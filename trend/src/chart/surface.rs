//! `trend surface`: heights over a grid of x and y, seen from above and to
//! one side. The colour is the height, the thin lines are the grid; what lies
//! behind is hidden. `--turn` walks around it.

use super::contour::{grid_of, Grid};
use super::forms::{clean, columns_here, many, number, numeric, of_kind, rows_left, Ask, Ramp, Sheet, Units};
use super::treemap::text_on;
use super::{unasked, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped};
use crate::theme::Tone;
use crate::width::str_width;

/// How high one looks down, and how tall the surface stands beside the
/// longer side of its floor.
const DOWN: f64 = 32.0;
const TALL: f64 = 0.8;
/// Degrees it is turned by where nothing else is asked.
pub(super) const TURN: f64 = 35.0;
/// Grid lines drawn each way, and squares coloured.
const LINES: usize = 18;
const SQUARES: usize = 160;

/// A corner as it is seen: dots across and down, and how near it is.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    x: f64,
    y: f64,
    near: f64,
    v: f64,
}

/// Every k-th line of a grid, both ends kept, so that `most` are left.
fn every(n: usize, most: usize) -> Vec<usize> {
    let step = (n - 1).div_ceil(most).max(1);
    let mut kept: Vec<usize> = (0..n).step_by(step).collect();
    if kept.last() != Some(&(n - 1)) {
        kept.push(n - 1);
    }
    kept
}

/// The dots of the plot, each with what stands nearest there.
struct Dots {
    w: usize,
    h: usize,
    near: Vec<f64>,
    v: Vec<f64>,
}

