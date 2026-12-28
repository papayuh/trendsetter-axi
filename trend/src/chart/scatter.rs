//! A scatter plot: one dot per text cell that holds points, sized by how many
//! it holds; with `--fine`, one braille dot per place.
//!
//! A cell takes the colour of the group with the most points in it, ties going
//! to the group seen first.

use std::collections::HashMap;

pub mod panels;

use super::hist::wrap_parts;
use super::{draw_summary, default_rows, draw_plot, draw_x_axis, paint_panel, wrap_notes, y_gutter, Options};
use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};
use crate::num::{derived, format_value, full, full_grouped, power_text, Unit};
use crate::scale::{x_cells, x_log_cells, y_linear, y_log_tight, CellScale, PlacedTick, YScale};
use super::hist::percentile;
use super::words;
use crate::data::{id_name, Kind};
use crate::stats;
use crate::theme::{Tone, SERIES_HUES};
use crate::width::{str_width, truncate};

/// The fewest points at an end of x that are quoted as typical.
const FEWEST: usize = 3;
/// A weaker r leaves no ends worth comparing.
const RELATED: f64 = 0.3;

/// A mean of y: money to the cent.
fn mean_text(v: f64, unit: Option<Unit>, word: Option<&str>) -> String {
    let number = match unit {
        Some(Unit::Prefix(_)) if v.abs() < 1000.0 => format!("{:.2}", v.abs()),
        _ => format_value(v.abs()),
    };
    let sign = if v < 0.0 && number.bytes().any(|b| (b'1'..=b'9').contains(&b)) { "−" } else { "" };
    let text = format!("{sign}{}", unit.map_or(number.clone(), |u| u.apply(&number)));
    word.map_or(text.clone(), |w| format!("{text} {w}"))
}

/// Whether every word of the unit is in the name already.
fn repeats(name: &str, unit: &str) -> bool {
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    let unit = unit.to_lowercase();
    unit.split_whitespace()
        .all(|u| words.iter().any(|w| *w == u || w.strip_suffix('s') == Some(u)))
}

/// What a dot stands for in words: a point, or a row where the values are
/// themselves points.
fn noun(unit: Option<&str>) -> &'static str {
    let taken = |u: &str| ["point", "points", "pts"].contains(&u.trim().to_lowercase().as_str());
    match unit.is_some_and(taken) {
        true => "row",
        false => "point",
    }
}

/// y in words at both ends of x: its mean over the fifth of the points lowest
/// in x and the fifth highest, at least [`FEWEST`] each, points that share an x
/// kept together. So the lowest and the highest x are always in.
fn ends_said(
    (x_name, y_name): (&str, &str),
    points: &[(f64, f64)],
    related: Option<f64>,
    x_unit: Option<Unit>,
    // A mean of y, with the unit word or without.
    y_text: &dyn Fn(f64, bool) -> String,
    width: usize,
) -> Option<String> {
    if related.is_none_or(|r| r.abs() < RELATED) {
        return None;
    }
    let mut by_x = points.to_vec();
    by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = by_x.len();
    let fifth = (n / 5).max(FEWEST);
    if fifth > n {
        return None;
    }
    // The inner x of each end, and every point out to it.
    let (to, from) = (by_x[fifth - 1].0, by_x[n - fifth].0);
    if to >= from {
        return None;
    }
    let low = &by_x[..by_x.partition_point(|p| p.0 <= to)];
    let high = &by_x[by_x.partition_point(|p| p.0 < from)..];
    let mean = |of: &[(f64, f64)]| derived(of.iter().map(|p| p.1 / of.len() as f64).sum());
    let limit = |v: f64| {
        let text = full_grouped(v);
        x_unit.map_or(text.clone(), |u| u.apply(&text))
    };
    let (x, y) = (x_name.replace(char::is_control, " "), y_name.replace(char::is_control, " "));
    // A bound that is the end of the data is said as the end: nothing is
    // below the lowest value.
    let up_to = match to == by_x[0].0 {
        true => limit(to),
        false => format!("up to {}", limit(to)),
    };
    let from_up = match from == by_x[n - 1].0 {
        true => format!("at {}", limit(from)),
        false => format!("from {} up", limit(from)),
    };
    // The unit word once a sentence.
    let (mean_a, mean_b) = (y_text(mean(low), true), y_text(mean(high), false));
    let way = if related.is_some_and(|r| r > 0.0) { "rises" } else { "falls" };
    [
        format!("{y} averages {mean_a} where {x} is {up_to}, {mean_b} {from_up}"),
        format!("{y} {way} as {x} rises"),
    ]
    .into_iter()
    .find(|s| str_width(s) <= super::HEADLINE && wrap_notes(std::slice::from_ref(s), width).len() <= 3)
}

/// Which columns to draw.
#[derive(Debug, Clone)]
pub struct ScatterSpec {
    pub x: usize,
    pub y: usize,
    /// Colour the points by the value of this column.
    pub by: Option<usize>,
}

