//! Nice ticks, the snapped y scale, the x scales and time axis labels.

use crate::canvas::Resolution;
use crate::num::{format_ticks, shared_power, Unit};
use crate::time::{days_from_civil, DateTime, Zone, DAY_MS, MONTHS};
use crate::width::str_width;

/// Step mantissas as `(units, exponent offset, score)`: 1, 2, 2.5 and 5.
const STEPS: [(i64, i32, f64); 4] = [(1, 0, 0.3), (2, 0, 0.15), (25, -1, 0.0), (5, 0, 0.2)];

/// `units * 10^exp`, correctly rounded.
fn scaled(units: i64, exp: i32) -> f64 {
    format!("{units}e{exp}").parse().unwrap_or(0.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct YTick {
    pub value: f64,
    /// Text rows below the top rule; the tick is the bottom edge of that row.
    pub row: usize,
    pub label: String,
}

/// A y scale snapped to text rows.
#[derive(Debug, Clone)]
pub struct YScale {
    pub log: bool,
    /// Added to a value before its logarithm: 100 for a scale of the ratios
    /// that percent changes stand for.
    pub shift: f64,
    /// The ends of the range, as `log10` values when `log` is set.
    pub lo: f64,
    pub hi: f64,
    /// Text rows below the top rule.
    pub body_rows: usize,
    /// Ticks from the top down.
    pub ticks: Vec<YTick>,
    /// The pixels marks are placed on.
    pub marks: Resolution,
    /// When set, tick labels are mantissas of this power of ten.
    pub power: Option<i32>,
}

impl YScale {
    /// Text rows in the plot, the top rule's row included.
    pub fn rows(&self) -> usize {
        self.body_rows + 1
    }

    fn transform(&self, v: f64) -> f64 {
        if self.log {
            (v + self.shift).log10()
        } else {
            v
        }
    }

    /// Pixel rows below the top rule.
    fn pixel_rows(&self) -> usize {
        self.body_rows * self.marks.rows()
    }

    /// The continuous position in pixel units, measured down from the top of
    /// the top rule's row. A tick's rule, the bottom edge of text row `row`,
    /// is at `(row + 1) * marks.rows()`.
    pub fn pos(&self, v: f64) -> f64 {
        let below = (self.hi - self.transform(v)) / (self.hi - self.lo);
        below * self.pixel_rows() as f64 + self.marks.rows() as f64
    }

    /// The pixel row of `v`, in a grid of [`Self::rows`] text rows. A value on
    /// the boundary between two pixels takes the one above, whatever the last
    /// bits of the float say.
    pub fn dot(&self, v: f64) -> usize {
        let max = (self.rows() * self.marks.rows() - 1) as f64;
        ((self.pos(v) - 1e-9).ceil() - 1.0).clamp(0.0, max) as usize
    }
}

impl YScale {
    /// The text row whose middle is nearest to `v`, where the middle of a
    /// tick's row stands for the tick: a mark that fills its cell is read
    /// against the labels beside the rows. A value halfway takes the row above.
    pub fn nearest_row(&self, v: f64) -> usize {
        let rows = self.pos(v) / self.marks.rows() as f64 - 0.5;
        ((rows - 1e-9).ceil() - 1.0).clamp(0.0, (self.rows() - 1) as f64) as usize
    }

    /// The same scale with marks placed on another pixel grid.
    pub fn with_marks(mut self, marks: Resolution) -> Self {
        self.marks = marks;
        self
    }

    /// Put a currency or percent sign on every tick label.
    pub fn apply_unit(&mut self, unit: Unit) {
        for tick in &mut self.ticks {
            tick.label = unit.apply(&tick.label);
        }
    }
}

/// Keep the range wide enough for steps to be told apart in an `f64`.
fn usable_range(min: f64, max: f64) -> (f64, f64) {
    let big = min.abs().max(max.abs());
    if big < 1e-290 {
        return (-1.0, 1.0);
    }
    if max - min <= big * 1e-10 {
        let c = min / 2.0 + max / 2.0;
        let pad = c.abs() * 0.1;
        return (c - pad, c + pad);
    }
    (min, max)
}

/// The largest `k` with `k * units * 10^exp <= x`.
pub(crate) fn floor_step(x: f64, units: i64, exp: i32) -> i64 {
    let mut k = (x / scaled(units, exp)).floor() as i64;
    if scaled((k + 1) * units, exp) <= x {
        k += 1;
    }
    while scaled(k * units, exp) > x {
        k -= 1;
    }
    k
}

fn ceil_step(x: f64, units: i64, exp: i32) -> i64 {
    -floor_step(-x, units, exp)
}

/// The least part of a step that, empty under the lowest value, is cut off.
const EMPTY_STEP: f64 = 0.75;

/// How much of the lowest step stands empty under the data, in steps; none
/// where that is under [`EMPTY_STEP`] or the axis has to start at zero.
fn empty_below(min: f64, k_lo: i64, units: i64, exp: i32, force_zero: bool) -> f64 {
    let below = (min - scaled(k_lo * units, exp)) / scaled(units, exp);
    if force_zero || below < EMPTY_STEP {
        0.0
    } else {
        below
    }
}

/// A linear y scale for data in `[min, max]`, in at most `avail` text rows
/// (at least 3).
pub fn y_linear(min: f64, max: f64, avail: usize, force_zero: bool) -> YScale {
    let (mut min, mut max) = (min, max);
    if force_zero {
        min = min.min(0.0);
        max = max.max(0.0);
    }
    let (min, max) = usable_range(min, max);
    let avail = avail.max(3);
    let range = max - min;
    let top = range.log10().floor() as i32;

    // (score, k_lo, n, rows per step, units, exp); `cut` scores the scales
    // with their empty rows under the data cut off.
    let search = |cuts: bool| {
        let mut best: Option<(f64, i64, usize, usize, i64, i32)> = None;
        for e in top - 3..=top + 1 {
            for (units, offset, simple) in STEPS {
                let exp = e + offset;
                let k_lo = floor_step(min, units, exp);
                let k_hi = ceil_step(max, units, exp).max(k_lo + 1);
                let n = (k_hi - k_lo) as usize;
                // Under twice the rows: more could not be cut back to fit.
                if n > if cuts { 2 * avail } else { avail - 1 } {
                    continue;
                }
                let span = scaled(k_hi * units, exp) - scaled(k_lo * units, exp);
                let below = if cuts { empty_below(min, k_lo, units, exp, force_zero) } else { 0.0 };
                for r in 1..=2 * avail {
                    let cut = ((below * r as f64 - 1e-9).floor().max(0.0) as usize).min(n * r);
                    let body = n * r - cut;
                    if body > avail - 1 {
                        break;
                    }
                    let ticks = body / r + 1;
                    if ticks < 2 || body < 2 {
                        continue;
                    }
                    let span = span - cut as f64 * scaled(units, exp) / r as f64;
                    let fill = range / span;
                    let tick_score = match ticks {
                        3..=6 => 1.0,
                        2 => 0.2,
                        _ => (0.4 - 0.2 * (ticks as f64 - 7.0)).max(-2.0),
                    };
                    let r_score = match r {
                        2..=4 => 0.5,
                        5 | 6 => 0.25,
                        _ => 0.0,
                    };
                    let used = (body + 1) as f64 / avail as f64;
                    let score = 3.0 * fill + 2.0 * used + tick_score + r_score + simple;
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, k_lo, n, r, units, exp));
                    }
                }
            }
        }
        // A step ten times the range always fits in three rows.
        best.unwrap_or((0.0, -1, 2, 1, 1, top + 1))
    };
    let mut found = search(false);
    // Only where the usual choice leaves an empty band is another looked for,
    // so that every other chart keeps its axis.
    let cuts = empty_below(min, found.1, found.4, found.5, force_zero) > 0.0;
    if cuts {
        found = search(true);
    }
    let (_, k_lo, n, r, units, exp) = found;
    let below = if cuts { empty_below(min, k_lo, units, exp, force_zero) } else { 0.0 };
    let cut = ((below * r as f64 - 1e-9).floor().max(0.0) as usize).min(n * r - 1);
    let body = n * r - cut;
    let kept = body / r;
    let values: Vec<i64> = (0..=kept).map(|i| (k_lo + (n - i) as i64) * units).collect();
    let (labels, power) = match shared_power(&values, exp) {
        Some((labels, power)) => (labels, Some(power)),
        None => (format_ticks(&values, units, exp), None),
    };
    let ticks = values
        .iter()
        .zip(labels)
        .enumerate()
        .map(|(i, (&u, label))| YTick {
            value: scaled(u, exp),
            row: i * r,
            label,
        })
        .collect();
    YScale {
        shift: 0.0,
        log: false,
        lo: scaled(k_lo * units, exp) + cut as f64 * scaled(units, exp) / r as f64,
        hi: scaled((k_lo + n as i64) * units, exp),
        body_rows: body,
        ticks,
        marks: Resolution::default(),
        power,
    }
}

