//! `--by` a few groups: a small panel each on shared axes, and a sentence that
//! answers per group with the slope of a straight-line fit.

use super::*;
use crate::num::group_thousands;

/// The most groups that get a panel each; more stay on one plot.
pub const MOST: usize = 4;
/// Fewer points than this give no slope.
const FITTED: usize = 8;
const GAP: usize = 2;
/// The narrowest plot worth standing beside another.
const NARROW: usize = 20;

/// The least-squares line of one group, in the values themselves.
struct Line {
    slope: f64,
    at_zero: f64,
}

/// Why a group has no slope.
enum Without {
    Few,
    Still,
}

fn line(points: &[(f64, f64)]) -> std::result::Result<Line, Without> {
    let n = points.len() as f64;
    if points.len() < FITTED {
        return Err(Without::Few);
    }
    if points.iter().all(|p| p.0 == points[0].0) {
        return Err(Without::Still);
    }
    let mean_x: f64 = points.iter().map(|p| p.0 / n).sum();
    let mean_y: f64 = points.iter().map(|p| p.1 / n).sum();
    let across: f64 = points.iter().map(|p| (p.0 - mean_x).powi(2)).sum();
    let both: f64 = points.iter().map(|p| (p.0 - mean_x) * (p.1 - mean_y)).sum();
    let slope = both / across;
    let at_zero = mean_y - slope * mean_x;
    match slope.is_finite() && at_zero.is_finite() {
        true => Ok(Line { slope, at_zero }),
        false => Err(Without::Still),
    }
}

/// The step of x a slope is told over: 1 or 5 times a power of ten, whichever
/// is nearest a tenth of the range; 2 as well where all of x spans under 10.
fn step_of(range: f64) -> f64 {
    let tenth = range / 10.0;
    if !(tenth > 0.0 && tenth.is_finite()) {
        return 1.0;
    }
    let ten = 10f64.powf(tenth.log10().floor());
    let near = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .filter(|&k| k != 2.0 || range < 10.0)
        .map(|k| k * ten)
        .min_by(|a, b| (a - tenth).abs().total_cmp(&(b - tenth).abs()));
    derived(near.unwrap_or(1.0))
}

/// Unit words a column name ends in, after an underscore.
const UNITS: [&str; 27] = [
    "km", "mi", "miles", "m", "cm", "mm", "kg", "g", "lb", "hours", "hrs", "h", "min", "mins", "s",
    "sec", "ms", "days", "weeks", "months", "years", "yrs", "l", "ml", "kwh", "mb", "gb",
];

/// `per 10,000 km`, `per absence`, `per 2 absences`; `per 500 more price` for
/// a name that has neither a unit nor a plural.
fn per(column: &str, said: &str, step: f64) -> String {
    let number = full_grouped(step);
    let one = step == 1.0;
    let unit = column
        .rsplit_once('_')
        .map(|(_, last)| last)
        .filter(|last| UNITS.contains(&last.to_lowercase().as_str()));
    if let Some(unit) = unit {
        return match one {
            true => format!("per {unit}"),
            false => format!("per {number} {unit}"),
        };
    }
    let mut words: Vec<String> = said.split(' ').map(str::to_string).collect();
    let plural = words.iter_mut().find(|w| {
        w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is")
    });
    match plural {
        Some(word) if one => {
            match word.strip_suffix("ies") {
                Some(stem) => *word = format!("{stem}y"),
                None => {
                    word.pop();
                }
            }
            format!("per {}", words.join(" "))
        }
        Some(_) => format!("per {number} {said}"),
        None => format!("per {number} more {said}"),
    }
}

/// Two significant digits of a slope's size.
fn two_digits(v: f64) -> String {
    let step = 10f64.powf(v.abs().log10().floor() - 1.0);
    let v = derived((v.abs() / step).round() * step);
    full_grouped(v)
}

/// A group in a sentence: `section A` for a short name, else the name.
fn called(column: &str, name: &str) -> String {
    let name = name.replace(char::is_control, " ");
    let short = name.chars().count() <= 3 || name.parse::<f64>().is_ok();
    match short {
        true => format!("{column} {name}"),
        false => name,
    }
}