/// Where the plot is and how points map into it.
#[derive(Debug, Clone)]
pub struct ScatterMeta {
    /// The plot area in cells. The top rule is on row `y - 1`.
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub x_scale: CellScale,
    /// `x_scale` runs over the `log10` of x.
    pub x_log: bool,
    pub y_scale: YScale,
    pub x_ticks: Vec<PlacedTick>,
    pub axis_row: usize,
    /// Points on each place a mark can go, row by row: each cell, or with
    /// `--fine` each dot, `2 * w` to a row.
    pub counts: Vec<u32>,
    pub points: usize,
    /// Places with at least one point.
    pub marks: usize,
    /// The density tone of each cell, row by row; `None` for a blank cell.
    /// Empty when cells are not toned.
    pub tones: Vec<Option<u8>>,
    /// Largest first, ties in order of first appearance; empty without `--by`.
    pub groups: Vec<String>,
}

const MAX_HEIGHT: usize = 500;
const HUGE: f64 = 1e300;
/// Groups named in the key before the rest are only counted.
const KEY_GROUPS: usize = 12;

struct Data {
    /// `(x, y, group)`.
    points: Vec<(f64, f64, usize)>,
    /// The table row of each point.
    rows: Vec<usize>,
    groups: Vec<String>,
    missing: usize,
    too_large: usize,
}

fn gather(table: &Table, spec: &ScatterSpec) -> Result<Data> {
    let (xs, ys) = (&table.columns[spec.x], &table.columns[spec.y]);
    let mut points = Vec::with_capacity(table.row_count);
    let mut rows = Vec::with_capacity(table.row_count);
    let mut groups: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let (mut missing, mut too_large) = (0, 0);
    for (x, y) in xs.values.iter().zip(&ys.values) {
        let row = points.len() + missing + too_large;
        let (Value::Num(x), Value::Num(y)) = (x, y) else {
            missing += 1;
            continue;
        };
        if x.abs() > HUGE || y.abs() > HUGE {
            too_large += 1;
            continue;
        }
        let group = spec.by.map_or(0, |c| {
            let name = table.columns[c]
                .label(row)
                .unwrap_or_else(|| "(none)".to_string());
            *index.entry(name.clone()).or_insert_with(|| {
                groups.push(name);
                groups.len() - 1
            })
        });
        points.push((*x, *y, group));
        rows.push(row);
    }
    // The key runs from the largest group down, and so do the colours and the
    // ties between them.
    let mut sizes = vec![0usize; groups.len()];
    for p in &points {
        if let Some(n) = sizes.get_mut(p.2) {
            *n += 1;
        }
    }
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&g| std::cmp::Reverse(sizes[g]));
    let mut rank = vec![0; groups.len()];
    for (place, &g) in order.iter().enumerate() {
        rank[g] = place;
    }
    for p in &mut points {
        p.2 = rank.get(p.2).copied().unwrap_or(0);
    }
    let groups = order.iter().map(|&g| groups[g].clone()).collect();
    if points.is_empty() {
        return Err(Error::new(format!(
            "no row has a value in both '{}' and '{}'",
            xs.name, ys.name
        ))
        .hint("pick other columns with -x and -y"));
    }
    Ok(Data {
        points,
        rows,
        groups,
        missing,
        too_large,
    })
}

/// Pearson's r, when there are three points and both sides vary.
pub(crate) fn correlation(points: &[(f64, f64, usize)]) -> Option<f64> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    // Deviations scaled to at most 1, so that squares stay finite.
    let deviations = |pick: fn(&(f64, f64, usize)) -> f64| -> Option<Vec<f64>> {
        let first = pick(&points[0]);
        if points.iter().all(|p| pick(p) == first) {
            return None;
        }
        let mean: f64 = points.iter().map(|p| pick(p) / n).sum();
        let most = points
            .iter()
            .fold(0.0f64, |m, p| m.max((pick(p) - mean).abs()));
        (most > 0.0).then(|| points.iter().map(|p| (pick(p) - mean) / most).collect())
    };
    let a = deviations(|p| p.0)?;
    let b = deviations(|p| p.1)?;
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let r = dot(&a, &b) / (dot(&a, &a).sqrt() * dot(&b, &b).sqrt());
    r.is_finite().then(|| r.clamp(-1.0, 1.0))
}

/// The group key as rows of `(column, text, series)`.
fn key_rows(groups: &[String], width: usize) -> Vec<Vec<(usize, String, usize)>> {
    let mut entries: Vec<(String, usize)> = groups
        .iter()
        .take(KEY_GROUPS)
        .enumerate()
        .map(|(i, name)| {
            let name: String = name
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            (format!("▪ {}", truncate(&name, width - 2)), i)
        })
        .collect();
    if groups.len() > KEY_GROUPS {
        let more = format!("▪ {} more", groups.len() - KEY_GROUPS);
        entries.push((more, SERIES_HUES));
    }
    let mut rows: Vec<Vec<(usize, String, usize)>> = Vec::new();
    let mut at = 0;
    for (text, series) in entries {
        let w = str_width(&text);
        if rows.is_empty() || at + 2 + w > width {
            rows.push(Vec::new());
            at = 0;
        } else {
            at += 2;
        }
        if let Some(row) = rows.last_mut() {
            row.push((at, text, series));
        }
        at += w;
    }
    rows
}

