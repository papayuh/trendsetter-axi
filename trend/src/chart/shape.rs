//! Where the values of a histogram are: bins that double for a long tail, the
//! rows they are drawn as, two clusters, and the sentences about them.

use super::hist::percentile;
use super::words;
use crate::canvas::{Canvas, Role};
use crate::frame::Surface;
use crate::num::{full_grouped, group_thousands, Unit};
use crate::theme::Tone;
use crate::width::str_width;

/// The most rows of doubling bins.
const MOST_ROWS: usize = 12;
/// Fewer values than this are not reshaped.
const FEW_VALUES: usize = 10;
/// Fewer rows than this say less than equal bins.
const LEAST_ROWS: usize = 4;

/// Bins between cuts, the first from the smallest value and the last to the
/// largest.
#[derive(Debug, Clone)]
pub(super) struct Cuts {
    pub cuts: Vec<f64>,
    pub min: f64,
    pub max: f64,
    /// A value on a cut is in the bin below it, so that "over" a limit on a
    /// cut is whole bins.
    pub upper: bool,
    pub whole: bool,
    pub widths: Widths,
    /// The limit asked for, which is an edge.
    pub limit: Option<f64>,
}

/// How much wider each bin is than the one before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Widths {
    Double,
    /// Edges at 1, 3, 10, 30, 100.
    Half,
    /// Edges at 1, 10, 100.
    Decade,
}

/// The decimals `v` is written with.
fn decimals_of(v: f64) -> usize {
    let text = format!("{}", crate::num::derived(v));
    text.split_once('.').map_or(0, |(_, d)| d.len())
}

impl Cuts {
    pub fn count(&self) -> usize {
        self.cuts.len() + 1
    }

    pub fn of(&self, v: f64) -> usize {
        self.cuts
            .partition_point(|&c| if self.upper { c < v } else { c <= v })
    }

    pub fn counts(&self, values: &[f64]) -> Vec<usize> {
        let mut counts = vec![0; self.count()];
        for &v in values {
            counts[self.of(v)] += 1;
        }
        counts
    }

    pub fn edges(&self) -> Vec<f64> {
        std::iter::once(self.min)
            .chain(self.cuts.iter().copied())
            .chain(std::iter::once(self.max))
            .collect()
    }

    /// What bin `i` holds, as its row says it: `25–49` for whole numbers,
    /// `25 to 50` for others.
    pub fn label(&self, i: usize, unit: Option<Unit>) -> String {
        let last = i + 1 == self.count();
        let mut from = if i == 0 { self.min } else { self.cuts[i - 1] };
        let mut to = if last { self.max } else { self.cuts[i] };
        if self.whole {
            if i > 0 {
                from = if self.upper { from.floor() + 1.0 } else { from.ceil() };
            }
            if !last {
                to = if self.upper { to.floor() } else { to.ceil() - 1.0 };
            }
        }
        let text = |v: f64| {
            let s = full_grouped(crate::num::derived(v));
            match unit {
                Some(u @ Unit::Prefix(_)) => u.apply(&s),
                _ => s,
            }
        };
        // The ends of the wide bins are open: the least and the largest value
        // are no edges anyone would choose.
        if self.widths != Widths::Double && self.count() > 1 {
            if i == 0 {
                let edge = text(self.cuts[0]);
                return match self.upper {
                    true => format!("up to {edge}"),
                    false => format!("under {edge}"),
                };
            }
            if last {
                let edge = text(self.cuts[i - 1]);
                return match self.upper {
                    true => format!("over {edge}"),
                    false => format!("{edge} and over"),
                };
            }
        }
        let (a, b) = (text(from), text(to));
        match (from == to, self.whole) {
            (true, _) => a,
            (false, true) => format!("{a}–{b}"),
            (false, false) => format!("{a} to {b}"),
        }
    }

