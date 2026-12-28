//! A histogram: nice bins, columns in eighths of a row on the ledger rules.
//!
//! In plain text a rule and a one-eighth column are the same glyph. So that
//! the two cannot be confused, the baseline rule is colour only, and a rule
//! cell that sits right on top of a column is not shown in plain text.

use super::shape::{self, Cuts, Rows};
use super::{draw_summary, paint_panel, wrap_notes, y_gutter, Better, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{id_name, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};
use crate::num::{derived, format_ticks, format_value, full_grouped, group_thousands, Unit};
use crate::scale::{y_linear, YScale};
use crate::summary::{self, Fmt};
use crate::theme::Tone;
use crate::width::{str_width, truncate};
use super::fold;

/// Which column to draw.
#[derive(Debug, Clone)]
pub struct HistSpec {
    pub column: usize,
    /// About how many bins were asked for.
    pub bins: Option<usize>,
}

/// The bins, where they are drawn and the count scale.
#[derive(Debug, Clone)]
pub struct HistMeta {
    /// `counts.len() + 1` edges; bin `i` holds `edges[i] <= v < edges[i + 1]`.
    pub edges: Vec<f64>,
    /// Bin `i` holds `edges[i] < v <= edges[i + 1]` instead: a limit is one of
    /// the edges, and a value equal to it is not over it.
    pub right: bool,
    pub counts: Vec<usize>,
    pub bin_width: f64,
    pub cells_per_bin: usize,
    /// The column area: `x..x + w`, rows `y..y + h`. The top rule is on `y - 1`.
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    /// The count at the top rule.
    pub hi: f64,
    pub count_per_row: f64,
    pub axis_row: usize,
    /// Labelled edges as `(edge index, label)`.
    pub x_labels: Vec<(usize, String)>,
    /// Values left of the first edge and at or right of the last, not drawn
    /// because they are a long tail.
    pub below: usize,
    pub above: usize,
    /// Bins that double, drawn as rows: `w` columns for the longest bar, one
    /// row a bin from `y` down.
    pub rows: bool,
}

const MAX_HEIGHT: usize = 500;
/// Rows of columns unless `--height` says otherwise.
const PLOT_ROWS: usize = 12;
/// The peaks of two groups drawn as columns are this many bins apart: one low
/// column between two is as likely a gap between round numbers.
const PEAKS_APART: usize = 3;

/// Whether the columns show two groups, at every width they may be drawn at
/// beside their count labels.
fn columns_show_two(
    span: &Span,
    sorted: &[f64],
    asked: Option<usize>,
    width: usize,
    centres: Option<(f64, f64)>,
) -> bool {
    !shape::heaped(sorted) && (3..=9).all(|taken| {
        let bins = choose_bins(span, width.saturating_sub(taken).max(2), asked);
        let mut counts = vec![0usize; bins.count];
        for &v in sorted {
            if v >= bins.edge(0) && bins.reaches(v) {
                counts[bins.of(v)] += 1;
            }
        }
        let at = centres.map(|(low, high)| (bins.of(low), bins.of(high)));
        shape::shows_two(&counts, PEAKS_APART, at)
    })
}
pub(super) const HUGE: f64 = 1e300;
pub(super) const MAX_CELLS_PER_BIN: usize = 6;
const MAX_BIN_LINES: usize = 60;
pub(super) const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// Step mantissas as `(units, exponent offset)`: 1, 2, 2.5 and 5.
const STEPS: [(i64, i32); 4] = [(1, 0), (2, 0), (25, -1), (5, 0)];

/// `units * 10^exp`, correctly rounded.
pub(super) fn scaled(units: i64, exp: i32) -> f64 {
    format!("{units}e{exp}").parse().unwrap_or(0.0)
}

/// The largest `k` with `k * units * 10^exp <= x`.
fn floor_step(x: f64, units: i64, exp: i32) -> i64 {
    let mut k = (x / scaled(units, exp)).floor() as i64;
    if scaled((k + 1) * units, exp) <= x {
        k += 1;
    }
    while scaled(k * units, exp) > x {
        k -= 1;
    }
    k
}

/// The largest `k` with `(k * units + offset) * 10^exp <= x`.
fn floor_edge(x: f64, units: i64, offset: i64, exp: i32) -> i64 {
    if offset == 0 {
        return floor_step(x, units, exp);
    }
    let mut k = ((x - scaled(offset, exp)) / scaled(units, exp)).floor() as i64;
    while scaled((k + 1) * units + offset, exp) <= x {
        k += 1;
    }
    while scaled(k * units + offset, exp) > x {
        k -= 1;
    }
    k
}

/// Bins of width `units * 10^exp` from `first` times that width, moved by
/// `offset * 10^exp` where they are to break at a limit.
#[derive(Debug, Clone)]
pub(super) struct Bins {
    pub(super) units: i64,
    pub(super) exp: i32,
    first: i64,
    offset: i64,
    /// The bin that starts at the limit, by its place among all: every other
    /// or fifth edge that has a label is counted from it.
    anchor: i64,
    /// Each bin holds its upper edge, not its lower one: with `over 30` a value
    /// of 30 is not over.
    pub(super) right: bool,
    pub(super) count: usize,
    /// The largest value is on the last edge and is counted in the last bin.
    pub(super) closed: bool,
    step: f64,
    edges: Vec<f64>,
    /// The bin whose upper edge is the limit.
    limit_bin: Option<usize>,
}

impl Bins {
    pub(super) fn edge(&self, i: usize) -> f64 {
        self.edges
            .get(i)
            .copied()
            .unwrap_or_else(|| scaled((self.first + i as i64) * self.units + self.offset, self.exp))
    }

    /// Whether `v` is not past the last bin.
    pub(super) fn reaches(&self, v: f64) -> bool {
        let last = self.edge(self.count);
        v < last || ((self.closed || self.right) && v <= last)
    }

    /// What the note says of a largest value on the last edge.
    pub(super) fn closed_note(&self) -> Option<String> {
        if self.right {
            let at = self.limit_bin.unwrap_or(0);
            let (from, to) = (edge_text(self, at), edge_text(self, at + 1));
            return Some(format!("each bin includes its upper edge: {to} is in {from}–{to}"));
        }
        self.closed.then(|| {
            let (from, to) = (edge_text(self, self.count - 1), edge_text(self, self.count));
            format!("the last bin, {from}–{to}, includes {to}")
        })
    }

    pub(super) fn of(&self, v: f64) -> usize {
        if !self.edges.is_empty() && self.step > 0.0 && self.step.is_finite() {
            let mut i = ((v - self.edges[0]) / self.step)
                .floor()
                .clamp(0.0, (self.count - 1) as f64) as usize;
            while i + 1 < self.count && self.edges[i + 1] <= v {
                i += 1;
            }
            while i > 0 && self.edges[i] > v {
                i -= 1;
            }
            if self.right && i > 0 && self.edges[i] == v {
                i -= 1;
            }
            return i;
        }
        let mut k = floor_edge(v, self.units, self.offset, self.exp);
        if self.right && scaled(k * self.units + self.offset, self.exp) == v {
            k -= 1;
        }
        ((k - self.first).max(0) as usize).min(self.count - 1)
    }
}

/// The data the bins have to cover.
pub(super) struct Span<'a> {
    sorted: &'a [f64],
    pub(super) min: f64,
    pub(super) max: f64,
    /// Where a long tail starts, when it is to be left off.
    pub(super) low_tail: Option<f64>,
    pub(super) high_tail: Option<f64>,
    whole: bool,
    step: Option<Step>,
    limit: Option<Limit>,
}

/// A limit among the values: no bin may hold values on both sides of it, or its
/// colour would say other than the sentence.
#[derive(Debug, Clone, Copy)]
struct Limit {
    /// It is `units * 10^exp`, where nine decimals write it.
    whole: Option<(i64, i32)>,
    /// The largest value on its near side and the smallest on its far side.
    around: (f64, f64),
}

impl Limit {
    fn split_by(&self, bins: &Bins) -> bool {
        bins.of(self.around.0) != bins.of(self.around.1)
    }
}

/// The values are all a whole number of steps apart: `units * 10^exp`.
#[derive(Debug, Clone, Copy)]
struct Step {
    units: i64,
    exp: i32,
    /// Distinct values a step must lie between to be taken from their
    /// differences.
    apart: bool,
}