fn counted(n: usize, one: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{} {one}{s}", group_thousands(&n.to_string()))
}

/// The groups of `by` that the points fall in.
pub fn groups(table: &Table, spec: &ScatterSpec) -> usize {
    gather(table, spec, &[]).map_or(0, |d| d.groups.len())
}

pub fn render(table: &Table, spec: &ScatterSpec, opts: &Options) -> Result<Frame> {
    let inner = opts.content();
    let mut frame = draw_panels(table, spec, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        frame = draw_panels(table, spec, &inner.without_summary())?;
    }
    opts.card(&mut frame);
    Ok(frame)
}

fn draw_panels(table: &Table, spec: &ScatterSpec, opts: &Options) -> Result<Frame> {
    let data = gather(table, spec, &opts.order)?;
    let (x_column, y_column) = (&table.columns[spec.x], &table.columns[spec.y]);
    let by_column = spec.by.map(|c| words::for_people(&table.columns[c].name, None)).unwrap_or_default();
    let width = opts.width;
    let n = data.points.len();
    let panels = data.groups.len().max(1);

    let symbol = opts.unit.as_deref().and_then(Unit::from_symbol);
    let word = opts.unit.clone().filter(|u| symbol.is_none() && !u.is_empty());
    let y_unit = if opts.unit.is_some() { symbol } else { y_column.unit };
    let one = noun(opts.unit.as_deref());
    let title = opts.title.clone().unwrap_or_else(|| {
        let y = words::for_people(&y_column.name, opts.unit.as_deref());
        format!("{y} against {} by {by_column}", words::for_people(&x_column.name, None))
    });
    let sorted = |pick: fn(&(f64, f64, usize)) -> f64| {
        let mut v: Vec<f64> = data.points.iter().map(pick).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let (xs, ys) = (sorted(|p| p.0), sorted(|p| p.1));
    let (x0, x1, y0, y1) = (xs[0], xs[n - 1], ys[0], ys[n - 1]);
    let (y0, y1) = opts.level.map_or((y0, y1), |v| (y0.min(v), y1.max(v)));
    let names = (x_column.name.as_str(), y_column.name.as_str());
    let (x_log, y_log) = log_axes(&xs, &with_level(ys.clone(), opts), names, opts)?;
    let across = |v: f64| if x_log { v.log10() } else { v };
    let said_x = words::for_people(&x_column.name, None);
    let said_y = words::for_people(&y_column.name, opts.unit.as_deref());

    let held: Vec<Vec<(f64, f64)>> = (0..panels)
        .map(|g| data.points.iter().filter(|p| p.2 == g).map(|p| (p.0, p.1)).collect())
        .collect();
    let fits: Vec<std::result::Result<Line, Without>> = held.iter().map(|p| line(p)).collect();

    // `falls about £690 per 10,000 km in Hatchback (120 points), £1,100 in
    // SUV; in Classic it hardly changes (£10)`.
    let step = step_of(x1 - x0);
    // A change over the whole of x under this is none to speak of.
    let small = (percentile(&ys, 0.75) - percentile(&ys, 0.25)) / 10.0;
    let still = |fit: &Line| fit.slope == 0.0 || (fit.slope * (x1 - x0)).abs() < small;
    // The sign of the money says what a `_gbp` at the end of the name would.
    let money = matches!(y_unit, Some(Unit::Prefix(_)));
    let said_of_y = y_column
        .name
        .rsplit_once('_')
        .filter(|(_, last)| money && ["gbp", "usd", "eur"].contains(&last.to_lowercase().as_str()))
        .map_or_else(|| said_y.clone(), |(head, _)| words::for_people(head, None));
    let sentence = |counts: bool| {
        let per = per(&x_column.name, &said_x, step);
        let mut said = String::new();
        let mut last = None;
        // The unit word once, and not where the name says it.
        let mut worded = false;
        let mut amount = |slope: f64| {
            let number = if slope == 0.0 { "0".to_string() } else { two_digits(slope * step) };
            let number = y_unit.map_or(number.clone(), |u| u.apply(&number));
            let word = word.as_ref().filter(|w| !worded && !repeats(&said_y, w));
            worded = true;
            word.map_or(number.clone(), |w| format!("{number} {w}"))
        };
        let fitted = fits.iter().enumerate().filter_map(|(g, f)| Some((g, f.as_ref().ok()?)));
        let count_of = |g: usize| match counts {
            true => format!(" ({})", counted(held[g].len(), one)),
            false => String::new(),
        };
        for (g, fit) in fitted.clone().filter(|f| !still(f.1)) {
            let name = called(&by_column, &data.groups[g]);
            let count = count_of(g);
            let verb = if fit.slope > 0.0 { "rises" } else { "falls" };
            let a = amount(fit.slope);
            let part = match last {
                // The same direction is not said again, nor the words with it.
                Some(before) if before == verb => {
                    let short = data.groups[g].replace(char::is_control, " ");
                    format!("{a} in {short}{count}")
                }
                _ => format!("{verb} about {a} {per} in {name}{count}"),
            };
            said = match said.is_empty() {
                true => format!("on a straight-line fit, {said_of_y} {part}"),
                false => format!("{said}, {part}"),
            };
            last = Some(verb);
        }
        for (g, fit) in fitted.filter(|f| still(f.1)) {
            let name = called(&by_column, &data.groups[g]);
            let count = count_of(g);
            let a = amount(fit.slope);
            said = match said.is_empty() {
                true => format!("on a straight-line fit, {said_of_y} hardly changes in {name}{count} ({a} {per})"),
                false => format!("{said}; in {name}{count} it hardly changes ({a})"),
            };
        }
        for (g, fit) in fits.iter().enumerate() {
            let Err(why) = fit else { continue };
            let name = called(&by_column, &data.groups[g]);
            let why = match why {
                Without::Few => format!("only {}", counted(held[g].len(), one)),
                Without::Still => format!("the same {said_x} at every point"),
            };
            let part = format!("no slope for {name} ({why})");
            said = if said.is_empty() { part } else { format!("{said}, {part}") };
        }
        said
    };
    // Every group is answered, however many lines that takes when narrow.
    let sides = |of: &[(f64, f64)]| reference::Sides::of(of.iter().copied(), opts);
    let level_said = reference::name(opts, |v| y_unit.map_or(v.to_string(), |u| u.apply(v)));
    let all: Vec<(f64, f64)> = data.points.iter().map(|p| (p.0, p.1)).collect();
    let sides_said = sides(&all).map(|s| s.said(one, &level_said));
    let told = || {
        if data.too_large > 0 {
            return String::new();
        }
        let short = sentence(false);
        let bare = short.strip_prefix("on a straight-line fit, ").map(str::to_string);
        // The slopes there are go before the groups that have none.
        let cut = |s: String| {
            let slopes = s.split("; ").next().unwrap_or_default();
            let slopes = slopes.split(", no slope for ").next().unwrap_or_default().to_string();
            // At the least the first group's.
            let first = [", rises ", ", falls "].iter().filter_map(|w| slopes.find(w)).min();
            let first = slopes[..first.unwrap_or(slopes.len())].to_string();
            [s, slopes, first]
        };
        let fits = |s: &String| s.chars().count() <= super::super::HEADLINE;
        [Some(sentence(true)), Some(short), bare].into_iter().flatten().map(cut).fold(None, |held: Option<String>, all| held.or_else(|| all.into_iter().find(fits))).unwrap_or_default()
    };
    let summary = opts.summary_within(if width < 60 { 7 } else { 3 }, || beside(sides_said.as_ref(), told(), width));

    let mut parts = vec![format!("{said_y} ↑"), format!("{said_x} →")];
    parts.extend(word.clone().filter(|w| w != "points" && !repeats(&said_y, w)));
    parts.push(counted(n, one));
    match (x_log, y_log) {
        (true, true) => parts.push("both on log scales".to_string()),
        (true, false) => parts.push(format!("{said_x} on a log scale")),
        (false, true) => parts.push(format!("{said_y} on a log scale")),
        (false, false) => {}
    }
    parts.push("same scales in every panel".to_string());
    if opts.live {
        parts.push("live".to_string());
    }
    let subtitle = wrap_parts(&parts, width);
    let head = 1 + subtitle.len() + summary.len() + 1;

    let scale = |rows: usize| {
        let mut y = if y_log {
            y_log_tight(y0, y1, rows).with_marks(opts.marks)
        } else {
            y_linear(y0, y1, rows, false).with_marks(opts.marks)
        };
        if let Some(level) = opts.level {
            reference::tick(&mut y, level);
        }
        if let Some(u) = y_unit {
            y.apply_unit(u);
        }
        y
    };
    // As many across as stay wide enough, all of them or two.
    let fits_across = |columns: usize, gutter: usize| {
        width.saturating_sub(columns * gutter + (columns - 1) * GAP) / columns >= NARROW
    };
    let mut rows = (width / 10).clamp(6, 10);
    if let Some(height) = opts.height.filter(|_| opts.track_rows) {
        let gutter = y_gutter(&scale(rows));
        let columns = [panels, 2, 1].into_iter().find(|&c| c <= panels && fits_across(c, gutter)).unwrap_or(1);
        rows = (height.min(super::MAX_HEIGHT).saturating_sub(head + 3) / panels.div_ceil(columns)).saturating_sub(3).max(3);
    }
    let (y, gutter, columns) = loop {
        let y = scale(rows);
        let gutter = y_gutter(&y);
        let columns = [panels, 2, 1]
            .into_iter()
            .find(|&c| c <= panels && fits_across(c, gutter))
            .unwrap_or(1);
        let total = head + panels.div_ceil(columns) * (y.rows() + 3);
        match opts.height {
            Some(h) if total > h && rows > 3 => rows -= 1,
            _ => break (y, gutter, columns),
        }
    };
    let power = y.power.map(power_text);
    let room = (width.saturating_sub((columns - 1) * GAP) / columns).saturating_sub(gutter);
    let x = x_scale(x0, x1, room, x_column.unit, x_log);
    let (w, h) = (x.cells(), y.rows());
    let fine = opts.marks == Resolution::Braille;
    let per_row = opts.marks.rows();
    let step = gutter + room + GAP;
    // A panel: header, the plot, the x labels, a blank.
    let block = 1 + h + 1 + 1;
    let grid_rows = panels.div_ceil(columns);
    let below = head + grid_rows * block - 1;

    let mut indexed = opts.track_rows.then(|| vec![vec![Vec::new(); w * h]; panels]);
    if let Some(ids) = &mut indexed {
        for (&(px, py, group), &id) in data.points.iter().zip(&data.rows) {
            let (dx, dy) = (x.dot(across(px)), y.dot(py));
            let row = if fine { dy / per_row } else { y.nearest_row(py) };
            ids[group][row * w + dx / 2].push(id);
        }
    }
    let mut notes = Vec::new();
    let mut crowded = false;
    let counts: Vec<Vec<u32>> = (0..panels)
        .map(|g| {
            let mut cells = vec![0u32; w * h];
            for &(px, py) in &held[g] {
                let (dx, dy) = (x.dot(across(px)), y.dot(py));
                let row = if fine { dy / per_row } else { y.nearest_row(py) };
                cells[row * w + dx / 2] += 1;
            }
            crowded |= cells.iter().any(|&c| c > 1);
            cells
        })
        .collect();
    if crowded && !fine {
        notes.push(match opts.surface {
            Surface::Plain => format!("· one {one}, • two or three, ● four or more"),
            Surface::Colour => format!("● holds two or more {one}s"),
        });
    }
    if data.missing > 0 {
        let rows = if data.missing == 1 { "row" } else { "rows" };
        notes.push(format!("{} {rows} with a missing value skipped", data.missing));
    }
    if data.too_large > 0 {
        notes.push(format!("{} values beyond 1e300 not shown", data.too_large));
    }
    notes.extend(data.ungrouped.clone());
    notes.extend(table.notes.iter().cloned());
    let note_lines = wrap_notes(&notes, width);
    let height = match note_lines.is_empty() {
        true => below,
        false => below + 1 + note_lines.len(),
    };

    let mut canvas = Canvas::new(width, height);
    canvas.text(0, 0, &truncate(&title, width), Role::Title, None);
    for (i, line) in subtitle.iter().enumerate() {
        canvas.text(0, 1 + i, line, Role::Subtitle, None);
    }
    draw_summary(&mut canvas, &summary, 1 + subtitle.len());
    for (g, cells) in counts.iter().enumerate() {
        let left = (g % columns) * step + gutter;
        let header = head + (g / columns) * block;
        let top = header + 1;
        let name = data.groups[g].replace(char::is_control, " ");
        let mut label = format!("{name} · {}", counted(held[g].len(), one));
        if str_width(&label) > room {
            label = format!("{name} · {}", group_thousands(&held[g].len().to_string()));
        }
        // As much of each side as there is room for.
        if let Some(s) = sides(&held[g]) {
            let both = [format!("{label} · {} above, {} below", s.above, s.below), format!("{label} · {} above", s.above)];
            label = both.into_iter().find(|l| str_width(l) <= room).unwrap_or(label);
        }
        if let Some(p) = &power {
            label = format!("{label} · {p}");
        }
        canvas.text(left, header, &truncate(&label, room), Role::Label, None);
        let mut dots = Pixels::new(if fine { w } else { 0 }, h);
        if fine {
            for &(px, py) in &held[g] {
                dots.set(x.dot(across(px)), y.dot(py), 0);
            }
        }
        // `draw_plot` puts its labels left of the plot it is given.
        draw_plot(&mut canvas, &y, &dots, left, top);
        for (at, &count) in cells.iter().enumerate().filter(|c| *c.1 > 0) {
            let (cx, cy) = (left + at % w, top + at / w);
            let ch = if fine { canvas.get(cx, cy).ch } else { dot(count, opts.surface) };
            canvas.put(cx, cy, ch, Role::Mark, Some(0));
        }
        if opts.surface == Surface::Colour {
            paint_panel(&mut canvas, (left, top), w, h, false);
        }
        draw_reference(&mut canvas, (&x, x_log), &y, (left, top), opts);
        let ticks = x.flags((w + 2).min(width.saturating_sub(left)));
        draw_x_axis(&mut canvas, &ticks, left, top + h);
        let of = spec.by.map(|by| (by, data.groups[g].clone()));
        let under = under::Panel { of, under: cells_of(spec, &x, x_log, &y) };
        let rect = (left, top, w, h);
        match &mut indexed {
            Some(ids) => canvas.lies_under(rect, under::Indexed { under, width: w, rows: std::mem::take(&mut ids[g]) }),
            None => canvas.lies_under(rect, under),
        }
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, below + 1 + i, line, Role::Note, None);
    }

    // What `--stats` says of the one plot, with the fit of each group after
    // its first line.
    let stats = if opts.stats {
        let mut lines = super::draw(table, spec, opts)?.0.meta.stats;
        let each = fits.iter().enumerate().map(|(g, fit)| {
            let name = data.groups[g].replace(char::is_control, " ");
            let count = held[g].len();
            match fit {
                Ok(f) => {
                    let flagged: Vec<(f64, f64, usize)> = held[g].iter().map(|p| (p.0, p.1, 0)).collect();
                    let r = correlation(&flagged).map_or(String::new(), |r| format!(" r={}", full(derived(r))));
                    format!(
                        "{name}: n={count} slope={} intercept={}{r}",
                        full(derived(f.slope)),
                        full(derived(f.at_zero))
                    )
                }
                Err(_) => format!("{name}: n={count} no slope"),
            }
        });
        let at = lines.len().min(1);
        lines.splice(at..at, each);
        lines
    } else {
        Vec::new()
    };
    Ok(Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta: Meta {
            plots: Vec::new(),
            notes,
            merged_cells: 0,
            marks: Vec::new(),
            stats,
        },
    })
}
