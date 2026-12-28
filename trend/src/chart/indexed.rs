//! Several series as their change since one x (`--index`, `--since`), and the
//! sentence that answers from their real values.

use super::line::{Axis, Data, Series};
use super::smooth;
use crate::scale::Grain;
use crate::time::DAY_MS;
use crate::error::{Error, Result};
use crate::num::group_thousands;

/// What one series did from the value it is measured against.
pub(super) struct One {
    pub(super) name: String,
    /// The x and value of the row the changes are measured from.
    pub(super) first: (f64, f64),
    /// The last value, as the file has it.
    pub(super) last: f64,
    /// The value the change at the end is of: `last`, or the mean of the last
    /// rows.
    pub(super) now: f64,
    /// The percent at the end.
    pub(super) end: f64,
    /// The x and percent where it stood lowest.
    pub(super) low: (f64, f64),
    /// The x and percent where it stood highest.
    pub(super) high: (f64, f64),
    /// The values at the two, as the file has them.
    pub(super) reached: (f64, f64),
    /// No row at or before the x asked for: measured from its first.
    pub(super) late: bool,
    /// Starts under [`SMALL_BASE`] of the largest start: its percents are too
    /// big to rank against the others.
    pub(super) small_base: bool,
    /// The rows from the x asked for on, as the file has them, where there
    /// are rows before it.
    pub(super) after: Vec<(f64, f64)>,
}

/// A start under this share of the largest one is too small to lead.
const SMALL_BASE: f64 = 0.05;

impl Indexed {
    /// For series split from one column, so that their values share a unit:
    /// mark those that start too small to lead.
    pub(super) fn mark_small(&mut self) {
        let largest = self.series.iter().map(|one| one.first.1).fold(0.0, f64::max);
        for one in &mut self.series {
            one.small_base = one.first.1 < SMALL_BASE * largest;
        }
    }

    /// The note of a small start whose line reaches past all the others.
    pub(super) fn small_note(&self, names: &[String]) -> Option<String> {
        let reach = self.ranked().map(|i| self.series[i].high.1).fold(0.0, f64::max);
        let past: Vec<&str> = self
            .series
            .iter()
            .zip(names)
            .filter(|(one, _)| one.small_base && one.high.1 > reach)
            .map(|(_, name)| name.as_str())
            .collect();
        let (starts, does) = match past.len() {
            0 => return None,
            1 => ("starts", "does"),
            _ => ("start", "do"),
        };
        Some(format!("{} {starts} under 5% of the largest and {does} not lead", past.join(", ")))
    }

    /// The series that may lead the sentence. The largest start is never small.
    fn ranked(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.series.len()).filter(|&i| !self.series[i].small_base)
    }
}

pub(super) struct Indexed {
    pub(super) series: Vec<One>,
    /// Measured from the mean of rows before `--since`, to the mean of the
    /// last ones.
    pub(super) meaned: Option<Means>,
    /// Whether rows lie before `--since`: the change is from the level there.
    pub(super) before: Option<f64>,
}

/// How many rows the two levels of a jumpy series are the means of.
#[derive(Clone, Copy)]
pub(super) struct Means {
    /// Rows before `--since`.
    pub(super) base: usize,
    /// Rows at the end.
    pub(super) now: usize,
}

/// Turn every value into its percent change from the series' first, or from the
/// last at or before `since`. Every row is drawn: those before `since` are what
/// was usual.
pub(super) fn apply(data: &mut Data, since: Option<f64>, flag: &str) -> Result<Indexed> {
    let mut all = Vec::new();
    // Of days the week before and the last week, weekdays all in them; of
    // other rows the twelve before and the last four.
    let daily = matches!(data.axis, Axis::Time { grain: Grain::Day, .. })
        && data.series.iter().all(|s| {
            let days = s.drawn().map(|p| p.0).zip(s.drawn().skip(1).map(|p| p.0));
            days.filter(|(a, b)| b - a < 2.0 * DAY_MS as f64).count() * 2 >= s.drawn().count()
        });
    let (base, now) = if daily { (WEEK, WEEK) } else { (BEFORE, NOW) };
    // One jumpy series and every level is a mean: all are measured alike.
    let meaned = since.and_then(|at| {
        let earlier: Vec<Vec<(f64, f64)>> =
            data.series.iter().map(|s| s.drawn().take_while(|p| p.0 < at).collect()).collect();
        let jumps = data.series.iter().zip(&earlier).any(|(s, points)| {
            let jumpy = smooth::jumpy(&data.axis, points, s.noisy) || restless(points);
            points.len() > 1 && jumpy && (daily || !calm(points))
        });
        let fewest = earlier.iter().map(Vec::len).filter(|&n| n > 0).min()?;
        jumps.then_some(Means { base: base.min(fewest), now })
    });
    let before = since.filter(|&at| data.series.iter().any(|s| s.drawn().next().is_some_and(|p| p.0 < at)));
    for series in &mut data.series {
        if let Some(one) = one(series, since, meaned, flag)? {
            all.push(one);
        }
    }
    data.series.retain(|s| s.drawn().next().is_some());
    if meaned.is_some() {
        data.ids = None;
    }
    Ok(Indexed { series: all, meaned, before })
}

