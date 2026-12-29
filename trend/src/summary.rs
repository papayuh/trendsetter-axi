//! One sentence about the data of a chart, true for every input.
//!
//! Every number is an exact statistic of the values given, rounded only by the
//! formatters (percents, ratios and r by the rules here), and every word
//! follows from a comparison. No data gives an empty string.

use std::cmp::Ordering;

use crate::chart::bar::stat;
use crate::chart::scatter::correlation;
use crate::num::{format_value, group_thousands};
use crate::stats::{band_places, band_value, bands, Level};

pub use crate::stats::Period;

/// The period of evenly spaced values that repeat, or `None`, as the sentence
/// of a line chart and its `--stats` tell it.
pub fn period(values: &[f64]) -> Option<Period> {
    crate::stats::period(values)
}

/// Said of a series that went nowhere.
const NO_TREND: &str = ", with no clear trend";

/// A sentence with the word, at its end, that the series repeats: a clause a
/// narrow card drops whole.
pub(crate) fn repeats(sentence: String, every: &str) -> String {
    if sentence.is_empty() {
        sentence
    } else if sentence.contains(NO_TREND) {
        sentence.replacen(NO_TREND, &format!(" and repeats about every {every}"), 1)
    } else if let Some((name, _)) = sentence.split_once("no clear change") {
        // That it goes round is more than that it went nowhere.
        format!("{}repeats about every {every}", name.replacen(": ", " ", 1))
    } else {
        format!("{sentence}; repeats about every {every}")
    }
}

/// One series: `(x, y)` in x order, finite y only.
pub struct SeriesFacts<'a> {
    pub name: &'a str,
    pub points: &'a [(f64, f64)],
}

/// How the chart writes a value and an x.
pub struct Fmt<'a> {
    pub value: &'a dyn Fn(f64) -> String,
    pub x: &'a dyn Fn(f64) -> String,
    /// The x are years, so one of them is said `in`.
    pub year: bool,
}

impl Fmt<'_> {
    /// `on` a day, `in` a month or a year, else `at`.
    pub(crate) fn before(&self, x: &str) -> &'static str {
        if self.year {
            "in"
        } else {
            preposition(x)
        }
    }
}

fn clean(name: &str) -> String {
    crate::chart::words::without_figure(&name.replace(char::is_control, " ")).to_string()
}

/// How far `other` is from `base`.
enum Change {
    /// `12%`, `4.5%`, `less than 0.1%`
    Percent(String),
    /// `14.2×`: `other` over `base`, from 1000% up.
    Times(String),
}

/// A percent: one decimal below 10, whole from 10.
fn percent_text(p: f64, differs: bool) -> String {
    let one = format!("{p:.1}");
    if one == "0.0" && differs {
        "less than 0.1%".to_string()
    } else if one.parse::<f64>().is_ok_and(|v| v < 10.0) {
        format!("{one}%")
    } else {
        format!("{:.0}%", p.round())
    }
}

/// `None` when a percent would mislead: a base of zero or below, or a
/// negative value.
fn change(base: f64, other: f64) -> Option<Change> {
    if !(base > 0.0 && other >= 0.0) {
        return None;
    }
    let p = (other - base).abs() / base * 100.0;
    if !p.is_finite() {
        return None;
    }
    Some(if other > base && p.round() >= 1000.0 {
        let ratio = other / base;
        if ratio >= 1e6 {
            Change::Times(format!("{}×", crate::num::format_value(ratio)))
        } else {
            let times = format!("{:.1}", ratio);
            Change::Times(format!("{}×", group_thousands(&times)))
        }
    } else {
        Change::Percent(percent_text(p, other != base))
    })
}

/// `fell 89%` or `rose 2 points`, from two figures as they are printed, rounded
/// as the sentence of a line rounds; `rose` or `fell` alone where a percent
/// would mislead.
pub(crate) fn moved(from: &str, to: &str, points: bool) -> String {
    // A word unit follows the number.
    let read = |s: &str| s.split(' ').next().and_then(crate::num::parse_number).map(|n| n.0);
    let (Some(a), Some(b)) = (read(from), read(to)) else {
        return "went".to_string();
    };
    let verb = if b > a { "rose" } else { "fell" };
    match change(a, b) {
        _ if points => format!("{verb} {}", points_apart(a, b)),
        Some(Change::Percent(s) | Change::Times(s)) => format!("{verb} {s}"),
        None => verb.to_string(),
    }
}

/// Whether a change of these values is told in points: they are percents
/// themselves, by their unit or else by their name and range.
pub(crate) fn in_points(name: &str, mut values: impl Iterator<Item = f64>, percent: bool) -> bool {
    let name = name.trim().to_lowercase();
    let named = ["pct", "percent", "_rate"].iter().any(|end| name.ends_with(end));
    percent || (named && !computed(&name) && values.all(|v| (0.0..=100.0).contains(&v)))
}

/// The number a reader finds in the text of `v`, so that a difference told
/// beside two numbers is theirs.
pub(crate) fn printed(v: f64, value: &dyn Fn(f64) -> String) -> f64 {
    let text = value(v).replace('−', "-").replace(',', "");
    let Some(from) = text.find(|c: char| c.is_ascii_digit()) else {
        return v;
    };
    let sign = if text[..from].contains('-') { -1.0 } else { 1.0 };
    let digits = &text[from..];
    let mut end = 0;
    let bytes = digits.as_bytes();
    while end < bytes.len() {
        let exponent = bytes[end] == b'e'
            && bytes.get(end + 1).is_some_and(|&c| c == b'-' || c.is_ascii_digit());
        if !(bytes[end].is_ascii_digit() || bytes[end] == b'.' || exponent) {
            break;
        }
        end += 1 + usize::from(exponent);
    }
    let scale = match digits[end..].chars().next() {
        Some('k') => 1e3,
        Some('M') => 1e6,
        Some('B') => 1e9,
        Some('T') => 1e12,
        _ => 1.0,
    };
    match digits[..end].parse::<f64>() {
        Ok(number) if scale == 1.0 => sign * number,
        // Without the dust of the scaling.
        Ok(number) => sign * format!("{:.6e}", number * scale).parse().unwrap_or(v),
        Err(_) => v,
    }
}

/// `1.97 points`, between two percents.
fn points_apart(a: f64, b: f64) -> String {
    let text = format_value(crate::stats::difference(a, b).abs());
    let s = if text == "1" { "" } else { "s" };
    format!("{text} point{s}")
}

/// [`in_points`] for series written by `value`.
fn told_in_points(series: &[&SeriesFacts], value: &dyn Fn(f64) -> String) -> bool {
    series.iter().all(|s| {
        let percent = s.points.first().is_some_and(|p| value(p.1).ends_with('%'));
        in_points(s.name, s.points.iter().map(|p| p.1), percent)
    })
}

/// The correctly carried sum (Shewchuk's partials), so that cancelling values
/// do not invent a difference.
fn exact_sum(values: impl Iterator<Item = f64>) -> f64 {
    let mut partials: Vec<f64> = Vec::new();
    for mut x in values {
        let mut kept = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let high = x + y;
            let low = y - (high - x);
            if low != 0.0 {
                partials[kept] = low;
                kept += 1;
            }
            x = high;
        }
        partials.truncate(kept);
        partials.push(x);
    }
    partials.iter().sum()
}

/// A factor that keeps sums of huge values finite.
fn shrink(values: impl Iterator<Item = f64>) -> f64 {
    if values.fold(0.0f64, |m, v| m.max(v.abs())) > 1e290 {
        2f64.powi(-100)
    } else {
        1.0
    }
}

fn mean(values: &[f64]) -> f64 {
    let k = shrink(values.iter().copied());
    exact_sum(values.iter().map(|v| v * k)) / values.len() as f64 / k
}

/// Compare two computed means. They are equal when they agree to the 15
/// digits an f64 is sure to keep: the mean of 0.1 and 0.2 is 0.15.
fn compare_means(a: f64, b: f64) -> Ordering {
    if a == b || format!("{a:.14e}") == format!("{b:.14e}") {
        Ordering::Equal
    } else {
        a.total_cmp(&b)
    }
}

/// With a real minus sign, as a sentence writes it.
fn minus(number: &str) -> String {
    number.replace('-', "−")
}

/// A mark drawn on the chart: its x and its label. One with no label marks a
/// value the chart does not show a name for: the sentence has to give it.
pub type Stated<'a> = (f64, &'a str);

/// Whether a mark at `x` already says that the value there is a peak or a low.
fn is_stated(marks: &[Stated], x: f64, value: &str) -> bool {
    marks.iter().filter(|m| m.0 == x).any(|m| {
        ["max", "min", "last", "peak", "high", "low"].iter().any(|word| {
            let said = format!("{word} {value}");
            let label = minus(m.1);
            // The whole value: `peak 5` is not said by `peak 50`.
            label.match_indices(&said).any(|(at, _)| {
                // Nor `low 5` by `below 5`.
                if at > 0 && !label[..at].ends_with(' ') {
                    return false;
                }
                let rest = &label[at + said.len()..];
                rest.is_empty() || rest.starts_with(' ') || rest.starts_with(", ")
            })
        })
    })
}

/// Whether the change from the first value to the last is half of the range or
/// more.
fn went_somewhere(points: &[(f64, f64)]) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return false;
    };
    let start = (f64::INFINITY, f64::NEG_INFINITY);
    let (low, high) = points
        .iter()
        .fold(start, |r, p| (r.0.min(p.1), r.1.max(p.1)));
    // Halved, so that the spread of huge values stays finite.
    (last.1 / 2.0 - first.1 / 2.0).abs() >= (high / 2.0 - low / 2.0) * 0.5
}