/// A linear scale for data in `[min, max]` in a plot held to `avail` rows.
/// A short plot has few row counts that a scale ending on ticks can take, so
/// `near`, [`y_linear`] for those rows, may span far more than the data or
/// leave rows unused. Then an end may lie between ticks: the ticks are still
/// round and on rows of their own, and the axis ends a whole number of rows
/// from them. `wide` is the scale of a plot of the default height, and `near`
/// stands when it spans no more than that and fills the rows.
pub fn y_fitted(
    near: YScale,
    wide: &YScale,
    (min, max): (f64, f64),
    avail: usize,
) -> YScale {
    let span = |s: &YScale| s.hi - s.lo;
    let tight = span(&near) <= span(wide) * (1.0 + 1e-9);
    if tight && near.rows() + 2 >= avail {
        return near;
    }
    let (min, max) = usable_range(min, max);
    let top = (max - min).log10().floor() as i32;
    let most = avail.max(3) - 1;
    // (score, rows below zero, body, rows per step, units, exp)
    let mut best: Option<(f64, i64, usize, i64, i64, i32)> = None;
    for e in top - 2..=top + 1 {
        for (units, offset, simple) in STEPS {
            let exp = e + offset;
            let step = scaled(units, exp);
            // Parts of a step that are still short decimals.
            for per in [1i64, 2, 4, 5] {
                let row = step / per as f64;
                let mut low = (min / row + 1e-9).floor() as i64;
                let mut high = (max / row - 1e-9).ceil() as i64;
                if (high - low) as usize > most {
                    continue;
                }
                // Spare rows go above and below in turn, no further than
                // the taller plot reaches.
                let mut up = true;
                while (high - low < most as i64)
                    && (high - low + 1) as f64 * row <= span(wide) * (1.0 + 1e-9)
                {
                    if up || (min >= 0.0 && low <= 0) {
                        high += 1;
                    } else {
                        low -= 1;
                    }
                    up = !up;
                }
                let body = (high - low) as usize;
                let ticks = (high.div_euclid(per) - (low + per - 1).div_euclid(per) + 1).max(0);
                if body < 2 || ticks < 2 {
                    continue;
                }
                let tick_score = match ticks {
                    3..=6 => 1.0,
                    2 => 0.2,
                    _ => (0.4 - 0.2 * (ticks as f64 - 7.0)).max(-2.0),
                };
                let fill = (max - min) / (body as f64 * row);
                let used = (body + 1) as f64 / avail as f64;
                let score = 3.0 * fill + 2.0 * used + tick_score + simple;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, low, body, per, units, exp));
                }
            }
        }
    }
    let Some((_, low, body, per, units, exp)) = best else {
        return near;
    };
    let high = low + body as i64;
    let (first, last) = ((low + per - 1).div_euclid(per), high.div_euclid(per));
    let values: Vec<i64> = (first..=last).rev().map(|k| k * units).collect();
    let (labels, power) = match shared_power(&values, exp) {
        Some((labels, power)) => (labels, Some(power)),
        None => (format_ticks(&values, units, exp), None),
    };
    let ticks = values
        .iter()
        .zip(labels)
        .enumerate()
        .map(|(i, (&u, label))| YTick {
            value: scaled(u, exp),
            row: (high - (last - i as i64) * per) as usize,
            label,
        })
        .collect();
    let row = scaled(units, exp) / per as f64;
    YScale {
        shift: 0.0,
        log: false,
        lo: low as f64 * row,
        hi: high as f64 * row,
        body_rows: body,
        ticks,
        marks: near.marks,
        power,
    }
}