/// The most decimals a step is looked for in.
const MOST_DECIMALS: i32 = 9;
/// Fewer distinct values than this say nothing of the distance between them.
const SHOWN: usize = 5;
/// Possible values few enough to have a bin each.
const EACH: f64 = 12.0;

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

/// The data's own step. The values are scaled by the least power of ten that
/// makes them all whole, and the gcd taken.
///
/// With five distinct values or more it is the gcd of their differences: a bin
/// `k` such steps wide then holds `k` possible values wherever its edges are,
/// so no bin holds more than its neighbour. The gcd of the values alone would
/// not do: of 0.05, 0.15, 0.25 it is 0.05, and bins of 0.25 would hold two and
/// three in turn. It divides the differences' gcd, so a width of whole such
/// steps is a whole multiple of every value's step too. Fewer values do not
/// show how far apart values can be, and the gcd of the values is taken.
///
/// `None` for values of more than nine decimals, or too large to tell.
fn data_step(sorted: &[f64]) -> Option<Step> {
    'decimals: for d in 0..=MOST_DECIMALS {
        let mut whole: Vec<i64> = Vec::with_capacity(sorted.len());
        for &v in sorted {
            let x = v * 10f64.powi(d);
            if x.abs() >= 1e14 {
                return None;
            }
            if (x - x.round()).abs() > (x.abs() * 1e-15).max(1e-9) {
                continue 'decimals;
            }
            whole.push(x.round() as i64);
        }
        whole.dedup();
        let apart = whole.len() >= SHOWN;
        let from = if apart { whole[0] } else { 0 };
        let units = whole.iter().fold(0, |g, &k| gcd(g, k - from));
        return (units > 0).then_some(Step {
            units,
            exp: -d,
            apart,
        });
    }
    None
}

impl Step {
    fn value(&self) -> f64 {
        scaled(self.units, self.exp)
    }

    /// Whether a width of `units * 10^exp` is a whole number of steps.
    fn divides(&self, units: i64, exp: i32) -> bool {
        let shift = exp - self.exp;
        let ten = |n: i32| 10i128.checked_pow(n as u32);
        let (step, width) = (i128::from(self.units), i128::from(units));
        if shift >= 0 {
            // 10^shift modulo the step, so that no power overflows.
            let ten = (0..shift).fold(1 % step, |m, _| m * 10 % step);
            (width % step) * ten % step == 0
        } else {
            ten(-shift)
                .and_then(|t| t.checked_mul(step))
                .is_some_and(|of| width % of == 0)
        }
    }

    /// Whether 1, 2, 2.5 and 5 times a power of ten give every width worth
    /// having. A step of 3 or of 7 is a factor of none of them.
    fn nice(&self) -> bool {
        let mut units = self.units;
        while units % 10 == 0 {
            units /= 10;
        }
        matches!(units, 1 | 2 | 5 | 25)
    }
}

impl Span<'_> {
    pub(super) fn new(sorted: &[f64]) -> Span<'_> {
        let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
        let low = percentile(sorted, 0.005);
        let high = percentile(sorted, 0.995);
        // A tail is only cut when what stays has some spread of its own.
        Span {
            sorted,
            min,
            max,
            low_tail: (max > low && low - min > 1.5 * (max - low)).then_some(low),
            high_tail: (high > min && max - high > 1.5 * (high - min)).then_some(high),
            whole: sorted.iter().all(|v| v.fract() == 0.0),
            step: data_step(sorted),
            limit: None,
        }
    }

    /// With bins that break at `limit`, where values lie on both sides of it. A
    /// value equal to it is `under` nothing and over nothing.
    pub(super) fn split_at(mut self, limit: Option<f64>, under: bool) -> Self {
        let Some(limit) = limit else { return self };
        let far = match under {
            true => self.sorted.partition_point(|&v| v < limit),
            false => self.sorted.partition_point(|&v| v <= limit),
        };
        let (low, high) = self.ends();
        if far == 0 || far == self.sorted.len() || limit <= low || limit >= high {
            return self;
        }
        let whole = (0..=MOST_DECIMALS).find_map(|d| {
            let x = limit * 10f64.powi(d);
            let near = (x - x.round()).abs() <= (x.abs() * 1e-15).max(1e-9);
            (near && x.abs() < 1e14).then(|| (x.round() as i64, -d))
        });
        self.limit = Some(Limit { whole, around: (self.sorted[far - 1], self.sorted[far]) });
        self
    }

    pub(super) fn ends(&self) -> (f64, f64) {
        (
            self.low_tail.unwrap_or(self.min),
            self.high_tail.unwrap_or(self.max),
        )
    }

    /// Bins of width `units * 10^exp` over the span. Where a limit would fall
    /// inside one, a value on an edge goes to the bin under it, and where that
    /// does not do, the edges move to the limit.
    fn bins(&self, units: i64, exp: i32) -> Bins {
        let plain = self.bins_from(units, exp, (0, 0), false);
        let Some(limit) = self.limit.filter(|l| !l.split_by(&plain)) else {
            return plain;
        };
        let right = self.bins_from(units, exp, (0, 0), true);
        if limit.split_by(&right) {
            return self.told(right, limit);
        }
        let moved = limit.whole.and_then(|(at, at_exp)| {
            let least = exp.min(at_exp);
            let up = |v: i64, by: i32| 10i64.checked_pow(by as u32).and_then(|t| v.checked_mul(t));
            let (units, at) = (up(units, exp - least)?, up(at, at_exp - least)?);
            let from = (at.rem_euclid(units), at.div_euclid(units));
            [false, true]
                .map(|right| self.bins_from(units, least, from, right))
                .into_iter()
                .find(|b| limit.split_by(b))
        });
        moved.map_or(plain, |b| self.told(b, limit))
    }

    fn told(&self, mut bins: Bins, limit: Limit) -> Bins {
        bins.limit_bin = Some(bins.of(limit.around.0));
        bins
    }

    /// The bins of [`Span::bins`] with their edges moved by `offset`, and the
    /// place `anchor` of the limit's edge. A cut high edge holds no value, so
    /// that everything left off is truly above it.
    fn bins_from(&self, units: i64, exp: i32, (offset, anchor): (i64, i64), right: bool) -> Bins {
        let (low, high) = self.ends();
        let first = floor_edge(low, units, offset, exp);
        let mut end = floor_edge(high, units, offset, exp) + 1;
        if right && end - 1 > first && scaled((end - 1) * units + offset, exp) == high {
            end -= 1;
        }
        if self.high_tail.is_some() && !right {
            let taken = |k: i64| {
                let edge = scaled(k * units + offset, exp);
                self.sorted.binary_search_by(|v| v.total_cmp(&edge)).is_ok()
            };
            while taken(end) {
                end += 1;
            }
        }
        // A largest value on an edge opens no bin past itself, where a bin
        // holds several possible values: one more in the last is no comb.
        let several = self
            .step
            .is_none_or(|s| scaled(units, exp) >= 4.999 * s.value());
        let closed = self.high_tail.is_none()
            && !right
            && several
            && end - 1 > first
            && scaled((end - 1) * units + offset, exp) == high;
        if closed {
            end -= 1;
        }
        let count = (end - first) as usize;
        let step = scaled(units, exp);
        let edges = if count <= 1024 {
            (0..=count)
                .map(|i| scaled((first + i as i64) * units + offset, exp))
                .collect()
        } else {
            Vec::new()
        };
        Bins {
            units,
            exp,
            first,
            offset,
            anchor,
            right,
            count,
            closed,
            step,
            edges,
            limit_bin: None,
        }
    }
}

/// The columns an 80-column chart has for its bins, and the most bins chosen
/// for the data: few enough for a cell each from 48 columns up.
const REFERENCE_CELLS: usize = 76;
const MOST_BINS: usize = 40;

/// The bins of a chart with `cells` columns. Their width comes from the data
/// alone, so that a wider chart shows the same bins with wider columns; only a
/// plot with less than a cell for each merges neighbours, by whole multiples.
/// A number of bins `asked` for is fitted to the cells.
pub(super) fn choose_bins(span: &Span, cells: usize, asked: Option<usize>) -> Bins {
    if asked.is_some() {
        return best_bins(span, cells, asked);
    }
    let bins = best_bins(span, REFERENCE_CELLS, None);
    let (units, exp) = (bins.units, bins.exp);
    let (mut merged, mut times) = (bins, 1);
    while merged.count > cells {
        times += 1;
        merged = span.bins(units * times, exp);
    }
    merged
}