    /// What the subtitle says of the bins.
    pub fn said(&self) -> String {
        let (said, factors): (&str, &[f64]) = match self.widths {
            Widths::Double => ("bins double in width", &[2.0]),
            Widths::Half => ("each bin about 3 times as wide as the one before", &[3.0, 10.0 / 3.0]),
            Widths::Decade => ("each bin 10 times as wide as the one before", &[10.0]),
        };
        let odd: Vec<bool> = self
            .cuts
            .windows(2)
            .map(|w| !factors.iter().any(|f| (w[1] / w[0] / f - 1.0).abs() < 0.01))
            .collect();
        match (odd.iter().any(|&o| o), self.limit) {
            (false, _) => said.to_string(),
            // A limit put between two edges cuts one bin in two.
            (true, Some(_)) => format!("{said}, with an edge at the limit"),
            (true, None) => "bins widen as the values grow".to_string(),
        }
    }

    /// The least value, where the lowest row does not say it.
    pub fn least_note(&self) -> Option<String> {
        (self.widths != Widths::Double && self.count() > 1)
            .then(|| format!("the smallest value is {}", full_grouped(self.min)))
    }

    /// Where a value on an edge is counted, for values that are not whole.
    pub fn edge_note(&self) -> Option<&'static str> {
        (!self.whole && self.count() > 1).then_some(if self.upper {
            "a value on an edge is counted in the row that ends with it"
        } else {
            "a value on an edge is counted in the row that starts with it"
        })
    }
}

/// The digits a number needs: 1 for 400, 3 for 12.5.
fn digits(v: f64) -> usize {
    let text = format!("{:.11e}", v.abs());
    let mantissa = text.split('e').next().unwrap_or_default().replace('.', "");
    mantissa.trim_end_matches('0').len().max(1)
}

/// The cuts `anchor × factor^k` inside the values, the low ones only as far
/// down as they stay short numbers.
fn family(sorted: &[f64], anchor: f64, factor: f64, long: bool, cuts: &Cuts) -> Vec<f64> {
    let median = percentile(sorted, 0.5);
    let inside = |c: f64| {
        if cuts.upper {
            c >= cuts.min && c < cuts.max
        } else {
            c > cuts.min && c <= cuts.max
        }
    };
    let mut all: Vec<f64> = (-1100i32..=1100)
        .map(|k| anchor * factor.powi(k))
        .filter(|&c| c.is_finite() && c > 0.0 && inside(c))
        .collect();
    all.sort_by(f64::total_cmp);
    all.dedup();
    let short = |c: f64| {
        digits(c) <= if long { 4 } else { 3 } && (!cuts.whole || c.fract() == 0.0)
    };
    let from = (0..all.len())
        .rev()
        .filter(|&i| all[i] <= median)
        .find(|&i| !short(all[i]))
        .map_or(0, |i| i + 1);
    all.drain(..from);
    all
}

/// Half decades, or whole ones where those still need over [`MOST_ROWS`]
/// bins, with the thin ends folded away. A `limit` stays an edge.
fn wide(sorted: &[f64], limit: Option<f64>, places: usize, cuts: &mut Cuts) {
    let (min, max, upper, whole) = (cuts.min, cuts.max, cuts.upper, cuts.whole);
    let inside = |c: f64| match upper {
        true => c >= min && c < max,
        false => c > min && c <= max,
    };
    let edges = |steps: &[f64]| {
        let mut all: Vec<f64> = ((min.log10().floor() as i32 - 1).max(-305)..=(max.log10().ceil() as i32 + 1).min(305))
            .flat_map(|k| steps.iter().map(move |s| crate::num::derived(s * 10f64.powi(k))))
            .filter(|&c| inside(c))
            .filter(|&c| if whole { c.fract() == 0.0 } else { decimals_of(c) <= places })
            .collect();
        all.extend(limit.filter(|&t| inside(t)));
        all.sort_by(f64::total_cmp);
        all.dedup();
        all
    };
    cuts.widths = Widths::Half;
    cuts.cuts = edges(&[1.0, 3.0]);
    if cuts.count() > MOST_ROWS {
        cuts.widths = Widths::Decade;
        cuts.cuts = edges(&[1.0]);
    }
    let n = sorted.len();
    let below = |c: f64| sorted.partition_point(|&v| if upper { v <= c } else { v < c });
    // Under 1% at the low end is one row with the next.
    while cuts.cuts.len() > 1
        && below(cuts.cuts[0]) * 100 < n
        && limit.is_none_or(|t| t > cuts.cuts[0])
    {
        cuts.cuts.remove(0);
    }
    // The high end only under 0.5%, and only to keep the rows few.
    while cuts.count() > 10
        && cuts.cuts.last().is_some_and(|&c| (n - below(c)) * 200 < n && limit.is_none_or(|t| t < c))
    {
        cuts.cuts.pop();
    }
}

