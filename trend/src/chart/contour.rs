//! `trend contour`: lines of equal height. Of points, each line holds a share
//! of them, by a Gaussian kernel density; with `-z`, the lines join equal
//! values of a table that holds one for every x and y.

use super::forms::{clean, columns_here, many, number, numeric, of_kind, rows_left, Ask, Ramp, Sheet, Units, STEPS};
use super::{default_rows, draw_plot, draw_x_axis, paint_panel, y_gutter, Options};
use crate::canvas::{Pixels, Resolution, Role};
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped};
use crate::scale::{x_cells, y_linear};
use crate::theme::Tone;
use crate::width::str_width;

/// The shares of the points that the lines hold, from the outermost in.
const SHARES: [f64; 4] = [0.95, 0.75, 0.5, 0.25];
/// Kernels beyond this many of their widths add nothing.
const REACH: f64 = 5.0;
/// Points beyond which those of one spot are taken together.
const MANY: usize = 3000;
/// Fewer say little about where the crowd lies.
const FEW: usize = 30;

/// Heights on the grid of dots: two across a cell, four down. `NaN` where
/// nothing is known.
struct Field {
    w: usize,
    h: usize,
    at: Vec<f64>,
}

impl Field {
    fn get(&self, x: usize, y: usize) -> f64 {
        self.at[y * self.w + x]
    }

    /// Whether the line at `level` runs through this dot: it lies at or above
    /// the level and a neighbour below it.
    fn on_line(&self, x: usize, y: usize, level: f64) -> bool {
        let under = |x: usize, y: usize| self.get(x, y) < level;
        self.get(x, y) >= level
            && (x > 0 && under(x - 1, y)
                || y > 0 && under(x, y - 1)
                || x + 1 < self.w && under(x + 1, y)
                || y + 1 < self.h && under(x, y + 1))
    }
}

/// Scott's rule in two dimensions, as `scipy.stats.gaussian_kde` has it: the
/// covariance of the kernel is that of the points times this squared.
fn scott(n: usize) -> f64 {
    (n as f64).powf(-1.0 / 6.0)
}

/// Variances and covariance.
fn spread(points: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = points.len() as f64;
    let (mx, my) = points.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n));
    let (xx, yy, xy) = points.iter().fold((0.0, 0.0, 0.0), |s, p| {
        let (a, b) = (p.0 - mx, p.1 - my);
        (s.0 + a * a, s.1 + b * b, s.2 + a * b)
    });
    (xx / (n - 1.0), yy / (n - 1.0), xy / (n - 1.0))
}

/// The density of `points`, given in dots, on a grid of `w` by `h` dots, up to
/// a factor. `None` where the points lie on one line.
fn density(points: &[(f64, f64)], w: usize, h: usize) -> Option<Field> {
    let (xx, yy, xy) = spread(points);
    let f = scott(points.len()).powi(2);
    let (xx, yy, xy) = (xx * f, yy * f, xy * f);
    let det = xx * yy - xy * xy;
    if det.is_nan() || det <= 1e-9 * xx * yy {
        return None;
    }
    let (a, b, c) = (yy / det, xx / det, -xy / det);
    // Many points: one for each quarter of a dot, as heavy as all in it.
    let mut heavy: Vec<(f64, f64, f64)> = Vec::new();
    if points.len() > MANY {
        let mut held = std::collections::BTreeMap::new();
        for p in points {
            *held.entry(((p.0 * 2.0).floor() as i64, (p.1 * 2.0).floor() as i64)).or_insert(0.0) += 1.0;
        }
        heavy.extend(held.into_iter().map(|((x, y), n)| ((x as f64 + 0.5) / 2.0, (y as f64 + 0.5) / 2.0, n)));
    } else {
        heavy.extend(points.iter().map(|p| (p.0, p.1, 1.0)));
    }
    let (rx, ry) = (xx.sqrt() * REACH, yy.sqrt() * REACH);
    let mut at = vec![0.0; w * h];
    // Heights at every second dot across, the ones between are their mean,
    // where the kernel is wide enough not to show it.
    let skip = if xx.sqrt() > 4.0 { 2 } else { 1 };
    for (px, py, n) in heavy {
        let rows = (py - ry).floor().max(0.0) as usize..((py + ry).ceil().max(0.0) as usize).min(h);
        for y in rows {
            let dy = y as f64 + 0.5 - py;
            let from = (px - rx).floor().max(0.0) as usize;
            let to = ((px + rx).ceil().max(0.0) as usize).min(w);
            for x in (from.next_multiple_of(skip)..to).step_by(skip) {
                let dx = x as f64 + 0.5 - px;
                at[y * w + x] += n * (-0.5 * (a * dx * dx + b * dy * dy + 2.0 * c * dx * dy)).exp();
            }
        }
    }
    if skip == 2 {
        for row in at.chunks_mut(w) {
            for x in (1..w).step_by(2) {
                row[x] = if x + 1 < w { (row[x - 1] + row[x + 1]) / 2.0 } else { row[x - 1] };
            }
        }
    }
    Some(Field { w, h, at })
}