/// The dot for a cell holding `count` points. Colour output has two sizes and
/// a tone; plain text has three.
fn dot(count: u32, surface: Surface) -> char {
    match (surface, count) {
        (Surface::Colour, 1) => '•',
        (Surface::Plain, 1) => '·',
        (Surface::Plain, 2 | 3) => '•',
        _ => '●',
    }
}

/// At this many points in the median cell the faintest tone is of use.
const DENSE: u32 = 4;

/// Tones by the counts of the cells that hold any: four, by their quartiles,
/// where cells hold many points. Where they hold few, three, by their terciles,
/// without the faintest: a point on its own is then often the one to see.
fn tones(per_cell: &[u32]) -> Vec<Option<u8>> {
    let mut held: Vec<u32> = per_cell.iter().copied().filter(|&c| c > 0).collect();
    held.sort_unstable();
    let dense = held.get(held.len() / 2).is_some_and(|&c| c >= DENSE);
    let (parts, faintest) = if dense { (4, 0) } else { (3, 1) };
    let bounds: Vec<u32> = (1..parts)
        .filter_map(|q| held.get(held.len().saturating_sub(1) * q / parts).copied())
        .collect();
    per_cell
        .iter()
        .map(|&c| (c > 0).then(|| faintest + bounds.iter().filter(|&&b| c > b).count() as u8))
        .collect()
}

/// How much of the range from the least to the most the median may be at
/// before an axis counts as crowded.
const CROWDED: f64 = 0.2;
/// The spread, most over least, at which a crowded axis takes a log scale by
/// itself, and at which `--log` takes any axis.
const BY_ITSELF: f64 = 20.0;
const ASKED: f64 = 10.0;

/// Whether all are above zero and the median lies in the lowest fifth of the
/// range.
fn crowded_low(sorted: &[f64]) -> bool {
    let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
    min > 0.0 && max > min && percentile(sorted, 0.5) - min <= CROWDED * (max - min)
}

/// Which axes are logarithmic.
fn log_axes(xs: &[f64], ys: &[f64], (x_name, y_name): (&str, &str), opts: &Options) -> Result<(bool, bool)> {
    if opts.linear {
        return Ok((false, false));
    }
    let spread = |v: &[f64]| if v[0] > 0.0 { v[v.len() - 1] / v[0] } else { 0.0 };
    for (flag, forced, v, name) in [("--logx", opts.logx, xs, x_name), ("--logy", opts.logy, ys, y_name)] {
        if forced && v[0] <= 0.0 {
            return Err(Error::new(format!(
                "{flag} needs values above zero, the smallest of '{name}' is {}",
                full_grouped(v[0])
            ))
            .hint(format!("leave {flag} out")));
        }
    }
    let auto = |v: &[f64]| crowded_low(v) && spread(v) >= BY_ITSELF;
    let (mut x, mut y) = (auto(xs) || opts.logx, auto(ys) || opts.logy);
    if opts.log {
        let (a, b) = (crowded_low(xs), crowded_low(ys));
        let (a, b) = if a || b { (a, b) } else { (spread(xs) >= ASKED, spread(ys) >= ASKED) };
        if !(a || b) {
            return Err(Error::new(format!(
                "--log: neither axis is crowded at its low end, and neither is all above zero \
                 with the most {ASKED} times the least"
            ))
            .hint("leave --log out, or force one with --logx or --logy"));
        }
        (x, y) = (x || a, y || b);
    }
    Ok((x, y))
}

/// The most names each side of the trend.
const NAMES: usize = 2;
/// Fewer points than this have no trend to stand out from.
const TRENDED: usize = 8;

/// The straight line of best fit in the drawn coordinates, and the points
/// furthest above and below it as `(point, distance)`.
struct Fit {
    slope: f64,
    at_zero: f64,
    above: Vec<(usize, f64)>,
    below: Vec<(usize, f64)>,
}

fn fit(drawn: &[(f64, f64)]) -> Option<Fit> {
    let n = drawn.len();
    if n < TRENDED {
        return None;
    }
    let mean_x: f64 = drawn.iter().map(|p| p.0 / n as f64).sum();
    let mean_y: f64 = drawn.iter().map(|p| p.1 / n as f64).sum();
    let across: f64 = drawn.iter().map(|p| (p.0 - mean_x).powi(2)).sum();
    let both: f64 = drawn.iter().map(|p| (p.0 - mean_x) * (p.1 - mean_y)).sum();
    let slope = both / across;
    let at_zero = mean_y - slope * mean_x;
    if !(slope.is_finite() && at_zero.is_finite()) {
        return None;
    }
    // Named only where clearly off the line, against the other residuals.
    let residuals: Vec<f64> = drawn.iter().map(|p| p.1 - (at_zero + slope * p.0)).collect();
    let tiny = drawn.iter().fold(0.0f64, |m, p| m.max(p.1.abs())) * 1e-9;
    let (mut above, mut below) = stand_apart(&residuals);
    above.retain(|o| o.1 > tiny);
    below.retain(|o| o.1 < -tiny);
    Some(Fit {
        slope,
        at_zero,
        above,
        below,
    })
}