/// Cuts that double, or go by [`wide`] steps where doubling needs over
/// [`MOST_ROWS`] bins or edges finer than the data. `sorted` is all positive. A `limit` is a cut where one
/// of the values lies past it.
pub(super) fn doubling(sorted: &[f64], limit: Option<f64>, upper: bool) -> Cuts {
    let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
    let mut cuts = Cuts {
        cuts: Vec::new(),
        min,
        max,
        upper,
        whole: sorted.iter().all(|v| v.fract() == 0.0),
        widths: Widths::Double,
        limit,
    };
    let median = percentile(sorted, 0.5);
    let limit = limit.filter(|&t| t > 0.0 && t.is_finite());
    // The family whose cuts are shortest around the median.
    let anchor = limit.unwrap_or_else(|| {
        let top = median.log10().floor() as i32;
        let length = |anchor: f64| {
            let near: Vec<f64> = (-1100i32..=1100)
                .map(|k| anchor * 2f64.powi(k))
                .filter(|&c| c >= median / 4.0 && c <= median * 4.0)
                .collect();
            let cost = |&c: &f64| {
                digits(c) as f64 + if cuts.whole && c.fract() != 0.0 { 10.0 } else { 0.0 }
            };
            near.iter().map(cost).sum::<f64>() / near.len().max(1) as f64
        };
        (top - 1..=top + 2)
            .map(|j| 10f64.powi(j))
            .min_by(|&a, &b| length(a).total_cmp(&length(b)))
            .unwrap_or(1.0)
    });
    cuts.cuts = family(sorted, anchor, 2.0, limit.is_some(), &cuts);
    // An edge with more decimals than the data is one nobody measured to.
    let places = sorted
        .iter()
        .map(|&v| decimals_of(v))
        .max()
        .unwrap_or(0)
        .min(6.max((-min.log10().floor() as i32 + 2).max(0) as usize));
    let writable = |c: f64| cuts.whole || decimals_of(c) <= places;
    if cuts.count() > MOST_ROWS || !cuts.cuts.iter().all(|&c| writable(c)) {
        wide(sorted, limit, places, &mut cuts);
    }
    let over = cuts.count().saturating_sub(MOST_ROWS);
    cuts.cuts.drain(..over);
    // No bin of whole numbers without a whole number in it.
    if cuts.whole {
        let first = |c: f64| if upper { c.floor() } else { c.ceil() };
        cuts.cuts.dedup_by(|a, b| first(*a) == first(*b));
    }
    cuts
}