/// The rows of a week; of other rows the most before `--since` that make the
/// level, and the fewest at the end that say where it is now.
const WEEK: usize = 7;
const BEFORE: usize = 12;
const NOW: usize = 4;
/// A move this many times the usual one is a step.
const STEPPED: f64 = 5.0;
/// The share of the span's moves below which a row-to-row move is small.
const CALM: f64 = 0.1;

/// Whether the moves from row to row are small against the moves over the
/// span, as of a price that wanders.
fn calm(points: &[(f64, f64)]) -> bool {
    let mut steps: Vec<f64> = points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    steps.sort_by(f64::total_cmp);
    let (low, high) = crate::stats::range(points.iter().map(|p| p.1));
    steps.get(steps.len() / 2).is_some_and(|&step| step < (high - low) * CALM)
}

/// Whether the middle move from one row to the next is a fiftieth of the
/// middle value or more: too much to measure from one row.
fn restless(points: &[(f64, f64)]) -> bool {
    let middle = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let step = middle(points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect());
    let level = middle(points.iter().map(|p| p.1.abs()).collect());
    // A steady climb moves no more from row to row than it does on the whole.
    let drift = match points {
        [first, .., last] => (last.1 - first.1).abs() / (points.len() - 1) as f64,
        _ => 0.0,
    };
    level > 0.0 && step >= level * 0.02 && step > 2.0 * drift
}

/// The mean of the values, to a tenth.
fn level(values: &[f64]) -> f64 {
    (values.iter().map(|v| v / values.len() as f64).sum::<f64>() * 10.0).round() / 10.0
}

fn one(series: &mut Series, since: Option<f64>, meaned: Option<Means>, flag: &str) -> Result<Option<One>> {
    // The level before is of rows before the x asked for, never at or after it.
    let earlier: Vec<(f64, f64)> =
        since.map_or_else(Vec::new, |at| series.drawn().take_while(|p| p.0 < at).collect());
    let at_it = since.and_then(|at| series.drawn().take_while(|p| p.0 <= at).last());
    // A calm series: the row at that x says what was usual, unless the step
    // into it is already the event's.
    let stepped = match (at_it, earlier.last()) {
        (Some(at), Some(last)) if at.0 != last.0 => {
            let mut steps: Vec<f64> = earlier.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
            steps.sort_by(f64::total_cmp);
            let usual = steps.get(steps.len() / 2).copied().unwrap_or(f64::INFINITY);
            (at.1 - last.1).abs() > STEPPED * usual.max(last.1.abs() * 0.01)
        }
        _ => false,
    };
    let before = match stepped {
        true => earlier.last().copied(),
        false => at_it,
    };
    let late = since.is_some() && before.is_none();
    let Some(mut first) = before.or_else(|| series.drawn().next()) else {
        return Ok(None);
    };
    let after: Vec<(f64, f64)> = match earlier.is_empty() {
        true => Vec::new(),
        false => series.drawn().skip(earlier.len()).collect(),
    };
    let mut ending = None;
    if let (Some(at), Some(means), false) = (since, meaned, earlier.is_empty()) {
        let base: Vec<f64> = earlier.iter().rev().take(means.base).map(|p| p.1).collect();
        first = (earlier.last().map_or(at, |p| p.0), level(&base));
        let last: Vec<f64> = after.iter().rev().take(means.now).map(|p| p.1).collect();
        ending = (!last.is_empty()).then(|| level(&last));
    }
    let name = series.name.replace(char::is_control, " ");
    if first.1 <= 0.0 {
        return Err(Error::new(format!(
            "{flag}: {name} starts at {}, and a percent change needs a first value above 0",
            crate::num::format_value(first.1)
        ))
        .hint(format!("drop {flag}, or start later with --since X")));
    }
    let percent = |v: f64| (v - first.1) / first.1 * 100.0;
    let last = series.drawn().last().map_or(first.1, |p| p.1);
    let now = ending.unwrap_or(last);
    let real = |lower: bool| {
        // Rows before the x asked for are what was usual: no fall or rise.
        let from = since.filter(|_| ending.is_some()).unwrap_or(first.0);
        series.drawn().filter(|p| p.0 >= from).fold(first, |found, p| {
            match if lower { p.1 < found.1 } else { p.1 > found.1 } {
                true => p,
                false => found,
            }
        })
    };
    let (least, most) = (real(true), real(false));
    for point in &mut series.points {
        point.1 = point.1.map(percent);
    }
    for point in &mut series.keep {
        point.1 = percent(point.1);
    }
    // Every value is on its line.
    if !after.is_empty() {
        series.noisy = false;
    }
    Ok(Some(One {
        name: series.name.clone(),
        first,
        last,
        now,
        end: percent(now),
        low: (least.0, percent(least.1)),
        high: (most.0, percent(most.1)),
        reached: (least.1, most.1),
        late,
        small_base: false,
        after,
    }))
}