/// The means of the values before place `k` and from it on: the two levels of a
/// [`crate::stats::step`].
pub(crate) fn level_means(values: &[f64], k: usize) -> (f64, f64) {
    (mean(&values[..k]), mean(&values[k..]))
}

/// `23%`: how far the mean `after` is from the mean `before`, as a part of it.
/// `None` unless both are positive.
pub(crate) fn level_percent(before: f64, after: f64) -> Option<String> {
    let p = (after - before).abs() / before * 100.0;
    (before > 0.0 && after > 0.0 && p.is_finite()).then(|| percent_text(p, after != before))
}

/// One lasting step as the sentence tells it.
pub(crate) struct Told {
    pub up: bool,
    /// `188.6 KB`, without a sign.
    pub size: String,
    /// The neighbouring values on each side.
    pub from: String,
    pub to: String,
    pub when: String,
}

/// `name jumped 188.6 KB on Nov 5 and fell 143.3 KB on Nov 26; ends at 501.2`:
/// a series by its lasting steps. A lone step says from what to what.
pub(crate) fn stepped(name: &str, steps: &[Told], last: &str) -> String {
    let clauses: Vec<String> = steps
        .iter()
        .map(|s| {
            let verb = if s.up { "jumped" } else { "fell" };
            format!("{verb} {} {} {}", s.size, preposition(&s.when), s.when)
        })
        .collect();
    let mut said = match clauses.split_last() {
        Some((end, rest)) if !rest.is_empty() => format!("{} and {end}", rest.join(", ")),
        _ => clauses.join(""),
    };
    if let [one] = steps {
        said += &format!(", from {} to {}", minus(&one.from), minus(&one.to));
    }
    let said = format!("{said}; ends at {}", minus(last));
    match clean(name) {
        n if n.is_empty() => said,
        n => format!("{n} {said}"),
    }
}

/// The points under which a low is told with the value before it.
const SHORT_SERIES: usize = 30;

fn one_series(series: &SeriesFacts, said: &str, fmt: &Fmt, marks: &[Stated], log: bool) -> String {
    let points = series.points;
    let (Some(&(x0, first)), Some(&(_, last))) = (points.first(), points.last()) else {
        return String::new();
    };
    let name = said.to_string();
    let lead = |rest: String| {
        if name.is_empty() {
            rest
        } else {
            format!("{name} {rest}")
        }
    };
    let value = fmt.value;
    if points.len() == 1 {
        let x = (fmt.x)(x0);
        let rest = format!("one value, {} {} {x}", value(first), fmt.before(&x));
        return if name.is_empty() {
            rest
        } else {
            format!("{name}: {rest}")
        };
    }
    // The first of equal extremes.
    let (mut low, mut high) = (points[0], points[0]);
    for &p in points {
        if p.1 < low.1 {
            low = p;
        }
        if p.1 > high.1 {
            high = p;
        }
    }
    if low.1 == high.1 {
        return lead(format!("is flat at {}", value(first))).replacen("is flat", "flat", usize::from(name.is_empty()));
    }
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let noisy = crate::stats::noisy_on(&values, values.iter().copied(), log);
    if let Some(there) = there_and_back(points, low, high, fmt).filter(|_| !noisy) {
        return lead(there);
    }
    let went = went_somewhere(points);
    let placed = |p: (f64, f64)| placed(points, p, fmt, marks);
    let before_low = points
        .iter()
        .position(|p| *p == low)
        .filter(|&k| k > 0 && points.len() < SHORT_SERIES && points[k - 1].1 != high.1)
        // Once reached, and from a value the sentence has not said already.
        .filter(|&k| times_at(points, low.1) == 1 && points[k - 1].1 != first)
        // Only a fall that is much of the whole range and of the value left.
        .filter(|&k| {
            let fall = points[k - 1].1 - low.1;
            fall >= (high.1 - low.1) * 0.5 && fall >= points[k - 1].1.abs() * 0.2
        })
        .map(|k| points[k - 1].1);
    let placed = |p: (f64, f64)| {
        let said = placed(p)?;
        Some(match before_low.filter(|_| p == low) {
            Some(before) => format!("{said} (down from {})", value(before)),
            None => said,
        })
    };
    let tied = times_at(points, low.1) > 1 || times_at(points, high.1) > 1;
    if !went || noisy {
        if let Some(two) = two_levels(points, fmt) {
            return lead(two);
        }
        let ends = format!("ranged from {} to {}", value(low.1), value(high.1));
        let level = if noisy { crate::stats::level(&values, log) } else { None };
        let out = match (level, placed(low), placed(high)) {
            // One value among many is no end to speak of: the level is, and a
            // change of it comes first.
            (Some(Level::Step(k)), ..) => {
                let (before, after) = level_means(&values, k);
                format!("averages {} before {} and {} from then on", value(before), (fmt.x)(points[k].0), value(after))
            }
            // No one change, but the ends lie at different levels.
            (Some(Level::Drift(k)), ..) => {
                let n = values.len();
                let (before, after) = (mean(&values[..k]), mean(&values[n - k..]));
                format!(
                    "averages {} up to {} and {} from {} on",
                    value(before),
                    (fmt.x)(points[k - 1].0),
                    value(after),
                    (fmt.x)(points[n - k].0)
                )
            }
            _ if trendless(&values) => format!("{ends}, with no clear trend"),
            // Read in order, "from ... to" must not run back in time.
            (_, Some(l), Some(h)) if !tied && low.0 <= high.0 => format!("ranged from {l} to {h}"),
            (_, Some(l), Some(h)) if !tied => format!("peaked at {h}, with a low of {l}"),
            _ => ends,
        };
        return lead(out);
    }
    // It went somewhere, so the two ends differ.
    let verb = if last > first { "rose" } else { "fell" };
    let by = match change(first, last) {
        _ if told_in_points(&[series], value) => format!(" {}", points_apart(printed(first, value), printed(last, value))),
        Some(Change::Percent(s) | Change::Times(s)) => format!(" {s}"),
        None => String::new(),
    };
    let head = format!("{verb}{by} from {} to {}", value(first), value(last));
    // An extreme that is an end has been said, though not when it was.
    let owed = |p: (f64, f64)| marks.iter().any(|m| m.0 == p.0 && m.1.is_empty());
    let peaked = (high.1 > first && high.1 > last) || owed(high);
    let dipped = (low.1 < first && low.1 < last) || owed(low);
    let held = |p: (f64, f64), told: bool| placed(p).filter(|_| told);
    match (held(high, peaked), held(low, dipped)) {
        (Some(h), Some(l)) => format!("{}; it peaked at {h}, with a low of {l}", lead(head)),
        (Some(h), None) => format!("{}; it peaked at {h}", lead(head)),
        (None, Some(l)) => format!("{}; its low was {l}", lead(head)),
        (None, None) => lead(head),
    }
}

/// The fewest values of which it is said that they have no trend, and how far
/// from even the pairs that rise and the pairs that fall may be.
const TREND_POINTS: usize = 8;
const TRENDLESS: f64 = 0.25;

/// Whether later values are about as often under earlier ones as over them:
/// Kendall's tau near zero. Of a long series every so many values are taken.
fn trendless(values: &[f64]) -> bool {
    let some: Vec<f64> = values.iter().copied().step_by(values.len().div_ceil(400)).collect();
    let n = some.len();
    let mut score = 0i64;
    for (i, a) in some.iter().enumerate() {
        score += some[i + 1..].iter().map(|b| i64::from(b > a) - i64::from(b < a)).sum::<i64>();
    }
    n >= TREND_POINTS && (score as f64).abs() < TRENDLESS * (n * (n - 1) / 2) as f64
}

/// `is 40 in 78 of 120 values and 0 in the rest`: a series of two values that goes
/// from one to the other more than once.
fn two_levels(points: &[(f64, f64)], fmt: &Fmt) -> Option<String> {
    let a = points.first()?.1;
    let b = points.iter().find(|p| p.1 != a)?.1;
    let changes = points.windows(2).filter(|w| w[0].1 != w[1].1).count();
    if points.len() < TREND_POINTS || changes < 3 || points.iter().any(|p| p.1 != a && p.1 != b) {
        return None;
    }
    let (often, other) = if 2 * times_at(points, a) >= points.len() { (a, b) } else { (b, a) };
    let count = |k: usize| group_thousands(&k.to_string());
    Some(format!(
        "is {} in {} of {} values and {} in the rest",
        (fmt.value)(often),
        count(times_at(points, often)),
        count(points.len()),
        (fmt.value)(other)
    ))
}

/// How much of the range the way there and the way back must each be.
const BACK: f64 = 0.15;

/// `rose from 66 to 205 in 2022, then fell to 185`: a series that turned once,
/// at its lone high or low inside. One that comes back all the way or more, or
/// only by next to nothing, is told by its ends and extremes.
fn there_and_back(points: &[(f64, f64)], low: (f64, f64), high: (f64, f64), fmt: &Fmt) -> Option<String> {
    let (first, last) = (points[0].1, points[points.len() - 1].1);
    let range = high.1 - low.1;
    let tops = high.1 > first.max(last);
    let dips = low.1 < first.min(last);
    let (turn, there, back) = match (tops, dips) {
        (true, false) => (high, "rose", "fell"),
        (false, true) => (low, "fell", "rose"),
        _ => return None,
    };
    let far = |end: f64| (turn.1 - end).abs() >= BACK * range;
    if points.len() < 4 || !range.is_finite() || times_at(points, turn.1) > 1 || !far(first) || !far(last) {
        return None;
    }
    let x = (fmt.x)(turn.0);
    let value = fmt.value;
    Some(format!(
        "{there} from {} to {} {} {x}, then {back} to {}",
        value(first),
        value(turn.1),
        fmt.before(&x),
        value(last)
    ))
}