/// Cuts that double where the usual equal bins would hide the values: half of
/// them or more in the first bin, or some left off. `equal` are the counts of
/// the equal bins and `off` how many they leave off.
pub(super) fn long_tail(
    sorted: &[f64],
    equal: &[usize],
    off: usize,
    limit: Option<f64>,
    upper: bool,
) -> Option<Cuts> {
    let n = sorted.len();
    if n < FEW_VALUES || sorted[0] <= 0.0 {
        return None;
    }
    let first = equal.first().copied().unwrap_or(0);
    let crammed = equal.len() > 1 && first * 2 >= n;
    if !crammed && off == 0 {
        return None;
    }
    let cuts = doubling(sorted, limit, upper);
    let fullest = cuts.counts(sorted).into_iter().max().unwrap_or(n);
    let better = (crammed && fullest < first) || (off > 0 && fullest * 2 <= n);
    (cuts.count() >= LEAST_ROWS && better).then_some(cuts)
}

/// The share of `k` in `n` as a percent that says "100%" only of all.
pub(super) fn share(k: usize, n: usize) -> String {
    if k == 0 {
        return "0%".to_string();
    }
    let p = k as f64 / n as f64 * 100.0;
    let said = words::percent(p);
    if k < n && said == "100%" {
        let one = format!("{p:.1}%");
        return if one == "100.0%" { ">99.9%".to_string() } else { one };
    }
    said
}

fn count_text(k: usize) -> String {
    group_thousands(&k.to_string())
}

/// `7.9% are over 400 (33 of 420); the median is 80`.
pub(super) fn limit_sentence(
    sorted: &[f64],
    limit: f64,
    under: bool,
    show: &dyn Fn(f64) -> String,
    median: &str,
) -> String {
    let n = sorted.len();
    let k = if under {
        sorted.partition_point(|&v| v < limit)
    } else {
        n - sorted.partition_point(|&v| v <= limit)
    };
    let side = if under { "under" } else { "over" };
    let at = show(limit);
    let head = match k {
        0 => format!("none of {} values are {side} {at}", count_text(n)),
        k if k == n => format!("all {} values are {side} {at}", count_text(n)),
        k => format!(
            "{} are {side} {at} ({} of {})",
            share(k, n),
            count_text(k),
            count_text(n)
        ),
    };
    match median {
        "" => head,
        _ => format!("{head}; the median is {median}"),
    }
}

/// The share of the total held by the largest 5% of the values, rounded up,
/// where that is over half.
pub(super) fn top_share(sorted: &[f64]) -> Option<String> {
    let n = sorted.len();
    if n < 20 || sorted[0] <= 0.0 {
        return None;
    }
    let k = n.div_ceil(20);
    let total: f64 = sorted.iter().sum();
    let top: f64 = sorted[n - k..].iter().sum();
    if !(total.is_finite() && top * 2.0 > total) {
        return None;
    }
    let verb = if k == 1 { "value) holds" } else { "values) hold" };
    Some(format!(
        "the largest 5% ({} {verb} {} of the total",
        count_text(k),
        words::percent(top / total * 100.0)
    ))
}

/// Two clusters of values with a deep valley between them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Clusters {
    pub low: (usize, f64),
    pub high: (usize, f64),
}

/// Each cluster holds at least this part of the values. A little over 15%:
/// the long low tail of a class's scores holds 17% and is no second class.
const CLUSTER: f64 = 0.18;
/// The most the density in the valley may be, against the lower peak.
const DEEP: f64 = 0.5;

/// Whether nearly all values sit on a handful of numbers, as amounts people
/// round do: the gaps between those numbers are no valleys.
pub(super) fn heaped(sorted: &[f64]) -> bool {
    let mut held: Vec<usize> = sorted.chunk_by(|a, b| a == b).map(<[f64]>::len).collect();
    held.sort_unstable_by(|a, b| b.cmp(a));
    held.iter().take(10).sum::<usize>() * 4 >= sorted.len() * 3
}

/// Two humps in the smoothed density of the values, found from the values
/// alone so that no choice of bins makes or hides them.
pub(super) fn clusters(sorted: &[f64], step: Option<f64>) -> Option<Clusters> {
    valley(sorted, step, CLUSTER, DEEP)
}