/// Values between those of a grid, straight along each side. `xs` and `ys`
/// are its lines, in dots and rising.
fn between(xs: &[f64], ys: &[f64], held: &[Option<f64>], w: usize, h: usize) -> Field {
    let find = |lines: &[f64], v: f64| -> Option<(usize, f64)> {
        let last = lines.len() - 1;
        if v < lines[0] - 1.0 || v > lines[last] + 1.0 {
            return None;
        }
        let i = lines.partition_point(|l| *l <= v).clamp(1, last) - 1;
        Some((i, ((v - lines[i]) / (lines[i + 1] - lines[i])).clamp(0.0, 1.0)))
    };
    let mut at = vec![f64::NAN; w * h];
    for y in 0..h {
        let Some((j, u)) = find(ys, y as f64 + 0.5) else { continue };
        for x in 0..w {
            let Some((i, t)) = find(xs, x as f64 + 0.5) else { continue };
            let of = |i: usize, j: usize| held[j * xs.len() + i];
            if let (Some(a), Some(b), Some(c), Some(d)) = (of(i, j), of(i + 1, j), of(i, j + 1), of(i + 1, j + 1)) {
                at[y * w + x] = (a * (1.0 - t) + b * t) * (1.0 - u) + (c * (1.0 - t) + d * t) * u;
            }
        }
    }
    Field { w, h, at }
}

/// Round heights between `lo` and `hi`, five to nine of them.
fn heights(lo: f64, hi: f64) -> Vec<f64> {
    let raw = (hi - lo) / 8.0;
    let ten = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|m| m * ten).find(|s| *s >= raw * 0.999).unwrap_or(raw);
    let first = (lo / step).floor() as i64 + 1;
    (first..first + 12).map(|k| crate::num::tidy(k as f64 * step)).take_while(|v| *v < hi).filter(|v| *v > lo).collect()
}

/// A height for every x and y: the lines of the grid, rising, and its values
/// row by row. `None` where a spot has none.
pub(super) struct Grid {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub held: Vec<Option<f64>>,
}

