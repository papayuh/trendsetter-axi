//! `trend density`: how many points fall in each cell of the plot, for a
//! scatter too full to read. The spread of x stands over the plot, that of y
//! beside it.

use std::collections::HashMap;

use super::forms::{block, clean, count, ink, many, number, of_kind, rows_left, Ask, Ramp, Sheet, Units, STEPS};
use super::group::{self, GroupLabel};
use super::{default_rows, draw_plot, draw_x_axis, paint_panel, rows, time_range, y_gutter, Options};
use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped, Unit};
use crate::scale::{place_ticks, time_ticks, x_cells, x_log_cells, y_linear, y_log_tight, CellScale, Grain, PlacedTick, XScale, YScale};
use crate::theme::Tone;
use crate::time::Zone;
use crate::under::{edges, Axes, Axis, Panel, Spot, Tiles, Under};
use crate::width::str_width;

/// Groups left out that are named before the rest are only counted.
const NAMED: usize = 4;
/// Rows of the spread over the plot, cells of the one beside it.
const OVER: usize = 2;
const BESIDE: usize = 8;
const LOWER: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const LEFT: [char; 9] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];

enum Across {
    Number(CellScale, bool),
    Time(XScale),
}

impl Across {
    fn cells(&self) -> usize {
        match self {
            Across::Number(s, _) => s.cells(),
            Across::Time(s) => s.cells,
        }
    }

    fn cell(&self, v: f64) -> usize {
        let cell = match self {
            Across::Number(s, log) => s.dot(if *log { v.log10() } else { v }) / 2,
            Across::Time(s) => s.dot(v) / 2,
        };
        cell.min(self.cells() - 1)
    }
}

/// The colour step of a count: equal steps are equal factors, for counts of a
/// crowd and of its edge differ by hundreds.
fn step_of(n: usize, most: usize) -> i32 {
    if most <= STEPS {
        // Every count has a colour of its own.
        return ((n - 1) * (STEPS - 1) / (most - 1).max(1)) as i32;
    }
    let t = (n as f64).ln() / (most as f64).ln();
    ((t * STEPS as f64 + 1e-9).floor() as i32).clamp(0, STEPS as i32 - 1)
}

struct Point(f64, f64, usize);

struct Plane {
    columns: (usize, usize),
    x_bounds: (f64, f64),
    y_bounds: (f64, f64),
    log_x: bool,
    log_y: bool,
    timed: bool,
    zone: Zone,
    unit: Option<Unit>,
    points: Vec<Point>,
}

struct Grid {
    across: Across,
    up: YScale,
    ticks: Vec<PlacedTick>,
    left: usize,
    w: usize,
    h: usize,
}

impl Grid {
    fn new(plane: &Plane, rows: usize, beside: usize, width: usize) -> Self {
        let (x0, x1) = plane.x_bounds;
        let (y0, y1) = plane.y_bounds;
        let mut up = match plane.log_y {
            true => y_log_tight(y0, y1, rows),
            false => y_linear(y0, y1, rows, false),
        }.with_marks(Resolution::Quadrant);
        if let Some(unit) = plane.unit {
            up.apply_unit(unit);
        }
        let left = y_gutter(&up);
        let avail = width.saturating_sub(left + beside).max(4);
        let across = match (plane.timed, plane.log_x) {
            (true, _) => Across::Time(XScale { min: x0, max: x1, cells: avail }),
            (_, true) => Across::Number(x_log_cells(x0, x1, avail), true),
            // The last label needs room of its own.
            _ => Across::Number(x_cells(x0, x1, avail), false),
        };
        let ticks = match &across {
            Across::Number(s, _) => s.flags(width - left),
            Across::Time(s) => {
                let grain = Grain::of(plane.points.iter().map(|p| p.0 as i64), &plane.zone);
                place_ticks(&time_ticks(s, grain, &plane.zone, width - left), s, width - left)
            }
        };
        let (w, h) = (across.cells(), up.rows());
        Self { across, up, ticks, left, w, h }
    }