/// The nice bins that best fill `cells` without straying far from a readable
/// number of them, or, when `asked`, the number nearest it. A width is a whole
/// multiple of the data's own step: ratings in steps of 0.1 in bins of 0.25
/// would give alternate bins 2 and 3 possible values, a comb the data does not
/// have.
fn best_bins(span: &Span, cells: usize, asked: Option<usize>) -> Bins {
    let (low, high) = span.ends();
    if low == high {
        let mut exp = if low == 0.0 {
            0
        } else {
            (low.abs().log10().floor() as i32 - 1).max(-300)
        };
        if span.whole {
            exp = exp.max(0);
        }
        return span.bins(1, exp);
    }
    let big = low.abs().max(high.abs());
    // A handful of possible values: a bin for each.
    if let Some(step) = span.step.filter(|s| asked.is_none() && s.apart) {
        let possible = (high - low) / step.value() + 1.0;
        if possible <= EACH.min(cells as f64 / 2.0) && big / step.value() <= 1e14 {
            // No such bin holds values of both sides.
            return span.bins_from(step.units, step.exp, (0, 0), false);
        }
    }
    let target = (cells / 4).clamp(8, 40);
    let top = (high - low).log10().floor() as i32;
    let mut widths: Vec<(i64, i32)> = Vec::new();
    for e in top - 4..=top + 20 {
        for (units, offset) in STEPS {
            if span.step.is_none_or(|s| s.divides(units, e + offset)) {
                widths.push((units, e + offset));
            }
        }
    }
    if let Some(step) = span.step.filter(|s| !s.nice()) {
        for e in 0..=20 {
            for (units, offset) in STEPS {
                let Some(units) = step.units.checked_mul(units) else {
                    continue;
                };
                // Whole numbers of steps only.
                if e + offset >= 0 {
                    widths.push((units, step.exp + e + offset));
                }
            }
        }
        widths.sort_by(|a, b| scaled(a.0, a.1).total_cmp(&scaled(b.0, b.1)));
    }
    // Widths that go a whole number of times into a limit, such as 9 into 27.
    let into = widths.len();
    if let Some((at, at_exp)) = span.limit.and_then(|l| l.whole).filter(|w| w.0 > 0) {
        let fits = |units: i64| span.step.is_none_or(|s| s.divides(units, at_exp));
        widths.extend((1..=MOST_BINS as i64).filter(|m| at % m == 0).map(|m| (at / m, at_exp)).filter(|w| fits(w.0)));
    }
    let mut widths: Vec<(i64, i32, f64)> =
        widths.into_iter().enumerate().map(|(i, (u, e))| (u, e, if i < into { 0.0 } else { 0.6 })).collect();
    widths.sort_by(|a, b| scaled(a.0, a.1).total_cmp(&scaled(b.0, b.1)));
    let mut best: Option<(f64, Bins)> = None;
    for (units, exp, odd) in widths {
        let width = scaled(units, exp);
        if !width.is_finite() || width < 1e-300 || big / width > 1e14 {
            continue;
        }
        // Too fine to fit, before walking any edges.
        if (high - low) / width > cells as f64 {
            continue;
        }
        let bins = span.bins(units, exp);
        let per = (cells / bins.count).min(MAX_CELLS_PER_BIN);
        if per == 0 || (asked.is_none() && bins.count > MOST_BINS) {
            continue;
        }
        // Round edges read best; an edge below zero of values that never are
        // reads worst.
        let below = bins.edge(0) < 0.0 && low >= 0.0;
        let odd = match bins.offset {
            0 => odd,
            _ if below => 0.9,
            _ => 0.65,
        };
        let score = match asked {
            Some(n) => -(bins.count.abs_diff(n) as f64) - odd,
            None => {
                let fill = (bins.count * per) as f64 / cells as f64;
                let off = (bins.count as f64 / target as f64).log2().abs();
                fill - 0.3 * off - if per == 1 { 0.2 } else { 0.0 } - odd
            }
        };
        // Widths only grow: a tie goes to the wider bins, except that a
        // count asked for keeps the finer ones.
        let better = best.as_ref().is_none_or(|b| {
            if asked.is_some() {
                score > b.0
            } else {
                score >= b.0 - 1e-12
            }
        });
        if better {
            best = Some((score, bins));
        }
    }
    // A width far beyond the range always gives one or two bins.
    best.expect("some width fits").1
}

/// Give the painted columns in these cells another tone.
fn tint(canvas: &mut Canvas, (x, top): (usize, usize), w: usize, rows: usize, to: Tone) {
    let ink = |tone: Tone| if tone == Tone::Area { to } else { tone };
    for row in top..top + rows {
        for column in x..x + w {
            let cell = canvas.get(column, row);
            if let Role::Paint { fg, bg } = cell.role {
                let (ch, series, under) = (cell.ch, cell.series, cell.under);
                let role = Role::Paint { fg: ink(fg), bg: ink(bg) };
                canvas.put(column, row, ch, role, series);
                if under {
                    canvas.underline(column, row);
                }
            }
        }
    }
}

/// The count scale. Counts are whole, so prefer a scale with whole ticks.
fn count_scale(most: usize, rows: usize) -> YScale {
    let whole = |s: &YScale| s.ticks.iter().all(|t| t.value.fract() == 0.0);
    let mut scale = (3..=rows.max(3))
        .rev()
        .map(|r| y_linear(0.0, most as f64, r, true))
        .find(|s| whole(s) && s.rows() * 2 > rows)
        .unwrap_or_else(|| y_linear(0.0, most as f64, rows, true));
    scale.ticks.retain(|t| t.value.fract() == 0.0);
    if scale.power.is_none() {
        for t in scale.ticks.iter_mut() {
            let suffix = t.label.chars().last().is_some_and(|c| "kMBT".contains(c));
            if !suffix && t.label.contains('.') {
                t.label = group_thousands(&(t.value.round() as i64).to_string());
            }
        }
    }
    scale
}

/// An edge with the decimals its bin width has, so that no two read alike.
pub(super) fn edge_text(bins: &Bins, i: usize) -> String {
    let v = bins.edge(i);
    if bins.exp < -12 || v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-4) {
        return format_value(v);
    }
    let decimals = (-bins.exp).max(0) as usize;
    let mut text = format!("{v:.decimals$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    group_thousands(&text)
}

/// The fullest bin and what to write over it: `peak 3,723, 50–75 ms`. None
/// where another is as full, or where the bins are too few to have a peak.
fn peak_note(
    bins: &Bins,
    counts: &[usize],
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<(usize, String)> {
    let most = *counts.iter().max()?;
    let mut at = counts.iter().enumerate().filter(|(_, &c)| c == most);
    let (bin, _) = at.next()?;
    let filled = counts.iter().filter(|&&c| c > 0).count();
    if at.next().is_some() || filled < 4 || most < 5 {
        return None;
    }
    let to = edge_text(bins, bin + 1);
    let to = unit.map_or(to.clone(), |u| u.apply(&to));
    let word = word.filter(|w| !w.is_empty()).map_or(String::new(), |w| format!(" {w}"));
    let count = group_thousands(&most.to_string());
    Some((bin, format!("peak {count}, {}–{to}{word}", edge_text(bins, bin))))
}

/// `bin 70–75: 65` for each bin that holds anything, in order. The reader of a
/// plain chart should not have to count columns.
fn bin_lines(bins: &Bins, counts: &[usize]) -> Vec<String> {
    let mut lines: Vec<String> = counts
        .iter()
        .enumerate()
        .filter(|(_, &c)| c > 0)
        .map(|(i, c)| format!("bin {}–{}: {c}", edge_text(bins, i), edge_text(bins, i + 1)))
        .collect();
    if lines.len() > MAX_BIN_LINES {
        let more = lines.len() - (MAX_BIN_LINES - 1);
        lines.truncate(MAX_BIN_LINES - 1);
        lines.push(format!("{more} more bins not listed"));
    }
    lines
}

/// The percentile of sorted values, interpolating between neighbours.
pub(crate) fn percentile(sorted: &[f64], q: f64) -> f64 {
    let at = (sorted.len() - 1) as f64 * q;
    let low = sorted[at.floor() as usize];
    let high = sorted[at.ceil() as usize];
    low + (high - low) * at.fract()
}

/// Values enough to list percentiles of.
const MANY: usize = 20;

/// The exact numbers of one column of values, sorted. The percentiles are the
/// ones numpy and pandas give; a reader who counts to the 95th of 100 gets a
/// value a little off, so the rule is named.
pub(super) fn numbers(name: &str, sorted: &[f64]) -> Vec<String> {
    let n = sorted.len();
    let mean: f64 = sorted.iter().map(|v| v / n as f64).sum();
    // A percentile that falls on a value is that value; between two it is
    // worked out.
    let at = |q: f64| {
        let place = (n - 1) as f64 * q;
        let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
        full_grouped(if (place - place.round()).abs() < 1e-9 {
            sorted[place.round() as usize]
        } else if low == high {
            low
        } else {
            derived(percentile(sorted, q))
        })
    };
    let name = name.replace(char::is_control, " ");
    let listed: Vec<String> = [10, 25, 50, 75, 90, 95, 99]
        .iter()
        .map(|&q| format!("p{q}={}", at(f64::from(q) / 100.0)))
        .collect();
    let first = format!(
        "{name}: n={n} min={} max={} mean={} median={} p95={}",
        full_grouped(sorted[0]),
        full_grouped(sorted[n - 1]),
        full_grouped(derived(mean)),
        at(0.5),
        at(0.95)
    );
    // Of a handful of values they would only repeat the values.
    let more = (n >= MANY)
        .then(|| format!("{name} percentiles: {} (interpolated, as numpy and pandas do)", listed.join(" ")));
    std::iter::once(first).chain(more).collect()
}

/// Two groups of values with next to nothing between them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Humps {
    /// The lower group is under the first value, the upper from the second up.
    pub ends: (f64, f64),
    /// Values in the lower group, between the two, and in the upper.
    pub counts: (usize, usize, usize),
    texts: (String, String),
}