/// How many points hold the value `v`.
pub(crate) fn times_at(points: &[(f64, f64)], v: f64) -> usize {
    points.iter().filter(|p| p.1 == v).count()
}

/// `83.3 (3 times)`: a value that `k` points hold.
pub(crate) fn times(value: &str, k: usize) -> String {
    format!("{value} ({} times)", group_thousands(&k.to_string()))
}

/// The least a fall or rise covers of the range to be the story of a series,
/// the most of it that may be taken back on the way, and the least of it that
/// the move after it undoes to be told too.
const SWING_SHARE: f64 = 0.6;
const SWING_SETBACK: f64 = 0.4;
const UNDOES: f64 = 1.0 / 3.0;
/// The sides of the plot, as a part of its x range, where neither end of that
/// move may lie: from there it is the change from the first value or to the
/// last.
const SWING_SIDE: f64 = 20.0;

/// The least a series has to move from one turn to the next, as a part of its
/// whole range, for a turn to be a major one.
const TURN_SHARE: f64 = 0.25;
/// The most turns a sentence names, and the fewest values a path is told of.
const MOST_TURNS: usize = 5;
const TURN_POINTS: usize = 24;

/// The major turns of a series, as places among its values in order: each at
/// least [`TURN_SHARE`] of the range from the one kept before it, the first
/// value being the first of those (the zigzag rule). The furthest value reached
/// after the last turn is one too where it is the highest or lowest of all and
/// not the last. Past [`MOST_TURNS`] the two ends of the smallest swing go
/// first, but never the highest or lowest value; past twice as many those two
/// alone are left. The flag says that some went.
pub(crate) fn turns(values: &[f64]) -> (Vec<usize>, bool) {
    let n = values.len();
    let (low, high) = crate::stats::range(values.iter().copied());
    let least = (high / 2.0 - low / 2.0) * 2.0 * TURN_SHARE;
    let mut found: Vec<usize> = Vec::new();
    if n < TURN_POINTS || !(least > 0.0 && least.is_finite()) {
        return (found, false);
    }
    // The way the series is going and the furthest it has been that way.
    let (mut way, mut far) = (0.0, 0);
    for i in 1..n {
        if way == 0.0 {
            if (values[i] - values[0]).abs() >= least {
                (way, far) = ((values[i] - values[0]).signum(), i);
            }
        } else if (values[i] - values[far]) * way > 0.0 {
            far = i;
        } else if (values[far] - values[i]) * way >= least {
            found.push(far);
            (way, far) = (-way, i);
        }
    }
    let extreme = values.get(far).is_some_and(|&v| v == low || v == high);
    if !found.is_empty() && far + 1 < n && extreme && values[far] != values[n - 1] {
        found.push(far);
    }
    let cut = found.len() > MOST_TURNS;
    // The highest and the lowest value are never the ones to go.
    let ends: Vec<usize> = [low, high]
        .iter()
        .filter_map(|end| found.iter().copied().find(|&k| values[k] == *end))
        .collect();
    if found.len() > 2 * MOST_TURNS {
        // Most of the turns would go: those left would be any five of many.
        found.retain(|k| ends.contains(k));
    }
    while found.len() > MOST_TURNS {
        let size = |k: usize| {
            let next = found.get(k + 1).copied().unwrap_or(n - 1);
            (values[next] - values[found[k]]).abs()
        };
        let open = |k: usize| found[k..(k + 2).min(found.len())].iter().all(|i| !ends.contains(i));
        // The first of equal swings.
        let Some(k) = (0..found.len()).filter(|&k| open(k)).reduce(|k, i| if size(i) < size(k) { i } else { k }) else {
            break;
        };
        found.drain(k..(k + 2).min(found.len()));
    }
    let (low, high) = crate::stats::range(values.iter().copied());
    let least = (high / 2.0 - low / 2.0) * 2.0 * TURN_SHARE;
    let alone = |k: usize| {
        let off = |j: usize| (values[j] - values[k]).abs() >= least;
        k > 0 && k + 1 < n && off(k - 1) && off(k + 1)
    };
    if found.iter().any(|&k| alone(k)) {
        found.clear();
    }
    (found, cut)
}

/// The path of a series in time order, from its first value through each of the
/// [`turns`] to its end: `fell from 2.25 in Dec 2016 to 1.77 in Apr 2020, rose to
/// 5.01 in Jun 2022 and ended at 3.32`. Every number is one value of the series.
pub(crate) fn path(
    points: &[(f64, f64)],
    turned: &[usize],
    fmt: &Fmt,
    word: Option<&str>,
) -> String {
    let value = |k: usize| minus(&(fmt.value)(points[k].1));
    let dated = |k: usize| {
        let x = (fmt.x)(points[k].0);
        format!("{} {} {x}", value(k), fmt.before(&x))
    };
    let verb = |a: usize, b: usize| if points[b].1 > points[a].1 { "rose" } else { "fell" };
    let last = points.len() - 1;
    let word = word.map_or(String::new(), |w| format!(" {w}"));
    let Some((&first, more)) = turned.split_first() else {
        return match value(0) == value(last) {
            true => format!("began and ended at {}{word}", value(0)),
            false => format!("{} from {} to {}{word}", verb(0, last), dated(0), value(last)),
        };
    };
    let mut out = format!("{} from {} to {}", verb(0, first), dated(0), dated(first));
    let mut from = first;
    for &k in more {
        out += &format!(", {} to {}", verb(from, k), dated(k));
        from = k;
    }
    format!("{out} and ended at {}{word}", value(last))
}

/// `V on X` for the point `p`, or nothing for what a mark says. A value that
/// several points hold says how many, and that X is the first.
fn placed(points: &[(f64, f64)], p: (f64, f64), fmt: &Fmt, marks: &[Stated]) -> Option<String> {
    let v = (fmt.value)(p.1);
    (!is_stated(marks, p.0, &v)).then(|| {
        let x = (fmt.x)(p.0);
        match times_at(points, p.1) {
            1 => format!("{v} {} {x}", fmt.before(&x)),
            k => format!("{}, first {} {x}", times(&v, k), fmt.before(&x)),
        }
    })
}

/// `from X to Y`, two x as a sentence writes them; where both are times of one
/// day the day is said once: `from 01:13 to 02:18 on Dec 23`.
pub(crate) fn from_to(from: &str, to: &str) -> String {
    let timed = |x: &str| {
        let (day, clock) = x.rsplit_once(", ")?;
        let clocked = clock.contains(':') && clock.starts_with(|c: char| c.is_ascii_digit());
        clocked.then(|| (day.to_string(), clock.to_string()))
    };
    match (timed(from), timed(to)) {
        (Some(a), Some(b)) if a.0 == b.0 => format!("from {} to {} on {}", a.1, b.1, a.0),
        _ => format!("from {from} to {to}"),
    }
}

/// The sentence of a lone series of which the stretch `[a, b)` stands at
/// another level than the rest ([`crate::stats::stretch`]): the two means and
/// from when to when, then the highest value, called a peak where the chart
/// marks it as one. A high inside the stretch has been said by its level: a
/// marked lone low is told in its place.
pub(crate) fn stretched(
    series: &SeriesFacts,
    name: &str,
    (a, b): (usize, usize),
    fmt: &Fmt,
    marks: &[Stated],
) -> String {
    let points = series.points;
    let sum = |part: &[(f64, f64)]| part.iter().map(|p| p.1).sum::<f64>();
    let held = sum(&points[a..b]);
    let inside = held / (b - a) as f64;
    let outside = (sum(points) - held) / (points.len() - (b - a)) as f64;
    let before = sum(&points[..a]) / a as f64;
    let after = sum(&points[b..]) / (points.len() - b) as f64;
    // One figure for both only where they are about one level.
    let around = if (after - before).abs() <= before.abs().max(after.abs()) / 10.0 {
        format!("{} before and after", (fmt.value)(outside))
    } else {
        format!("{} before, {} after", (fmt.value)(before), (fmt.value)(after))
    };
    let lead = format!(
        "averages {} {} and {around}",
        (fmt.value)(inside),
        from_to(&(fmt.x)(points[a].0), &(fmt.x)(points[b - 1].0)),
    );
    let lead = if name.is_empty() { lead } else { format!("{name} {lead}") };
    // The first of equal extremes.
    let (mut low, mut high) = (0, 0);
    for (i, p) in points.iter().enumerate() {
        if p.1 < points[low].1 {
            low = i;
        }
        if p.1 > points[high].1 {
            high = i;
        }
    }
    let marked = |i: usize, word: &str| {
        marks.iter().any(|m| m.0 == points[i].0 && m.1.starts_with(word))
    };
    let dip = (a..b).contains(&high) && marked(low, "low ");
    let (word, i) = match dip {
        true => ("low", low),
        false if marked(high, "peak ") => ("peak", high),
        false => ("high", high),
    };
    // Told though a mark says it too.
    placed(points, points[i], fmt, &[])
        .map_or(lead.clone(), |said| format!("{lead}; {word} {said}"))
}