/// The deepest valley of the smoothed density with `share` of the values on
/// each side and at most `deep` of the lower peak in it.
pub(super) fn valley(sorted: &[f64], step: Option<f64>, share: f64, deep: f64) -> Option<Clusters> {
    let n = sorted.len();
    if n < 40 {
        return None;
    }
    if heaped(sorted) {
        return None;
    }
    let (low, high) = (percentile(sorted, 0.005), percentile(sorted, 0.995));
    let kept: Vec<f64> = sorted.iter().copied().filter(|&v| v >= low && v <= high).collect();
    let mean = kept.iter().map(|v| v / kept.len() as f64).sum::<f64>();
    let sd = (kept.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / kept.len() as f64).sqrt();
    let iqr = percentile(sorted, 0.75) - percentile(sorted, 0.25);
    let spread = if iqr > 0.0 { sd.min(iqr / 1.34) } else { sd };
    // Values on a grid are not humps of their own.
    let width = (0.7 * spread * (n as f64).powf(-0.2)).max(0.8 * step.unwrap_or(0.0));
    if !(width.is_finite() && width > 0.0) {
        return None;
    }
    let from = low - 2.0 * width;
    let cells = ((high + 2.0 * width - from) / (width / 5.0)).ceil();
    if !(cells.is_finite() && cells >= 3.0) {
        return None;
    }
    let cells = (cells as usize).min(4000);
    let dx = (high + 2.0 * width - from) / cells as f64;
    if dx > width {
        return None;
    }
    let mut held = vec![0f64; cells + 1];
    for &v in &kept {
        held[(((v - from) / dx).round() as usize).min(cells)] += 1.0;
    }
    let reach = (4.0 * width / dx).ceil() as usize;
    let kernel: Vec<f64> = (0..=reach)
        .map(|k| (-0.5 * (k as f64 * dx / width).powi(2)).exp())
        .collect();
    let mut density = vec![0f64; cells + 1];
    for (i, &count) in held.iter().enumerate().filter(|(_, &c)| c > 0.0) {
        for j in i.saturating_sub(reach)..=(i + reach).min(cells) {
            density[j] += count * kernel[i.abs_diff(j)];
        }
    }
    let mut right = density.clone();
    for i in (0..cells).rev() {
        right[i] = right[i].max(right[i + 1]);
    }
    let mut left = 0f64;
    let mut best: Option<(f64, usize)> = None;
    for i in 0..=cells {
        left = left.max(density[i]);
        let lower = left.min(right[i]);
        let depth = density[i] / lower;
        if !(lower > 0.0 && depth <= deep) || best.is_some_and(|b| depth >= b.0) {
            continue;
        }
        let below = sorted.partition_point(|&v| v < from + i as f64 * dx);
        if below as f64 >= share * n as f64 && (n - below) as f64 >= share * n as f64 {
            best = Some((depth, below));
        }
    }
    let below = best?.1;
    Some(Clusters {
        low: (below, percentile(&sorted[..below], 0.5)),
        high: (n - below, percentile(&sorted[below..], 0.5)),
    })
}

impl Clusters {
    /// `two groups: 212 values around 2.0 and 428 around 4.5`. The centres
    /// have the decimals that tell them apart, at most one more than the data.
    pub fn sentence(&self, decimals: usize, unit: Option<Unit>, word: Option<&str>) -> String {
        let apart = (self.high.1 - self.low.1) / 20.0;
        let places = if apart > 0.0 {
            (-apart.log10().floor()).max(0.0) as usize
        } else {
            0
        };
        let places = places.min(decimals + 1);
        let centre = |v: f64| {
            let text = format!("{v:.places$}");
            let (sign, digits) = text.strip_prefix('-').map_or(("", &text[..]), |d| ("-", d));
            let text = format!("{sign}{}", group_thousands(digits));
            let text = unit.map_or(text.clone(), |u| u.apply(&text));
            word.map_or(text.clone(), |w| format!("{text} {w}"))
        };
        format!(
            "two groups: {} values around {} and {} around {}",
            count_text(self.low.0),
            centre(self.low.1),
            count_text(self.high.0),
            centre(self.high.1)
        )
    }
}