    fn cell(&self, p: &Point) -> usize {
        (self.up.dot(p.1) / 2) * self.w + self.across.cell(p.0)
    }

    fn axes(&self, plane: &Plane) -> Axes {
        let (x, y) = plane.columns;
        let mut ys = edges(self.h, plane.y_bounds, plane.log_y, |v| self.h - 1 - self.up.dot(v) / 2);
        ys.reverse();
        Axes {
            across: Some(Axis::Edges {
                column: x, edges: edges(self.w, plane.x_bounds, plane.log_x, |v| self.across.cell(v)),
            }),
            up: Some(Axis::Edges { column: y, edges: ys }),
            said: Vec::new(),
        }
    }

    fn paint(&self, canvas: &mut Canvas, top: usize, colour: bool, ramp: &Ramp, most: usize,
             cells: impl Iterator<Item = (usize, usize)>) {
        let Self { left, w, h, .. } = *self;
        draw_plot(canvas, &self.up, &Pixels::new(w, h), left, top);
        if colour {
            paint_panel(canvas, (left, top), w, h, false);
        }
        // Paint alone: ink and paint of one colour are two tones in Apple's Terminal.
        for (i, n) in cells.filter(|&(_, n)| n > 0) {
            let at = (left + i % w, top + i / w);
            let step = step_of(n, most);
            if colour {
                let tone = ramp.tone(step);
                canvas.put(at.0, at.1, '█', Role::Paint { fg: tone, bg: tone }, None);
            } else {
                canvas.put(at.0, at.1, ramp.shade(step), Role::Mark, Some(0));
            }
        }
        draw_x_axis(canvas, &self.ticks, left, top + h);
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.z.is_some() {
        return Err(Error::new("density counts the points of one pair of columns").hint("drop -z"));
    }
    let y = match ask.ys[..] {
        [] => None,
        [y] => Some(super::forms::numeric(table, y, "-y")?),
        _ => return Err(Error::new("density takes one -y").hint("trend density FILE -x COL -y COL")),
    };
    let numbers = of_kind(table, Kind::Number, &[]);
    let open = |skip: &[Option<usize>]| {
        let real = |i: &&usize| !skip.contains(&Some(**i)) && crate::data::numbering(&table.columns[**i]).is_none();
        numbers.iter().find(real).copied()
    };
    let missing = || {
        Error::new("density needs two columns of numbers").hint("trend density FILE -x COL -y COL").hint(super::forms::columns_here(table))
    };
    let x = ask.x.or_else(|| open(&[y])).ok_or_else(missing)?;
    let y = y.or_else(|| open(&[Some(x)])).ok_or_else(missing)?;
    let timed = table.columns[x].kind == Kind::Time;
    if table.columns[x].kind == Kind::Text {
        return Err(Error::new(format!("-x {}: density needs numbers or times", clean(&table.columns[x].name)))
            .hint(super::forms::columns_here(table)));
    }
    let (log_x, log_y) = ((opts.log || opts.logx) && !timed, opts.log || opts.logy);
    let zone = match table.columns[x].values.iter().any(|v| matches!(v, Value::Time { naive: true, .. })) {
        true => Zone::Utc,
        false => opts.zone.clone(),
    };
    let (mut blank, mut below) = (0, 0);
    let mut points = Vec::new();
    for row in 0..table.row_count {
        let across = match table.columns[x].values[row] {
            Value::Time { ms, .. } => Some(ms as f64),
            _ => number(table, x, row),
        };
        match across.zip(number(table, y, row)) {
            None => blank += 1,
            Some((a, b)) if log_x && a <= 0.0 || log_y && b <= 0.0 => below += 1,
            Some((a, b)) => points.push(Point(a, b, row)),
        }
    }
    if points.is_empty() {
        return Err(Error::new("no points to plot").hint("check that -x and -y name columns with values in the same rows"));
    }
    let ends = |of: fn(&Point) -> f64| {
        points.iter().map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    let ((x0, x1), (y0, y1)) = (ends(|p| p.0), ends(|p| p.1));

    let (x_name, y_name) = (clean(&table.columns[x].name), clean(&table.columns[y].name));
    let units = Units::of(table, Some(y), opts);
    let title = opts.title.clone().unwrap_or_else(|| {
        let y = super::words::for_people(&y_name, opts.unit.as_deref());
        format!("{y} against {}", super::words::for_people(&x_name, None))
    });
    let mut notes = Vec::new();
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    if below > 0 {
        notes.push(format!("{} at or below 0 have no place on a log axis", many(below, "point", "points")));
    }
    notes.extend(table.notes.iter().cloned());
    let mut subtitle = vec![format!("{y_name} ↑"), format!("{x_name} →"), many(points.len(), "point", "points")];
    subtitle.extend(units.word().map(str::to_string));
    if timed {
        let grain = Grain::of([x0 as i64, x1 as i64].into_iter(), &zone);
        subtitle.push(time_range(x0 as i64, x1 as i64, grain, &zone));
    }
    if log_x || log_y {
        subtitle.push(match (log_x, log_y) {
            (true, true) => "both log scales".to_string(),
            (true, _) => format!("{x_name} on a log scale"),
            _ => format!("{y_name} on a log scale"),
        });
    }

    let plane = Plane {
        columns: (x, y), x_bounds: (x0, x1), y_bounds: (y0, y1), log_x, log_y, timed, zone,
        unit: opts.unit.as_deref().and_then(Unit::from_symbol).or(table.columns[y].unit), points,
    };
    let ramp = Ramp::between(0.0, 1.0, ask.ascii);
    if let Some(by) = ask.by {
        let sheet = Header { title, subtitle, notes };
        // `within` starts at 8; what it adds is how far the last try was too tall.
        let draw = |opts: &Options, less| (draw_groups(table, by, &plane, sheet.clone(), &ramp, opts, less - 8), ());
        return Ok(super::dist::within(opts, draw).0);
    }
    let (points, zone) = (&plane.points, &plane.zone);
    let width = opts.width;
    let roomy = width >= 64 && points.len() >= 30;
    let over = if roomy && opts.height.is_none_or(|h| h >= 22) { OVER } else { 0 };
    let beside = if roomy { BESIDE + 1 } else { 0 };
    let rows = rows_left(opts, &subtitle, &notes, default_rows(width) + 2 + over + 3).saturating_sub(over + 3).max(3);
    let colour = opts.surface == Surface::Colour;
    let grid = Grid::new(&plane, rows, beside, width);
    let Grid { w, h, left, .. } = grid;
    let mut held = vec![0usize; w * h];
    for p in points {
        held[grid.cell(p)] += 1;
    }
    let most = held.iter().copied().max().unwrap_or(1).max(1);

    // The cells, the fullest first, that together hold half of the points.
    let mut full: Vec<usize> = held.iter().copied().filter(|n| *n > 0).collect();
    full.sort_unstable_by(|a, b| b.cmp(a));
    let mut sum = 0;
    let half = full.iter().take_while(|n| {
        let more = sum * 2 < points.len();
        sum += **n;
        more
    });
    let half = half.count();
    // The middle of the points in the fullest cell says where it is.
    let peak = held.iter().position(|n| *n == most).unwrap_or(0);
    let inside: Vec<_> = points.iter().filter(|p| grid.cell(p) == peak).collect();
    let middle = |of: fn(&Point) -> f64| inside.iter().map(|p| of(p) / inside.len() as f64).sum::<f64>();
    let (px, py) = (middle(|p| p.0), middle(|p| p.1));
    // Along an even axis the fullest cell is a matter of luck, and no place.
    let along_x = !even(held[peak / w * w..][..w].to_vec());
    let along_y = !even((0..h).map(|r| held[r * w + peak % w]).collect());
    let summary = || {
        if points.len() < 30 || most == 1 {
            return String::new();
        }
        let short = |v: f64| format_value(two(v));
        let x_said = match timed {
            true => crate::scale::full_date(&crate::time::DateTime::from_ms(zone.wall_ms(px as i64))),
            false => short(px),
        };
        let percent = half as f64 / (w * h) as f64 * 100.0;
        let percent = if percent < 1.0 { "under 1%".to_string() } else { format!("{percent:.0}%") };
        let (across, up) = (format!("{x_name} {x_said}"), format!("{y_name} {}", units.sign(&short(py))));
        let place = match (along_x, along_y) {
            (true, true) => format!(", densest near {across}, {up}"),
            (true, false) => format!(", densest near {across} at any {y_name}"),
            (false, true) => format!(", densest near {up} at any {x_name}"),
            (false, false) => String::new(),
        };
        format!("half of the points fill {percent} of the plot{place}")
    };

    let mut sheet = Sheet::new(&title, &subtitle, summary, over + h + 3, notes, opts);
    let top = sheet.top + over;
    let canvas = &mut sheet.canvas;
    grid.paint(canvas, top, colour, &ramp, most, held.iter().copied().enumerate());
    canvas.lies_under((left, top, w, h), Tiles(grid.axes(&plane)));

    // The two spreads, each on a scale of its own.
    let quiet = ink(opts, Tone::Rest, false);
    if over > 0 {
        let mut sums = vec![0usize; w];
        held.iter().enumerate().for_each(|(i, n)| sums[i % w] += n);
        let high = *sums.iter().max().unwrap_or(&1);
        for (cx, &n) in sums.iter().enumerate().filter(|s| *s.1 > 0) {
            let eighths = (n * over * 8).div_ceil(high.max(1)).max(1);
            for k in 0..over {
                let part = eighths.saturating_sub(k * 8).min(8);
                if part > 0 {
                    canvas.put(left + cx, top - 1 - k, LOWER[part], block(opts, Tone::Rest, part), Some(0));
                    if k > 0 && colour {
                        canvas.underline(left + cx, top - 1 - k);
                    }
                }
            }
        }
    }
    if beside > 0 {
        let sums: Vec<usize> = held.chunks(w).map(|r| r.iter().sum()).collect();
        let high = *sums.iter().max().unwrap_or(&1);
        for (cy, &n) in sums.iter().enumerate().filter(|s| *s.1 > 0) {
            let eighths = (n * BESIDE * 8).div_ceil(high.max(1)).max(1);
            for k in 0..BESIDE {
                let part = eighths.saturating_sub(k * 8).min(8);
                if part > 0 {
                    canvas.put(left + w + 1 + k, top + cy, LEFT[part], quiet, Some(0));
                }
            }
        }
    }

    // The key: the steps in use, and what the ends count.
    let row = top + h + 2;
    let mut steps: Vec<i32> = full.iter().map(|&n| step_of(n, most)).collect();
    steps.sort_unstable();
    steps.dedup();
    let steps = if most > STEPS { (0..STEPS as i32).collect() } else { steps };
    canvas.text(left, row, "1", Role::TickLabel, None);
    let mut at = left + 2;
    if most > 1 {
        for step in steps {
            ramp.fill(canvas, (at, row), 2, step, "");
            at += 2;
        }
        let factor = (most as f64).powf(1.0 / STEPS as f64);
        let more = match most > STEPS {
            true => format!(", each colour ×{} the last", format_value((factor * 10.0).round() / 10.0)),
            false => String::new(),
        };
        let more = if colour { more } else { more.replace("colour", "shade") };
        let ends = format!("{} points in a cell", count(most));
        canvas.text(at + 1, row, &ends, Role::TickLabel, None);
        at += 1 + str_width(&ends);
        if at + str_width(&more) <= width {
            canvas.text(at, row, &more, Role::TickLabel, None);
        }
    } else {
        canvas.text(at, row, "point in a cell", Role::TickLabel, None);
    }

    let mut stats = Vec::new();
    if opts.stats {
        let n = points.len() as f64;
        let part = |name: &str, of: fn(&Point) -> f64| {
            let mut v: Vec<f64> = points.iter().map(of).collect();
            v.sort_by(f64::total_cmp);
            let at = |p: f64| full_grouped(derived(super::hist::percentile(&v, p)));
            let mean = v.iter().map(|x| x / n).sum::<f64>();
            format!("{name}: n={} min={} p25={} median={} p75={} max={} mean={}", count(v.len()), full_grouped(v[0]), at(0.25), at(0.5), at(0.75), full_grouped(v[v.len() - 1]), full_grouped(derived(mean)))
        };
        if !timed {
            stats.push(part(&x_name, |p| p.0));
        }
        stats.push(part(&y_name, |p| p.1));
        stats.push(format!("cells: {} of {} hold points, the fullest {} of {}", count(full.len()), count(w * h), count(most), count(points.len())));
    }
    Ok(sheet.done(stats, opts))
}

#[derive(Clone)]
struct Header {
    title: String,
    subtitle: Vec<String>,
    notes: Vec<String>,
}

#[derive(Debug)]
struct GroupCells {
    axes: Panel<Tiles>,
    w: usize,
    rows: HashMap<usize, Vec<usize>>,
}

impl Under for GroupCells {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        self.axes.at(x, y)
    }

    fn is_tiled(&self) -> bool {
        true
    }

    fn row_ids(&self, x: usize, y: usize) -> Option<&[usize]> {
        Some(self.rows.get(&(y * self.w + x)).map(Vec::as_slice).unwrap_or_default())
    }
}

fn draw_groups(
    table: &Table, by: usize, plane: &Plane, mut header: Header, ramp: &Ramp, opts: &Options, over: usize,
) -> Frame {
    let column = &table.columns[by];
    let mut ids = HashMap::new();
    let (mut names, mut sizes) = (Vec::new(), Vec::new());
    let mut of = Vec::with_capacity(plane.points.len());
    let mut plotted = Vec::with_capacity(plane.points.len());
    for &Point(_, _, row) in &plane.points {
        let id = *ids.entry(GroupLabel::of(column, row)).or_insert_with_key(|label| {
            let name = label.clone().caption(column);
            names.push(if *label == GroupLabel::Missing { format!("{name} [blank]") } else { name });
            sizes.push(0);
            names.len() - 1
        });
        of.push(id);
        sizes[id] += 1;
        plotted.push(row);
    }
    if let Some(note) = group::missing_note(table, by, &plotted) {
        header.notes.push(note);
    }
    header.subtitle.push(format!("by {}, shared axes and count scale", clean(&column.name)));
    let mut order: Vec<_> = (0..names.len()).collect();
    // Keep the fullest groups first when space is limited. Ties stay in file order.
    let layout = opts.height.map_or(32, |h| (h.saturating_sub(6 + over) / 7).max(1));
    let limit = opts.top.unwrap_or(8).min(layout).clamp(1, 32);
    if order.len() > limit {
        order.sort_by_key(|&id| std::cmp::Reverse(sizes[id]));
        let mut dropped = order.split_off(limit);
        order.sort_unstable();
        let held = |ids: &[usize]| ids.iter().map(|&id| sizes[id]).sum();
        header.notes.push(format!("{} not drawn ({})", many(dropped.len(), "group", "groups"), many(held(&dropped), "eligible point", "eligible points")));
        let more = dropped.split_off(if dropped.len() > NAMED + 1 { NAMED } else { dropped.len() });
        header.notes.extend(dropped.into_iter().map(|id| {
            format!("{}: {}", rows::key_name(&names[id], opts.width, opts.ascii), many(sizes[id], "point", "points"))
        }));
        if !more.is_empty() {
            header.notes.push(format!("{} more: {}", more.len(), many(held(&more), "point", "points")));
        }
    }

    let width = opts.width;
    let names: Vec<_> = order.iter().map(|&id| names[id].clone()).collect();
    let labels = rows::panel_labels(&names, width, opts, &mut header.notes);
    let n = order.len();
    let room = rows_left(opts, &header.subtitle, &header.notes, n * (default_rows(width) / 2 + 4) + 1);
    let rows = (room.saturating_sub(1 + over) / n).saturating_sub(4).clamp(3, 40);
    let grid = Grid::new(plane, rows, 0, width);
    let mut panels = (0..n).map(|_| HashMap::<usize, Vec<usize>>::new()).collect::<Vec<_>>();
    let mut slot = vec![None; sizes.len()];
    for (i, &id) in order.iter().enumerate() {
        slot[id] = Some(i);
    }
    for (p, id) in plane.points.iter().zip(of) {
        if let Some(i) = slot[id] {
            panels[i].entry(grid.cell(p)).or_default().push(p.2);
        }
    }
    let most = panels.iter().flat_map(|p| p.values().map(Vec::len)).max().unwrap_or(1);
    let step = grid.h + 4;
    let mut sheet = Sheet::new(&header.title, &header.subtitle, String::new, n * step + 1, header.notes, opts);
    let canvas = &mut sheet.canvas;
    let axes = grid.axes(plane);
    for (i, held) in panels.into_iter().enumerate() {
        let row = sheet.top + i * step;
        canvas.text(0, row, &labels[i], Role::Title, None);
        let n = many(sizes[order[i]], "point", "points");
        if str_width(&labels[i]) + 2 + str_width(&n) <= width {
            canvas.text(str_width(&labels[i]) + 2, row, &n, Role::Subtitle, None);
        }
        grid.paint(canvas, row + 1, opts.surface == Surface::Colour, ramp, most, held.iter().map(|(&i, r)| (i, r.len())));
        if opts.ascii && opts.surface == Surface::Plain {
            // ASCII maps the dotted rules to the same glyph as the lightest shade.
            for tick in &grid.up.ticks {
                for x in grid.left..grid.left + grid.w {
                    let y = row + 1 + tick.row;
                    let cell = canvas.get(x, y);
                    if cell.dash && matches!(cell.role, Role::Rule | Role::ZeroRule) {
                        canvas.put(x, y, '-', Role::XTick, None);
                    }
                }
            }
        }
        let under = Panel { of: Some((by, names[i].clone())), under: Tiles(axes.clone()) };
        canvas.lies_under((grid.left, row + 1, grid.w, grid.h), GroupCells { axes: under, w: grid.w, rows: held });
    }
    let row = sheet.top + n * step;
    let prefix = "Points per cell: 1";
    canvas.text(0, row, prefix, Role::TickLabel, None);
    let mut at = str_width(prefix) + 1;
    let steps: Vec<_> = if most > STEPS { (0..STEPS as i32).collect() } else { (1..=most).map(|n| step_of(n, most)).collect() };
    for step in steps {
        ramp.fill(canvas, (at, row), 1, step, "");
        at += 1;
    }
    if most > 1 {
        canvas.text(at + 1, row, &count(most), Role::TickLabel, None);
    }
    let stats = if opts.stats {
        order.iter().enumerate().map(|(i, &id)| format!("{}: {} plotted", names[i], many(sizes[id], "point", "points"))).collect()
    } else {
        Vec::new()
    };
    sheet.done(stats, opts)
}

/// To two digits.
fn two(v: f64) -> f64 {
    if v == 0.0 {
        return v;
    }
    format!("{v:.1e}").parse().unwrap_or(v)
}

/// Whether the fullest of these cells holds no more than chance or a tenth
/// puts there over the middle one.
fn even(mut counts: Vec<usize>) -> bool {
    counts.sort_unstable();
    let middle = counts[counts.len() / 2] as f64;
    counts[counts.len() - 1] as f64 <= middle + (4.0 * middle.sqrt()).max(middle / 10.0)
}