/// `value rose 58%, from 101.9 to 160.9; high 163.7 on Jun 18, low 97.6 on Feb
/// 18`: the first and the last value of a lone series, then the ends between
/// them. `None` for two points, whose ends are all there is, and for a change
/// too small to print.
pub(crate) fn went(series: &SeriesFacts, name: &str, fmt: &Fmt) -> Option<String> {
    let points = series.points;
    let (first, last) = (points.first()?, points.last()?);
    let value = |v: f64| minus(&(fmt.value)(v));
    if points.len() < 3 || value(first.1) == value(last.1) {
        return None;
    }
    let verb = if last.1 > first.1 { "rose" } else { "fell" };
    let by = match change(first.1, last.1) {
        _ if told_in_points(&[series], fmt.value) => {
            format!(" {},", points_apart(printed(first.1, fmt.value), printed(last.1, fmt.value)))
        }
        Some(Change::Percent(by)) => format!(" {by},"),
        Some(Change::Times(by)) => format!(" to {by} its start,"),
        None => String::new(),
    };
    let name = if name.is_empty() { String::new() } else { format!("{name} ") };
    let mut said = format!("{name}{verb}{by} from {} to {}", value(first.1), value(last.1));
    let end = |sign: f64| points.iter().copied().reduce(|a, b| if sign * b.1 > sign * a.1 { b } else { a });
    let ends = [("high", end(1.0)?), ("low", end(-1.0)?)].into_iter().filter(|(_, p)| p.1 != first.1 && p.1 != last.1);
    let ends: Vec<String> = ends
        .map(|(which, p)| {
            let x = (fmt.x)(p.0);
            format!("{which} {} {} {x}", value(p.1), fmt.before(&x))
        })
        .collect();
    if !ends.is_empty() {
        said += &format!("; {}", ends.join(", "));
    }
    Some(said)
}

/// The story of a lone series with no change of level and no drift, whose
/// largest fall or rise from one value to a later one is most of its range and
/// lies inside the plot: `a fell 79% from 9 in X to 2 in Y, then rose to 7 by
/// Z; ends at 5`. Every number is one value of the series. `None` where noise
/// would tell the same: the values around the two ends do not lie half as far
/// apart.
pub(crate) fn swung(series: &SeriesFacts, name: &str, fmt: &Fmt, log: bool) -> Option<String> {
    let points = series.points;
    let n = points.len();
    if n < crate::stats::SWING_POINTS {
        return None;
    }
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let (low, high) = crate::stats::range(values.iter().copied());
    let size = |(i, j): (usize, usize)| (values[j] - values[i]).abs();
    let found = [1.0, -1.0]
        .into_iter()
        .filter_map(|sign| Some((sign, crate::stats::swing(points, sign)?)));
    // The larger of the two, of equal ones the earlier.
    let (sign, (i, j)) = found.reduce(|a, b| {
        let (first, second) = (size(a.1), size(b.1));
        if second > first || (second == first && b.1 .0 < a.1 .0) {
            b
        } else {
            a
        }
    })?;
    let most = size((i, j));
    if !(most.is_finite() && most >= SWING_SHARE * (high - low)) {
        return None;
    }
    let (first_x, last_x) = (points[0].0, points[n - 1].0);
    let side = (last_x - first_x) / SWING_SIDE;
    let inside = |k: usize| points[k].0 - first_x >= side && last_x - points[k].0 >= side;
    let setback = crate::stats::swing(&points[i..=j], -sign).map_or(0.0, |(a, b)| size((i + a, i + b)));
    let window = (n / 12).max(5);
    let around = |k: usize| {
        let from = k.saturating_sub(window / 2).min(n - window);
        mean(&values[from..from + window])
    };
    let seen = sign * (around(j) - around(i)) >= 0.5 * most;
    let noisy = crate::stats::noisy_on(&values, values.iter().copied(), log);
    let level = noisy && crate::stats::level(&values, log).is_some();
    if !(inside(i) && inside(j) && setback <= SWING_SETBACK * most && seen) || level {
        return None;
    }
    let value = |k: usize| minus(&(fmt.value)(values[k]));
    let x = |k: usize| (fmt.x)(points[k].0);
    let dated = |k: usize| {
        let x = x(k);
        format!("{} {} {x}", value(k), fmt.before(&x))
    };
    let verb = |sign: f64| if sign > 0.0 { "rose" } else { "fell" };
    let by = match change(values[i], values[j]) {
        _ if told_in_points(&[series], fmt.value) => {
            let of = |k: usize| printed(values[k], fmt.value);
            format!(" {}", points_apart(of(i), of(j)))
        }
        // Never `100%` of a fall that stops short of nothing.
        Some(Change::Percent(s)) if s == "100%" && sign < 0.0 && values[j] != 0.0 => String::new(),
        Some(Change::Percent(s) | Change::Times(s)) => format!(" {s}"),
        None => String::new(),
    };
    let mut out = format!("{}{by} from {} to {}", verb(sign), dated(i), dated(j));
    let mut told = j;
    if let Some((a, b)) = crate::stats::swing(&points[j..], -sign) {
        let (a, b) = (j + a, j + b);
        if size((a, b)) >= UNDOES * most && values[a] == values[j] {
            out += &format!(", then {} to {} by {}", verb(-sign), value(b), x(b));
            told = b;
        }
    }
    if told != n - 1 {
        out += &format!("; ends at {}", value(n - 1));
    }
    Some(if name.is_empty() { out } else { format!("{name} {out}") })
}

/// [`preposition`], where a day keeps its `on` when a time of day follows it:
/// `on Mar 4, 04:00`.
pub(crate) fn on_day(x: &str) -> &'static str {
    let day = x.split_once(", ").is_some_and(|(day, _)| preposition(day) == "on");
    if day {
        "on"
    } else {
        preposition(x)
    }
}

/// What goes before an x: `on` a day, `in` a month, else `at`.
fn preposition(x: &str) -> &'static str {
    const MONTHS: &str = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec";
    let mut words = x.split_whitespace();
    // A season, `2020/21`, or a quarter is a period.
    let span = |w: &str| {
        let digits = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
        w.split_once(['/', '-']).is_some_and(|(a, b)| digits(a, 4) && digits(b, 2))
            || w.strip_prefix('Q').is_some_and(|q| digits(q, 1))
    };
    if x.split_whitespace().next().is_some_and(span) {
        return "in";
    }
    let month = words.next().is_some_and(|w| w.len() == 3 && MONTHS.contains(w));
    match words.next() {
        None if month => "in",
        Some(next) if month && !x.contains(':') => {
            if next.trim_end_matches(',').len() == 4 {
                "in"
            } else {
                "on"
            }
        }
        _ => "at",
    }
}

/// `; peak V (name) at X`: the highest value of the series compared, the
/// earliest of equal ones. Nothing when its series is one of those whose end
/// has just been said (`told`) and prints the same, or when all values are one.
fn overall_peak(
    series: &[SeriesFacts],
    compared: &[(usize, f64)],
    told: &[usize],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
    marks: &[Stated],
) -> String {
    let points = || {
        compared.iter().flat_map(|&(i, _)| {
            series[i].points.iter().map(move |&(x, y)| (x, y, i))
        })
    };
    let peak = points().reduce(|best, p| {
        if p.1 > best.1 || (p.1 == best.1 && p.0 < best.0) {
            p
        } else {
            best
        }
    });
    match peak {
        Some((x, y, i))
            if !(told.contains(&i)
                && series[i]
                    .points
                    .last()
                    .is_some_and(|p| (fmt.value)(p.1) == (fmt.value)(y)))
                && points().any(|p| p.1 < y)
                && !is_stated(marks, x, &(fmt.value)(y)) =>
        {
            let v = (fmt.value)(y);
            match points().filter(|p| p.1 == y).count() {
                1 => {
                    let x = (fmt.x)(x);
                    format!("; peak {v} ({}) {} {x}", name(i), fmt.before(&x))
                }
                k => format!("; peak {} ({})", times(&v, k), name(i)),
            }
        }
        _ => String::new(),
    }
}

/// The series compared whose change from its first value to its last is at
/// least twice the next largest, in size, and which itself went somewhere: the
/// ends of one that is noise around a level differ by chance.
fn mover(series: &[SeriesFacts], compared: &[(usize, f64)]) -> Option<usize> {
    let mut changes: Vec<(usize, f64)> = compared
        .iter()
        .filter_map(|&(i, last)| {
            let points = series[i].points;
            // Halved, so that the change of huge values stays finite.
            (points.len() > 1).then(|| (i, (last / 2.0 - points[0].1 / 2.0).abs()))
        })
        .collect();
    changes.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (&(i, most), &(_, next)) = (changes.first()?, changes.get(1)?);
    // How many times its first value a series ends at, as a distance: where
    // another moved further by that measure, "most" would be true of amounts
    // and false of growth, and a reader cannot tell which is meant.
    let factor = |k: usize| {
        let points = series[k].points;
        let (first, last) = (points.first()?.1, points.last()?.1);
        (first > 0.0 && last > 0.0).then(|| (last / first).ln().abs())
    };
    let outgrown = factor(i).is_some_and(|own| {
        compared.iter().any(|&(k, _)| k != i && factor(k).is_some_and(|other| other > own))
    });
    (most > 0.0 && most / 2.0 >= next && !outgrown && went_somewhere(series[i].points))
        .then_some(i)
}

/// Last words of a series name that say what it is measured in.
const UNIT_WORDS: &str = "c f k degc degf w kw mw v a ma ms s sec secs min mins h hr hrs pct \
    percent ratio b kb mb gb tb bytes bps kbps mbps gbps rps qps rpm hz khz mhz usd eur gbp \
    count n kg g lb km mi m mm cm psi bar db";

/// The unit a series name ends in: `temp_c`, `power (W)`. A name that is one
/// letter and no more (`a`, `b`) is only a name.
pub(crate) fn unit_of(name: &str) -> Option<String> {
    // `bytes / s` is not measured in seconds.
    if computed(name) {
        return None;
    }
    let mut words = name
        .split(['_', ' ', '-', '.', '(', ')'])
        .filter(|t| !t.is_empty())
        .rev();
    let last = words.next()?.to_lowercase();
    let a_name = last.len() == 1 && words.next().is_none();
    (!a_name && UNIT_WORDS.split_whitespace().any(|u| u == last)).then_some(last)
}