/// Whether the bins as drawn show two groups: two peaks, at least `apart`
/// bins from each other, and a bin between them under half of the smaller,
/// with [`CLUSTER`] of the values on each side of it. `centres` are the bins
/// of the centres a sentence names, which that bin must part.
pub(super) fn shows_two(counts: &[usize], apart: usize, centres: Option<(usize, usize)>) -> bool {
    let n: usize = counts.iter().sum();
    let enough = |side: &[usize]| side.iter().sum::<usize>() as f64 >= CLUSTER * n as f64;
    (1..counts.len().saturating_sub(1)).any(|j| {
        if centres.is_some_and(|(low, high)| !(low < j && j < high)) {
            return false;
        }
        let (left, right) = (&counts[..j], &counts[j + 1..]);
        let peak = |side: &[usize]| side.iter().copied().max().unwrap_or(0);
        let (a, b) = (peak(left), peak(right));
        // The nearest of equal peaks: a comb is not far apart.
        let from = left.iter().rposition(|&c| c == a).unwrap_or(0);
        let to = j + 1 + right.iter().position(|&c| c == b).unwrap_or(0);
        counts[j] * 2 < a.min(b) && to - from >= apart && enough(left) && enough(right)
    })
}

/// Rows of doubling bins: what each row holds, its bar, count and share.
pub(super) struct Rows {
    pub labels: Vec<String>,
    pub counts: Vec<usize>,
}

impl Rows {
    pub fn new(cuts: &Cuts, values: &[f64], unit: Option<Unit>) -> Rows {
        Rows {
            labels: (0..cuts.count()).map(|i| cuts.label(i, unit)).collect(),
            counts: cuts.counts(values),
        }
    }

    fn tail(&self, i: usize) -> String {
        let n = self.counts.iter().sum();
        format!("{}  {}", count_text(self.counts[i]), share(self.counts[i], n))
    }

    /// The column bars start on and the columns the longest may take, for
    /// labels `label` wide. `None` where the numbers leave a bar no room.
    pub fn room(&self, label: usize, width: usize) -> Option<(usize, usize)> {
        let tail = (0..self.counts.len()).map(|i| str_width(&self.tail(i))).max()?;
        let x = label + 1;
        let cells = width.checked_sub(x + 1 + tail)?;
        (cells >= 4).then_some((x, cells))
    }

    pub fn label_width(&self) -> usize {
        self.labels.iter().map(|l| str_width(l)).max().unwrap_or(0)
    }

    /// Draw from canvas row `top`; a bar of `full` values fills `cells`. In
    /// colour the `lit` rows keep the series hue and the others are calm.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        top: usize,
        (x, cells): (usize, usize),
        full: usize,
        lit: &[bool],
        surface: Surface,
    ) {
        for (i, (label, &count)) in self.labels.iter().zip(&self.counts).enumerate() {
            let row = top + i;
            canvas.text(
                (x - 1).saturating_sub(str_width(label)),
                row,
                label,
                Role::Label,
                None,
            );
            let exact = count as f64 / full.max(1) as f64 * (cells * 8) as f64;
            let eighths = (exact.round() as usize).max(usize::from(count > 0));
            let calm = surface == Surface::Colour && !lit.get(i).copied().unwrap_or(false);
            let role = if calm {
                Role::Paint {
                    fg: Tone::Quiet,
                    bg: Tone::Ground,
                }
            } else {
                Role::Mark
            };
            for k in 0..eighths.div_ceil(8) {
                canvas.put(x + k, row, super::across(eighths - k * 8), role, Some(0));
            }
            let at = x + eighths.div_ceil(8) + usize::from(eighths > 0);
            canvas.text(at, row, &self.tail(i), Role::Subtitle, None);
        }
    }
}