impl Humps {
    pub fn stat(&self) -> String {
        let ((low, between, high), (a, b)) = (self.counts, &self.texts);
        format!("two groups: {low} values under {a}, {high} from {b} up, {between} between")
    }
}

impl Humps {
    fn sentence(&self, show: &dyn Fn(f64) -> String, word: &str) -> String {
        let ((low, between, high), (a, b)) = (self.counts, self.ends);
        let many = |n: usize| group_thousands(&n.to_string());
        let between = if between == 0 { "nothing".to_string() } else { many(between) };
        format!(
            "two groups: {} values under {}{word}, {} from {}{word} up; {between} between them",
            many(low),
            show(a),
            many(high),
            show(b)
        )
    }
}

/// The least part of the values either group may be.
const HUMP: f64 = 0.05;
/// The most a bin between the groups may hold, against the lower peak.
const VALLEY: f64 = 0.08;

/// The widest run of nearly empty bins with a real group on both sides.
pub(super) fn humps(bins: &Bins, counts: &[usize], sorted: &[f64]) -> Option<Humps> {
    let n = sorted.len();
    let mut best: Option<(usize, usize)> = None;
    for from in 1..counts.len() {
        for to in from + 2..counts.len() {
            let peak = |c: &[usize]| c.iter().copied().max().unwrap_or(0);
            let lower = peak(&counts[..from]).min(peak(&counts[to..])) as f64;
            let empty = counts[from..to].iter().all(|&c| c as f64 <= lower * VALLEY);
            if empty && best.is_none_or(|(a, b)| to - from > b - a) {
                best = Some((from, to));
            }
        }
    }
    let (from, to) = best?;
    let ends = (bins.edge(from), bins.edge(to));
    let low = sorted.partition_point(|&v| v < ends.0);
    let high = n - sorted.partition_point(|&v| v < ends.1);
    let between = n - low - high;
    let real = |k: usize| k >= 20 && k as f64 >= n as f64 * HUMP;
    (real(low) && real(high) && (between as f64) < n as f64 * 0.02).then(|| Humps {
        ends,
        counts: (low, between, high),
        texts: (edge_text(bins, from), edge_text(bins, to)),
    })
}

/// Flag ticks as `(edge index, label)`: the finest round step whose labels
/// stay two cells apart. `room` is the columns from the first edge on.
pub(super) fn edge_labels(bins: &Bins, cells_per_bin: usize, room: usize) -> Vec<(usize, String)> {
    let labelled = |every: i64| -> Vec<(usize, String)> {
        let at: Vec<usize> = (0..=bins.count)
            .filter(|&i| (bins.first + i as i64 - bins.anchor) % every == 0)
            .collect();
        let units: Vec<i64> = at
            .iter()
            .map(|&i| (bins.first + i as i64) * bins.units + bins.offset)
            .collect();
        let labels = format_ticks(&units, every * bins.units, bins.exp);
        at.into_iter().zip(labels).collect()
    };
    let end = |i: usize, label: &str| i * cells_per_bin + 1 + str_width(label);
    let clear = |ticks: &[(usize, String)]| {
        ticks
            .windows(2)
            .all(|p| p[1].0 * cells_per_bin >= end(p[0].0, &p[0].1) + 2)
            && ticks.iter().all(|(i, l)| end(*i, l) <= room)
    };
    // Widths of 3 or of 7 make no round step: every other bin, every fifth.
    let mut plain = bins.units;
    while plain % 10 == 0 {
        plain /= 10;
    }
    if !matches!(plain, 1 | 2 | 5 | 25) {
        for every in [1, 2, 5, 10, 20, 50, 100] {
            let ticks = labelled(every);
            if !ticks.is_empty() && clear(&ticks) {
                return ticks;
            }
        }
    }
    for e in 0..16u32 {
        for (units, offset) in STEPS {
            // `every` bins make a step of `units * 10^(exp + e + offset)`.
            let numerator = units * 10i64.pow(e);
            let denominator = bins.units * 10i64.pow((-offset) as u32);
            if numerator % denominator != 0 {
                continue;
            }
            let ticks = labelled(numerator / denominator);
            if !ticks.is_empty() && clear(&ticks) {
                return ticks;
            }
        }
    }
    // No round step fits: keep whichever edges have room.
    let mut kept: Vec<(usize, String)> = Vec::new();
    for (i, label) in labelled(1) {
        let after = kept.last().map_or(0, |(j, l)| end(*j, l) + 2);
        if i * cells_per_bin >= after && end(i, &label) <= room {
            kept.push((i, label));
        }
    }
    kept
}

/// The decimals the values are written with.
pub(super) fn decimals(sorted: &[f64]) -> usize {
    data_step(sorted).map_or(0, |s| (-s.exp).max(0) as usize)
}

/// The distance between possible values, where the data shows one.
pub(super) fn grid(sorted: &[f64]) -> Option<f64> {
    data_step(sorted).map(|s| s.value())
}

/// A number worked out from the values, with at most one decimal more than
/// they have.
pub(super) fn worked(sorted: &[f64], v: f64) -> String {
    if data_step(sorted).is_none() || v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-4) {
        return format_value(v);
    }
    let places = decimals(sorted) + 1;
    full_grouped(format!("{v:.places$}").parse().unwrap_or(v))
}

/// A worked-out sum of money as money is written: cents at most, and none from
/// a thousand on.
pub(super) fn money(v: f64) -> String {
    let cents = (v * 100.0).round() / 100.0;
    if cents.abs() >= 1000.0 || cents.fract() == 0.0 {
        full_grouped(cents.round())
    } else {
        format!("{cents:.2}")
    }
}

/// Each of two groups told in words holds at least this many of 100 values.
const GROUP: usize = 15;
/// And the dip between them holds under this many of 100 of the lower peak.
const DIP: usize = 60;
/// The most the smoothed density in the valley may be, against the lower peak.
const SMOOTH_DIP: f64 = 0.75;
/// Fewer values than this show no groups.
const GROUPED: usize = 40;
/// A peak holds at least this many, and a quarter of the other: a few values
/// far out in a long tail are no second group.
const PEAK: usize = 8;
/// Values this lopsided are a long tail, whose far bins rise and fall by chance.
const SKEWED: f64 = 1.2;

/// Whether the values may as well be spread evenly from the lowest to the
/// highest: the Kolmogorov distance from that, at the 1% level. Flat values
/// wander from bin to bin, and their dips mean nothing.
fn flat(sorted: &[f64]) -> bool {
    let n = sorted.len() as f64;
    let (Some(&low), Some(&high)) = (sorted.first(), sorted.last()) else {
        return true;
    };
    let far = sorted.iter().enumerate().fold(0.0, |far: f64, (i, &v)| {
        let even = (v - low) / (high - low);
        far.max((even - i as f64 / n).abs()).max((even - (i + 1) as f64 / n).abs())
    });
    far * n.sqrt() < 1.63
}