/// The label of `m * 10^e` on a log axis.
fn log_label(m: i64, e: i32) -> String {
    if !(-4..15).contains(&e) {
        return format!("{m}e{e}");
    }
    if e >= 3 {
        let j = (e / 3).min(4) as usize;
        let n = m * 10i64.pow((e - 3 * j as i32) as u32);
        return format!("{n}{}", ["", "k", "M", "B", "T"][j]);
    }
    if e >= 0 {
        (m * 10i64.pow(e as u32)).to_string()
    } else {
        format!("0.{}{m}", "0".repeat((-e - 1) as usize))
    }
}

/// The log scale of data spanning less than two decades: it starts at the 1, 2
/// or 5 times a power of ten under the lowest value, is ticked at those, each on
/// its row to half a pixel and a power of ten exactly, and
/// ends on the first row edge at or over the highest, so that no band under the
/// data stands empty. `None` where the data span more, or no whole number of
/// rows a decade puts two ticks or more close enough to row edges.
fn y_log_near(min: f64, max: f64, avail: usize, marks: Resolution) -> Option<YScale> {
    if !(min > 0.0 && max > min && (max / min).log10() < 2.0) {
        return None;
    }
    let under = min.log10().floor() as i32;
    let start = [5i64, 2, 1].into_iter().find(|&m| scaled(m, under) <= min).unwrap_or(1);
    let first = scaled(start, under).log10();
    let most = ((avail - 1) as f64 / (max.log10() - first)).floor().min(400.0) as i64;
    (3..=most).rev().find_map(|per| {
        let row = |v: f64| v * per as f64;
        let mut low = row(first).round() as i64;
        if low as f64 > row(min.log10()) + 1e-9 {
            low -= 1;
        }
        let high = (row(max.log10()) - 1e-9).ceil() as i64;
        let body = usize::try_from(high - low).ok().filter(|&b| b >= 2 && b < avail)?;
        let inside: Vec<(i64, i32, f64)> = (under..=under + 3)
            .flat_map(|e| [1i64, 2, 5].map(|m| (m, e)))
            .filter(|&(m, e)| scaled(m, e) >= scaled(start, under))
            .map(|(m, e)| (m, e, row(scaled(m, e).log10()) - low as f64))
            .filter(|t| t.2 <= body as f64 + 1e-9)
            .collect();
        // Within half a pixel of the marks of its row's edge.
        let off = 0.5 / marks.rows() as f64;
        let near = inside.iter().all(|t| (t.2 - t.2.round()).abs() <= off);
        (inside.len() >= 2 && near).then(|| YScale {
            shift: 0.0,
            log: true,
            lo: low as f64 / per as f64,
            hi: high as f64 / per as f64,
            body_rows: body,
            ticks: inside
                .iter()
                .rev()
                .map(|&(m, e, up)| YTick {
                    value: scaled(m, e),
                    row: body.saturating_sub(up.round().max(0.0) as usize),
                    label: log_label(m, e),
                })
                .collect(),
            marks,
            power: None,
        })
    })
}

/// Equal steps for equal factors, of percent changes from a start: ticks where
/// the value is a half, the same, twice or four times what it was. `min` and
/// `max` are changes above -100.
pub fn y_ratio(min: f64, max: f64, avail: usize, marks: Resolution) -> YScale {
    let of = |v: f64| ((v + 100.0) / 100.0).log2();
    // A change of nothing is always on it.
    let lo = of(min.min(0.0)).floor() as i32;
    let hi = (of(max.max(0.0)).ceil() as i32).max(lo + 1);
    let most = (avail.max(3) - 1).clamp(2, 8) as i32;
    let mut step = 1;
    let (mut a, mut b) = (lo, hi);
    while (b - a) / step > most {
        step += 1;
        a = lo.div_euclid(step) * step;
        b = -(-hi).div_euclid(step) * step;
    }
    // The top is just over the largest change, to a quarter of a step: not a
    // whole factor further, which would leave half the plot bare.
    let step = f64::from(step);
    let top = ((of(max.max(0.0)) - f64::from(a)) / step * 4.0).ceil() / 4.0;
    let top = top.max(1.0);
    let per_step = (((avail.max(3) - 1) as f64 / top).floor() as usize).max(1);
    let body = (top * per_step as f64).ceil() as usize;
    let step = step as i32;
    let n = (body / per_step).min(((b - a) / step) as usize);
    let change = |e: i32| 100.0 * 2f64.powi(e) - 100.0;
    let ticks = (0..=n)
        .rev()
        .map(|i| {
            let value = change(a + i as i32 * step);
            let sign = if value > 0.0 { "+" } else { "" };
            let shown = (value * 10.0).round() / 10.0;
            YTick {
                value,
                row: body - i * per_step,
                label: format!("{sign}{}%", crate::num::full_grouped(shown)),
            }
        })
        .collect();
    let low = (100.0 * 2f64.powi(a)).log10();
    let factor = f64::from(step) * 2f64.log10();
    YScale {
        log: true,
        shift: 100.0,
        lo: low,
        hi: low + body as f64 / per_step as f64 * factor,
        body_rows: body,
        ticks,
        marks,
        power: None,
    }
}