impl Dots {
    /// Fill a triangle, the nearer hiding the farther.
    fn fill(&mut self, t: [Seen; 3]) {
        let [a, b, c] = t;
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() < 1e-9 {
            return;
        }
        let low = |f: fn(&Seen) -> f64| t.iter().map(f).fold(f64::INFINITY, f64::min).floor().max(0.0) as usize;
        let high = |f: fn(&Seen) -> f64, most: usize| (t.iter().map(f).fold(0.0, f64::max).ceil().max(0.0) as usize).min(most - 1);
        for y in low(|s| s.y)..=high(|s| s.y, self.h) {
            for x in low(|s| s.x)..=high(|s| s.x, self.w) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let u = ((px - a.x) * (c.y - a.y) - (py - a.y) * (c.x - a.x)) / area;
                let w = ((b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)) / area;
                if u < -1e-9 || w < -1e-9 || u + w > 1.0 + 1e-9 {
                    continue;
                }
                let near = a.near + u * (b.near - a.near) + w * (c.near - a.near);
                let i = y * self.w + x;
                if near > self.near[i] {
                    self.near[i] = near;
                    self.v[i] = a.v + u * (b.v - a.v) + w * (c.v - a.v);
                }
            }
        }
    }

    /// The dots of a line that nothing nearer hides.
    fn line(&self, a: Seen, b: Seen, lit: &mut [bool], slack: f64) {
        let n = (b.x - a.x).abs().max((b.y - a.y).abs()).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let (x, y) = (a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
                continue;
            }
            let i = y as usize * self.w + x as usize;
            if a.near + t * (b.near - a.near) + slack >= self.near[i] {
                lit[i] = true;
            }
        }
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a surface").hint("one chart per group: --where COL=VALUE"));
    }
    if ask.ys.len() > 1 {
        return Err(Error::new("surface takes one -y").hint("trend surface FILE -x COL -y COL -z HEIGHT"));
    }
    // The columns not named: across, along, and the height last.
    let mut taken: Vec<usize> = ask.x.into_iter().chain(ask.ys.iter().copied()).chain(ask.z).collect();
    let mut next = |given: Option<usize>, flag: &str| -> Result<usize> {
        if let Some(c) = given {
            return numeric(table, c, flag);
        }
        let open = of_kind(table, Kind::Number, &taken);
        let c = *open.first().ok_or_else(|| {
            Error::new("surface needs three columns of numbers: across, along and the height")
                .hint("trend surface FILE -x COL -y COL -z HEIGHT")
                .hint(columns_here(table))
        })?;
        taken.push(c);
        Ok(c)
    };
    let (x, y, z) = (next(ask.x, "-x")?, next(ask.ys.first().copied(), "-y")?, next(ask.z, "-z")?);
    if ask.z.is_none() {
        let spot = |row: usize| Some((number(table, x, row)?.to_bits(), number(table, y, row)?.to_bits()));
        let open = unasked::open(table, &[x, y]);
        if !open.is_empty() && unasked::meet((0..table.row_count).filter_map(spot)) {
            return Err(unasked::refused(table, &open, ("surface", "a spot"), "-z"));
        }
    }
    let name = |c: usize| clean(&table.columns[c].name);
    let mut blank = 0;
    let mut points: Vec<(f64, f64, f64)> = Vec::new();
    for row in 0..table.row_count {
        match (number(table, x, row), number(table, y, row), number(table, z, row)) {
            (Some(a), Some(b), Some(c)) => points.push((a, b, c)),
            _ => blank += 1,
        }
    }
    let mut notes = Vec::new();
    let Grid { xs, ys, held } = grid_of(&points, ("surface", &name(x), &name(y), &name(z)), &mut notes)?;
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    let values: Vec<f64> = held.iter().copied().flatten().collect();
    let (z0, z1) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));

    let units = Units::of(table, Some(z), opts);
    let turn = ask.turn.unwrap_or(TURN).rem_euclid(360.0);
    let title = opts.title.clone().unwrap_or_else(|| format!("{} over {} and {}", name(z), name(x), name(y)));
    let mut subtitle = vec![format!("colour and height are {}{}", name(z), units.word().map_or(String::new(), |u| format!(" ({u})")))];
    subtitle.push(format!("turned by {}°, --turn shows other sides", format_value(turn)));
    let top_spot = |v: f64| held.iter().position(|h| *h == Some(v)).unwrap_or(0);
    let spot = |v: f64| {
        let i = top_spot(v);
        format!("{} {}, {} {}", name(x), format_value(xs[i % xs.len()]), name(y), format_value(ys[i / xs.len()]))
    };
    let summary = || {
        format!("the highest is {} at {}, the lowest {} at {}", units.sign(&format_value(derived(z1))), spot(z1), units.sign(&format_value(derived(z0))), spot(z0))
    };
    notes.extend(table.notes.iter().cloned());

    // Seen from the front with x across; the turn is that of the surface.
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dsin, dcos) = DOWN.to_radians().sin_cos();
    let part = |v: f64, lo: f64, hi: f64| if hi > lo { (v - lo) / (hi - lo) } else { 0.0 };
    let flat = |a: f64, b: f64, c: f64, v: f64| {
        let (a, b) = (a * 2.0 - 1.0, b * 2.0 - 1.0);
        let (across, deep) = (a * cos - b * sin, a * sin + b * cos);
        let up = c * TALL * 2.0;
        // Deep is away from the eye.
        Seen { x: across, y: -(deep * dsin + up * dcos), near: up * dsin - deep * dcos, v }
    };
    let floor = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let width = opts.width;
    let usual = (width * 3 / 10).clamp(12, 34);
    let h = rows_left(opts, &subtitle, &notes, usual + 4).saturating_sub(4).max(5);
    // Floor and surface fill the plot; their shape is kept.
    let place = |i: usize, j: usize| (part(xs[i], xs[0], xs[xs.len() - 1]), part(ys[j], ys[0], ys[ys.len() - 1]));
    let mut corners: Vec<Seen> = floor.iter().map(|c| flat(c.0, c.1, 0.0, 0.0)).collect();
    corners.extend(held.iter().enumerate().filter_map(|(k, v)| {
        let (a, b) = place(k % xs.len(), k / xs.len());
        v.map(|v| flat(a, b, part(v, z0, z1), v))
    }));
    let span = |f: fn(&Seen) -> f64| corners.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let ((x_lo, x_hi), (y_lo, y_hi)) = (span(|s| s.x), span(|s| s.y));
    let (dots_w, dots_h) = (width * 2, h * 4);
    let down = (dots_h as f64 - 1.0) / (y_hi - y_lo);
    // Wider than true by a fourth at most, as the plot is wide.
    let across = ((dots_w as f64 - 1.0) / (x_hi - x_lo)).min(down * 1.25);
    let left = (dots_w as f64 - across * (x_hi - x_lo)) / 2.0;
    let see = |a: f64, b: f64, c: f64, v: f64| {
        let s = flat(a, b, c, v);
        Seen { x: left + (s.x - x_lo) * across, y: (s.y - y_lo) * down, ..s }
    };

    let mut dots = Dots { w: dots_w, h: dots_h, near: vec![f64::NEG_INFINITY; dots_w * dots_h], v: vec![f64::NAN; dots_w * dots_h] };
    let corner = |i: usize, j: usize| -> Option<Seen> {
        let v = held[j * xs.len() + i]?;
        let (a, b) = place(i, j);
        Some(see(a, b, part(v, z0, z1), v))
    };
    let (across_at, along_at) = (every(xs.len(), SQUARES), every(ys.len(), SQUARES));
    for i in across_at.windows(2) {
        for j in along_at.windows(2) {
            let four = [corner(i[0], j[0]), corner(i[1], j[0]), corner(i[1], j[1]), corner(i[0], j[1])];
            if let [Some(a), Some(b), Some(c), Some(d)] = four {
                dots.fill([a, b, c]);
                dots.fill([a, c, d]);
            }
        }
    }
    let mut lit = vec![false; dots_w * dots_h];
    let slack = 0.05;
    for &j in &every(ys.len(), LINES) {
        for i in across_at.windows(2) {
            if let (Some(a), Some(b)) = (corner(i[0], j), corner(i[1], j)) {
                dots.line(a, b, &mut lit, slack);
            }
        }
    }
    for &i in &every(xs.len(), LINES) {
        for j in along_at.windows(2) {
            if let (Some(a), Some(b)) = (corner(i, j[0]), corner(i, j[1])) {
                dots.line(a, b, &mut lit, slack);
            }
        }
    }
    // The floor's sides, where the surface leaves them free.
    let mut ground = vec![false; dots_w * dots_h];
    for k in 0..4 {
        let (a, b) = (floor[k], floor[(k + 1) % 4]);
        dots.line(see(a.0, a.1, 0.0, 0.0), see(b.0, b.1, 0.0, 0.0), &mut ground, -1e-3);
    }

    let mut sheet = Sheet::new(&title, &subtitle, summary, h + 4, notes, opts);
    let (canvas, top) = (&mut sheet.canvas, sheet.top);
    let colour = opts.surface == Surface::Colour;
    let ramp = Ramp::between(z0, z1, ask.ascii);
    const BITS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    for cy in 0..h {
        for cx in 0..width {
            let eight = (0..8).map(|k| (k % 2, k / 2, (cy * 4 + k / 2) * dots_w + cx * 2 + k % 2));
            let glyph = |on: &[bool]| {
                let bits: u32 = eight.clone().filter(|e| on[e.2]).map(|e| BITS[e.1][e.0]).sum();
                char::from_u32(0x2800 + bits).filter(|_| bits > 0)
            };
            let covered: Vec<f64> = eight.clone().map(|e| dots.v[e.2]).filter(|v| !v.is_nan()).collect();
            let at = (cx, top + cy);
            if covered.is_empty() || colour && covered.len() < 4 {
                // At the edge the outline alone.
                let role = if colour { Role::Paint { fg: Tone::Quiet, bg: Tone::Ground } } else { Role::Mark };
                if let Some(g) = glyph(&ground).filter(|_| covered.is_empty()) {
                    canvas.put(at.0, at.1, g, role, None);
                }
                continue;
            }
            if colour {
                let mean = covered.iter().sum::<f64>() / covered.len() as f64;
                let tone = ramp.tone(ramp.step(mean));
                let (ch, role) = match glyph(&lit) {
                    Some(g) => (g, Role::Paint { fg: text_on(opts.theme, tone), bg: tone }),
                    None => ('█', Role::Paint { fg: tone, bg: tone }),
                };
                canvas.put(at.0, at.1, ch, role, None);
            } else if let Some(g) = glyph(&lit) {
                canvas.put(at.0, at.1, g, Role::Mark, Some(0));
            }
        }
    }
    // The two sides of the floor nearest to the eye, named under them from
    // their one end to the other as they are seen.
    let seen: Vec<Seen> = floor.iter().map(|c| see(c.0, c.1, 0.0, 0.0)).collect();
    let nearest = (0..4).max_by(|&a, &b| seen[a].near.total_cmp(&seen[b].near)).unwrap_or(0);
    let mut sides = [(nearest, (nearest + 1) % 4), (nearest, (nearest + 3) % 4)];
    sides.sort_by(|a, b| (seen[a.0].x + seen[a.1].x).total_cmp(&(seen[b.0].x + seen[b.1].x)));
    let ends = |k: usize, of_x: bool| {
        let (v, line) = if of_x { (floor[k].0, &xs) } else { (floor[k].1, &ys) };
        format_value(if v == 0.0 { line[0] } else { line[line.len() - 1] })
    };
    let row = top + h;
    let mut free = 0;
    for (k, &(a, b)) in sides.iter().enumerate() {
        let of_x = floor[a].1 == floor[b].1;
        let (from, to) = if seen[a].x <= seen[b].x { (a, b) } else { (b, a) };
        let text = format!("{} {} → {}", name(if of_x { x } else { y }), ends(from, of_x), ends(to, of_x));
        let middle = ((seen[a].x + seen[b].x) / 4.0) as usize;
        let long = str_width(&text);
        // On rows of their own where both do not fit beside each other.
        let mut start = middle.saturating_sub(long / 2).min(width.saturating_sub(long));
        let mut line = row;
        if k == 1 && start < free + 2 {
            if free + 2 + long <= width { start = free + 2 } else { line += 1 }
        }
        canvas.text(start, line, &text, Role::TickLabel, None);
        free = start + long;
    }
    if colour {
        ramp.key(canvas, (0, top + h + 3), width.min(44), &|v| units.sign(&format_value(derived(v))));
    }

    let mut stats = Vec::new();
    if opts.stats {
        let mean = values.iter().map(|v| v / values.len() as f64).sum::<f64>();
        stats.push(format!("{}: n={} min={} max={} mean={}", name(z), values.len(), full_grouped(derived(z0)), full_grouped(derived(z1)), full_grouped(derived(mean))));
        stats.push(format!("highest at {}", spot(z1)));
        stats.push(format!("lowest at {}", spot(z0)));
        // A cut through the middle each way.
        let few = |n: usize| every(n, 8);
        let cut = |i: usize, j: usize| held[j * xs.len() + i].map_or("none".to_string(), |v| full_grouped(derived(v)));
        let (mi, mj) = (xs.len() / 2, ys.len() / 2);
        let along: Vec<String> = few(xs.len()).iter().map(|&i| format!("{} {}", format_value(xs[i]), cut(i, mj))).collect();
        stats.push(format!("along {} at {} {}: {}", name(x), name(y), format_value(ys[mj]), along.join(", ")));
        let along: Vec<String> = few(ys.len()).iter().map(|&j| format!("{} {}", format_value(ys[j]), cut(mi, j))).collect();
        stats.push(format!("along {} at {} {}: {}", name(y), name(x), format_value(xs[mi]), along.join(", ")));
    }
    Ok(sheet.done(stats, opts))
}