/// Whether a name is that of a computed column, `a / b`.
fn computed(name: &str) -> bool {
    [" / ", " * ", " + ", " - "].iter().any(|op| name.contains(op))
}

/// About the longest sentence that reads as one.
const SENTENCE: usize = 150;

/// What two lines of the narrowest card the plugin draws (64 columns) hold.
const TWO_LINES: usize = 118;

/// Where one series went, in the fewest words: `a rose 5% from 1 to 2`, or the
/// span of one that went nowhere or is noisy.
fn brief(series: &SeriesFacts, name: &str, fmt: &Fmt, log: bool) -> String {
    let values: Vec<f64> = series.points.iter().map(|p| p.1).collect();
    let (low, high) = crate::stats::range(values.iter().copied());
    let said = one_series(series, name, fmt, &[], log);
    if values.len() < 2 || low == high {
        said
    } else if !went_somewhere(series.points)
        || crate::stats::noisy_on(&values, values.iter().copied(), log)
    {
        format!(
            "{name} ranged from {} to {}",
            (fmt.value)(low),
            (fmt.value)(high)
        )
    } else {
        said.split("; ").next().unwrap_or_default().to_string()
    }
}

/// Series not known to share a unit: each is told of by itself, never against
/// another.
fn apart(
    series: &[SeriesFacts],
    names: &[String],
    told: &[usize],
    fmt: &Fmt,
    marks: &[Stated],
    log: bool,
) -> String {
    let whole: Vec<String> = told
        .iter()
        .map(|&i| match one_series(&series[i], &names[i], fmt, marks, log) {
            said if said.is_empty() => brief(&series[i], &names[i], fmt, log),
            said => said,
        })
        .collect();
    // What says that a value is held more than once costs no statement.
    let length = |s: &str| {
        let ties = s.match_indices(" times), first ").count();
        s.chars().count().saturating_sub(ties * " (2 times), first".len())
    };
    let joined = whole.join("; ");
    if length(&joined) <= TWO_LINES {
        return joined;
    }
    // Too long for a narrow card, which would cut the last series off: the
    // first thing said of each, then the shortest.
    // A high and a low that a tie keeps apart are one thing said.
    let first = |w: &str| {
        let mut parts = w.split("; ");
        let lead = parts.next().unwrap_or(w);
        match parts.next() {
            Some(low) if low.starts_with("low ") => format!("{lead}; {low}"),
            _ => lead.to_string(),
        }
    };
    let firsts: Vec<String> = whole.iter().map(|w| first(w)).collect();
    let firsts = firsts.join("; ");
    if length(&firsts) <= TWO_LINES {
        return firsts;
    }
    let short: Vec<String> =
        told.iter().map(|&i| brief(&series[i], &names[i], fmt, log)).collect();
    short.join("; ")
}

/// The one event of a chart of several series: a peak of one series far above
/// everything the others did, or else a low far below it.
///
/// For a peak, let `top` be the highest value of all, in series S; `rest` the
/// highest and `floor` the lowest value of the other series; `usual` the median
/// of S, which needs four values. It is an event when `top - rest` and
/// `top - usual` are both at least twice `rest - floor`, and `usual` lies no
/// more than a quarter of `top - rest` above `rest`: S is mostly among the
/// others, so a series that climbed away from them is not one. A low is the
/// mirror of this.
pub(crate) fn event(
    series: &[SeriesFacts],
    told: &[usize],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
    marks: &[Stated],
) -> Option<(usize, String)> {
    let value = fmt.value;
    let found = [1.0, -1.0].into_iter().find_map(|way: f64| {
        // Turned over for a low, and halved so that no difference overflows.
        let key = |v: f64| v * way / 2.0;
        // The first of the furthest values of one series.
        let furthest = |i: usize| {
            series[i]
                .points
                .iter()
                .copied()
                .reduce(|a, b| if key(b.1) > key(a.1) { b } else { a })
        };
        let (s, top) = told
            .iter()
            .filter_map(|&i| Some((i, furthest(i)?)))
            .reduce(|a, b| if key(b.1 .1) > key(a.1 .1) { b } else { a })?;
        let others = || told.iter().copied().filter(|&i| i != s);
        let rest = others()
            .filter_map(furthest)
            .map(|p| p.1)
            .reduce(|a, b| if key(b) > key(a) { b } else { a })?;
        let floor = others()
            .flat_map(|i| series[i].points.iter().map(|p| key(p.1)))
            .fold(f64::INFINITY, f64::min);
        let mut own: Vec<f64> = series[s].points.iter().map(|p| key(p.1)).collect();
        if own.len() < 4 {
            return None;
        }
        own.sort_by(f64::total_cmp);
        let usual = own[(own.len() - 1) / 2] / 2.0 + own[own.len() / 2] / 2.0;
        let (gap, spread) = (key(top.1) - key(rest), key(rest) - floor);
        let stands = gap >= 2.0 * spread
            && key(top.1) - usual >= 2.0 * spread
            && usual - key(rest) <= gap / 4.0
            && value(top.1) != value(rest);
        stands.then_some((way > 0.0, s, top, rest))
    })?;
    let (up, s, top, rest) = found;
    let (went, never, held) = if up {
        ("peaked at", "went above", "stayed at or under")
    } else {
        ("dropped to", "went below", "stayed at or over")
    };
    let v = value(top.1);
    let mut out = format!("{} {went} {v}", name(s));
    let often = times_at(series[s].points, top.1);
    if often > 1 {
        out = format!("{} {went} {}", name(s), times(&v, often));
    }
    if often == 1 && !is_stated(marks, top.0, &v) {
        let x = (fmt.x)(top.0);
        let before = if fmt.year { "in" } else { on_day(&x) };
        out += &format!(" {before} {x}");
    }
    match told {
        &[a, b] => {
            let other = if a == s { b } else { a };
            out += &format!(", {} {held} {}", name(other), value(rest));
        }
        _ => out += &format!(", no other series {never} {}", value(rest)),
    }
    let ends = told.iter().filter_map(|&i| series[i].points.last().map(|p| p.1));
    let (low, high) = crate::stats::range(ends);
    let count = match told.len() {
        2 => "both".to_string(),
        n => {
            const WORDS: [&str; 8] = ["three", "four", "five", "six", "seven", "eight", "nine", "ten"];
            let word = WORDS.get(n - 3).map_or_else(|| n.to_string(), |w| w.to_string());
            format!("all {word}")
        }
    };
    let tail = if value(low) == value(high) {
        format!("; {count} end at {}", value(low))
    } else {
        format!("; {count} end between {} and {}", value(low), value(high))
    };
    if out.chars().count() + tail.chars().count() <= SENTENCE {
        out += &tail;
    }
    Some((s, out))
}

/// What two lines in one unit say where one led and no longer does.
pub(crate) fn lead_closed(series: &[SeriesFacts], name: &dyn Fn(usize) -> String, fmt: &Fmt) -> Option<String> {
    let told: Vec<usize> = (0..series.len()).filter(|&i| !series[i].points.is_empty()).collect();
    let &[a, b] = &told[..] else { return None };
    let points = told_in_points(&[&series[a], &series[b]], fmt.value);
    let size = |v: f64| if points { points_apart(0.0, v) } else { (fmt.value)(v) };
    crate::gaps::closed(series, &told, name, fmt, &size)
}

/// What is said instead of who ends highest, where that is not the story:
/// nothing, where the lines end at different places and each has its value
/// beside it, else where they lie widest apart.
fn end_untold(
    series: &[SeriesFacts],
    ends: &[(usize, f64)],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
) -> Option<String> {
    if ends.len() < 2 {
        return None;
    }
    if crate::gaps::reaching(series, ends).len() < ends.len() {
        return Some(String::new());
    }
    let told: Vec<usize> = ends.iter().map(|e| e.0).collect();
    crate::gaps::widest(series, &told, name, fmt)
}

/// [`lead_closed`], else [`end_untold`], of all the series.
pub(crate) fn apart_told(series: &[SeriesFacts], name: &dyn Fn(usize) -> String, fmt: &Fmt) -> Option<String> {
    let ends: Vec<(usize, f64)> =
        series.iter().enumerate().filter_map(|(i, s)| Some((i, s.points.last()?.1))).collect();
    lead_closed(series, name, fmt).or_else(|| end_untold(series, &ends, name, fmt))
}

/// How the series move, or how their last values compare.
pub fn line(series: &[SeriesFacts], fmt: &Fmt) -> String {
    line_marked(series, fmt, &[], true)
}

/// [`line`] under a chart with `marks`: a peak or low one of them states is
/// not said again. `alike` says that the series are known to share a unit: they
/// are groups of one column, or a unit was given. Two series that are not, and
/// whose names do not end in one unit word, are never compared: a price beside
/// a wage, a count beside a duration. Three columns or more on one axis are
/// taken for one measure of several things, as a table turned on its side is.
pub fn line_marked(series: &[SeriesFacts], fmt: &Fmt, marks: &[Stated], alike: bool) -> String {
    let names: Vec<String> = series.iter().map(|s| clean(s.name)).collect();
    line_judged(series, &names, fmt, marks, alike, false)
}