/// A log y scale for positive data in `[min, max]`.
///
/// Powers of ten sit exactly on row edges. Under three decades 2 and 5 are
/// ticked too, using a row count per decade that puts them within half a pixel
/// of a row edge; the scale itself stays a true log scale.
pub fn y_log(min: f64, max: f64, avail: usize, marks: Resolution) -> YScale {
    let avail = avail.max(3);
    if let Some(near) = y_log_near(min, max, avail, marks) {
        return near;
    }
    let mut lo = min.log10().floor() as i32;
    let mut hi = max.log10().ceil() as i32;
    if min == max && lo == hi {
        lo -= 1;
        hi += 1;
    }
    hi = hi.max(lo + 1);
    let mut step = 1;
    let (mut a, mut b) = (lo, hi);
    let most = (avail - 1).clamp(2, 8) as i32;
    while (b - a) / step > most {
        step += 1;
        a = lo.div_euclid(step) * step;
        b = -(-hi).div_euclid(step) * step;
    }
    let n = ((b - a) / step) as usize;
    let mut per_step = ((avail - 1) / n).max(1);
    let mut minor = false;
    if b - a < 3 {
        let near = |r: usize| {
            let at = r as f64 * 2f64.log10();
            (at - at.round()).abs() <= 0.5 / marks.rows() as f64
        };
        if let Some(r) = (3..=per_step).rev().find(|&r| near(r)) {
            // Prefer a fuller plot, but never leave the row budget.
            per_step = r;
            minor = true;
        }
    }
    let body = n * per_step;
    let mut ticks = Vec::new();
    for i in (0..=n).rev() {
        let e = a + i as i32 * step;
        if minor && i < n {
            for m in [5i64, 2] {
                let from_top =
                    (f64::from(b) - (f64::from(e) + (m as f64).log10())) * per_step as f64;
                ticks.push(YTick {
                    value: scaled(m, e),
                    row: from_top.round() as usize,
                    label: log_label(m, e),
                });
            }
        }
        ticks.push(YTick {
            value: scaled(1, e),
            row: (n - i) * per_step,
            label: log_label(1, e),
        });
    }
    ticks.sort_by_key(|t| t.row);
    YScale {
        shift: 0.0,
        log: true,
        lo: f64::from(a),
        hi: f64::from(b),
        body_rows: body,
        ticks,
        marks,
        power: None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellTick {
    pub value: f64,
    /// The tick is the left edge of this cell, counted from the plot's left.
    /// The last tick's cell is one past the plot.
    pub cell: usize,
    pub label: String,
}

/// A linear x scale snapped to cells: every tick is exactly a cell's left
/// edge, `lo` is the plot's left edge and `hi` its right edge.
#[derive(Debug, Clone, PartialEq)]
pub struct CellScale {
    pub lo: f64,
    pub hi: f64,
    pub steps: usize,
    pub cells_per_step: usize,
    /// Ticks from left to right, `steps + 1` of them.
    pub ticks: Vec<CellTick>,
}

impl CellScale {
    /// The plot's width in cells.
    pub fn cells(&self) -> usize {
        self.steps * self.cells_per_step
    }

    /// The continuous position in pixel columns from the left edge.
    pub fn pos(&self, x: f64) -> f64 {
        (x - self.lo) / (self.hi - self.lo) * (2 * self.cells()) as f64
    }

    /// The pixel column of `x`; on a boundary, the one to the right.
    pub fn dot(&self, x: f64) -> usize {
        let max = (2 * self.cells()).saturating_sub(1) as f64;
        (self.pos(x) + 1e-9).floor().clamp(0.0, max) as usize
    }

    /// The tick flags, for [`crate::chart::draw_x_axis`]. A label that would
    /// collide with the one before, or pass `limit` cells from the plot's left
    /// edge, is dropped with its mark. Leave room right of the plot for the
    /// last label.
    pub fn flags(&self, limit: usize) -> Vec<PlacedTick> {
        let mut placed: Vec<PlacedTick> = Vec::new();
        for t in &self.ticks {
            let end = t.cell + 1 + str_width(&t.label);
            let collides = placed
                .last()
                .is_some_and(|p| t.cell < p.cell + 1 + str_width(&p.label) + 2);
            if end <= limit && !collides {
                placed.push(PlacedTick {
                    value: t.value,
                    cell: t.cell,
                    mark: '▏',
                    label: t.label.clone(),
                    group: None,
                });
            }
        }
        placed
    }
}

/// A snapped x scale for data in `[min, max]`, at most `avail` cells wide
/// (at least 2). Ticks have a nice step and the same whole number of cells
/// between them.
pub fn x_cells(min: f64, max: f64, avail: usize) -> CellScale {
    let (min, max) = usable_range(min, max);
    let avail = avail.max(2);
    let range = max - min;
    let top = range.log10().floor() as i32;
    // (score, k_lo, steps, cells per step, units, exp)
    let mut best: Option<(f64, i64, usize, usize, i64, i32)> = None;
    for e in top - 3..=top + 1 {
        for (units, offset, simple) in STEPS {
            let exp = e + offset;
            let k_lo = floor_step(min, units, exp);
            let k_hi = ceil_step(max, units, exp).max(k_lo + 1);
            let n = (k_hi - k_lo) as usize;
            if n > avail {
                continue;
            }
            let per = avail / n;
            let values: Vec<i64> = (k_lo..=k_hi).map(|k| k * units).collect();
            let widest = format_ticks(&values, units, exp)
                .iter()
                .map(|l| str_width(l))
                .max()
                .unwrap_or(1);
            // A mark, the label and two blanks.
            let room = if per >= widest + 3 { 0.0 } else { -10.0 };
            let span = scaled(k_hi * units, exp) - scaled(k_lo * units, exp);
            let tick_score = match n + 1 {
                4..=8 => 1.0,
                3 => 0.6,
                2 => 0.2,
                t => (1.0 - 0.15 * (t as f64 - 8.0)).max(-2.0),
            };
            let used = (n * per) as f64 / avail as f64;
            let score = 3.0 * range / span + 2.0 * used + tick_score + simple + room;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, k_lo, n, per, units, exp));
            }
        }
    }
    // A step ten times the range needs at most two steps.
    let (_, k_lo, steps, cells_per_step, units, exp) =
        best.unwrap_or((0.0, -1, 2, avail / 2, 1, top + 1));
    let values: Vec<i64> = (0..=steps).map(|i| (k_lo + i as i64) * units).collect();
    let ticks = values
        .iter()
        .zip(format_ticks(&values, units, exp))
        .enumerate()
        .map(|(i, (&u, label))| CellTick {
            value: scaled(u, exp),
            cell: i * cells_per_step,
            label,
        })
        .collect();
    CellScale {
        lo: scaled(k_lo * units, exp),
        hi: scaled((k_lo + steps as i64) * units, exp),
        steps,
        cells_per_step,
        ticks,
    }
}