/// The grid that rows of x, y and height make, the mean where a spot has
/// several; an error where they make none.
pub(super) fn grid_of(
    points: &[(f64, f64, f64)],
    (kind, x, y, z): (&str, &str, &str, &str),
    notes: &mut Vec<String>,
) -> Result<Grid> {
    let lines = |of: fn(&(f64, f64, f64)) -> f64| {
        let mut v: Vec<f64> = points.iter().map(of).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let (xs, ys) = (lines(|p| p.0), lines(|p| p.1));
    if xs.len() < 2 || ys.len() < 2 {
        let one = if xs.len() < 2 { x } else { y };
        return Err(Error::new(format!("{kind} -z needs a grid, {one} holds {}", if points.is_empty() { "nothing" } else { "one value" })));
    }
    let spots = xs.len().saturating_mul(ys.len());
    if spots > points.len().saturating_mul(2) {
        return Err(Error::new(format!("{kind} -z needs {z} for every {x} and {y}"))
            .hint(format!("here {} hold {} of {} spots", many(points.len(), "row", "rows"), points.len(), super::forms::count(spots)))
            .hint("trend heat groups such rows, trend contour without -z shows where they lie"));
    }
    let mut held = vec![(0.0, 0usize); spots];
    for p in points {
        let at = |v: &[f64], x: f64| v.partition_point(|l| *l < x);
        let cell = &mut held[at(&ys, p.1) * xs.len() + at(&xs, p.0)];
        *cell = (cell.0 + p.2, cell.1 + 1);
    }
    if held.iter().any(|c| c.1 > 1) {
        notes.push("several rows for a spot: averaged".to_string());
    }
    let empty = held.iter().filter(|c| c.1 == 0).count();
    if empty > 0 {
        notes.push(format!("{} of {} without a value: nothing drawn there", super::forms::count(empty), many(spots, "spot", "spots")));
    }
    let held: Vec<Option<f64>> = held.into_iter().map(|(sum, n)| (n > 0).then(|| sum / n as f64)).collect();
    let first = held.iter().flatten().next();
    if held.iter().flatten().all(|v| Some(v) == first) {
        return Err(Error::new(format!("no {kind}: {z} holds one value throughout")));
    }
    Ok(Grid { xs, ys, held })
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a contour chart").hint("one chart per group: --where COL=VALUE"));
    }
    let y = match ask.ys[..] {
        [] => None,
        [y] => Some(numeric(table, y, "-y")?),
        _ => return Err(Error::new("contour takes one -y").hint("trend contour FILE -x COL -y COL")),
    };
    if let Some(z) = ask.z {
        numeric(table, z, "-z")?;
    }
    let numbers = of_kind(table, Kind::Number, &[]);
    let open = |skip: &[Option<usize>]| {
        let real = |i: &&usize| !skip.contains(&Some(**i)) && crate::data::numbering(&table.columns[**i]).is_none();
        numbers.iter().find(real).copied()
    };
    let missing = || {
        Error::new("contour needs two columns of numbers").hint("trend contour FILE -x COL -y COL, and -z COL for heights").hint(columns_here(table))
    };
    let x = ask.x.or_else(|| open(&[y, ask.z])).ok_or_else(missing)?;
    numeric(table, x, "-x")?;
    let y = y.or_else(|| open(&[Some(x), ask.z])).ok_or_else(missing)?;

    let mut blank = 0;
    let mut points: Vec<(f64, f64, f64)> = Vec::new();
    for row in 0..table.row_count {
        let z = ask.z.map_or(Some(0.0), |z| number(table, z, row));
        match (number(table, x, row), number(table, y, row), z) {
            (Some(a), Some(b), Some(c)) => points.push((a, b, c)),
            _ => blank += 1,
        }
    }
    let ends = |of: fn(&(f64, f64, f64)) -> f64| {
        points.iter().map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    let ((x0, x1), (y0, y1), (z0, z1)) = (ends(|p| p.0), ends(|p| p.1), ends(|p| p.2));
    let hint = "trend scatter shows every point";
    if points.len() < 3 {
        return Err(Error::new(format!("contour needs more points, found {}", points.len())).hint(hint));
    }
    if x0 == x1 || y0 == y1 {
        let c = if x0 == x1 { x } else { y };
        return Err(Error::new(format!("no contour: {} holds one value throughout", clean(&table.columns[c].name))).hint(hint));
    }

    let name = |c: usize| clean(&table.columns[c].name);
    let units = Units::of(table, ask.z.or(Some(y)), opts);
    let mut notes = Vec::new();
    let subtitle = vec![
        format!("{} ↑", name(y)),
        format!("{} →", name(x)),
        match ask.z {
            Some(z) => format!("each line joins equal {}{}", name(z), units.word().map_or(String::new(), |u| format!(" ({u})"))),
            None => format!("{} · each line holds a share of them", many(points.len(), "point", "points")),
        },
    ];
    if ask.z.is_none() && points.len() < FEW {
        notes.push(format!("{} are few for a line to be trusted", many(points.len(), "point", "points")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }

    let grid = match ask.z {
        Some(z) => {
            let Grid { xs, ys, held } = grid_of(&points, ("contour", &name(x), &name(y), &name(z)), &mut notes)?;
            Some((xs, ys, held))
        }
        None => None,
    };
    notes.extend(table.notes.iter().cloned());

    let width = opts.width;
    let rows = rows_left(opts, &subtitle, &notes, default_rows(width) + 6).saturating_sub(3).max(4);
    // The outer line runs beyond the points by about a kernel.
    let (px, py) = match grid.is_some() {
        true => (0.0, 0.0),
        false => {
            let (xx, yy, _) = spread(&points.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
            let kernel = scott(points.len());
            ((xx.sqrt() * kernel).min((x1 - x0) * 0.15), (yy.sqrt() * kernel).min((y1 - y0) * 0.15))
        }
    };
    let mut up = y_linear(y0 - py, y1 + py, rows, false).with_marks(Resolution::Braille);
    if let Some(unit) = table.columns[y].unit {
        up.apply_unit(unit);
    }
    let left = y_gutter(&up);
    let across = x_cells(x0 - px, x1 + px, width.saturating_sub(left + 1).max(4));
    let (w, h) = (across.cells(), up.rows());

    let field = match &grid {
        Some((xs, ys, held)) => {
            // Rows of dots run down, values up.
            let across: Vec<f64> = xs.iter().map(|v| across.pos(*v)).collect();
            let down: Vec<f64> = ys.iter().rev().map(|v| up.pos(*v)).collect();
            let held: Vec<Option<f64>> = held.chunks(xs.len()).rev().flatten().copied().collect();
            between(&across, &down, &held, w * 2, h * 4)
        }
        None => {
            let dots: Vec<(f64, f64)> = points.iter().map(|p| (across.pos(p.0), up.pos(p.1))).collect();
            density(&dots, w * 2, h * 4).ok_or_else(|| Error::new("no contour: the points lie on one line").hint(hint))?
        }
    };
    let known = || field.at.iter().copied().filter(|v| !v.is_nan());
    let top_height = known().fold(f64::NEG_INFINITY, f64::max);
    // From the lowest to the highest, and what each is called.
    let mut levels: Vec<(f64, String)> = match &grid {
        Some(_) => heights(z0, z1).into_iter().map(|v| (v, units.sign(&format_value(v)))).collect(),
        None => {
            let mut own: Vec<f64> = points
                .iter()
                .map(|p| field.get(across.dot(p.0), up.dot(p.1)))
                .collect();
            own.sort_by(|a, b| b.total_cmp(a));
            SHARES.iter().map(|s| (own[((s * own.len() as f64).ceil() as usize).max(1) - 1], format!("{:.0}%", s * 100.0))).collect()
        }
    };
    levels.dedup_by(|b, a| a.0 == b.0);

    let title = opts.title.clone().unwrap_or_else(|| match ask.z {
        Some(z) => format!("{} by {} and {}", name(z), name(x), name(y)),
        None => format!("Where {} and {} lie", name(x), name(y)),
    });
    let short = |v: f64| format_value(format!("{v:.1e}").parse().unwrap_or(v));
    let peak = field.at.iter().position(|v| *v == top_height).unwrap_or(0);
    // The value under a dot.
    let across_at = |dot: f64| across.lo + (across.hi - across.lo) * dot / (2 * w) as f64;
    let up_at = |dot: f64| {
        let (a, b) = (up.pos(y0), up.pos(y1));
        y0 + (y1 - y0) * (dot - a) / (b - a)
    };
    let densest = (across_at((peak % field.w) as f64 + 0.5), up_at((peak / field.w) as f64 + 0.5));
    let inside = |level: f64| known().filter(|v| *v >= level).count() as f64 / field.at.len() as f64;
    let half = levels.iter().find(|l| l.1 == "50%").map(|l| l.0);
    let summary = || match ask.z {
        Some(_) => {
            let of = |v: f64| points.iter().find(|p| p.2 == v).copied().unwrap_or(points[0]);
            let (low, high) = (of(z0), of(z1));
            let spot = |p: (f64, f64, f64)| format!("{} {}, {} {}", name(x), format_value(p.0), name(y), format_value(p.1));
            format!("the highest is {} at {}, the lowest {} at {}", units.sign(&format_value(z1)), spot(high), units.sign(&format_value(z0)), spot(low))
        }
        None if points.len() < FEW => String::new(),
        None => format!(
            "densest near {} {}, {} {}, half of the points lie in {:.0}% of the plot",
            name(x), short(densest.0), name(y), short(densest.1), half.map_or(0.0, inside) * 100.0
        ),
    };

    let mut sheet = Sheet::new(&title, &subtitle, summary, h + 1, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let mut lines = Pixels::new(w, h);
    // The higher line stays whole where two share a cell.
    for y in 0..field.h {
        for x in 0..field.w {
            if let Some(k) = (0..levels.len()).rev().find(|&k| field.on_line(x, y, levels[k].0)) {
                lines.set(x, y, k);
            }
        }
    }
    draw_plot(canvas, &up, &lines, left, top);
    let colour = opts.surface == Surface::Colour;
    let heights: Vec<f64> = levels.iter().map(|l| l.0).collect();
    let ramp = match grid.is_some() && z0 < 0.0 && z1 > 0.0 {
        true => Ramp::between(z0, z1, ask.ascii),
        false => Ramp::between(0.0, 1.0, ask.ascii),
    };
    let tone = |k: usize| match ramp.both {
        true => {
            let step = ramp.step(heights[k]);
            // Lines need more than the palest colours.
            if step == 0 { Tone::Text } else { ramp.tone(step.signum() * step.abs().max(3)) }
        }
        false => {
            let least = STEPS / 2;
            ramp.tone((least + k * (STEPS - 1 - least) / (heights.len() - 1).max(1)) as i32)
        }
    };
    // The line of each cell, before colours take its place.
    let of_cell = |canvas: &crate::canvas::Canvas, cx: usize, cy: usize| -> Option<usize> {
        let cell = canvas.get(left + cx, top + cy);
        cell.series.filter(|_| ('\u{2801}'..='\u{28ff}').contains(&cell.ch))
    };
    let owner: Vec<Option<usize>> = (0..w * h).map(|i| of_cell(canvas, i % w, i / w)).collect();
    if colour {
        paint_panel(canvas, (left, top), w, h, false);
        for (i, k) in owner.iter().enumerate() {
            if let Some(k) = k {
                let (cx, cy) = (left + i % w, top + i / w);
                let glyph = canvas.get(cx, cy).ch;
                canvas.put(cx, cy, glyph, Role::Paint { fg: tone(*k), bg: Tone::Panel }, None);
            }
        }
    }
    // A name on every line, where it runs level and away from the others.
    let mut taken: Vec<(usize, usize, usize)> = Vec::new();
    for (k, (_, text)) in levels.iter().enumerate().rev() {
        let room = str_width(text) + 2;
        if room > w {
            continue;
        }
        let mut best: Option<(i64, usize, usize)> = None;
        for cy in 0..h {
            for cx in 0..=w - room {
                if taken.iter().any(|t| t.1.abs_diff(cy) < 1 && cx < t.0 + t.2 + 2 && t.0 < cx + room + 2) {
                    continue;
                }
                let span = &owner[cy * w + cx..cy * w + cx + room];
                let own = span.iter().filter(|o| **o == Some(k)).count() as i64;
                let others = span.iter().filter(|o| o.is_some_and(|o| o != k)).count() as i64;
                let through = span[0] == Some(k) && span[room - 1] == Some(k);
                // Near the middle, where the eye is.
                let aside = (cx + room / 2).abs_diff(w / 2) as i64;
                let score = own * 20 - others * 60 + if through { 15 } else { 0 } - aside / 4;
                if own > 0 && others == 0 && best.is_none_or(|b| score > b.0) {
                    best = Some((score, cx, cy));
                }
            }
        }
        if let Some((_, cx, cy)) = best {
            let role = if colour { Role::Paint { fg: tone(k), bg: Tone::Panel } } else { Role::Label };
            canvas.text(left + cx, top + cy, &format!(" {text} "), role, None);
            taken.push((cx, cy, room));
        }
    }
    draw_x_axis(canvas, &across.flags(width - left), left, top + h);

    let mut stats = Vec::new();
    if opts.stats {
        match ask.z {
            Some(z) => {
                let sum = points.iter().map(|p| p.2 / points.len() as f64).sum::<f64>();
                stats.push(format!("{}: n={} min={} max={} mean={}", name(z), points.len(), full_grouped(z0), full_grouped(z1), full_grouped(derived(sum))));
                stats.push(format!("lines at {}", levels.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join(", ")));
            }
            None => {
                let raw: Vec<(f64, f64)> = points.iter().map(|p| (p.0, p.1)).collect();
                let (xx, yy, xy) = spread(&raw);
                stats.push(format!("densest at {} {}, {} {}", name(x), full_grouped(derived(densest.0)), name(y), full_grouped(derived(densest.1))));
                stats.push(format!("kernel (Scott's rule {:.4}): {} by {}, r={:.3}", scott(points.len()), full_grouped(derived(xx.sqrt() * scott(points.len()))), full_grouped(derived(yy.sqrt() * scott(points.len()))), xy / (xx * yy).sqrt()));
                for (level, text) in &levels {
                    stats.push(format!("the {text} line fills {:.1}% of the plot, at {:.4} of the greatest density", inside(*level) * 100.0, level / top_height));
                }
            }
        }
    }
    Ok(sheet.done(stats, opts))
}