/// [`line_marked`] under a chart whose scale is a log scale when `log`: noise
/// and changes of level are judged as [`crate::stats::noisy_on`] does.
/// `names` are how the series' names are written; what a name says of its
/// unit is told from the series' own.
pub(crate) fn line_judged(
    series: &[SeriesFacts],
    names: &[String],
    fmt: &Fmt,
    marks: &[Stated],
    alike: bool,
    log: bool,
) -> String {
    let value = |v: f64| minus(&(fmt.value)(v));
    let fmt = &Fmt {
        value: &value,
        x: fmt.x,
        year: fmt.year,
    };
    let flat = |s: &SeriesFacts| s.points.windows(2).all(|w| w[0].1 == w[1].1);
    // A series that never changes is not ranked against ones that do.
    let some_vary = series.iter().any(|s| !flat(s));
    let ends = |all: bool| -> Vec<(usize, f64)> {
        let told = series.iter().enumerate().filter(|(_, s)| all || !(some_vary && flat(s)));
        told.filter_map(|(i, s)| s.points.last().map(|p| (i, p.1))).collect()
    };
    // Of three or more the highest and the lowest are named: of all, then.
    let ends = match ends(false) {
        few if few.len() < 3 => few,
        _ => ends(true),
    };
    let name = |i: usize| match &names[i] {
        n if n.is_empty() => format!("series {}", i + 1),
        n => n.clone(),
    };
    let value = fmt.value;
    // What follows who ends where: the series that moved most, when one did,
    // then the peak, unless it is where a series already told of ends.
    let after = |told: &[usize]| {
        let mut told = told.to_vec();
        let moved = mover(series, &ends).map_or(String::new(), |i| {
            told.push(i);
            let points = series[i].points;
            let (first, last) = (points[0].1, points[points.len() - 1].1);
            let verb = if last > first { "rose" } else { "fell" };
            format!("; {} {verb} most, from {} to {}", name(i), value(first), value(last))
        });
        moved + &overall_peak(series, &ends, &told, &name, fmt, marks)
    };
    let units: Vec<String> = ends.iter().filter_map(|e| unit_of(series[e.0].name)).collect();
    // Values in different units are never ranked.
    if units.windows(2).any(|w| w[0] != w[1]) {
        // Where each ends stands beside its line.
        return if ends.len() == 2 { all_moved(series, &ends, &name, fmt).unwrap_or_default() } else { String::new() };
    }
    let told: Vec<usize> = (0..series.len()).filter(|&i| !series[i].points.is_empty()).collect();
    let word = |&i: &usize| unit_of(series[i].name);
    let one_word = told.first().and_then(word).is_some_and(|first| {
        told.iter().all(|i| word(i).as_ref() == Some(&first))
    });
    if !alike && !one_word && told.len() == 2 {
        return apart(series, names, &told, fmt, marks, log);
    }
    if let Some(said) = lead_closed(series, &name, fmt) {
        return said;
    }
    if told.len() > 1 {
        if let Some((_, said)) = event(series, &told, &name, fmt, marks) {
            return said;
        }
    }
    // Where a series is noisy its last value is one of many, so the series are
    // compared by their means, and none is said to have moved.
    let all = ends.iter().flat_map(|&(i, _)| series[i].points.iter().map(|p| p.1));
    let range = crate::stats::range(all);
    let noise = ends.iter().any(|&(i, _)| {
        let values: Vec<f64> = series[i].points.iter().map(|p| p.1).collect();
        crate::stats::noisy_on(&values, [range.0, range.1].into_iter(), log)
    });
    if noise && ends.len() > 1 {
        let means: Vec<(usize, f64)> = ends
            .iter()
            .map(|&(i, _)| (i, mean(&series[i].points.iter().map(|p| p.1).collect::<Vec<_>>())))
            .collect();
        let by_mean = |a: &&(usize, f64), b: &&(usize, f64)| compare_means(a.1, b.1);
        let (Some(&high), Some(&low)) =
            (means.iter().rev().max_by(by_mean), means.iter().min_by(by_mean))
        else {
            return String::new();
        };
        let peak = overall_peak(series, &ends, &[], &name, fmt, marks);
        if compare_means(high.1, low.1) == Ordering::Equal {
            let who = match means[..] {
                [a, b] => format!("{} and {} both average", name(a.0), name(b.0)),
                _ => format!("all {} series average", means.len()),
            };
            return format!("{who} {}", value(high.1)) + &peak;
        }
        if means.len() > 2 {
            return format!(
                "{} averages highest at {}, {} lowest at {}",
                name(high.0),
                value(high.1),
                name(low.0),
                value(low.1)
            ) + &peak;
        }
        return format!(
            "{} averages higher than {}: {} against {}",
            name(high.0),
            name(low.0),
            value(high.1),
            value(low.1)
        ) + &peak;
    }
    if let Some(said) = all_moved(series, &ends, &name, fmt) {
        return said;
    }
    if let Some(said) = end_untold(series, &ends, &name, fmt) {
        return said;
    }
    match ends[..] {
        [] => String::new(),
        [(i, _)] => one_series(&series[i], &names[i], fmt, marks, log),
        [first, second] => {
            let ((a, va), (b, vb)) = if second.1 > first.1 {
                (second, first)
            } else {
                (first, second)
            };
            if va == vb {
                let both = format!("{} and {} both end at {}", name(a), name(b), value(va));
                return both + &after(&[a, b]);
            }
            // The difference, never a ratio: two series on one axis need not
            // be amounts.
            let points = [&series[a], &series[b]];
            let (high, low) = (printed(va, value), printed(vb, value));
            let how = if told_in_points(&points, value) {
                points_apart(low, high)
            } else {
                value(crate::stats::difference(high, low).abs())
            };
            format!(
                "{} ends {how} above {}: {} against {}",
                name(a),
                name(b),
                value(va),
                value(vb)
            ) + &after(&[a, b])
        }
        _ => {
            let (mut high, mut low) = (ends[0], ends[0]);
            for &e in &ends {
                if e.1 > high.1 {
                    high = e;
                }
                if e.1 < low.1 {
                    low = e;
                }
            }
            if high.1 == low.1 {
                let all = format!("all {} series end at {}", ends.len(), value(high.1));
                let told: Vec<usize> = ends.iter().map(|e| e.0).collect();
                return all + &after(&told);
            }
            format!(
                "{} ends highest at {}, {} lowest at {}",
                name(high.0),
                value(high.1),
                name(low.0),
                value(low.1)
            ) + &after(&[high.0, low.0])
        }
    }
}

/// Where every one of two to six series went somewhere: two each from where to
/// where, more by the way they all went and the one that moved most.
fn all_moved(
    series: &[SeriesFacts],
    ends: &[(usize, f64)],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
) -> Option<String> {
    let value = fmt.value;
    let all = (2..=6).contains(&ends.len()) && ends.len() == series.len();
    if !all || !ends.iter().all(|&(i, _)| series[i].points.len() > 1 && went_somewhere(series[i].points)) {
        return None;
    }
    let first = |i: usize| series[i].points[0].1;
    let ups = ends.iter().filter(|e| e.1 > first(e.0)).count();
    // What prints alike did not move for a reader.
    if ends.iter().any(|e| value(e.1) == value(first(e.0))) {
        return None;
    }
    let verb = |up: bool| if up { "rose" } else { "fell" };
    if let [a, b] = ends[..] {
        let told = |(i, last): (usize, f64), verb: &str| {
            format!("{}{verb} from {} to {}", name(i), value(first(i)), value(last))
        };
        let (up_a, up_b) = (a.1 > first(a.0), b.1 > first(b.0));
        return Some(match up_a == up_b {
            true => format!("{}, {}", told(a, &format!(" {}", verb(up_a))), told(b, "")),
            false => format!("{} while {}", told(a, &format!(" {}", verb(up_a))), told(b, &format!(" {}", verb(up_b)))),
        });
    }
    if ups != 0 && ups != ends.len() {
        return None;
    }
    let (n, verb) = (ends.len(), verb(ups > 0));
    Some(match mover(series, ends) {
        Some(i) => format!(
            "all {n} {verb}, {} most, from {} to {}",
            name(i),
            value(first(i)),
            value(series[i].points[series[i].points.len() - 1].1)
        ),
        None => format!("all {n} {verb}"),
    })
}

/// The means before `at` and from `at` on.
pub fn split(series: &SeriesFacts, at: f64, label: &str, fmt: &Fmt) -> String {
    split_in(series, at, label, fmt, None)
}

/// [`split`] with a word for the unit, which follows the first mean.
pub(crate) fn split_in(series: &SeriesFacts, at: f64, label: &str, fmt: &Fmt, unit: Option<&str>) -> String {
    if series.points.is_empty() {
        return String::new();
    }
    let side = |after: bool| -> Vec<f64> {
        series
            .points
            .iter()
            .filter(|p| (p.0 >= at) == after)
            .map(|p| p.1)
            .collect()
    };
    let (before, after) = (side(false), side(true));
    let label = clean(label);
    if before.is_empty() {
        return format!("no values before {label}");
    }
    if after.is_empty() {
        return format!("no values after {label}");
    }
    let (b, a) = (mean(&before), mean(&after));
    let value = |v: f64| minus(&(fmt.value)(v));
    let word = unit.map(|w| format!(" {w}")).unwrap_or_default();
    let x = (fmt.x)(at);
    let name = if label == x || label.is_empty() { String::new() } else { format!(" ({label})") };
    let (less, more) = if matches!(unit.map(str::to_string).or_else(|| unit_of(series.name)).as_deref(), Some("ms" | "s")) {
        ("less", "more")
    } else {
        ("lower", "higher")
    };
    let how = match compare_means(a, b) {
        _ if value(a) == value(b) => return format!("averaged {}{word} both before and after {x}{name}", value(a)),
        Ordering::Equal => String::new(),
        order => {
            let way = if order == Ordering::Greater { more } else { less };
            // Of the two numbers as they stand in the sentence.
            match change(printed(b, &value), printed(a, &value)) {
                _ if told_in_points(&[series], &value) => {
                    format!("{} {way}", points_apart(printed(b, &value), printed(a, &value)))
                }
                Some(Change::Percent(s)) => format!("{s} {way}"),
                Some(Change::Times(s)) => format!("{s} as much"),
                None => way.to_string(),
            }
        }
    };
    let how = if how.is_empty() { how } else { format!(": {how}") };
    format!("averaged {}{word} before {x}{name} and {} from then on{how}", value(b), value(a))
}