/// The ends and the ticks of a log axis for positive data in `[min, max]`:
/// ticks at 1, 2 and 5 times powers of ten under two decades of data, else at
/// powers of ten.
fn log_ticks(min: f64, max: f64) -> (f64, f64, Vec<(f64, String)>) {
    let (min, max) = if max > min { (min, max) } else { (min / 2.0, max * 2.0) };
    let (bottom, top) = (min.log10().floor() as i32 - 1, max.log10().ceil() as i32 + 1);
    let every = |mantissas: &[i64]| -> Vec<(f64, String)> {
        (bottom..=top)
            .flat_map(|e| mantissas.iter().map(move |&m| (scaled(m, e), log_label(m, e))))
            .collect()
    };
    // From the tick at or under the data to the one at or over it.
    let within = |all: &[(f64, String)]| -> (f64, f64) {
        let lo = all.iter().rev().find(|t| t.0 <= min).map_or(min, |t| t.0);
        let hi = all.iter().find(|t| t.0 >= max).map_or(max, |t| t.0);
        (lo, hi)
    };
    let (lo, hi) = within(&every(&[1, 2, 5]));
    let held = |all: Vec<(f64, String)>, lo: f64, hi: f64| -> Vec<(f64, String)> {
        all.into_iter().filter(|t| t.0 >= lo && t.0 <= hi).collect()
    };
    if (max / min).log10() >= 2.0 {
        let mut ticks = held(every(&[1]), lo, hi);
        let thin = ticks.len().div_ceil(7).max(1);
        ticks = ticks.into_iter().step_by(thin).collect();
        return (lo, hi, ticks);
    }
    for mantissas in [&[1, 2, 5][..], &[1, 2, 3, 4, 5, 6, 7, 8, 9]] {
        let all = every(mantissas);
        let (lo, hi) = within(&all);
        let ticks = held(all, lo, hi);
        if ticks.len() >= 3 {
            return (lo, hi, ticks);
        }
    }
    // A range too narrow for those: round numbers as on a linear axis.
    let linear = y_linear(min, max, 8, false);
    let ticks: Vec<(f64, String)> = linear
        .ticks
        .iter()
        .rev()
        .filter(|t| t.value > 0.0)
        .map(|t| (t.value, crate::num::full_grouped(t.value)))
        .collect();
    let lo = if linear.lo > 0.0 { linear.lo } else { min };
    (lo, linear.hi, ticks)
}

/// Rows or cells per decade, at most `room` in all, that put the ticks nearest
/// to whole ones; and how many that makes.
fn per_decade(lo: f64, hi: f64, ticks: &[(f64, String)], room: usize) -> (f64, usize) {
    let span = hi.log10() - lo.log10();
    let most = room as f64 / span;
    let off = |r: f64| {
        ticks
            .iter()
            .map(|t| {
                let at = (t.0.log10() - lo.log10()) * r;
                (at - at.round()).abs()
            })
            .chain(std::iter::once({
                let end = span * r;
                (end - end.round()).abs()
            }))
            .fold(0.0, f64::max)
    };
    let best = (0..=200)
        .map(|i| most * (1.0 - f64::from(i) * 0.001))
        .min_by(|&a, &b| off(a).total_cmp(&off(b)))
        .unwrap_or(most);
    (best, ((span * best - 1e-6).ceil() as usize).clamp(1, room))
}

/// A log x scale at most `avail` cells wide. `lo` and `hi` are `log10` values,
/// so a point is placed by the log of its value; a tick's cell is the one
/// nearest to its value.
pub fn x_log_cells(min: f64, max: f64, avail: usize) -> CellScale {
    let (lo, hi, ticks) = log_ticks(min, max);
    let (per, cells) = per_decade(lo, hi, &ticks, avail.max(2));
    CellScale {
        lo: lo.log10(),
        hi: lo.log10() + cells as f64 / per,
        steps: cells,
        cells_per_step: 1,
        ticks: ticks
            .into_iter()
            .map(|(value, label)| CellTick {
                value,
                cell: ((value.log10() - lo.log10()) * per).round() as usize,
                label,
            })
            .collect(),
    }
}

/// A log y scale that ends at the ticks just outside the data, in at most
/// `avail` text rows.
pub fn y_log_tight(min: f64, max: f64, avail: usize) -> YScale {
    let (lo, hi, ticks) = log_ticks(min, max);
    let (per, body) = per_decade(lo, hi, &ticks, avail.max(3) - 1);
    let mut placed: Vec<YTick> = ticks
        .into_iter()
        .rev()
        .map(|(value, label)| YTick {
            value,
            row: (((hi.log10() - value.log10()) * per).round() as usize).min(body),
            label,
        })
        .collect();
    placed.dedup_by_key(|t| t.row);
    YScale {
        shift: 0.0,
        log: true,
        lo: hi.log10() - body as f64 / per,
        hi: hi.log10(),
        body_rows: body,
        ticks: placed,
        marks: Resolution::default(),
        power: None,
    }
}

/// Maps `[min, max]` onto a plot `cells` wide: `min` is the centre of the
/// first dot column and `max` of the last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XScale {
    pub min: f64,
    pub max: f64,
    pub cells: usize,
}

impl XScale {
    /// The continuous position in dot units from the left edge.
    pub fn pos(&self, x: f64) -> f64 {
        if self.max <= self.min {
            return self.cells as f64;
        }
        0.5 + (x - self.min) / (self.max - self.min) * (2 * self.cells - 1) as f64
    }

    /// The dot column nearest the true position.
    pub fn dot(&self, x: f64) -> usize {
        let max = (2 * self.cells).saturating_sub(1) as f64;
        (self.pos(x) + 1e-9).floor().clamp(0.0, max) as usize
    }
}

/// A tick before it is placed. `group` is the second-row label; `group_full`
/// replaces it when the one before it had to make way.
#[derive(Debug, Clone, PartialEq)]
pub struct XTick {
    pub value: f64,
    pub label: String,
    pub group: Option<String>,
    pub group_full: Option<String>,
}