/// The third moment against the cube of the standard deviation.
fn skew(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean: f64 = values.iter().map(|v| v / n).sum();
    let moment = |k: i32| values.iter().map(|v| (v - mean).powi(k) / n).sum::<f64>();
    let skew = moment(3) / moment(2).powf(1.5);
    if skew.is_finite() { skew } else { 0.0 }
}

/// The bins of two peaks and of the lowest dip between them: each side of the
/// dip has its share of the values, and the dip stands out of the noise where
/// `sure` asks for that.
fn two_peaks(counts: &[usize], sure: bool) -> Option<(usize, usize, usize)> {
    let n: usize = counts.iter().sum();
    let mut best: Option<(f64, (usize, usize, usize))> = None;
    for dip in 1..counts.len().saturating_sub(1) {
        let (left, right) = (&counts[..dip], &counts[dip + 1..]);
        let most = |side: &[usize]| side.iter().copied().max().unwrap_or(0);
        let (a, b) = (most(left), most(right));
        let lower = a.min(b);
        let enough = |side: &[usize]| side.iter().sum::<usize>() * 100 >= n * GROUP;
        let small = lower < PEAK || lower * 4 < a.max(b);
        if small || counts[dip] * 100 >= lower * DIP || !enough(left) || !enough(right) {
            continue;
        }
        // Counts wander by their square root.
        if sure && ((lower - counts[dip]) as f64) < 2.0 * (lower as f64).sqrt() {
            continue;
        }
        let ratio = counts[dip] as f64 / lower as f64;
        if best.is_none_or(|b| ratio < b.0) {
            let low = left.iter().position(|&c| c == a)?;
            let high = dip + 1 + right.iter().position(|&c| c == b)?;
            best = Some((ratio, (low, dip, high)));
        }
    }
    best.map(|b| b.1)
}

/// `two groups: one around 24 (about 40% of the values), one around 36; few
/// lie near 30`, where the bins of the chart and bins half as wide both show
/// two peaks.
fn told_groups(sorted: &[f64], span: &Span, show: &dyn Fn(f64) -> String) -> Option<String> {
    let n = sorted.len();
    let odd = shape::heaped(sorted) || skew(sorted).abs() > SKEWED || flat(sorted);
    if n < GROUPED || odd {
        return None;
    }
    let counted = |bins: &Bins| {
        let mut counts = vec![0usize; bins.count];
        for &v in sorted.iter().filter(|&&v| v >= bins.edge(0) && bins.reaches(v)) {
            counts[bins.of(v)] += 1;
        }
        counts
    };
    // A dip of the bins alone may be chance: flat values wander from bin to
    // bin. The smoothed density must dip too.
    shape::valley(sorted, grid(sorted), GROUP as f64 / 100.0, SMOOTH_DIP)?;
    let bins = choose_bins(span, REFERENCE_CELLS, None);
    let (low, dip, high) = two_peaks(&counted(&bins), true)?;
    // Half as wide, or twice where the data has no places so fine.
    let half = scaled(bins.units * 5, bins.exp - 1);
    let fine = grid(sorted).is_none_or(|step| {
        let steps = half / step;
        (steps - steps.round()).abs() < 1e-6 && steps >= 1.0 - 1e-6
    });
    let other = match fine {
        true => span.bins(bins.units * 5, bins.exp - 1),
        false => span.bins(bins.units * 2, bins.exp),
    };
    let (_, near, _) = two_peaks(&counted(&other), false)?;
    let centre = |b: &Bins, i: usize| (b.edge(i) + b.edge(i + 1)) / 2.0;
    let valley = centre(&other, near);
    if !(valley > centre(&bins, low) && valley < centre(&bins, high)) {
        return None;
    }
    let z = centre(&bins, dip);
    let below = sorted.partition_point(|&v| v < z);
    if below == 0 || below == n {
        return None;
    }
    let (a, b) = (percentile(&sorted[..below], 0.5), percentile(&sorted[below..], 0.5));
    // Decimals enough to tell the two apart.
    let apart = (b - a) / 20.0;
    let places = if apart > 0.0 { (-apart.log10().floor()).max(0.0) as usize } else { 0 };
    let places = places.min(decimals(sorted) + 1);
    let round = |v: f64| format!("{v:.places$}").parse().unwrap_or(v);
    let share = (below * 100 + n / 2) / n;
    Some(format!(
        "two groups: one around {} (about {share}% of the values), one around {}; few lie near {}",
        show(round(a)),
        show(round(b)),
        show(round(z))
    ))
}

/// A quartile: the decimals of the data, or money.
fn quartile(sorted: &[f64], unit: Option<Unit>, v: f64) -> String {
    let text = match unit {
        Some(Unit::Prefix(_)) => money(v),
        _ if data_step(sorted).is_none() || v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-4) => format_value(v),
        _ => {
            let places = decimals(sorted);
            full_grouped(format!("{v:.places$}").parse().unwrap_or(v))
        }
    };
    unit.map_or(text.clone(), |u| u.apply(&text))
}

/// A unit of several words stands at the first number only.
fn once(text: &str, word: Option<&str>) -> String {
    let Some(word) = word.filter(|w| w.contains(' ')) else {
        return text.to_string();
    };
    let said = format!(" {word}");
    match text.split_once(&said) {
        Some((head, tail)) => format!("{head}{said}{}", tail.replace(&said, "")),
        None => text.to_string(),
    }
}

/// `42 s`, `6 min 52 s`, `2 min`.
fn minutes(seconds: f64) -> String {
    let all = seconds.round() as i64;
    let (m, s) = (all / 60, all % 60);
    match (m, s) {
        (0, _) => format!("{s} s"),
        (_, 0) => format!("{m} min"),
        _ => format!("{m} min {s} s"),
    }
}

/// The ticks of an axis of seconds in whole minutes, as columns of a plot of
/// `w` from `first` to `last`, with `room` for the last label.
fn minute_ticks(first: f64, last: f64, w: usize, room: usize) -> Vec<(usize, String)> {
    let at = |step: f64| -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut t = (first / step).ceil() * step;
        while t <= last && out.len() <= w {
            let column = ((t - first) / (last - first) * w as f64) as usize;
            let label = match t == 0.0 {
                true => "0".to_string(),
                false => format!("{} min", full_grouped(t / 60.0)),
            };
            out.push((column.min(w - 1), label));
            t += step;
        }
        out
    };
    let fits = |ticks: &[(usize, String)]| {
        let end = |t: &(usize, String)| t.0 + 1 + str_width(&t.1);
        ticks.windows(2).all(|p| p[1].0 > end(&p[0])) && ticks.iter().all(|t| end(t) <= room)
    };
    [60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 21600.0, 86400.0]
        .into_iter()
        .map(at)
        .find(|t| fits(t))
        .unwrap_or_default()
}

/// Where half of the values lie, then the ends: the quartiles by linear
/// interpolation, and said as "half" only where the count bears it out.
fn quartile_range(
    sorted: &[f64],
    show: &dyn Fn(f64) -> String,
    // The number a text stands for, where it is not read off its digits.
    stands: Option<&dyn Fn(f64) -> f64>,
) -> String {
    // The count is made between the figures as they are written.
    let at = |q: f64| {
        let v = percentile(sorted, q);
        let text = show(v);
        // The figure alone: a unit word after it may hold digits.
        let figure = text.split_whitespace().next().unwrap_or_default();
        let digits: String = figure
            .replace('−', "-")
            .chars()
            .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
            .collect();
        let read = stands.map_or_else(|| digits.parse().unwrap_or(v), |f| f(v));
        (read, text)
    };
    let ((low, a), (high, b)) = (at(0.25), at(0.75));
    let inside = sorted.iter().filter(|&&v| v >= low && v <= high).count() as f64;
    let n = sorted.len() as f64;
    if inside > 0.55 * n {
        format!("at least half are between {a} and {b}")
    } else if inside >= 0.5 * n - 1.0 {
        format!("half are between {a} and {b}")
    } else {
        format!("the middle half runs from {a} to {b}")
    }
}

/// What the flags ask of the bins.
pub(super) struct Shaping {
    /// The doubling cuts, where the values are drawn as rows.
    pub cuts: Option<Cuts>,
}