/// The means of two runs of the same thing.
pub fn versus(now: &SeriesFacts, before: &SeriesFacts, fmt: &Fmt) -> String {
    if now.points.is_empty() || before.points.is_empty() {
        return String::new();
    }
    let of = |s: &SeriesFacts| mean(&s.points.iter().map(|p| p.1).collect::<Vec<_>>());
    let (a, b) = (of(now), of(before));
    let name = |s: &SeriesFacts, other: &str| match clean(s.name) {
        n if n.is_empty() => other.to_string(),
        n => n,
    };
    let (n1, n2) = (name(now, "the new run"), name(before, "the old run"));
    let value = |v: f64| minus(&(fmt.value)(v));
    let word = match compare_means(a, b) {
        Ordering::Equal => return format!("{n1} is equal to {n2} on average, {}", value(a)),
        Ordering::Greater => "higher",
        Ordering::Less => "lower",
    };
    let how = match change(b, a) {
        _ if told_in_points(&[now, before], &value) => {
            format!("{} {word} than {n2}", points_apart(printed(b, &value), printed(a, &value)))
        }
        Some(Change::Percent(s)) => format!("{s} {word} than {n2}"),
        Some(Change::Times(s)) => format!("{s} as high as {n2}"),
        None => format!("{word} than {n2}"),
    };
    format!(
        "{n1} is {how} on average: {} against {}",
        value(a),
        value(b)
    )
}

/// The largest bar, and its share or the smallest.
pub fn bars(rows: &[(&str, f64)], fmt: &Fmt) -> String {
    let rows: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1.is_finite()).collect();
    let Some(&start) = rows.first() else {
        return String::new();
    };
    let value = fmt.value;
    if rows.len() == 1 {
        return format!("{}: {}", clean(start.0), value(start.1));
    }
    let (mut top, mut bottom) = (start, start);
    for &r in &rows {
        if r.1 > top.1 {
            top = r;
        }
        if r.1 < bottom.1 {
            bottom = r;
        }
    }
    if top.1 == bottom.1 {
        return format!("every bar is {}", value(top.1));
    }
    if bottom.1 < 0.0 {
        return format!(
            "largest {} at {}, smallest {} at {}",
            clean(top.0),
            value(top.1),
            clean(bottom.0),
            value(bottom.1)
        );
    }
    let (holders, most) = holders(&rows, true);
    let tie = holders.len() > 1;
    let mut out = if tie {
        tied(&holders, rows.len(), "largest", &value(most))
    } else {
        format!("{} is largest at {}", clean(top.0), value(top.1))
    };
    if bottom.1 > 0.0 {
        let k = shrink(rows.iter().map(|r| r.1));
        let total = exact_sum(rows.iter().map(|r| r.1 * k));
        let share = top.1 * k / total * 100.0;
        let each = if tie { "each " } else { "" };
        out.push_str(&format!(", {each}{} of the total", percent_text(share, true)));
    }
    out
}

/// The most bars with one value that are named one by one.
pub(crate) const NAMED: usize = 3;

/// `a and b`, `a, b and c`.
fn and_list(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|n| clean(n)).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// `a and b tie for largest at 5`, or `9 of 23 tie for largest at 5` where
/// there are too many to name.
fn tied(holders: &[&str], of: usize, which: &str, value: &str) -> String {
    format!("{} tie for {which} at {value}", sharers(holders, of))
}

/// Who holds a value several have: `a and b`, or `9 of 23`.
pub(crate) fn sharers(holders: &[&str], of: usize) -> String {
    if holders.len() <= NAMED {
        and_list(holders)
    } else {
        format!(
            "{} of {}",
            group_thousands(&holders.len().to_string()),
            group_thousands(&of.to_string())
        )
    }
}

/// The names that have the largest value, or the smallest, and that value.
pub(crate) fn holders<'a>(rows: &[(&'a str, f64)], largest: bool) -> (Vec<&'a str>, f64) {
    let ends = rows.iter().map(|r| r.1);
    let end = if largest {
        ends.fold(f64::NEG_INFINITY, f64::max)
    } else {
        ends.fold(f64::INFINITY, f64::min)
    };
    (rows.iter().filter(|r| r.1 == end).map(|r| r.0).collect(), end)
}

/// The largest of all rows and, where `low` asks for it, the smallest of those
/// whose period is over. `open` is the name of the one that is not.
struct Extremes {
    top: String,
    low: Option<String>,
    /// Whether either is shared, so that a comma would not keep them apart.
    tie: bool,
}

impl Extremes {
    fn of(
        rows: &[(&str, f64)],
        open: Option<&str>,
        one_top: &dyn Fn(&str, &str) -> String,
        one_low: &dyn Fn(&str, &str) -> String,
        show: &dyn Fn(f64) -> String,
    ) -> Extremes {
        let (top, most) = holders(rows, true);
        let over: Vec<(&str, f64)> = rows.iter().copied().filter(|r| Some(r.0) != open).collect();
        let (low, least) = holders(&over, false);
        let said = |who: &[&str], v: f64, of: usize, which, one: &dyn Fn(&str, &str) -> String| {
            match who {
                [name] => one(&clean(name), &show(v)),
                // Counted among fewer than all the bars: said, so that `9 of
                // 23` and `5 of 22` do not read as a slip.
                _ if who.len() > NAMED && of < rows.len() => format!(
                    "{} of the {} that are over share the {which}, {}",
                    group_thousands(&who.len().to_string()),
                    group_thousands(&of.to_string()),
                    show(v)
                ),
                _ if who.len() > NAMED => format!("{} share the {which}, {}", sharers(who, of), show(v)),
                _ => format!("{} are {which} at {}", sharers(who, of), show(v)),
            }
        };
        // Where every period that is over has the largest value, none is least.
        let low_said = (!low.is_empty() && least < most)
            .then(|| said(&low, least, over.len(), "lowest", one_low));
        Extremes {
            tie: top.len() > 1 || (low_said.is_some() && low.len() > 1),
            top: said(&top, most, rows.len(), "highest", one_top),
            low: low_said,
        }
    }

    fn both(&self) -> String {
        match &self.low {
            Some(low) => format!("{}{} {low}", self.top, if self.tie { ";" } else { "," }),
            None => self.top.clone(),
        }
    }
}

/// The sentence of a row of columns where its usual one would name one of
/// several that are equal, or one whose period is not over as the lowest.
/// `None` where the usual one holds.
pub(crate) fn column_ends(
    rows: &[(&str, f64)],
    open: Option<&str>,
    show: &dyn Fn(f64) -> String,
) -> Option<String> {
    let (top, most) = holders(rows, true);
    let (low, least) = holders(rows, false);
    if most == least || (top.len() == 1 && low.len() == 1 && open.is_none()) {
        return None;
    }
    let ends = Extremes::of(
        rows,
        open,
        &|name, v| crate::chart::words::end_at("highest", name, v),
        // After the highest, or by itself.
        &|name, v| match top.is_empty() {
            true => crate::chart::words::end_at("lowest", name, v),
            false => format!("{name} lowest at {v}"),
        },
        show,
    );
    if least < 0.0 && most > 0.0 {
        let above = rows.iter().filter(|r| r.1 > 0.0).count();
        return Some(format!("{above} of {} above zero; {}", rows.len(), ends.both()));
    }
    Some(ends.both())
}

/// What [`not_over`] ends a sentence with, after the name of the period.
const NOT_OVER: &str = " is not over";

/// A sentence with the word that the latest period is not over.
pub(crate) fn not_over(sentence: String, open: Option<&str>) -> String {
    match open {
        Some(name) if !sentence.is_empty() => format!("{sentence}; {}{NOT_OVER}", clean(name)),
        _ => sentence,
    }
}

/// Whether a clause of a sentence warns of the data instead of describing it:
/// a sentence too long for its card keeps it and loses another.
pub(crate) fn caveat(clause: &str) -> bool {
    // That rows have no value is a warning too ([`crate::chart`]).
    let lost = clause.contains(" of ") && clause.contains(" no value");
    // A country that holds the most of few points on land is not where most are.
    clause.ends_with(NOT_OVER) || lost || clause == "most lie at sea"
}