impl XTick {
    pub fn plain(value: f64, label: String) -> Self {
        XTick {
            value,
            label,
            group: None,
            group_full: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedTick {
    pub value: f64,
    /// The mark's cell, counted from the plot's left edge.
    pub cell: usize,
    /// `▏` on a cell's left edge, `│` at its centre.
    pub mark: char,
    pub label: String,
    /// The second-row label and the cell it starts in.
    pub group: Option<(String, usize)>,
}

fn mark_at(scale: &XScale, value: f64) -> (usize, char) {
    let cells = scale.pos(value) / 2.0;
    // The nearest half cell, ties going left so the last cell is never passed.
    let halves = (cells * 2.0 + 0.5 - 1e-9).floor().max(0.0) as usize;
    let cell = (halves / 2).min(scale.cells.saturating_sub(1));
    (cell, if halves.is_multiple_of(2) { '▏' } else { '│' })
}

/// Whether every label has two cells of room before the next one.
pub fn ticks_fit(ticks: &[XTick], scale: &XScale, limit: usize) -> bool {
    let mut end: Option<usize> = None;
    for t in ticks {
        let (cell, _) = mark_at(scale, t.value);
        let next = cell + 1 + str_width(&t.label);
        if next > limit {
            continue;
        }
        if end.is_some_and(|e| cell < e + 2) {
            return false;
        }
        end = Some(next);
    }
    true
}

/// Place ticks, dropping any label that would collide or pass `limit` (a cell
/// count from the plot's left edge).
pub fn place_ticks(ticks: &[XTick], scale: &XScale, limit: usize) -> Vec<PlacedTick> {
    let mut placed: Vec<PlacedTick> = Vec::new();
    let mut full: Vec<Option<String>> = Vec::new();
    for t in ticks {
        let (cell, mark) = mark_at(scale, t.value);
        let end = cell + 1 + str_width(&t.label);
        let collides = placed
            .last()
            .is_some_and(|p| cell < p.cell + 1 + str_width(&p.label) + 2);
        if end > limit || collides {
            continue;
        }
        placed.push(PlacedTick {
            value: t.value,
            cell,
            mark,
            label: t.label.clone(),
            group: t.group.clone().map(|g| (g, cell + 1)),
        });
        full.push(t.group_full.clone());
    }
    // Second row: a later boundary wins over the label before it.
    let mut last: Option<(usize, usize)> = None; // (tick index, end cell)
    for i in 0..placed.len() {
        let Some((mut text, start)) = placed[i].group.clone() else {
            continue;
        };
        if let Some((prev, end)) = last {
            if start < end + 2 {
                placed[prev].group = None;
                if let Some(f) = &full[i] {
                    text = f.clone();
                }
            }
        }
        // It starts in its label's column, or it is not written at all.
        let w = str_width(&text);
        if start + w > limit {
            placed[i].group = None;
            continue;
        }
        last = Some((i, start + w));
        placed[i].group = Some((text, start));
    }
    placed
}

/// Ticks for a numeric x axis: the smallest nice step whose labels fit.
pub fn number_ticks(scale: &XScale, limit: usize) -> Vec<XTick> {
    let (min, max) = (scale.min, scale.max);
    let single = || vec![XTick::plain(min, crate::num::format_value(min))];
    let big = min.abs().max(max.abs());
    if max - min <= big * 1e-10 || max - min < 1e-290 {
        return single();
    }
    let first = ((max - min) / scale.cells as f64).log10().floor() as i32 - 1;
    let mut last = single();
    for e in first..first + 12 {
        for (units, offset, _) in STEPS {
            let exp = e + offset;
            let k_lo = ceil_step(min, units, exp);
            let k_hi = floor_step(max, units, exp);
            if k_hi < k_lo {
                return last;
            }
            if (k_hi - k_lo) as usize > scale.cells / 2 {
                continue;
            }
            let values: Vec<i64> = (k_lo..=k_hi).map(|k| k * units).collect();
            let ticks: Vec<XTick> = values
                .iter()
                .zip(format_ticks(&values, units, exp))
                .map(|(&u, label)| XTick::plain(scaled(u, exp), label))
                .collect();
            if ticks_fit(&ticks, scale, limit) {
                return ticks;
            }
            last = ticks;
        }
    }
    last
}

/// Evenly thinned labels for text x values at positions `0..labels.len()`.
pub fn ordinal_ticks(labels: &[String], scale: &XScale, limit: usize) -> Vec<XTick> {
    let n = labels.len();
    let every = |k: usize| -> Vec<XTick> {
        (0..n)
            .step_by(k)
            .map(|i| XTick::plain(i as f64, crate::width::truncate(&labels[i], 16)))
            .collect()
    };
    let start = (n / scale.cells.max(1)).max(1);
    (start..=n.max(1))
        .map(every)
        .find(|t| ticks_fit(t, scale, limit))
        .unwrap_or_else(|| every(n.max(1)))
}

/// The calendar steps a time axis can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeStep {
    Seconds(u32),
    /// Every day.
    Day,
    /// Odd days of the month up to the 29th.
    TwoDays,
    /// The 1st, 8th, 15th and 22nd.
    Week,
    Months(u32),
    Years(u32),
}

impl TimeStep {
    const LADDER: [TimeStep; 24] = [
        TimeStep::Seconds(1),
        TimeStep::Seconds(5),
        TimeStep::Seconds(15),
        TimeStep::Seconds(30),
        TimeStep::Seconds(60),
        TimeStep::Seconds(300),
        TimeStep::Seconds(900),
        TimeStep::Seconds(1800),
        TimeStep::Seconds(3600),
        TimeStep::Seconds(10_800),
        TimeStep::Seconds(21_600),
        TimeStep::Seconds(43_200),
        TimeStep::Day,
        TimeStep::TwoDays,
        TimeStep::Week,
        TimeStep::Months(1),
        TimeStep::Months(3),
        TimeStep::Months(6),
        TimeStep::Years(1),
        TimeStep::Years(2),
        TimeStep::Years(5),
        TimeStep::Years(10),
        TimeStep::Years(20),
        TimeStep::Years(50),
    ];

    /// The shortest span between two ticks of this step, in milliseconds.
    fn span_ms(self) -> i64 {
        match self {
            TimeStep::Seconds(s) => i64::from(s) * 1000,
            TimeStep::Day => DAY_MS,
            TimeStep::TwoDays => 2 * DAY_MS,
            TimeStep::Week => 7 * DAY_MS,
            TimeStep::Months(m) => i64::from(m) * 30 * DAY_MS,
            TimeStep::Years(y) => i64::from(y) * 365 * DAY_MS,
        }
    }
}

/// How finely the data is dated: the axis never ticks finer than this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grain {
    Fine,
    Minute,
    Hour,
    Day,
    Month,
    Year,
}

impl Grain {
    pub fn of(times: impl Iterator<Item = i64>, zone: &Zone) -> Grain {
        let mut grain = Grain::Year;
        for ms in times {
            let d = DateTime::from_ms(zone.wall_ms(ms));
            let g = if d.milli != 0 || d.second != 0 {
                Grain::Fine
            } else if d.minute != 0 {
                Grain::Minute
            } else if d.hour != 0 {
                Grain::Hour
            } else if d.day != 1 {
                Grain::Day
            } else if d.month != 1 {
                Grain::Month
            } else {
                Grain::Year
            };
            grain = grain.min(g);
        }
        grain
    }