/// Doubling bins for a long tail, or when `--log` asks; equal bins when
/// `--bins`, `--even` or `--linear` does. Two clusters (`two`) keep equal
/// bins unless one of them would be crammed into the first.
pub(super) fn shaping(
    sorted: &[f64],
    bins: Option<usize>,
    two: bool,
    opts: &Options,
) -> Result<Shaping> {
    let upper = opts.limit.is_some() && opts.better != Some(Better::Higher);
    if opts.log {
        if sorted[0] <= 0.0 {
            return Err(Error::new(format!(
                "--log needs values above zero, the smallest is {}",
                full_grouped(sorted[0])
            ))
            .hint("leave --log out"));
        }
        let cuts = shape::doubling(sorted, opts.limit, upper);
        return Ok(Shaping { cuts: Some(cuts) });
    }
    if bins.is_some() || opts.even || opts.linear {
        return Ok(Shaping { cuts: None });
    }
    let span = Span::new(sorted);
    let equal = choose_bins(&span, REFERENCE_CELLS, None);
    let mut counts = vec![0usize; equal.count];
    let mut off = 0;
    for &v in sorted {
        if v >= equal.edge(0) && equal.reaches(v) {
            counts[equal.of(v)] += 1;
        } else {
            off += 1;
        }
    }
    let crammed = counts[0] * 2 >= sorted.len();
    let cuts = (crammed || !two)
        .then(|| shape::long_tail(sorted, &counts, off, opts.limit, upper))
        .flatten();
    Ok(Shaping { cuts })
}

/// Join with ` · `, breaking lines between parts rather than inside one.
pub(super) fn wrap_parts(parts: &[String], width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in parts {
        match lines.last_mut() {
            Some(line) if str_width(line) + 3 + str_width(part) <= width => {
                line.push_str(" · ");
                line.push_str(part);
            }
            _ => lines.push(truncate(part, width)),
        }
    }
    lines
}