/// A plot of this many rows places lone points on braille dots.
const DOTTED_ROWS: usize = 16;
/// The bit of each dot of a braille cell, by column and row.
const BRAILLE: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
/// How many robust spreads from the middle a point is before it is named.
const APART: f64 = 2.5;
/// Under this, x and y have no linear relation.
const UNRELATED: f64 = 0.1;

/// The median, and the spread as a normal's standard deviation would be: by
/// the median distance from it, else by the middle half.
fn middle(values: &[f64]) -> (f64, f64) {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = percentile(&sorted, 0.5);
    let mut far: Vec<f64> = sorted.iter().map(|v| (v - median).abs()).collect();
    far.sort_by(f64::total_cmp);
    let spread = 1.4826 * percentile(&far, 0.5);
    let half = (percentile(&sorted, 0.75) - percentile(&sorted, 0.25)) / 1.349;
    (median, if spread > 0.0 { spread } else { half })
}

/// Points and how far off they are.
type Far = Vec<(usize, f64)>;

/// The points of `values` clearly above and clearly below the rest, the
/// furthest first, as `(point, distance)`.
fn stand_apart(values: &[f64]) -> (Far, Far) {
    let (median, spread) = middle(values);
    let mut off: Vec<(usize, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i, v - median))
        .filter(|o| spread > 0.0 && o.1.abs() > APART * spread)
        .collect();
    off.sort_by(|a, b| b.1.total_cmp(&a.1));
    let above = off.iter().copied().take_while(|o| o.1 > 0.0).take(NAMES).collect();
    let below = off.iter().rev().copied().take_while(|o| o.1 < 0.0).take(NAMES).collect();
    (above, below)
}

/// `Per Pupil Spending` of `Per Pupil Spending ($)`: a unit in brackets at
/// the end is no part of what a sentence calls the column.
fn unbracketed(name: &str) -> &str {
    let cut = name
        .strip_suffix(')')
        .and_then(|n| n.rsplit_once(" ("))
        .filter(|(head, unit)| !head.is_empty() && unit.chars().count() <= 12);
    cut.map_or(name, |c| c.0)
}

/// A code and no name: a letter or two and digits (`L325`), letters, a dash
/// and digits (`WI-1063`), or digits alone.
fn is_code(text: &str) -> bool {
    let rest = text.trim_start_matches(char::is_alphabetic);
    let letters = text[..text.len() - rest.len()].chars().count();
    let (dashed, digits) = rest.strip_prefix('-').map_or((false, rest), |d| (true, d));
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (letters <= 2 || dashed)
}

/// The column that names the points: `--label`, else the one text column with
/// a different value in every row, unless it holds ids or codes. With two or
/// more such columns it is not known which names a reader wants.
fn label_column(table: &Table, spec: &ScatterSpec, opts: &Options) -> Option<usize> {
    if opts.label.is_some() {
        return opts.label;
    }
    let distinct = |i: &usize| {
        let mut seen = std::collections::HashSet::new();
        *i != spec.x
            && *i != spec.y
            && Some(*i) != spec.by
            && table.columns[*i].kind == Kind::Text
            && (0..table.row_count)
                .all(|row| table.columns[*i].label(row).is_some_and(|name| seen.insert(name)))
    };
    let mut named = (0..table.columns.len()).filter(distinct);
    let only = named.next().filter(|_| named.next().is_none())?;
    let codes = (0..table.row_count)
        .filter(|&row| table.columns[only].label(row).is_some_and(|name| is_code(&name)))
        .count();
    (id_name(&table.columns[only].name).is_none() && codes * 2 <= table.row_count).then_some(only)
}

/// The x scale that leaves room right of the plot for its last label.
fn x_scale(min: f64, max: f64, room: usize, unit: Option<Unit>, log: bool) -> CellScale {
    let mut reserve = 0;
    loop {
        let avail = room.saturating_sub(reserve).max(2);
        let mut scale = if log { x_log_cells(min, max, avail) } else { x_cells(min, max, avail) };
        if let Some(u) = unit {
            for t in &mut scale.ticks {
                t.label = u.apply(&t.label);
            }
        }
        let label = scale.ticks.last().map_or(0, |t| str_width(&t.label));
        let over = (scale.cells() + 1 + label).saturating_sub(room);
        if over == 0 || reserve + over + 2 > room {
            return scale;
        }
        reserve += over;
    }
}