/// The line of a long series of percents: the means of `size` rows, on each
/// side of the `cuts` by itself, so that a change at a cut is not smeared
/// over it. The lowest and highest rows stay as they are.
pub(super) fn by_sides(points: &[(f64, f64)], cuts: &[f64], size: usize) -> Vec<(f64, f64)> {
    let low = (0..points.len()).min_by(|&a, &b| points[a].1.total_cmp(&points[b].1));
    let high = (0..points.len()).max_by(|&a, &b| points[a].1.total_cmp(&points[b].1));
    let mut ends: Vec<usize> = cuts.iter().map(|&at| points.partition_point(|p| p.0 < at)).collect();
    for k in [low, high].into_iter().flatten() {
        ends.extend([k, k + 1]);
    }
    ends.push(points.len());
    ends.sort_unstable();
    ends.dedup();
    let mut found: Vec<(f64, f64)> = points.first().into_iter().copied().collect();
    let mut from = 0;
    for to in ends {
        for part in points[from..to].chunks(size.max(1)) {
            let mean = |of: fn(&(f64, f64)) -> f64| part.iter().map(of).sum::<f64>() / part.len() as f64;
            found.push((mean(|p| p.0), mean(|p| p.1)));
        }
        from = to;
    }
    found.extend(points.last());
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// What happened from `--since` to a later mark, and where each series is now:
/// the one that fell furthest in the event, and the one furthest from back.
pub(super) fn recovery(
    indexed: &Indexed,
    names: &[String],
    value: &dyn Fn(f64) -> String,
    (start, end): (&str, f64),
    (event, per): (&str, &str),
    room: usize,
) -> Option<String> {
    indexed.before?;
    let during: Vec<Option<f64>> = indexed
        .series
        .iter()
        .map(|one| {
            let held: Vec<f64> = one.after.iter().filter(|p| p.0 < end).map(|p| p.1).collect();
            (!held.is_empty()).then(|| held.iter().sum::<f64>() / held.len() as f64)
        })
        .collect();
    let fell = |i: usize| during[i].map(|d| (d / indexed.series[i].first.1 - 1.0) * 100.0);
    let worst = (0..during.len().min(names.len()))
        .filter(|&i| fell(i).is_some_and(|f| f <= -ON_THE_WAY))
        .min_by(|&a, &b| fell(a).unwrap_or(0.0).total_cmp(&fell(b).unwrap_or(0.0)))?;
    let one = &indexed.series[worst];
    let whole = |v: f64| value(smooth::figures(v, 3, 1));
    let stands = |p: f64| match () {
        _ if p.abs() < 0.5 => "back at that level".to_string(),
        _ if p < 0.0 => format!("{} below", percent(p.round())),
        _ => format!("{} above", percent(p.round())),
    };
    let mean = match indexed.meaned {
        Some(means) if !per.is_empty() => format!(" (mean of the last {} {per}s)", means.now),
        Some(means) => format!(" (mean of the last {} rows)", means.now),
        None => String::new(),
    };
    let each = if per.is_empty() { String::new() } else { format!(" a {per}") };
    let furthest = (0..during.len().min(names.len()))
        .min_by(|&a, &b| indexed.series[a].end.total_cmp(&indexed.series[b].end))?;
    let left = indexed.series[furthest].end;
    let still = match furthest != worst && left < -10.0 {
        true => format!("; {} is still {}", names[furthest], stands(left)),
        false => String::new(),
    };
    let (fell, then, now) = (percent(fell(worst)?.round()), whole(during[worst]?), stands(one.end));
    let name = &names[worst];
    let said = format!(
        "{name} fell furthest: {fell} below its level before {start} {event} ({} to {then}{each}); it is now {now}{mean}{still}",
        whole(one.first.1),
    );
    // In fewer words where the lines for it would not hold both halves.
    if said.chars().count() <= room {
        return Some(said);
    }
    let mean = mean.replace("mean of the ", "");
    Some(format!("{name} fell furthest: {fell} below the level before {start} {event}; now {now}{mean}{still}"))
}

/// `760%`, `27.5%`: the size of a change, without its sign.
pub(super) fn percent(p: f64) -> String {
    let p = p.abs();
    let text = if p < 99.95 { format!("{p:.1}") } else { format!("{p:.0}") };
    format!("{}%", group_thousands(text.strip_suffix(".0").unwrap_or(&text)))
}

/// `+760%`, `-28%`, `0%`.
pub(super) fn signed(p: f64) -> String {
    let size = percent(p);
    match size.as_str() {
        "0%" => size,
        _ if p < 0.0 => format!("-{size}"),
        _ => format!("+{size}"),
    }
}

/// A fall on the way is told where the series ended this many points above it.
const ON_THE_WAY: f64 = 5.0;

/// How far a series went under its first value on the way, or over it with
/// `peaks`, in percent, and when and to what value.
fn depth(one: &One, peaks: bool) -> (f64, f64, f64) {
    match peaks {
        true => (one.high.1, one.high.0, one.reached.1),
        false => (-one.low.1, one.low.0, one.reached.0),
    }
}

/// The series that went furthest, where the way tells more than the ends: some
/// series went at least twice as far as where it ends, or ends the other side
/// of its start.
pub(super) fn furthest(indexed: &Indexed, peaks: bool) -> Option<usize> {
    let all = &indexed.series;
    let way = |one: &One| {
        let far = depth(one, peaks).0;
        let ends = if peaks { one.end } else { -one.end };
        far >= ON_THE_WAY && (ends <= 0.0 || far >= 2.0 * ends)
    };
    indexed.ranked().any(|i| way(&all[i])).then_some(())?;
    indexed.ranked().reduce(|a, b| if depth(&all[b], peaks).0 > depth(&all[a], peaks).0 { b } else { a })
}

/// The series that went next furthest after `first`, where one went far.
fn next_furthest(indexed: &Indexed, first: usize, peaks: bool) -> Option<usize> {
    let all = &indexed.series;
    indexed
        .ranked()
        .filter(|&i| i != first && depth(&all[i], peaks).0 >= ON_THE_WAY)
        .reduce(|a, b| if depth(&all[b], peaks).0 > depth(&all[a], peaks).0 { b } else { a })
}

/// The series the [`sentence`] names, in the order it names them.
pub(super) fn named(indexed: &Indexed, down: bool, peaks: bool) -> Vec<usize> {
    let all = &indexed.series;
    let mut found = match furthest(indexed, peaks).filter(|_| down || peaks) {
        Some(first) => std::iter::once(first).chain(next_furthest(indexed, first, peaks)).collect(),
        None => {
            let by_end = |a: &usize, b: &usize| all[*a].end.total_cmp(&all[*b].end);
            let (Some(top), Some(bottom)) = (indexed.ranked().max_by(by_end), indexed.ranked().min_by(by_end))
            else {
                return Vec::new();
            };
            if down { vec![bottom, top] } else { vec![top, bottom] }
        }
    };
    let mut seen = Vec::new();
    found.retain(|i| {
        let new = !seen.contains(i);
        seen.push(*i);
        new
    });
    found
}

/// The sentence of the depths: the series that went furthest, then the next.
fn on_the_way(
    indexed: &Indexed,
    first: usize,
    peaks: bool,
    names: &[String],
    value: &dyn Fn(f64) -> String,
    at: &dyn Fn(f64) -> String,
) -> String {
    let all = &indexed.series;
    let ends = |i: usize| match all[i].end {
        e if percent(e) == "0%" => "ends where it started".to_string(),
        e if e < 0.0 => format!("ends {} down", percent(e)),
        e => format!("ends {} up", percent(e)),
    };
    let verb = if peaks { "rose" } else { "fell" };
    let (far, when, reached) = depth(&all[first], peaks);
    let mut said = format!(
        "{} {verb} furthest: {} by {} ({} to {}), {}",
        names[first],
        percent(far),
        at(when),
        value(all[first].first.1),
        value(reached),
        ends(first)
    );
    if let Some(i) = next_furthest(indexed, first, peaks) {
        let (far, when, _) = depth(&all[i], peaks);
        said.push_str(&format!(
            "; {} {verb} {} by {}, {}",
            names[i],
            percent(far),
            at(when),
            ends(i)
        ));
    }
    said
}

/// Who changed most and who least, by their real values. `down` puts the falls first (`--lead lowest`, `--better lower`).
pub(super) fn sentence(
    indexed: &Indexed,
    names: &[String],
    down: bool,
    peaks: bool,
    value: &dyn Fn(f64) -> String,
    at: &dyn Fn(f64) -> String,
) -> String {
    // Asked for the falls or the peaks, the depths are the answer.
    if let Some(first) = furthest(indexed, peaks).filter(|_| down || peaks) {
        return on_the_way(indexed, first, peaks, names, value, at);
    }
    let all = &indexed.series;
    let by_end = |a: &usize, b: &usize| all[*a].end.total_cmp(&all[*b].end);
    let (Some(top), Some(bottom)) = (indexed.ranked().max_by(by_end), indexed.ranked().min_by(by_end)) else {
        return String::new();
    };
    let flat = |i: usize| percent(all[i].end) == "0%";
    let real = |i: usize| format!("{} to {}", value(all[i].first.1), value(all[i].now));
    let (mut first, mut other) = if down { (bottom, top) } else { (top, bottom) };
    if first == other {
        other = first;
        first = indexed.ranked().next().unwrap_or(0);
    }
    let lead = |i: usize| {
        let (name, p) = (&names[i], percent(all[i].end));
        match all[i].end {
            _ if flat(i) => format!("{name} ended where it started, at {}", value(all[i].now)),
            e if e > 0.0 && i == top => format!("{name} rose most, {p} ({})", real(i)),
            e if e < 0.0 && i == bottom => format!("{name} fell most, {p} ({})", real(i)),
            e if e > 0.0 => format!("{name} rose least, {p} ({})", real(i)),
            _ => format!("{name} fell least, {p} ({})", real(i)),
        }
    };
    let second = |i: usize| {
        let (name, p, e) = (&names[i], percent(all[i].end), all[i].end);
        let opposite = (e < 0.0) != (all[first].end < 0.0);
        match () {
            _ if flat(i) => format!("{name} ended where it started"),
            _ if opposite && e < 0.0 => format!("{name} fell {p} ({})", real(i)),
            _ if opposite => format!("{name} rose {p} ({})", real(i)),
            _ if i == bottom && e > 0.0 => format!("{name} least, {p} ({})", real(i)),
            _ if i == top && e < 0.0 => format!("{name} least, {p} ({})", real(i)),
            _ => format!("{name} {p} ({})", real(i)),
        }
    };
    match other != first {
        true => format!("{}; {}", lead(first), second(other)),
        false => lead(first),
    }
}

/// `--stats`: first, last and change of every series.
pub(super) fn stats(indexed: &Indexed, value: &dyn Fn(f64) -> String, at: &dyn Fn(f64) -> String) -> Vec<String> {
    indexed
        .series
        .iter()
        .map(|one| {
            // A change is of the last value, or of the mean of the last rows.
            let end = match indexed.meaned {
                Some(means) if one.now != one.last => {
                    format!("{}, mean of the last {} {}", value(one.last), means.now, value(one.now))
                }
                _ => value(one.last),
            };
            format!(
                "index {}: first {} at {}, last {}, change {}; lowest {} at {} ({}), highest {} at {} ({})",
                one.name.replace(char::is_control, " "),
                value(one.first.1),
                at(one.first.0),
                end,
                signed(one.end),
                value(one.reached.0),
                at(one.low.0),
                signed(one.low.1),
                value(one.reached.1),
                at(one.high.0),
                signed(one.high.1)
            )
        })
        .collect()
}