pub fn render(table: &Table, spec: &HistSpec, opts: &Options) -> Result<(Frame, HistMeta)> {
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

fn draw(table: &Table, spec: &HistSpec, opts: &Options) -> Result<(Frame, HistMeta)> {
    let column = &table.columns[spec.column];
    let (mut missing, mut too_large) = (0usize, 0usize);
    let mut values: Vec<f64> = Vec::with_capacity(table.row_count);
    for value in &column.values {
        match *value {
            Value::Num(v) if v.abs() <= HUGE => values.push(v),
            Value::Num(_) => too_large += 1,
            _ => missing += 1,
        }
    }
    if values.is_empty() {
        return Err(Error::new(format!(
            "column '{}' has no numeric values to plot",
            column.name
        ))
        .hint("pick another column with -y"));
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let under = opts.better == Some(Better::Higher);
    let span = Span::new(&values).split_at(opts.limit, under);
    let (min, max) = (span.min, span.max);

    let (unit, unit_word) = match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, symbol.is_none().then(|| u.clone()))
        }
        None => (column.unit, None),
    };
    let show = |v: f64| {
        let s = format_value(v);
        unit.map_or(s.clone(), |u| u.apply(&s))
    };

    // The time between two clock columns, and times that run past two minutes
    // in seconds: said as a reader says them.
    let timed = |units: &[&str]| unit_word.as_deref().is_some_and(|w| units.contains(&w));
    let seconds = ["s", "sec", "secs", "second", "seconds"];
    let clock = column.name.contains(" − ")
        && (timed(&seconds) || timed(&["min", "mins", "minutes", "h", "hours", "days"]));
    let long = timed(&seconds) && min >= 0.0 && max > 120.0;
    // One decimal, but no zero for a time that is none.
    let tenth = |v: f64| match (v * 10.0 + 1e-9).round() / 10.0 {
        r if r == 0.0 && v != 0.0 => worked(&values, v),
        r => full_grouped(r),
    };

    let width = opts.width;
    let title = opts.title.clone().unwrap_or_else(|| column.name.clone());
    let median = percentile(&values, 0.5);
    let budget = opts.height.map(|h| h.min(MAX_HEIGHT));
    let word = unit_word.as_deref().filter(|w| !w.is_empty());
    let worded = |s: String| match word {
        Some(w) if !long => format!("{s} {w}"),
        _ => s,
    };
    // Numbers worked out from the values, with their unit.
    let worked_out = |v: f64| {
        if long {
            return minutes(v);
        }
        let s = match unit {
            _ if clock => tenth(v),
            Some(Unit::Prefix(_)) => money(v),
            _ => worked(&values, v),
        };
        unit.map_or(s.clone(), |u| u.apply(&s))
    };
    let asked = spec.bins.map(|b| b.max(1));
    // The rows or the columns, where the values are two groups or are not.
    let form = |two: bool| -> Result<_> {
        // Rows only where their labels leave room for bars.
        Ok(shaping(&values, spec.bins, two, opts)?.cuts.and_then(|cuts| {
            let rows = Rows::new(&cuts, &values, unit);
            // Header, a blank, the rows and two lines of notes.
            let fits = opts.height.is_none_or(|h| h >= rows.counts.len() + 6);
            rows.room(rows.label_width(), width)
                .filter(|_| fits)
                .map(|room| (cuts, rows, room))
        }))
    };
    let mut two = if opts.log || too_large > 0 {
        None
    } else {
        shape::clusters(&values, grid(&values))
    };
    let mut rows_form = form(two.is_some())?;
    // Two groups only where the bins as drawn show them.
    let shown = two.is_some_and(|t| match &rows_form {
        Some((cuts, rows, _)) => {
            shape::shows_two(&rows.counts, 2, Some((cuts.of(t.low.1), cuts.of(t.high.1))))
        }
        None => columns_show_two(&span, &values, asked, width, Some((t.low.1, t.high.1))),
    });
    if two.is_some() && !shown {
        two = None;
        rows_form = form(false)?;
    }
    // A share of a total only where the values add up.
    let top_share = rows_form.as_ref().and_then(|_| {
        let name = &column.name;
        let adds = !fold::never_adds(name, unit.or(column.unit)) && id_name(name).is_none();
        adds.then(|| shape::top_share(&values)).flatten()
    });
    let median_said = worded(worked_out(median));
    // A value of the file, in the sentence.
    let value = |v: f64| if long { minutes(v) } else { show(v) };
    let summary = opts.summary_lines(|| {
        if too_large > 0 {
            return String::new();
        }
        let mut said = if let Some(limit) = opts.limit {
            let at = |v: f64| worded(value(v));
            // The median stands in the subtitle, but not over two groups.
            let median = if two.is_none() { "" } else { &median_said };
            shape::limit_sentence(&values, limit, opts.better == Some(Better::Higher), &at, median)
        } else if let Some(two) = two {
            match long {
                true => format!(
                    "two groups: {} values around {} and {} around {}",
                    group_thousands(&two.low.0.to_string()),
                    minutes(two.low.1),
                    group_thousands(&two.high.0.to_string()),
                    minutes(two.high.1)
                ),
                false => two.sentence(decimals(&values), unit, word),
            }
        } else if n < 4 || min == max {
            let number = |x: f64| x.to_string();
            let fmt = Fmt { value: &value, x: &number, year: false };
            match (min == max && n > 1, summary::histogram(&values, &fmt)) {
                (true, _) => worded(format!("every value is {}", value(min))),
                (false, said) => worded(said),
            }
        } else {
            // Half of the values "between" two far groups would be a poor account.
            let bins = choose_bins(&span, width.saturating_sub(6).max(2), spec.bins.map(|b| b.max(1)));
            let mut counts = vec![0usize; bins.count];
            let inside = |v: &&f64| **v >= bins.edge(0) && bins.reaches(**v);
            for &v in values.iter().filter(inside) {
                counts[bins.of(v)] += 1;
            }
            let gap = rows_form.is_none() && columns_show_two(&span, &values, asked, width, None);
            let apart = if gap { humps(&bins, &counts, &values) } else { None };
            if let Some(h) = apart {
                let word = word.filter(|_| !long).map_or(String::new(), |w| format!(" {w}"));
                h.sentence(&value, &word)
            } else if let Some(said) = rows_form
                .is_none()
                .then(|| {
                    let said = |v: f64| {
                        if long {
                            return minutes(v);
                        }
                        let text = format_value(v);
                        worded(unit.map_or(text.clone(), |u| u.apply(&text)))
                    };
                    told_groups(&values, &span, &said)
                })
                .flatten()
            {
                said
            } else {
                let quartiles = |v: f64| match (long, clock) {
                    (true, _) => minutes(v),
                    (_, true) => unit.map_or(tenth(v), |u| u.apply(&tenth(v))),
                    _ => quartile(&values, unit, v),
                };
                let whole = |v: f64| v.round();
                let range = quartile_range(&values, &quartiles, long.then_some(&whole));
                // A long unit goes after the first figure, not the last.
                let range = match word.filter(|w| w.contains(' ')).and_then(|_| range.split_once(" and ")) {
                    Some((head, tail)) => format!("{} and {tail}", worded(head.to_string())),
                    None => worded(range),
                };
                if rows_form.is_some() {
                    let median = match two {
                        Some(_) => format!("the median is {}, ", worked_out(median)),
                        None => String::new(),
                    };
                    format!("{range}; {median}the largest {}", value(max))
                } else {
                    let tight = min != max && value(min) == value(max);
                    let end = |v: f64| {
                        if !tight {
                            return value(v);
                        }
                        let q = quartile(&values, unit, v);
                        if quartile(&values, unit, min) != quartile(&values, unit, max) {
                            q
                        } else {
                            let s = full_grouped(v);
                            unit.map_or(s.clone(), |u| u.apply(&s))
                        }
                    };
                    format!("{range}; lowest {}, highest {}", end(min), end(max))
                }
            }
        };
        if let Some(top) = &top_share {
            said = format!("{said}; {top}");
        }
        once(&said, word)
    });

    let mut parts = vec![format!(
        "{} {}",
        group_thousands(&n.to_string()),
        if n == 1 { "value" } else { "values" }
    )];
    // The median of two clusters describes neither.
    if two.is_none() {
        parts.push(format!("median {median_said}"));
    }
    let values_of = |k: usize| if k == 1 { "value" } else { "values" };
    let mut skipped = Vec::new();
    if missing > 0 {
        skipped.push(format!("{missing} missing {} skipped", values_of(missing)));
    }
    if too_large > 0 {
        skipped.push(format!(
            "{too_large} {} beyond 1e300 not shown",
            values_of(too_large)
        ));
    }

    if let Some((cuts, rows, (x, room))) = rows_form {
        parts.push(cuts.said());
        if opts.live {
            parts.push("live".to_string());
        }
        let subtitle = wrap_parts(&parts, width);
        let mut notes: Vec<String> = cuts.edge_note().map(str::to_string).into_iter().collect();
        notes.extend(cuts.least_note());
        notes.extend(skipped);
        notes.extend(table.notes.iter().cloned());
        let note_lines = wrap_notes(&notes, width);
        let top = 1 + subtitle.len() + summary.len() + 1;
        let tall = rows.counts.len();
        let below = if note_lines.is_empty() { 0 } else { 1 + note_lines.len() };
        let mut canvas = Canvas::new(width, top + tall + below);
        canvas.text(0, 0, &truncate(&title, width), Role::Title, None);
        for (i, line) in subtitle.iter().enumerate() {
            canvas.text(0, 1 + i, line, Role::Subtitle, None);
        }
        draw_summary(&mut canvas, &summary, 1 + subtitle.len());
        // Lit: the rows past a limit, else the one that holds the median.
        let lit: Vec<bool> = match opts.limit {
            Some(t) => {
                let edges = cuts.edges();
                (0..tall)
                    .map(|i| match opts.better == Some(Better::Higher) {
                        true => edges[i + 1] <= t,
                        false => edges[i] >= t,
                    })
                    .collect()
            }
            None => match two {
                Some(two) => (0..tall)
                    .map(|i| i == cuts.of(two.low.1) || i == cuts.of(two.high.1))
                    .collect(),
                None => (0..tall).map(|i| i == cuts.of(median)).collect(),
            },
        };
        let full = rows.counts.iter().copied().max().unwrap_or(1);
        rows.draw(&mut canvas, top, (x, room), full, &lit, opts.surface);
        for (i, line) in note_lines.iter().enumerate() {
            canvas.text(0, top + tall + 1 + i, line, Role::Note, None);
        }
        let stats = if opts.stats {
            let mut lines = numbers(&column.name, &values);
            lines.extend(top_share.iter().cloned());
            lines.extend(
                rows.labels
                    .iter()
                    .zip(&rows.counts)
                    .filter(|(_, &c)| c > 0)
                    .map(|(label, c)| format!("bin {label}: {c}")),
            );
            lines
        } else {
            Vec::new()
        };
        let meta = HistMeta {
            edges: cuts.edges(),
            counts: rows.counts,
            right: false,
            bin_width: 0.0,
            cells_per_bin: 0,
            x,
            y: top,
            w: room,
            h: tall,
            hi: full as f64,
            count_per_row: 0.0,
            axis_row: top + tall,
            x_labels: Vec::new(),
            below: 0,
            above: 0,
            rows: true,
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
        return Ok((frame, meta));
    }

    let mut rows = PLOT_ROWS;
    let mut gutter = 2;
    let (bins, cells_per_bin, counts, scale, subtitle, notes, below, above) = loop {
        let cells = width.saturating_sub(gutter + 1).max(2);
        let bins = choose_bins(&span, cells, spec.bins.map(|b| b.max(1)));
        let cells_per_bin = (cells / bins.count).clamp(1, MAX_CELLS_PER_BIN);
        let (first, last) = (bins.edge(0), bins.edge(bins.count));
        let below = values.partition_point(|&v| v < first);
        let above = n - values.partition_point(|&v| bins.reaches(v));
        let mut counts = vec![0usize; bins.count];
        for &v in &values[below..n - above] {
            counts[bins.of(v)] += 1;
        }

        let mut parts = parts.clone();
        let mut bin = show(scaled(bins.units, bins.exp));
        // Said after the median, a long unit is not said again.
        let again = two.is_none() && unit_word.as_ref().is_some_and(|u| u.contains(' '));
        if let Some(word) = unit_word.as_ref().filter(|u| !u.is_empty() && !again) {
            bin = format!("{bin} {word}");
        }
        parts.push(format!("bins of {bin}"));
        if opts.live {
            parts.push("live".to_string());
        }
        let subtitle = wrap_parts(&parts, width);

        let mut notes = Vec::new();
        if below > 0 {
            notes.push(format!(
                "{below} {} below {} not shown (min {})",
                values_of(below),
                show(first),
                show(min)
            ));
        }
        if above > 0 {
            notes.push(format!(
                "{above} {} above {} not shown (max {})",
                values_of(above),
                show(last),
                show(max)
            ));
        }
        notes.extend(bins.closed_note());
        notes.extend(skipped.iter().cloned());
        notes.extend(table.notes.iter().cloned());

        if let Some(h) = budget {
            // Header, top rule, axis and notes are not columns.
            let fixed = 1 + subtitle.len() + summary.len() + 1 + 1;
            let note_rows = wrap_notes(&notes, width).len();
            let below_axis = note_rows + usize::from(note_rows > 0);
            rows = h.saturating_sub(fixed + below_axis).max(3);
        }
        let most = counts.iter().copied().max().unwrap_or(1).max(1);
        let scale = count_scale(most, rows);
        let needed = y_gutter(&scale);
        if needed <= gutter {
            break (
                bins,
                cells_per_bin,
                counts,
                scale,
                subtitle,
                notes,
                below,
                above,
            );
        }
        gutter = needed;
    };
    let note_lines = wrap_notes(&notes, width);

    let top = 1 + subtitle.len() + summary.len() + 1;
    let x = gutter;
    let w = bins.count * cells_per_bin;
    let body = scale.body_rows;
    let axis_row = top + scale.rows();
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

    let eighths: Vec<usize> = counts
        .iter()
        .map(|&c| {
            let exact = c as f64 / scale.hi * (body * 8) as f64;
            (exact.round() as usize).max(usize::from(c > 0))
        })
        .collect();
    // Rows are counted down from the top rule, as tick rows are.
    for (i, &tall) in eighths.iter().enumerate() {
        for row in 1..=body {
            let fill = tall.saturating_sub((body - row) * 8).min(8);
            if fill == 0 {
                continue;
            }
            for k in 0..cells_per_bin {
                let at = x + i * cells_per_bin + k;
                canvas.put(at, top + row, LEVELS[fill - 1], Role::Mark, Some(0));
            }
        }
    }
    for tick in &scale.ticks {
        let row = top + tick.row;
        let at = x.saturating_sub(1 + str_width(&tick.label));
        canvas.text(at, row, &tick.label, Role::TickLabel, None);
        // Eighths a column needs to reach into this row.
        let floor = (body - tick.row.min(body)) * 8;
        for cell in 0..w {
            let tall = eighths[cell / cells_per_bin];
            let covered = tick.row > 0 && tall > floor;
            if covered {
                continue;
            }
            let hidden = tick.row == body || (tall > 0 && tall == floor);
            // Plain text shows rules by column; column 1 is never shown.
            let column = if hidden { 1 } else { cell };
            canvas.rule(x + cell, row, column, Role::Rule);
        }
    }

    if opts.surface == Surface::Colour {
        paint_panel(&mut canvas, (x, top), w, scale.rows(), true);
        // Lit: the bins wholly past a limit, so that the share the sentence
        // leads with is the lit part. The others are quiet.
        if let Some(t) = opts.limit {
            // The nearest values past it, and the bin that holds them.
            let past = |v: f64| if under { v < t } else { v > t };
            let near = match under {
                true => values.iter().rev().find(|&&v| past(v)),
                false => values.iter().find(|&&v| past(v)),
            };
            // One that holds values of both sides, where the limit is not to be
            // written in nine decimals, is not wholly past it.
            let both = |bin: usize| values.iter().any(|&v| !past(v) && bins.of(v) == bin);
            let near = near.map(|&v| bins.of(v)).and_then(|bin| match (both(bin), under) {
                (false, _) => Some(bin),
                (true, true) => bin.checked_sub(1),
                (true, false) => Some(bin + 1),
            });
            for i in 0..counts.len() {
                let past = near.is_some_and(|near| if under { i <= near } else { i >= near });
                let tone = if past { Tone::Series(0) } else { Tone::Quiet };
                let at = (x + i * cells_per_bin, top);
                tint(&mut canvas, at, cells_per_bin, scale.rows(), tone);
            }
        }
    }

    // The limit as a labelled rule, where it falls among the bins: in every
    // row of the plot, over the grid and over a column alike.
    let (first, last) = (bins.edge(0), bins.edge(bins.count));
    let mut ruled = None;
    if let Some(limit) = opts.limit.filter(|t| (first..=last).contains(t)) {
        // Where each value has a bin of its own, the limit's is not over it.
        let own = !under && !bins.right && values.binary_search_by(|v| v.total_cmp(&limit)).is_ok();
        let stands = if own { bins.edge(bins.of(limit) + 1) } else { limit };
        let at = (((stands - first) / (last - first) * w as f64) as usize).min(w - 1);
        ruled = Some(at);
        for row in top..axis_row {
            let cell = canvas.get(x + at, row);
            let role = match (opts.surface, cell.role) {
                // On a painted column the rule keeps the column behind it.
                (Surface::Colour, Role::Paint { fg, bg }) => {
                    let bg = if cell.ch == '█' { fg } else { bg };
                    Role::Paint { fg: Tone::Mark, bg }
                }
                (Surface::Colour, _) => Role::Paint { fg: Tone::Mark, bg: Tone::Panel },
                (Surface::Plain, _) => Role::MarkLine,
            };
            canvas.put(x + at, row, '┊', role, None);
        }
        // Its label stands on the blank line over the plot.
        let side = if opts.better == Some(Better::Higher) { "under" } else { "over" };
        let said = if long { minutes(limit) } else { show(limit) };
        let text = format!("{side} {said}");
        let room = str_width(&text) + 1;
        let right = opts.better != Some(Better::Higher) && x + at + room < width || x + at < room;
        let (start, text) = match right {
            true => (x + at, format!("┊ {text}")),
            false => (x + at + 1 - room - 1, format!("{text} ┊")),
        };
        canvas.text(start, top - 1, &text, Role::MarkLabel, None);
    }
    // Whether words from column `at` of the plot leave the rule alone.
    let clear = |at: usize, len: usize| ruled.is_none_or(|r| r < at || r >= at + len);

    // A count over every column where each has room for its digits and a
    // blank on both sides, so that no count touches the column beside its own;
    // else the most common range, in the empty row over its column.
    let labels: Vec<String> = counts.iter().map(|c| group_thousands(&c.to_string())).collect();
    let counted = counts
        .iter()
        .zip(&labels)
        .enumerate()
        .all(|(bin, (&c, label))| {
            let len = str_width(label);
            let from = bin * cells_per_bin;
            c == 0
                || len + 2 <= cells_per_bin
                    && (clear(from, len) || clear(from + cells_per_bin - len, len))
        });
    let role = match opts.surface {
        Surface::Colour => Role::Paint {
            fg: Tone::Mark,
            bg: Tone::Panel,
        },
        Surface::Plain => Role::MarkLabel,
    };
    // Words in a row of the plot, with a space on both sides, so that no rule
    // of the grid runs into them; a taller column beside them is left whole.
    let mut write = |row: usize, at: usize, text: &str| {
        for cell in at.saturating_sub(1)..(at + str_width(text) + 1).min(w) {
            if eighths[cell / cells_per_bin] <= (top + body - row) * 8 && clear(cell, 1) {
                canvas.put(x + cell, row, ' ', role, None);
            }
        }
        canvas.text(x + at, row, text, role, None);
    };
    let over = |bin: usize| top + body - eighths[bin].div_ceil(8);
    if counted {
        for (bin, label) in labels.iter().enumerate().filter(|(i, _)| counts[*i] > 0) {
            let len = str_width(label);
            let (from, free) = (bin * cells_per_bin, cells_per_bin - len);
            // Centred, else as near it as the rule allows.
            let at = [free / 2, free, 0].into_iter().map(|k| from + k).find(|&at| clear(at, len));
            if let Some(at) = at {
                write(over(bin), at, label);
            }
        }
    } else {
        let peak = peak_note(&bins, &counts, unit, unit_word.as_deref());
        if let Some((bin, text)) = peak.filter(|p| opts.summary && str_width(&p.1) <= w) {
            let len = str_width(&text);
            let middle = bin * cells_per_bin + cells_per_bin / 2;
            // Over the column; where that runs off, beside its top.
            let top_row = over(bin) + 1;
            let (from, to) = (bin * cells_per_bin, (bin + 1) * cells_per_bin);
            let places = [
                middle.checked_sub(len / 2).map(|at| (at, over(bin))),
                Some((to + 1, top_row)),
                to.checked_sub(len).map(|at| (at, over(bin))),
                Some((from, over(bin))),
                from.checked_sub(len + 1).map(|at| (at, top_row)),
                // Past the rule, level with the column's top.
                ruled.filter(|&r| r >= from).map(|r| (r + 2, top_row)),
            ];
            // Beside the column, nothing taller may stand in the way.
            let free = |&(at, row): &(usize, usize)| {
                at + len <= w
                    && clear(at, len)
                    && (at..at + len).all(|c| eighths[c / cells_per_bin] <= (top + body - row) * 8)
            };
            if let Some((at, row)) = places.into_iter().flatten().find(free) {
                write(row, at, &text);
            }
        }
    }

    let x_labels = match long {
        true => Vec::new(),
        false => edge_labels(&bins, cells_per_bin, width - x),
    };
    let ticks: Vec<(usize, String)> = match long {
        true => minute_ticks(first, last, w, width - x),
        false => x_labels.iter().map(|(i, l)| (i * cells_per_bin, l.clone())).collect(),
    };
    for (at, label) in &ticks {
        canvas.put(x + at, axis_row, '▏', Role::XTick, None);
        canvas.text(x + at + 1, axis_row, label, Role::XTick, None);
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, notes_row + i, line, Role::Note, None);
    }

    let stats = if opts.stats {
        let mut lines = numbers(&column.name, &values);
        lines.extend(humps(&bins, &counts, &values).map(|h| h.stat()));
        lines.extend(bin_lines(&bins, &counts));
        lines
    } else {
        Vec::new()
    };
    let meta = HistMeta {
        edges: (0..=bins.count).map(|i| bins.edge(i)).collect(),
        counts,
        right: bins.right,
        bin_width: scaled(bins.units, bins.exp),
        cells_per_bin,
        x,
        y: top + 1,
        w,
        h: body,
        hi: scale.hi,
        count_per_row: scale.hi / body as f64,
        axis_row,
        x_labels,
        below,
        above,
        rows: false,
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