    fn allows(self, step: TimeStep) -> bool {
        match self {
            Grain::Fine => true,
            Grain::Minute => step.span_ms() >= 60_000,
            Grain::Hour => step.span_ms() >= 3_600_000,
            Grain::Day => step.span_ms() >= DAY_MS,
            Grain::Month => matches!(step, TimeStep::Months(_) | TimeStep::Years(_)),
            Grain::Year => matches!(step, TimeStep::Years(_)),
        }
    }
}

/// `Nov 3`
pub fn month_day(d: &DateTime) -> String {
    format!("{} {}", MONTHS[d.month as usize - 1], d.day)
}

/// `Nov 3, 2026`
pub fn full_date(d: &DateTime) -> String {
    format!("{}, {}", month_day(d), d.year)
}

/// `Nov 2026`
pub fn month_year(d: &DateTime) -> String {
    format!("{} {}", MONTHS[d.month as usize - 1], d.year)
}

/// `(instant, wall clock)` for each tick of `step` inside `[min, max]`.
fn step_instants(min: i64, max: i64, step: TimeStep, zone: &Zone) -> Vec<(i64, DateTime)> {
    // Room for a zone shift on either side.
    let margin = match step {
        TimeStep::Seconds(_) => DAY_MS / 6,
        _ => DAY_MS,
    };
    let (from, to) = (zone.wall_ms(min) - margin, zone.wall_ms(max) + margin);
    let mut out: Vec<(i64, DateTime)> = Vec::new();
    let mut push = |wall: i64, skipped_ok: bool| {
        let utc = match zone.utc_of_wall(wall) {
            Ok(u) => u,
            Err(u) if skipped_ok => u,
            Err(_) => return,
        };
        if utc >= min && utc <= max && out.last().is_none_or(|l| utc > l.0) {
            out.push((utc, DateTime::from_ms(wall)));
        }
    };
    match step {
        TimeStep::Seconds(s) => {
            let s = i64::from(s) * 1000;
            let mut wall = from.div_euclid(s) * s;
            while wall <= to {
                for utc in zone.utcs_of_wall(wall) {
                    if utc >= min && utc <= max {
                        out.push((utc, DateTime::from_ms(wall)));
                    }
                }
                wall += s;
            }
            out.sort_by_key(|a| a.0);
            out.dedup_by(|a, b| a.0 == b.0);
        }
        TimeStep::Day | TimeStep::TwoDays | TimeStep::Week => {
            for day in from.div_euclid(DAY_MS)..=to.div_euclid(DAY_MS) {
                let d = DateTime::from_ms(day * DAY_MS).day;
                let wanted = match step {
                    TimeStep::TwoDays => d % 2 == 1 && d < 31,
                    TimeStep::Week => matches!(d, 1 | 8 | 15 | 22),
                    _ => true,
                };
                if wanted {
                    push(day * DAY_MS, true);
                }
            }
        }
        TimeStep::Months(k) => {
            let (a, b) = (DateTime::from_ms(from), DateTime::from_ms(to));
            for index in a.year * 12 + i64::from(a.month) - 1..=b.year * 12 + i64::from(b.month) {
                if index.rem_euclid(i64::from(k)) == 0 {
                    let (y, m) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
                    push(days_from_civil(y, m, 1) * DAY_MS, true);
                }
            }
        }
        TimeStep::Years(k) => {
            for y in DateTime::from_ms(from).year..=DateTime::from_ms(to).year {
                if y.rem_euclid(i64::from(k)) == 0 {
                    push(days_from_civil(y, 1, 1) * DAY_MS, true);
                }
            }
        }
    }
    out
}

fn label_instants(instants: &[(i64, DateTime)], step: TimeStep) -> Vec<XTick> {
    let mut previous: Option<DateTime> = None;
    instants
        .iter()
        .map(|&(ms, d)| {
            let (label, group, group_full) = match step {
                TimeStep::Seconds(s) => {
                    let label = if s < 60 {
                        format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second)
                    } else {
                        format!("{:02}:{:02}", d.hour, d.minute)
                    };
                    let group = match previous {
                        None => Some(full_date(&d)),
                        Some(p) if (p.year, p.month, p.day) == (d.year, d.month, d.day) => None,
                        Some(p) if p.year == d.year => Some(month_day(&d)),
                        Some(_) => Some(full_date(&d)),
                    };
                    (label, group, Some(full_date(&d)))
                }
                TimeStep::Day | TimeStep::TwoDays | TimeStep::Week => {
                    let group = match previous {
                        None => Some(month_year(&d)),
                        Some(p) if (p.year, p.month) == (d.year, d.month) => None,
                        Some(p) if p.year == d.year => {
                            Some(MONTHS[d.month as usize - 1].to_string())
                        }
                        Some(_) => Some(month_year(&d)),
                    };
                    (d.day.to_string(), group, Some(month_year(&d)))
                }
                TimeStep::Months(_) => {
                    let group = previous
                        .is_none_or(|p| p.year != d.year)
                        .then(|| d.year.to_string());
                    (
                        MONTHS[d.month as usize - 1].to_string(),
                        group,
                        Some(d.year.to_string()),
                    )
                }
                TimeStep::Years(_) => (d.year.to_string(), None, None),
            };
            previous = Some(d);
            XTick {
                value: ms as f64,
                label,
                group,
                group_full,
            }
        })
        .collect()
}