pub fn render(table: &Table, spec: &ScatterSpec, opts: &Options) -> Result<(Frame, ScatterMeta)> {
    let inner = opts.content();
    let (mut frame, mut meta) = draw(table, spec, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(table, spec, &inner.without_summary())?;
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    meta.y += by;
    meta.axis_row += by;
    Ok((frame, meta))
}

fn draw(table: &Table, spec: &ScatterSpec, opts: &Options) -> Result<(Frame, ScatterMeta)> {
    let data = gather(table, spec)?;
    let (x_column, y_column) = (&table.columns[spec.x], &table.columns[spec.y]);
    let width = opts.width;
    let n = data.points.len();

    // `--unit` names the y values; a word goes in the subtitle.
    let symbol = opts.unit.as_deref().and_then(Unit::from_symbol);
    let word = opts
        .unit
        .clone()
        .filter(|u| symbol.is_none() && !u.is_empty());
    let y_unit = if opts.unit.is_some() {
        symbol
    } else {
        y_column.unit
    };

    let title = opts
        .title
        .clone()
        .unwrap_or_else(|| format!("{} against {}", y_column.name, x_column.name));
    let key = key_rows(&data.groups, width);

    let bounds = |pick: fn(&(f64, f64, usize)) -> f64| {
        data.points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(pick(p)), hi.max(pick(p)))
            })
    };
    let (x0, x1) = bounds(|p| p.0);
    let (y0, y1) = bounds(|p| p.1);

    let sorted = |pick: fn(&(f64, f64, usize)) -> f64| {
        let mut v: Vec<f64> = data.points.iter().map(pick).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let names = (x_column.name.as_str(), y_column.name.as_str());
    let (x_log, y_log) = log_axes(&sorted(|p| p.0), &sorted(|p| p.1), names, opts)?;
    let across = |v: f64| if x_log { v.log10() } else { v };
    let up = |v: f64| if y_log { v.log10() } else { v };
    let drawn: Vec<(f64, f64)> = data.points.iter().map(|p| (across(p.0), up(p.1))).collect();
    let said_x = words::for_people(&x_column.name, None);
    let said_y = words::for_people(&y_column.name, opts.unit.as_deref());
    let named = label_column(table, spec, opts);
    let mut fitted = fit(&drawn);
    let level = {
        let flagged: Vec<(f64, f64, usize)> = drawn.iter().map(|p| (p.0, p.1, 0)).collect();
        correlation(&flagged).is_some_and(|r| r.abs() < UNRELATED)
    };
    // With no relation there is no trend to stand off: the ends of y itself.
    if let Some(fit) = fitted.as_mut().filter(|_| level) {
        let ys: Vec<f64> = data.points.iter().map(|p| p.1).collect();
        (fit.above, fit.below) = stand_apart(&ys);
    }
    let name_of = |point: usize| {
        named.and_then(|c| table.columns[c].label(data.rows[point])).map(|n| n.replace(char::is_control, " "))
    };

    // The y tick labels may be mantissas of a power of ten, which the
    // subtitle then states.
    let subtitle_for = |power: Option<i32>| {
        let y_name = match power {
            Some(p) => format!("{said_y} {} ↑", power_text(p)),
            None => format!("{said_y} ↑"),
        };
        let mut parts = vec![y_name, format!("{said_x} →")];
        // Not `points · 268 points`, nor the name again.
        parts.extend(word.clone().filter(|w| w != "points" && !repeats(&said_y, w)));
        let s = if n == 1 { "" } else { "s" };
        let one = noun(opts.unit.as_deref());
        parts.push(format!("{} {one}{s}", crate::num::group_thousands(&n.to_string())));
        match (x_log, y_log) {
            (true, true) => parts.push("both on log scales".to_string()),
            (true, false) => parts.push(format!("{said_x} on a log scale")),
            (false, true) => parts.push(format!("{said_y} on a log scale")),
            (false, false) => {}
        }
        if opts.live {
            parts.push("live".to_string());
        }
        wrap_parts(&parts, width)
    };
    // Names of the points that stand out end the sentence, which may then
    // take a third line.
    let outliers = fitted.as_ref().filter(|_| named.is_some());
    // The names a side the sentence takes, and the plot then labels.
    let said_names = std::cell::Cell::new(NAMES);
    let summary = opts.summary_within(if outliers.is_some() { 3 } else { 2 }, || {
        if data.too_large > 0 {
            return String::new();
        }
        let points: Vec<(f64, f64)> = data.points.iter().map(|p| (p.0, p.1)).collect();
        // A unit that only repeats the column's name adds nothing.
        let added = word.as_deref().filter(|w| !repeats(&said_y, w));
        let y_text = |v: f64, unit: bool| mean_text(v, y_unit, added.filter(|_| unit));
        let flagged: Vec<(f64, f64, usize)> = drawn.iter().map(|p| (p.0, p.1, 0)).collect();
        let r = correlation(&flagged);
        let names = (unbracketed(&said_x), unbracketed(&said_y));
        let base = ends_said(names, &points, r, x_column.unit, &y_text, width).unwrap_or_else(|| {
            match r {
                // The subtitle says how many points there are.
                None => String::new(),
                Some(r) if r.abs() < UNRELATED => {
                    format!("no linear relation between {} and {}", names.0, names.1)
                }
                Some(r) => {
                    let verb = if r > 0.0 { "rises" } else { "falls" };
                    if r.abs() < RELATED {
                        format!("only a weak link: {} {verb} a little as {} rises", names.1, names.0)
                    } else {
                        format!("{} {verb} as {} rises", names.1, names.0)
                    }
                }
            }
        });
        let Some(fit) = outliers else {
            return base;
        };
        // As many names a side as three lines take.
        let with = |most: usize| {
            let list = |of: &[(usize, f64)]| {
                let one = |o: &(usize, f64)| {
                    let name = name_of(o.0)?;
                    if !level {
                        return Some(name);
                    }
                    let value = full_grouped(data.points[o.0].1);
                    let value = y_unit.map_or(value.clone(), |u| u.apply(&value));
                    Some(format!("{name} ({value})"))
                };
                of.iter().take(most).filter_map(one).collect::<Vec<_>>().join(", ")
            };
            let (high, low) = match level {
                true => ("highest: ", "lowest: "),
                false => ("furthest above the trend: ", "furthest below: "),
            };
            let mut said = base.clone();
            let (above, below) = (list(&fit.above), list(&fit.below));
            if !above.is_empty() {
                said = format!("{said}; {high}{above}");
            }
            if !below.is_empty() {
                said = format!("{said}; {low}{below}");
            }
            said
        };
        let most = (1..=NAMES)
            .rev()
            .find(|&n| wrap_notes(std::slice::from_ref(&with(n)), width).len() <= 3)
            .unwrap_or(1);
        said_names.set(most);
        with(most)
    });

    let head = 1 + subtitle_for(None).len() + summary.len() + key.len() + 1;
    let budget = opts.height.map(|h| h.min(MAX_HEIGHT));
    // With --height, leave the header, top rule, axis and two note rows.
    let rows = budget.map_or(default_rows(width), |h| h.saturating_sub(head + 4).max(3));
    let mut y = if y_log {
        y_log_tight(y0, y1, rows).with_marks(opts.marks)
    } else {
        y_linear(y0, y1, rows, false).with_marks(opts.marks)
    };
    if let Some(u) = y_unit {
        y.apply_unit(u);
    }
    let subtitle = subtitle_for(y.power);
    let top = 1 + subtitle.len() + summary.len() + key.len() + 1;
    let left = y_gutter(&y);
    let x = x_scale(x0, x1, width.saturating_sub(left), x_column.unit, x_log);
    let (w, h) = (x.cells(), y.rows());
    let per_row = opts.marks.rows();

    // Braille places a point on a dot, else it is placed in its cell.
    let fine = opts.marks == Resolution::Braille;
    let mut dots = Pixels::new(if fine { w } else { 0 }, h);
    let places = if fine { 2 * w * h * per_row } else { w * h };
    // A tall plot in plain text places a lone point on a braille dot, so that
    // two in one row of cells still differ in height. In colour such dots were
    // specks beside the round ones: blind readers took the round 12 of 12 times.
    let small = opts.surface == Surface::Plain && h >= DOTTED_ROWS;
    let dotted = (!fine && small).then(|| y.clone().with_marks(Resolution::Braille));
    let mut braille = vec![0u8; w * h];
    let mut counts = vec![0u32; places];
    // Points of each colour in each cell; groups past the hues count as one.
    let colours = data.groups.len().clamp(1, SERIES_HUES + 1);
    let mut in_cell = vec![0u32; w * h * colours];
    for &(px, py, group) in &data.points {
        let (dx, dy) = (x.dot(across(px)), y.dot(py));
        // A mark in a cell stands in the middle of its row, where a tick's
        // label stands: it takes the row of the nearest tick. On dots it has
        // its own dot row.
        let row = if fine { dy / per_row } else { y.nearest_row(py) };
        // The dot says where in its row the point lies, the tick at its middle.
        let sub = dotted.as_ref().map_or(0, |finer| finer.dot(py).saturating_sub(2 + 4 * row).min(3));
        let cell = row * w + dx / 2;
        if dotted.is_some() {
            braille[cell] |= BRAILLE[dx % 2][sub];
        }
        if fine {
            dots.set(dx, dy, 0);
            counts[dy * 2 * w + dx] += 1;
        } else {
            counts[cell] += 1;
        }
        in_cell[cell * colours + group.min(colours - 1)] += 1;
    }
    let marks = counts.iter().filter(|&&c| c > 0).count();

    let crowded = n as f64 > marks as f64 * 1.2;
    // One group has a hue to spare for showing how crowded a cell is.
    let tones = if crowded && spec.by.is_none() {
        let per_cell: Vec<u32> = in_cell.chunks(colours).map(|c| c.iter().sum()).collect();
        tones(&per_cell)
    } else {
        Vec::new()
    };
    let mut notes = Vec::new();
    let one = noun(opts.unit.as_deref());
    if crowded {
        let (n, held) = (format_value(n as f64), format_value(marks as f64));
        let shade = if opts.theme.light() {
            "darker"
        } else {
            "brighter"
        };
        let toned = opts.surface == Surface::Colour && !tones.is_empty();
        let cells = if marks == 1 { "cell" } else { "cells" };
        notes.push(match (fine, opts.surface) {
            (true, _) => {
                let how = if toned {
                    format!("{shade} cells hold more {one}s")
                } else {
                    format!("overlapping {one}s are drawn once")
                };
                let plural = if marks == 1 { "mark" } else { "marks" };
                format!("{n} {one}s on {held} {plural}: {how}")
            }
            (false, Surface::Plain) => format!(
                "{n} {one}s in {held} {cells}: {} one {one}, • two or three, ● four or more",
                if dotted.is_some() { '⠂' } else { '·' }
            ),
            (false, Surface::Colour) => {
                // The tone tells more only where the round dots have several.
                let mut of_many: Vec<Option<u8>> = counts
                    .iter()
                    .zip(&tones)
                    .filter(|(&c, _)| c > 1)
                    .map(|(_, &t)| t)
                    .collect();
                of_many.sort_unstable();
                of_many.dedup();
                let how = if toned && of_many.len() > 1 {
                    format!(", {shade} holds more")
                } else {
                    String::new()
                };
                format!("{n} {one}s in {held} {cells}: • one, ● two or more{how}")
            }
        });
    }
    // A name stands right beside its dot, else the dot takes a digit and the
    // line under the plot says whose it is. A name stands there only when no
    // other dot touches it, so that it is clear which one it means.
    let mut labels: Vec<(usize, usize, String)> = Vec::new();
    let mut numbered: Vec<((usize, usize), Vec<String>)> = Vec::new();
    let mut named_cells = Vec::new();
    if let Some(fit) = fitted.as_ref().filter(|_| named.is_some()) {
        let mut taken: Vec<bool> = in_cell
            .chunks(colours)
            .map(|tally| tally.iter().any(|&c| c > 0))
            .collect();
        let most = said_names.get();
        for &(point, _) in fit.above.iter().take(most).chain(fit.below.iter().take(most)) {
            let Some(name) = name_of(point) else { continue };
            let (px, py, _) = data.points[point];
            let (dx, dy) = (x.dot(across(px)), y.dot(py));
            let cy = if fine { dy / per_row } else { y.nearest_row(py) };
            let cx = dx / 2;
            named_cells.push((cx, cy));
            let long = str_width(&name);
            // A blank between the point and its name, and one past the name.
            let right = (cx + 2 + long <= w).then(|| (cx + 2, cx + 1..(cx + 3 + long).min(w)));
            let left_of = (cx > long + 1).then(|| (cx - long - 1, cx - long - 2..cx));
            let free = |span: &std::ops::Range<usize>| span.clone().all(|c| !taken[cy * w + c]);
            // Nor does a dot touch this one on its other side.
            let alone = |other: Option<usize>| other.is_none_or(|c| c >= w || !taken[cy * w + c]);
            let right = right.filter(|_| alone(cx.checked_sub(1)));
            let left_of = left_of.filter(|_| alone(Some(cx + 1)));
            let beside = [right, left_of].into_iter().flatten().find(|s| free(&s.1));
            if let Some((start, span)) = beside {
                for c in span {
                    taken[cy * w + c] = true;
                }
                labels.push((start, cy, name));
            } else if let Some(held) = numbered.iter_mut().find(|n| n.0 == (cx, cy)) {
                held.1.push(name);
            } else {
                numbered.push(((cx, cy), vec![name]));
            }
        }
    }
    let listed: Vec<String> = numbered
        .iter()
        .enumerate()
        .map(|(i, (_, names))| format!("{} {}", i + 1, names.join(", ")))
        .collect();
    for (i, &((cx, cy), _)) in numbered.iter().enumerate() {
        labels.push((cx, cy, (i + 1).to_string()));
    }
    let rows_of = |k: usize| if k == 1 { "row" } else { "rows" };
    if data.missing > 0 {
        notes.push(format!(
            "{} {} with a missing value skipped",
            data.missing,
            rows_of(data.missing)
        ));
    }
    if data.too_large > 0 {
        notes.push(format!(
            "{} {} beyond 1e300 not shown",
            data.too_large,
            rows_of(data.too_large)
        ));
    }
    // How many points each group has in all, and the cells that hold more
    // than one group.
    let mut totals = vec![0usize; colours];
    let mut shared = 0;
    for cell in in_cell.chunks(colours.max(1)) {
        for (total, &count) in totals.iter_mut().zip(cell) {
            *total += count as usize;
        }
        shared += usize::from(cell.iter().filter(|&&c| c > 0).count() > 1);
    }
    if spec.by.is_some() {
        notes.push("groups differ by colour only".to_string());
        if shared > 0 && opts.surface == Surface::Colour {
            let cells = if shared == 1 { "cell holds" } else { "cells hold" };
            notes.push(format!(
                "{shared} {cells} more than one group and show the smallest of them"
            ));
        }
    }
    if data.groups.len() > SERIES_HUES {
        notes.push(format!("groups past {SERIES_HUES} are grey"));
    }
    notes.extend(table.notes.iter().cloned());
    // The numbered names have their own lines, right under the axis.
    let mut note_lines = match listed.is_empty() {
        true => Vec::new(),
        false => wrap_notes(&[listed.join(" · ")], width),
    };
    note_lines.extend(wrap_notes(&notes, width));
    let axis_row = top + y.rows();
    let notes_row = axis_row + 2;
    let height = if note_lines.is_empty() {
        axis_row + 1
    } else {
        notes_row + note_lines.len()
    };
    let mut canvas = Canvas::new(width, height);
    canvas.text(0, 0, &truncate(&title, width), Role::Title, None);
    for (i, line) in subtitle.iter().enumerate() {
        canvas.text(0, 1 + i, line, Role::Subtitle, None);
    }
    draw_summary(&mut canvas, &summary, 1 + subtitle.len());
    for (i, row) in key.iter().enumerate() {
        for (at, text, series) in row {
            canvas.text(
                *at,
                1 + subtitle.len() + summary.len() + i,
                text,
                Role::Label,
                Some(*series),
            );
        }
    }
    draw_plot(&mut canvas, &y, &dots, left, top);
    for cy in 0..h {
        for cx in 0..w {
            let tally = &in_cell[(cy * w + cx) * colours..][..colours];
            // A cell that groups share is the smallest group's, the earlier of
            // equal ones: under the colour of a larger group it would not be
            // seen at all, and the larger one is seen all around.
            let most = tally.iter().copied().max().unwrap_or(0);
            if most > 0 {
                let held = (0..colours).filter(|&g| tally[g] > 0);
                let series = held.min_by_key(|&g| (totals[g], g)).unwrap_or(0);
                let points: u32 = tally.iter().sum();
                let ch = if fine {
                    canvas.get(left + cx, top + cy).ch
                } else if dotted.is_some() && points == 1 {
                    char::from_u32(0x2800 + u32::from(braille[cy * w + cx])).unwrap_or('·')
                } else {
                    dot(points, opts.surface)
                };
                let tone = tones.get(cy * w + cx).copied().flatten();
                let role = tone.map_or(Role::Mark, Role::Density);
                canvas.put(left + cx, top + cy, ch, role, Some(series));
            }
        }
    }
    if opts.surface == Surface::Colour {
        paint_panel(&mut canvas, (left, top), w, h, false);
    }
    let role = match opts.surface {
        Surface::Colour => Role::Paint {
            fg: Tone::Mark,
            bg: Tone::Panel,
        },
        Surface::Plain => Role::MarkLabel,
    };
    // A point that a name or a number speaks of keeps the heavier dot.
    if dotted.is_some() {
        for &(cx, cy) in &named_cells {
            let cell = canvas.get(left + cx, top + cy);
            if ('\u{2800}'..='\u{28ff}').contains(&cell.ch) {
                let (role, series) = (cell.role, cell.series);
                canvas.put(left + cx, top + cy, '•', role, series);
            }
        }
    }
    for (cx, cy, text) in &labels {
        canvas.text(left + cx, top + cy, text, role, None);
    }
    let x_ticks = x.flags(width - left);
    draw_x_axis(&mut canvas, &x_ticks, left, axis_row);
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, notes_row + i, line, Role::Note, None);
    }

    let stats = if opts.stats {
        let r = correlation(&data.points).map_or(String::new(), |r| format!(" r={}", full(derived(r))));
        let plain = |s: &str| s.replace(char::is_control, " ");
        let mut lines = vec![
            format!("n={n}{r}"),
            format!(
                "{}: min={} max={}",
                plain(&x_column.name),
                full_grouped(x0),
                full_grouped(x1)
            ),
            format!(
                "{}: min={} max={}",
                plain(&y_column.name),
                full_grouped(y0),
                full_grouped(y1)
            ),
        ];
        for (g, name) in data.groups.iter().enumerate() {
            let count = data.points.iter().filter(|p| p.2 == g).count();
            lines.push(format!("{}: n={count}", plain(name)));
        }
        let points: Vec<(f64, f64)> = data.points.iter().map(|p| (p.0, p.1)).collect();
        lines.extend(stats::scatter(&x_column.name, &y_column.name, &points));
        if let Some(fit) = fitted.as_ref().filter(|_| named.is_some()) {
            let of = |log: bool, name: &str| {
                if log { format!("log10({})", plain(name)) } else { plain(name) }
            };
            lines.push(format!(
                "fit: {} = {} + {} × {}",
                of(y_log, &y_column.name),
                full(derived(fit.at_zero)),
                full(derived(fit.slope)),
                of(x_log, &x_column.name)
            ));
            for (side, list) in [("above", &fit.above), ("below", &fit.below)] {
                for &(point, off) in list {
                    let p = data.points[point];
                    let name = name_of(point).map_or(String::new(), |n| format!("{n}: "));
                    // On a log axis a distance is a factor of the line's value.
                    let by = if y_log {
                        format!("{}× the line", format_value(10f64.powf(off)))
                    } else {
                        format!("{} {side} the line", format_value(off.abs()))
                    };
                    lines.push(format!(
                        "furthest {side}: {name}{} at {}, {by}",
                        full_grouped(p.1),
                        full_grouped(p.0)
                    ));
                }
            }
        }
        lines
    } else {
        Vec::new()
    };
    let meta = ScatterMeta {
        x: left,
        y: top,
        w,
        h,
        x_scale: x,
        x_log,
        y_scale: y,
        x_ticks,
        axis_row,
        counts,
        points: n,
        marks,
        tones,
        groups: data.groups,
    };
    let frame = Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta: Meta {
            plots: Vec::new(),
            notes,
            stats,
            merged_cells: 0,
            marks: Vec::new(),
        },
    };
    Ok((frame, meta))
}