/// Rows counted per period, every period from the first row to the last: the
/// total, the mean of the periods that are `whole`, the period with the most,
/// and the whole one with the fewest.
pub(crate) fn periods(
    rows: &[(&str, f64)],
    per: &str,
    whole: &[bool],
    when: &dyn Fn(&str) -> String,
) -> String {
    let count = |v: f64| group_thousands(&format!("{v:.0}"));
    let n = rows.len();
    let total: f64 = rows.iter().map(|r| r.1).sum();
    let many = |k: f64, word: &str| {
        let s = if k == 1.0 { "" } else { "s" };
        format!("{} {word}{s}", count(k))
    };
    let mut out = format!("{} in {}", many(total, "row"), many(n as f64, per));
    if n < 2 {
        return out;
    }
    let full: Vec<(&str, f64)> = rows.iter().zip(whole).filter(|r| *r.1).map(|r| *r.0).collect();
    let k = full.len();
    if k > 0 {
        let mean = full.iter().map(|r| r.1).sum::<f64>() / k as f64;
        let mean = if mean < 0.05 {
            "under 0.1".to_string()
        } else {
            let text = format!("{mean:.1}");
            group_thousands(text.strip_suffix(".0").unwrap_or(&text))
        };
        match k {
            _ if k == n => out.push_str(&format!(", {mean} a {per}")),
            1 => out.push_str(&format!(", {mean} in the one whole {per}")),
            _ => out.push_str(&format!(", {mean} a {per} over the {} whole {per}s", count(k as f64))),
        }
    }
    let (top, most) = holders(rows, true);
    if top.len() == n {
        out.push_str(&format!("; every {per} has {}", count(most)));
        return out;
    }
    match top[..] {
        [name] => out.push_str(&format!("; most {} {}", count(most), when(&clean(name)))),
        _ if top.len() <= NAMED => {
            out.push_str(&format!("; {} have the most, {}", and_list(&top), count(most)))
        }
        _ => out.push_str(&format!(
            "; {} of {} {per}s have the most, {}",
            count(top.len() as f64),
            count(n as f64),
            count(most)
        )),
    }
    // A period cut short has few rows for that alone.
    if k < 2 {
        return out;
    }
    let (low, least) = holders(&full, false);
    if least == most {
        return out;
    }
    let low = match low[..] {
        [name] => format!("fewest {} {}", count(least), when(&clean(name))),
        _ if low.len() <= NAMED => format!("{} have the fewest, {}", and_list(&low), count(least)),
        _ => format!("{} have the fewest, {}", many(low.len() as f64, per), count(least)),
    };
    let ends = (whole.first(), whole.last());
    let of = match ends {
        _ if k == n => String::new(),
        (Some(false), Some(false)) => {
            format!(", not counting the first and last {per}s")
        }
        (Some(false), _) => format!(", not counting the first {per}"),
        _ => format!(", not counting the last {per}"),
    };
    format!("{out}; {low}{of}")
}

/// The groups' medians: each of up to four in the order given, else the two
/// that lie furthest apart.
pub fn medians(groups: &[(&str, f64)], fmt: &Fmt) -> String {
    let value = fmt.value;
    let count = group_thousands(&groups.len().to_string());
    if groups.len() <= 4 {
        let mut parts = groups.iter().map(|&(name, m)| (name, value(m)));
        let Some((name, first)) = parts.next() else {
            return String::new();
        };
        let mut out = format!("{name} median {first}");
        for (name, m) in parts {
            out.push_str(&format!(", {name} {m}"));
        }
        return out;
    }
    let low = groups.iter().copied().reduce(|a, b| if b.1 < a.1 { b } else { a });
    let high = groups.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a });
    let (Some(low), Some(high)) = (low, high) else {
        return String::new();
    };
    if value(low.1) == value(high.1) {
        return format!("all {count} medians are {}", value(low.1));
    }
    format!(
        "of {count} medians, {} is highest at {}, {} lowest at {}",
        high.0,
        value(high.1),
        low.0,
        value(low.1)
    )
}

/// A range holding half of the values: `at least half` where more than 55% of
/// them lie in it.
pub fn histogram(values: &[f64], fmt: &Fmt) -> String {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let value = fmt.value;
    let count = group_thousands(&n.to_string());
    match n {
        0 => String::new(),
        1 => format!("one value, {}", value(sorted[0])),
        2 | 3 => format!(
            "{count} values from {} to {}",
            value(sorted[0]),
            value(sorted[n - 1])
        ),
        _ => {
            // Quartiles rounded outwards to values: interpolated ones can
            // hold less than half (2 of 6).
            let low = sorted[(n - 1) / 4];
            let high = sorted[(3 * (n - 1)).div_ceil(4)];
            let inside = sorted.iter().filter(|&&v| v >= low && v <= high).count();
            let least = if inside as f64 > 0.55 * n as f64 {
                "at least "
            } else {
                ""
            };
            format!(
                "{least}half of the values lie between {} and {}",
                value(low),
                value(high)
            )
        }
    }
}

/// Bands of x with fewer points than this say too little to quote.
const BAND_POINTS: usize = 3;
/// A weaker r leaves no ends worth comparing.
const RELATED: f64 = 0.3;

/// `; mean A below X, B above Y`: y in the outermost bands of x that hold
/// enough points, as `--stats` prints them.
fn scatter_ends(points: &[(f64, f64)]) -> String {
    let bands = bands(points);
    let enough = |i: &usize| bands[*i].n >= BAND_POINTS;
    let (Some(low), Some(high)) = (
        (0..bands.len()).find(enough),
        (0..bands.len()).rev().find(enough),
    ) else {
        return String::new();
    };
    if low == high {
        return String::new();
    }
    let places = band_places(&bands);
    // "below" and "above" only where no points lie further out.
    let at = |i: usize, outermost: usize, word: &str, edge: f64| {
        let band = &bands[i];
        let place = if i == outermost {
            format!("{word} {}", stat(edge))
        } else {
            format!("from {} to {}", stat(band.from), stat(band.to))
        };
        format!("{} {place}", band_value(band.mean, places))
    };
    format!(
        "; mean {}, {}",
        at(low, 0, "below", bands[low].to),
        at(high, bands.len() - 1, "above", bands[high].from)
    )
}

/// The direction of Pearson's r, and y at both ends of x.
pub fn scatter(x_name: &str, y_name: &str, points: &[(f64, f64)], _fmt: &Fmt) -> String {
    let points: Vec<(f64, f64, usize)> = points
        .iter()
        .filter(|p| p.0.is_finite() && p.1.is_finite())
        .map(|p| (p.0, p.1, 0))
        .collect();
    let n = points.len();
    if n == 0 {
        return String::new();
    }
    let Some(r) = correlation(&points) else {
        let s = if n == 1 { "" } else { "s" };
        return format!("{} point{s}", group_thousands(&n.to_string()));
    };
    let digits = format!("{:.2}", r.abs());
    let sign = if r < 0.0 && digits != "0.00" { "−" } else { "" };
    let (x, y) = (clean(x_name), clean(y_name));
    if r.abs() < 0.1 {
        format!("no linear relation between {x} and {y} (r = {sign}{digits})")
    } else {
        let verb = if r > 0.0 { "rises" } else { "falls" };
        let ends = if r.abs() < RELATED {
            String::new()
        } else {
            let pairs: Vec<(f64, f64)> = points.iter().map(|p| (p.0, p.1)).collect();
            scatter_ends(&pairs)
        };
        format!("{y} {verb} as {x} rises (r = {sign}{digits}){ends}")
    }
}

/// Of a grid that sets the same names against each other, each 1 with itself:
/// the pair furthest from zero, where one is.
fn closest_pair<'a>(cells: &[(&'a str, &'a str, f64)]) -> Option<(&'a str, &'a str, f64)> {
    let own: Vec<_> = cells.iter().filter(|c| c.0 == c.1).collect();
    let within = cells.iter().all(|c| c.2.abs() <= 1.0);
    let named = cells.iter().all(|c| own.iter().any(|o| o.0 == c.0) && own.iter().any(|o| o.0 == c.1));
    if own.len() < 3 || !within || !named || own.iter().any(|c| c.2 != 1.0) {
        return None;
    }
    let others = || cells.iter().filter(|c| c.0 != c.1);
    let most = others().map(|c| c.2.abs()).fold(0.0, f64::max);
    let mut held = others().filter(|c| c.2.abs() == most);
    let first = *held.next()?;
    // The same pair the other way round is the same pair.
    held.all(|c| c.0 == first.1 && c.1 == first.0).then_some(first)
}

/// The highest cell, then the lowest one or how many are zero. Cells are
/// `(row, column, value)` and are named in that order.
pub fn heat(cells: &[(&str, &str, f64)], fmt: &Fmt) -> String {
    let cells: Vec<_> = cells.iter().copied().filter(|c| c.2.is_finite()).collect();
    let Some(&start) = cells.first() else {
        return String::new();
    };
    let at = |c: (&str, &str, f64)| format!("{}, {}", clean(c.0), clean(c.1));
    let value = fmt.value;
    if let Some((a, b, v)) = closest_pair(&cells) {
        let way = if v < 0.0 { "move apart most" } else { "go together most" };
        return format!("{} and {} {way}, at {}", clean(a), clean(b), value(v));
    }
    if cells.len() == 1 {
        return format!("{} is {}", at(start), value(start.2));
    }
    let (mut high, mut low) = (start, start);
    for &c in &cells {
        if c.2 > high.2 {
            high = c;
        }
        if c.2 < low.2 {
            low = c;
        }
    }
    if high.2 == low.2 {
        return format!("every cell is {}", value(high.2));
    }
    let most = cells.iter().filter(|c| c.2 == high.2).count();
    if most > 1 {
        // Of many cells that share it none is worth a word.
        let held: Vec<String> = cells.iter().filter(|c| c.2 == high.2).map(|&c| at(c)).collect();
        return match &held[..] {
            [a, b] => format!("{a} and {b} are highest at {}", value(high.2)),
            _ => String::new(),
        };
    }
    let top = format!("{} is highest at {}", at(high), value(high.2));
    let lowest = cells.iter().filter(|c| c.2 == low.2).count();
    if lowest == 1 {
        format!("{top}; {} is lowest at {}", at(low), value(low.2))
    } else if low.2 == 0.0 {
        format!(
            "{top}; {} of {} cells are 0",
            group_thousands(&lowest.to_string()),
            group_thousands(&cells.len().to_string())
        )
    } else {
        top
    }
}