/// The single tick used when no calendar step falls inside the range.
fn lone_tick(ms: i64, grain: Grain, zone: &Zone) -> XTick {
    let d = DateTime::from_ms(zone.wall_ms(ms));
    let step = match grain {
        Grain::Year => TimeStep::Years(1),
        Grain::Month => TimeStep::Months(1),
        Grain::Day => TimeStep::Day,
        Grain::Hour | Grain::Minute => TimeStep::Seconds(60),
        Grain::Fine => TimeStep::Seconds(1),
    };
    label_instants(&[(ms, d)], step)
        .pop()
        .unwrap_or_else(|| XTick::plain(ms as f64, full_date(&d)))
}

/// Ticks for a time axis: the smallest calendar step whose labels fit.
pub fn time_ticks(scale: &XScale, grain: Grain, zone: &Zone, limit: usize) -> Vec<XTick> {
    let (min, max) = (scale.min as i64, scale.max as i64);
    let mut last = vec![lone_tick(min, grain, zone)];
    if max <= min {
        return last;
    }
    let long = [100, 200, 500, 1000, 2000, 5000].map(TimeStep::Years);
    for step in TimeStep::LADDER.into_iter().chain(long) {
        // Each tick needs at least four cells.
        if !grain.allows(step) || (max - min) / step.span_ms() > scale.cells as i64 {
            continue;
        }
        let instants = step_instants(min, max, step, zone);
        if instants.is_empty() {
            break;
        }
        let ticks = label_instants(&instants, step);
        if ticks_fit(&ticks, scale, limit) {
            return ticks;
        }
        last = ticks;
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_snapped_ticks() {
        let s = y_linear(85.0, 181.0, 16, false);
        assert_eq!((s.lo, s.hi, s.body_rows), (75.0, 200.0, 15));
        assert_eq!(
            s.ticks.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(),
            ["200", "175", "150", "125", "100", "75"]
        );
        assert_eq!(s.ticks[1].row, 3);
    }

    #[test]
    fn every_scale_covers_its_data_in_its_rows() {
        for (min, max) in [
            (0.0, 1.0),
            (5.0, 5.0),
            (0.0, 0.0),
            (-3.0, -3.0),
            (-7.0, 13.0),
            (1e-9, 3e-9),
            (1e12, 1e12 + 1.0),
            (-1e12, 1e12),
            (0.1, 0.3),
        ] {
            for avail in [3, 4, 8, 16, 60] {
                let s = y_linear(min, max, avail, false);
                assert!(s.lo <= min && s.hi >= max, "{min} {max} {avail}: {s:?}");
                assert!(s.rows() <= avail, "{min} {max} {avail}: {s:?}");
                assert_eq!(s.ticks.first().map(|t| t.row), Some(0));
                // The bottom is a tick, or less than a step under the last
                // one, where an empty band was cut off.
                let step = s.ticks.get(1).map_or(s.body_rows + 1, |t| t.row);
                assert!(s.body_rows - s.ticks.last().map_or(0, |t| t.row) < step, "{s:?}");
            }
        }
        assert_eq!(y_linear(10.0, 20.0, 12, true).lo, 0.0);
    }

    #[test]
    fn log_ticks() {
        let s = y_log(3.0, 40_000.0, 16, Resolution::Quadrant);
        assert_eq!((s.lo, s.hi), (0.0, 5.0));
        assert_eq!(s.ticks.last().map(|t| t.label.as_str()), Some("1"));
        assert_eq!(s.ticks.first().map(|t| t.label.as_str()), Some("100k"));
        for marks in [Resolution::Quadrant, Resolution::Braille] {
            let s = y_log(20.0, 70.0, 16, marks);
            for t in &s.ticks {
                let off = s.pos(t.value) - ((t.row + 1) * marks.rows()) as f64;
                assert!(off.abs() <= 0.5, "{s:?}");
            }
        }
        let s = y_log(20.0, 70.0, 16, Resolution::Quadrant);
        assert_eq!(
            s.ticks.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(),
            ["50", "20"]
        );
    }

    #[test]
    fn snapped_cells() {
        for (min, max) in [
            (0.0, 1.0),
            (3.0, 3.0),
            (-7.5, 912.0),
            (1e-9, 3e-9),
            (1e12, 1e12 + 1.0),
            (-1e6, 1e6),
        ] {
            for avail in [2, 7, 30, 68, 200] {
                let s = x_cells(min, max, avail);
                assert!(s.lo <= min && s.hi >= max, "{min} {max} {avail}: {s:?}");
                assert!(s.cells() <= avail && s.cells() >= 1);
                assert_eq!(s.ticks.len(), s.steps + 1);
                for t in &s.ticks {
                    // Exactly on a cell's left edge.
                    let off = s.pos(t.value) - (2 * t.cell) as f64;
                    let slack = 1e-6 + 4.0 * f64::EPSILON * t.value.abs() / (s.hi - s.lo) * 400.0;
                    assert!(off.abs() <= slack, "{off} {s:?}");
                }
                for x in [min, max, min / 2.0 + max / 2.0] {
                    assert!((s.dot(x) as f64 + 0.5 - s.pos(x)).abs() <= 0.5 + 1e-6);
                }
            }
        }
    }

    #[test]
    fn snapped_cell_flags() {
        let s = x_cells(0.0, 100.0, 60);
        assert_eq!((s.lo, s.hi), (0.0, 100.0));
        let flags = s.flags(70);
        assert_eq!(flags.len(), s.ticks.len(), "{s:?}");
        assert!(flags.iter().zip(&s.ticks).all(|(f, t)| f.cell == t.cell && f.mark == '▏'));
        // No room right of the plot: the last label goes.
        assert_eq!(s.flags(s.cells()).len(), flags.len() - 1);
    }

    #[test]
    fn x_positions() {
        let s = XScale {
            min: 0.0,
            max: 10.0,
            cells: 20,
        };
        assert_eq!((s.dot(0.0), s.dot(10.0)), (0, 39));
        assert_eq!(mark_at(&s, 0.0), (0, '▏'));
        assert_eq!(mark_at(&s, 10.0), (19, '│'));
        let one = XScale {
            min: 3.0,
            max: 3.0,
            cells: 20,
        };
        assert_eq!(one.dot(3.0), 20);
    }
}
