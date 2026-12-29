//! One series of many values that jump, drawn as the means of whole periods
//! over faint dots for the values, and told by what lasted: a change of level
//! on its day, a slow rise or fall, or that there is none.

use super::line::{self, Axis};
use crate::scale::Grain;
use crate::stats::Level;
use crate::time::{civil_from_days, Zone, DAY_MS};

/// The values a series needs before it is put together.
pub(super) const MOST_PLAIN: usize = 40;
/// The fewest and the most periods of a line of means.
const PERIODS: (usize, usize) = (6, 30);
/// The values from which a day of the week is taken to show.
const WEEKS: usize = 28;
/// The part of the day-to-day moves that the weekday must explain.
const BY_WEEKDAY: f64 = 0.25;
/// How many spreads of single values an event lies off, and how long a series
/// is before one is looked for.
const EVENT_SPREADS: f64 = 10.0;
const EVENT_EDGE: f64 = 4.0;
const LONG: usize = 300;

/// The standard errors that two sides of a mark, and the two ends of a series,
/// lie apart where the difference is told.
const ERRORS: f64 = 2.0;

/// What a smoothed series is drawn and told as.
pub(super) struct Smooth {
    /// `week`
    pub(super) period: &'static str,
    /// The means, each at the middle of its values.
    pub(super) means: Vec<(f64, f64)>,
    /// How the values are called: `days`, `readings`.
    pub(super) single: &'static str,
    /// The values of the periods that are points of the line: a period at
    /// either end holding under half the usual values is none.
    kept: (usize, usize),
    /// The runs of days that stand out of the means ([`super::odd`]).
    pub(super) odd: Vec<(usize, usize, usize)>,
}

fn mean(values: &[f64]) -> f64 {
    values.iter().map(|v| v / values.len() as f64).sum()
}

fn wall_day(zone: &Zone, x: f64) -> i64 {
    zone.wall_ms(x as i64).div_euclid(DAY_MS)
}

/// The usual step of the x, where the axis is a time.
fn usual_step(points: &[(f64, f64)]) -> f64 {
    let mut steps: Vec<f64> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    if steps.is_empty() {
        return 0.0;
    }
    let middle = steps.len() / 2;
    *steps.select_nth_unstable_by(middle, f64::total_cmp).1
}

fn daily(axis: &Axis, points: &[(f64, f64)]) -> Option<Zone> {
    let Axis::Time { zone, grain: Grain::Day, .. } = axis else {
        return None;
    };
    let step = usual_step(points) / DAY_MS as f64;
    (0.9..1.1).contains(&step).then(|| zone.clone())
}

/// What each day of the week adds to a daily series, judged by how far each
/// value lies from the mean of the week around it, so that a change of level
/// is not taken for a day of the week. `None` where the weekday says little.
fn weekly(points: &[(f64, f64)], zone: &Zone) -> Option<[f64; 7]> {
    if points.len() < WEEKS {
        return None;
    }
    let around: Vec<(usize, f64)> = points
        .windows(7)
        .map(|w| {
            let day = wall_day(zone, w[3].0).rem_euclid(7) as usize;
            (day, w[3].1 - w.iter().map(|p| p.1 / 7.0).sum::<f64>())
        })
        .collect();
    // Trim the outer tenth of the largest residuals so one short spike cannot
    // swamp either the weekday pattern or the variance it is judged against.
    let mut offs: Vec<f64> = around.iter().map(|a| a.1.abs()).collect();
    offs.sort_by(f64::total_cmp);
    let cap = offs[(offs.len() * 9 / 10).max(1) - 1];
    let held: Vec<(usize, f64)> =
        around.iter().map(|&(day, r)| (day, r.clamp(-cap, cap))).collect();
    let mut sums = [(0.0, 0usize); 7];
    for &(day, r) in &held {
        sums[day] = (sums[day].0 + r, sums[day].1 + 1);
    }
    let effect = sums.map(|(sum, n)| if n == 0 { 0.0 } else { sum / n as f64 });
    let all = mean(&held.iter().map(|a| a.1).collect::<Vec<_>>());
    let total: f64 = held.iter().map(|a| (a.1 - all).powi(2)).sum();
    let left: f64 = held.iter().map(|a| (a.1 - effect[a.0]).powi(2)).sum();
    (total > 0.0 && 1.0 - left / total >= BY_WEEKDAY).then(|| {
        let centre = effect.iter().sum::<f64>() / 7.0;
        effect.map(|e| e - centre)
    })
}

/// The values with what the day of the week adds taken off.
pub(super) fn level_values(axis: &Axis, points: &[(f64, f64)]) -> Vec<f64> {
    let effect = daily(axis, points).and_then(|zone| Some((weekly(points, &zone)?, zone)));
    points
        .iter()
        .map(|&(x, y)| match &effect {
            Some((effect, zone)) => y - effect[wall_day(zone, x).rem_euclid(7) as usize],
            None => y,
        })
        .collect()
}

/// Whether single values say little of the level: they jump, or follow the day
/// of the week.
pub(super) fn jumpy(axis: &Axis, points: &[(f64, f64)], noisy: bool) -> bool {
    noisy || daily(axis, points).is_some_and(|zone| weekly(points, &zone).is_some())
}

/// The first and last place of one short run far from everything else in a long
/// calm series: what happened, which a mean would take away.
pub(super) fn event(points: &[(f64, f64)]) -> Option<(usize, usize)> {
    calm_event(points).or_else(|| lone(points))
}

/// The values a series needs before a lone one is looked for, how many stand
/// on each side of it, and the longest run that is one event.
const LONE_LEAST: usize = 100;
const AROUND: usize = 8;
const LONE_RUN: usize = 8;
/// How many spreads off a lone value lies: of thousands that just scatter, none
/// lies past five.
const LONE_SPREADS: f64 = 6.0;

/// Up to [`LONE_RUN`] values in a row far from the values right around them, and
/// beyond every other value of the series: a spike on a wave, which lies no
/// farther from the middle of the series than the wave itself.
pub(super) fn lone(points: &[(f64, f64)]) -> Option<(usize, usize)> {
    far_from_its_own(points).filter(|&(_, _, beyond)| beyond).map(|(a, b, _)| (a, b))
}

/// A [`lone`] run, and whether it is beyond every other value: one that is not,
/// but is the only one so far from its neighbours, must not hide in a mean.
fn far_from_its_own(points: &[(f64, f64)]) -> Option<(usize, usize, bool)> {
    let n = points.len();
    if n < LONE_LEAST {
        return None;
    }
    let (spread, spikes) = spikes(points);
    let top = spikes.iter().max_by(|a, b| a.off.abs().total_cmp(&b.off.abs()))?;
    // What is told of a series is a quarter of all it spans, or more.
    let (low, high) = crate::stats::range(points.iter().map(|p| p.1));
    if top.off.abs() * 4.0 < high - low {
        return None;
    }
    let (a, b) = top.run;
    // Beyond all the others, by more than they stray.
    let sign = top.off.signum();
    let rest = points[..a].iter().chain(&points[b + 1..]).map(|p| p.1 * sign).fold(f64::NEG_INFINITY, f64::max);
    let beyond = points[top.at].1 * sign - rest > EVENT_EDGE * spread;
    // Among others as far off it is one of many, which a note counts.
    (b - a < LONE_RUN && a > 0 && b + 1 < n && (beyond || spikes.len() == 1)).then_some((a, b, beyond))
}

/// A short run of values far from those on both sides of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spike {
    /// The place of its farthest value.
    pub(super) at: usize,
    /// How far that lies from the nearer side: below zero for a low.
    pub(super) off: f64,
    pub(super) run: (usize, usize),
}

/// How far single values stray from those around them, and every run that lies
/// [`LONE_SPREADS`] times that from what stands before it and after it alike:
/// the brink of a cliff and the slope of a wave are no spikes.
pub(super) fn spikes(points: &[(f64, f64)]) -> (f64, Vec<Spike>) {
    /// The points of a long series, and what was found.
    type Found = (Vec<(f64, f64)>, (f64, Vec<Spike>));
    // One drawing asks this several times of the same points.
    thread_local!(static LAST: std::cell::RefCell<Vec<Found>> = const { std::cell::RefCell::new(Vec::new()) });
    if points.len() < 1000 {
        return find_spikes(points);
    }
    let known = LAST.with_borrow(|last| last.iter().find(|l| l.0 == points).map(|l| l.1.clone()));
    known.unwrap_or_else(|| {
        let found = find_spikes(points);
        LAST.with_borrow_mut(|last| {
            last.truncate(7);
            last.insert(0, (points.to_vec(), found.clone()));
        });
        found
    })
}

fn find_spikes(points: &[(f64, f64)]) -> (f64, Vec<Spike>) {
    let n = points.len();
    let mut held: Vec<f64> = Vec::new();
    let mut side = |part: &[(f64, f64)]| {
        held.clear();
        held.extend(part.iter().map(|p| p.1));
        let middle = held.len() / 2;
        (!held.is_empty()).then(|| *held.select_nth_unstable_by(middle, f64::total_cmp).1)
    };
    // What stands before one value stands after another further back.
    let before: Vec<Option<f64>> =
        (0..=n).map(|i| side(&points[i.saturating_sub(AROUND)..i])).collect();
    let off: Vec<f64> = (0..n)
        .map(|i| {
            let after = match i + 1 + AROUND <= n {
                true => before[i + 1 + AROUND],
                false => side(&points[i + 1..n]),
            };
            let before = before[i];
            match (before.map(|m| points[i].1 - m), after.map(|m| points[i].1 - m)) {
                (Some(a), Some(b)) if a * b > 0.0 => if a.abs() < b.abs() { a } else { b },
                _ => 0.0,
            }
        })
        .collect();
    let mut sizes: Vec<f64> = off.iter().map(|v| v.abs()).collect();
    sizes.sort_by(f64::total_cmp);
    if n == 0 {
        return (0.0, Vec::new());
    }
    // What nineteen of twenty lie within is two spreads.
    let spread = (sizes[n / 2] * 1.4826).max(sizes[n * 19 / 20] / 2.0);
    let mut out: Vec<Spike> = Vec::new();
    let mut i = 0;
    while i < n && spread > 0.0 {
        let sign = off[i].signum();
        if off[i].abs() < LONE_SPREADS * spread {
            i += 1;
            continue;
        }
        // The run is what stays past half the way, up to the values beside it.
        let half = points[i].1 - off[i] / 2.0;
        let out_there = |k: &usize| (points[*k].1 - half) * sign > 0.0;
        let a = (0..=i).rev().take_while(out_there).last().unwrap_or(i);
        let b = (i..n).take_while(out_there).last().unwrap_or(i);
        let at = (a..=b).rev().max_by(|&x, &y| (points[x].1 * sign).total_cmp(&(points[y].1 * sign))).unwrap_or(i);
        if b - a < LONE_RUN {
            out.push(Spike { at, off: off[i] + points[at].1 - points[i].1, run: (a, b) });
        }
        i = b + 1;
    }
    (spread, out)
}

/// Whether the values but those of one run end about where they began: the
/// means of their first and last whole period, or third where there is none,
/// differ by less than a tenth of all they span.
pub(super) fn trendless(axis: &Axis, rest: &[(f64, f64)]) -> bool {
    let third = rest.len() / 3;
    let (first, last) = match end_periods(axis, rest) {
        Some([(first, _), (last, _)]) => (first, last),
        None => (0..third, rest.len() - third..rest.len()),
    };
    let level = |held: std::ops::Range<usize>| mean(&rest[held].iter().map(|p| p.1).collect::<Vec<_>>());
    let (low, high) = crate::stats::range(rest.iter().map(|p| p.1));
    third > 0 && (level(first) - level(last)).abs() * 10.0 < high - low
}

/// The hours of a day that explain this part of what a series does within its
/// days make it a daily wave.
const BY_HOUR: f64 = 0.5;

/// How far the hours of the day carry a series of several days up and down,
/// where they explain most of what it does within a day.
fn daily_swing(axis: &Axis, points: &[(f64, f64)]) -> Option<(f64, usize)> {
    let Axis::Time { zone, .. } = axis else {
        return None;
    };
    if points.len() < LONE_LEAST {
        return None;
    }
    let days = runs(points, |i| key("day", zone, points[i].0));
    let count = days.len() - 1;
    if count < 4 || points.len() < count * 8 {
        return None;
    }
    let mut hours = [(0.0, 0usize); 24];
    let mut left: Vec<(usize, f64)> = Vec::with_capacity(points.len());
    // A part of a day at either end has a middle of its own.
    let (from, to) = whole_runs(&days);
    for day in days[from..=to].windows(2) {
        let part = &points[day[0]..day[1]];
        let middle = part.iter().map(|p| p.1 / part.len() as f64).sum::<f64>();
        for p in part {
            let hour = key("hour", zone, p.0).rem_euclid(24) as usize;
            hours[hour] = (hours[hour].0 + p.1 - middle, hours[hour].1 + 1);
            left.push((hour, p.1 - middle));
        }
    }
    let usual: Vec<Option<f64>> = hours.iter().map(|&(sum, n)| (n > 0).then(|| sum / n as f64)).collect();
    let all: f64 = left.iter().map(|l| l.1 * l.1).sum();
    let rest: f64 = left.iter().map(|l| (l.1 - usual[l.0].unwrap_or(0.0)).powi(2)).sum();
    let held = usual.iter().flatten();
    let swing = held.clone().fold(f64::MIN, |m, v| m.max(*v)) - held.fold(f64::MAX, |m, v| m.min(*v));
    (all > 0.0 && 1.0 - rest / all >= BY_HOUR).then_some((swing, count))
}

/// The most days of a daily wave that are drawn as the wave itself: more are
/// too narrow to be seen, and the mean of each day says more.
const WAVE_DAYS: usize = 15;

/// Whether a series is a daily wave, drawn as one.
pub(super) fn waves(axis: &Axis, points: &[(f64, f64)]) -> bool {
    daily_swing(axis, points).is_some_and(|(_, days)| days <= WAVE_DAYS)
}

/// The place of the highest value of a series that mostly goes up and down
/// with the day (the lowest, where that is what is asked about): its first
/// value against its last, or its first day against its last, would tell a
/// small change and miss what it does. `None` where the days themselves differ
/// by a quarter of the wave or more.
pub(super) fn wave_peak(axis: &Axis, points: &[(f64, f64)], lowest: bool) -> Option<usize> {
    let (swing, _) = daily_swing(axis, points)?;
    let [(first, _), (last, _)] = end_periods(axis, points)?;
    let level = |held: std::ops::Range<usize>| mean(&points[held].iter().map(|p| p.1).collect::<Vec<_>>());
    if (level(last) - level(first)).abs() * 4.0 >= swing {
        return None;
    }
    let sign = if lowest { -1.0 } else { 1.0 };
    // The first of equals.
    (0..points.len()).rev().max_by(|&a, &b| (points[a].1 * sign).total_cmp(&(points[b].1 * sign)))
}

/// A short run far from the middle of a series that is calm but for it.
pub(super) fn calm_event(points: &[(f64, f64)]) -> Option<(usize, usize)> {
    let n = points.len();
    if n < LONG {
        return None;
    }
    let mut sorted: Vec<f64> = points.iter().map(|p| p.1).collect();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted[n / 2];
    let mut steps: Vec<f64> = points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    steps.sort_by(f64::total_cmp);
    // The spread of single values, told by the middle difference of two.
    let spread = steps[steps.len() / 2] * 1.0483;
    let spread = spread.max((sorted[n * 3 / 4] - sorted[n / 4]) / 1.349);
    if spread <= 0.0 {
        return None;
    }
    let off = |i: usize| (points[i].1 - middle).abs();
    let peak = (0..n).max_by(|&a, &b| off(a).total_cmp(&off(b)))?;
    if off(peak) < EVENT_SPREADS * spread {
        return None;
    }
    let up = points[peak].1 > middle;
    let out = |i: usize| (points[i].1 > middle) == up && off(i) > EVENT_EDGE * spread;
    // Up to three values back inside do not end it.
    let (mut a, mut b) = (peak, peak);
    while let Some(i) = (a.saturating_sub(4)..a).find(|&i| out(i)) {
        a = i;
    }
    while let Some(i) = (b + 1..(b + 5).min(n)).rev().find(|&i| out(i)) {
        b = i;
    }
    ((b - a + 1) * 10 < n && a > 0 && b + 1 < n).then_some((a, b))
}

/// The key of the period an x stands in.
pub(super) fn key(period: &str, zone: &Zone, x: f64) -> i64 {
    let wall = zone.wall_ms(x as i64);
    let day = wall.div_euclid(DAY_MS);
    let (year, month, _) = civil_from_days(day);
    match period {
        "hour" => wall.div_euclid(3_600_000),
        "day" => day,
        // Day 0 was a Thursday: weeks start on Monday.
        "week" => (day + 3).div_euclid(7),
        "month" => year * 12 + i64::from(month) - 1,
        "quarter" => year * 4 + i64::from((month - 1) / 3),
        _ => year,
    }
}

/// The first place of each run of one key, and the number of values.
fn runs(points: &[(f64, f64)], key: impl Fn(usize) -> i64) -> Vec<usize> {
    let mut found: Vec<usize> =
        (0..points.len()).filter(|&i| i == 0 || key(i) != key(i - 1)).collect();
    found.push(points.len());
    found
}

/// The values of each run of one key, as `(mean x, mean y)`.
fn means_by(points: &[(f64, f64)], key: impl Fn(usize) -> i64) -> Vec<(f64, f64)> {
    runs(points, key)
        .windows(2)
        .map(|run| {
            let part = &points[run[0]..run[1]];
            let xs: Vec<f64> = part.iter().map(|p| p.0).collect();
            let ys: Vec<f64> = part.iter().map(|p| p.1).collect();
            (mean(&xs), mean(&ys))
        })
        .collect()
}

/// The runs that are whole periods: the first and the last are left out where
/// they hold under half the usual number of values.
fn whole_runs(starts: &[usize]) -> (usize, usize) {
    let mut sizes: Vec<usize> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    let count = sizes.len();
    if count == 0 {
        return (0, 0);
    }
    let (first, last) = (sizes[0], sizes[count - 1]);
    sizes.sort_unstable();
    let usual = sizes[count / 2];
    (usize::from(first * 2 < usual), count - usize::from(last * 2 < usual && count > 1))
}

/// What one value is called at this spacing of daily rows, and the periods
/// that can stand for it.
fn day_single(zone: &Zone, points: &[(f64, f64)]) -> (&'static [&'static str], &'static str) {
    // Several rows at one time are one step.
    let mut times = points.to_vec();
    times.dedup_by(|a, b| a.0 == b.0);
    let step = usual_step(&times) / DAY_MS as f64;
    if (0.85..=1.15).contains(&step) {
        return (&["week", "month", "quarter", "year"], "days");
    }
    if (6.0..=8.0).contains(&step) {
        return (&["month", "quarter", "year"], "weeks");
    }
    let months = (27.0..=32.0).contains(&step)
        && times.windows(2).all(|w| key("month", zone, w[0].0) != key("month", zone, w[1].0));
    if months {
        return (&["quarter", "year"], "months");
    }
    let candidates = if step >= 25.0 {
        &["quarter", "year"][..]
    } else if step >= 6.0 {
        &["month", "quarter", "year"][..]
    } else {
        &["week", "month", "quarter", "year"][..]
    };
    (candidates, "rows")
}

/// The zone, the periods that can stand for values as far apart as these, and
/// what one value is called.
fn periods_of<'a>(axis: &'a Axis, points: &[(f64, f64)]) -> Option<(&'a Zone, &'static [&'static str], &'static str)> {
    // Several rows at one time are one step.
    let mut times = points.to_vec();
    times.dedup_by(|a, b| a.0 == b.0);
    let step = usual_step(&times);
    if step.is_nan() || step <= 0.0 {
        return None;
    }
    let found: (&Zone, &[&'static str], &'static str) = match axis {
        Axis::Time { zone, grain, .. } => match grain {
            Grain::Year => return None,
            Grain::Month => (zone, &["quarter", "year"], "months"),
            Grain::Day => {
                let (candidates, single) = day_single(zone, points);
                (zone, candidates, single)
            }
            _ => (zone, &["hour", "day", "week", "month"], "readings"),
        },
        // Without times there is no period to speak of.
        _ => return None,
    };
    Some(found)
}

/// The rows from which a lone series is long enough that its change is told by
/// periods and never by two single rows.
pub(super) const MANY: usize = 60;

/// Whether the values of a long series go to and fro from row to row by more
/// than half of what its periods differ by: a line through each is a scribble.
pub(super) fn restless(axis: &Axis, points: &[(f64, f64)]) -> bool {
    if points.len() < MANY {
        return false;
    }
    let found = periods_of(axis, points).and_then(|(zone, candidates, _)| longest(zone, points, candidates));
    let Some((_, means, _)) = found else {
        return false;
    };
    let levels: Vec<f64> = means.iter().map(|m| m.1).collect();
    let middle = mean(&levels);
    let spread = (levels.iter().map(|v| (v - middle).powi(2)).sum::<f64>() / levels.len() as f64).sqrt();
    let steps = points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).sum::<f64>() / (points.len() - 1) as f64;
    steps > spread / 2.0
}

/// The first and the last whole period of a long series: the places each holds
/// and how a sentence names it.
fn end_periods(axis: &Axis, points: &[(f64, f64)]) -> Option<[(std::ops::Range<usize>, String); 2]> {
    if points.len() < MANY {
        return None;
    }
    let (zone, candidates, _) = periods_of(axis, points)?;
    let (period, _, (a, b)) = longest(zone, points, candidates)?;
    let of = |i: usize| key(period, zone, points[i].0);
    let first = a..(a..b).find(|&i| of(i) != of(a)).unwrap_or(b);
    let last = (a..b).rev().find(|&i| of(i) != of(b - 1)).map_or(a, |i| i + 1)..b;
    let years = key("year", zone, points[a].0) != key("year", zone, points[b - 1].0);
    let named = |i: usize| {
        let name = period_name(period, zone, points[i].0);
        let year = key("year", zone, points[i].0);
        let preposition = match period {
            "day" => "on",
            "hour" => "at",
            _ => "in",
        };
        match years && period != "year" {
            true => format!("{preposition} {name} {year}"),
            false => format!("{preposition} {name}"),
        }
    };
    let (head, tail) = (named(first.start), named(last.start));
    Some([(first, head), (last, tail)])
}

/// The most weeks a line with odd days in it is made of.
const ODD_WEEKS: usize = 60;

/// The period means of a lone series that jumps, where it is long enough to
/// need them: the longest period that gives [`PERIODS`] of them.
pub(super) fn plan(axis: &Axis, points: &[(f64, f64)], noisy: bool) -> Option<Smooth> {
    let is_weekly = daily(axis, points).and_then(|z| weekly(points, &z)).is_some();
    let odd = super::odd::runs(axis, points);
    if points.len() <= MOST_PLAIN
        || !matches!(axis, Axis::Time { .. })
        || !(is_weekly || noisy || restless(axis, points))
        || (!is_weekly && event(points).is_some())
        || odd.is_empty() && far_from_its_own(points).is_some()
        || waves(axis, points)
    {
        return None;
    }
    let (zone, candidates, single) = periods_of(axis, points)?;
    // Around days of their own the line is one of weeks, up to a year of them:
    // a month's mean is too coarse to stand a day against.
    let by_week = (!odd.is_empty()).then(|| longest_within(zone, points, &["week"], (4, ODD_WEEKS))).flatten();
    let (period, means, kept) = by_week.or_else(|| longest(zone, points, candidates)).or_else(|| {
        is_weekly.then(|| longest_at_least(zone, points, &["week"], 4)).flatten()
    })?;
    // Each period holds two values or more.
    (means.len() * 2 <= points.len()).then_some(Smooth { period, means, single, kept, odd })
}

/// The means of one period, and the values that those periods hold.
pub(super) type Longest = (&'static str, Vec<(f64, f64)>, (usize, usize));

/// The longest of `candidates` that gives [`PERIODS`] whole periods.
pub(super) fn longest(zone: &Zone, points: &[(f64, f64)], candidates: &[&'static str]) -> Option<Longest> {
    longest_at_least(zone, points, candidates, PERIODS.0)
}

/// The longest of `candidates` that gives at least `min` whole periods.
fn longest_at_least(zone: &Zone, points: &[(f64, f64)], candidates: &[&'static str], min: usize) -> Option<Longest> {
    longest_within(zone, points, candidates, (min, PERIODS.1))
}

fn longest_within(zone: &Zone, points: &[(f64, f64)], candidates: &[&'static str], (min, most): (usize, usize)) -> Option<Longest> {
    let found = candidates.iter().rev().find_map(|&period| {
        let by = |i: usize| key(period, zone, points[i].0);
        let starts = runs(points, by);
        let (a, b) = whole_runs(&starts);
        let kept = (starts[a], starts[b]);
        (b - a >= min).then(|| {
            let means = means_by(&points[kept.0..kept.1], |i| by(kept.0 + i));
            (period, means, kept)
        })
    })?;
    (found.1.len() <= most).then_some(found)
}

/// How the label at the end of a line of means names its last period.
pub(super) fn period_name(period: &str, zone: &Zone, x: f64) -> String {
    const NAMES: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let wall = zone.wall_ms(x as i64);
    let day = wall.div_euclid(DAY_MS);
    // A week is named by its Monday.
    let day = if period == "week" { day - (day + 3).rem_euclid(7) } else { day };
    let (year, month, date) = civil_from_days(day);
    let month_name = NAMES[(month as usize - 1) % 12];
    match period {
        "hour" => format!("{:02}:00", wall.rem_euclid(DAY_MS) / 3_600_000),
        "day" => format!("{month_name} {date}"),
        "week" => format!("wk {month_name} {date}"),
        "month" => month_name.to_string(),
        "quarter" => format!("Q{}", (month - 1) / 3 + 1),
        _ => year.to_string(),
    }
}

impl Smooth {
    /// The means again, taken on each side of the dates in `breaks` separately:
    /// a period that holds one is split there, and the line jumps at the date
    /// instead of ramping across it.
    pub(super) fn broken_at(&self, axis: &Axis, points: &[(f64, f64)], breaks: &[f64]) -> Vec<(f64, f64)> {
        let Axis::Time { zone, .. } = axis else {
            return self.means.clone();
        };
        let mut breaks: Vec<f64> = breaks
            .iter()
            .copied()
            .filter(|&b| points.first().is_some_and(|p| p.0 < b) && points.last().is_some_and(|p| p.0 >= b))
            .collect();
        breaks.sort_by(f64::total_cmp);
        breaks.dedup();
        // A part period at an end is no point, unless a change is told in it.
        let (from, to) = self.kept;
        let inside = |b: &f64| points[from].0 < *b && points[to - 1].0 >= *b;
        let every = points;
        let held = match breaks.iter().all(inside) {
            true => from..to,
            false => 0..points.len(),
        };
        // An odd day is a value of its own and in no mean.
        let odd = |i: &usize| self.odd.iter().any(|&(a, b, _)| (a..=b).contains(i));
        let points: Vec<(f64, f64)> = held.filter(|i| !odd(i)).map(|i| points[i]).collect();
        let mut means = Vec::new();
        let mut from = 0;
        for b in breaks.iter().copied().map(Some).chain([None]) {
            let to = b.map_or(points.len(), |b| points.partition_point(|p| p.0 < b));
            let part = &points[from..to];
            let found = means_by(part, |i| key(self.period, zone, part[i].0));
            // The level before runs on to the date, the one from it starts there.
            if let (Some(&last), Some(first)) = (breaks.iter().rfind(|&&x| b.is_none_or(|b| x < b)), found.first()) {
                means.push((last, first.1));
            }
            means.extend(found.iter().copied());
            if let (Some(b), Some(end)) = (b, found.last()) {
                means.push((b, end.1));
            }
            from = to;
        }
        super::odd::into_line(means, every, &self.odd)
    }
}

/// The fewest and the most periods each of two flows is drawn with.
const FLOW_PERIODS: (usize, usize) = (12, 30);

/// A period and the means of every series by it.
pub(super) type PeriodMeans = (&'static str, Vec<Vec<(f64, f64)>>);

/// The means of every series by the one period that gives [`FLOW_PERIODS`].
pub(super) fn flow_means(
    zone: &Zone,
    series: &[Vec<(f64, f64)>],
) -> Option<PeriodMeans> {
    ["week", "month", "quarter", "year"].into_iter().find_map(|period| {
        let found: Vec<Vec<(f64, f64)>> = series
            .iter()
            .map(|points| means_by(points, |i| key(period, zone, points[i].0)))
            .collect();
        let count = found.first()?.len();
        ((FLOW_PERIODS.0..=FLOW_PERIODS.1).contains(&count) && count * 2 <= series[0].len())
            .then_some((period, found))
    })
}

/// The period means of one of two flows taken on each side of a told step: the
/// period that holds it is split there, the level before runs on to the date
/// and the one from it starts there.
pub(super) fn flow_broken(zone: &Zone, period: &str, points: &[(f64, f64)], at: f64) -> Vec<(f64, f64)> {
    let cut = points.partition_point(|p| p.0 < at);
    let side = |part: &[(f64, f64)]| means_by(part, |i| key(period, zone, part[i].0));
    let (mut line, after) = (side(&points[..cut]), side(&points[cut..]));
    if let (Some(&(_, before)), Some(&(_, from))) = (line.last(), after.first()) {
        line.extend([(at, before), (at, from)]);
    }
    line.extend(after);
    line
}

/// How the sentence of a smoothed or jumpy series writes things.
pub(super) struct Words<'a> {
    pub(super) name: String,
    pub(super) value: &'a dyn Fn(f64) -> String,
    pub(super) x: &'a dyn Fn(f64) -> String,
    /// A unit that is a word, after its space.
    pub(super) unit: String,
    /// The values are percents themselves.
    pub(super) percent: bool,
    /// Higher is better, or lower, where `--better` says.
    pub(super) better: Option<bool>,
    /// The name of the x column.
    pub(super) counted: String,
    /// The line is its rows, so that a mean is called one.
    pub(super) means: bool,
}

impl Words<'_> {
    fn amount(&self, v: f64) -> String {
        format!("{}{}", (self.value)(v), self.unit)
    }

    /// A level told in round figures: whole from 20 up, and fine enough under 5
    /// that the percent beside it can be worked out from it.
    fn about(&self, v: f64) -> String {
        let fine = match v.abs() {
            20.0.. => 1.0,
            5.0.. => 10.0,
            _ => 100.0,
        };
        let round = (v * fine).round() / fine;
        (self.value)(round)
    }

    /// `30% lower`, or `5.1 points less` of a percent.
    fn apart(&self, before: f64, after: f64, more: &str, less: &str) -> String {
        let way = if after > before { more } else { less };
        if self.percent {
            let text = format!("{:.1}", (after - before).abs());
            let text = text.strip_suffix(".0").unwrap_or(&text);
            format!("{text} point{} {way}", if text == "1" { "" } else { "s" })
        } else if before > 0.0 && after >= 0.0 {
            format!("{} {way}", super::words::percent((after - before).abs() / before * 100.0))
        } else {
            way.to_string()
        }
    }
}

/// The place where the level of a jumpy series changed for good, the day of the
/// week taken off.
pub(super) fn step(axis: &Axis, points: &[(f64, f64)], log: bool) -> Option<usize> {
    match crate::stats::level(&level_values(axis, points), log) {
        Some(Level::Step(k)) => Some(k),
        _ => None,
    }
}

/// The variance of the mean of `part`: by its single values, or by the means
/// of runs of `block` where those say it is less sure, as it is where
/// neighbouring values lean on each other.
fn mean_variance(part: &[f64], block: usize) -> f64 {
    let of = |values: &[f64]| {
        let m = mean(values);
        let n = values.len() as f64;
        values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0) / n
    };
    let blocks: Vec<f64> = part.chunks_exact(block.max(1)).map(mean).collect();
    match blocks.len() {
        n if n >= 4 => of(part).max(of(&blocks)),
        _ => of(part),
    }
}

/// Whether the means of two parts lie [`ERRORS`] standard errors of their
/// difference apart, or more.
pub(super) fn apart(before: &[f64], after: &[f64]) -> bool {
    let error = (mean_variance(before, 7) + mean_variance(after, 7)).sqrt();
    before.len() > 1 && after.len() > 1 && (mean(after) - mean(before)).abs() > ERRORS * error
}

/// The rank correlation with time that period means need to bear out a change.
const BORNE_OUT: f64 = 0.5;

/// The standard errors the slope through all the rows lies from none where it
/// makes a change clear: more than two, as neighbouring rows hang together.
const SLOPE_ERRORS: f64 = 3.0;

/// Whether the straight line through every row runs the way of `change`, its
/// slope more than [`SLOPE_ERRORS`] standard errors from none: a slow drift
/// that the rows of two periods are too few to show. A dip at one end makes
/// such a slope by itself, so the drift has to show, by [`ERRORS`], without the
/// rows of the first period and without those of the last.
fn drifts(points: &[(f64, f64)], values: &[f64], change: f64, (head, tail): (usize, usize)) -> bool {
    // The slope of the rows in `held`, the way of the change, in its errors.
    let apart = |held: std::ops::Range<usize>| {
        let (points, values) = (&points[held.clone()], &values[held]);
        let n = values.len() as f64;
        if values.len() < 3 {
            return 0.0;
        }
        let x0 = points[0].0;
        let (mx, my) = (points.iter().map(|p| p.0 - x0).sum::<f64>() / n, mean(values));
        let (mut xx, mut xy) = (0.0, 0.0);
        for (p, v) in points.iter().zip(values) {
            let dx = p.0 - x0 - mx;
            (xx, xy) = (xx + dx * dx, xy + dx * (v - my));
        }
        if xx <= 0.0 {
            return 0.0;
        }
        let slope = xy / xx;
        let off: f64 =
            points.iter().zip(values).map(|(p, v)| (v - my - slope * (p.0 - x0 - mx)).powi(2)).sum();
        // Rows right on their line have no error to speak of.
        slope * change.signum() / (off / (n - 2.0) / xx).sqrt().max(f64::MIN_POSITIVE)
    };
    let n = values.len();
    apart(0..n) > SLOPE_ERRORS && apart(head.min(n)..n) > ERRORS && apart(0..n.saturating_sub(tail)) > ERRORS
}

/// Whether the change from the first whole period to the last is clear: their
/// means lie [`ERRORS`] standard errors of the single rows apart and the
/// periods in between move the same way, or the rows as a whole drift that way.
fn borne_out(axis: &Axis, points: &[(f64, f64)], values: &[f64], ends: &Ends) -> bool {
    let variance = |part: &[f64]| {
        let (m, n) = (mean(part), part.len() as f64);
        part.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0) / n
    };
    let change = mean(&ends.last) - mean(&ends.first);
    if ends.first.len() < 2 || ends.last.len() < 2 {
        return false;
    }
    if drifts(points, values, change, (ends.first.len(), ends.last.len())) {
        return true;
    }
    if change.abs() <= ERRORS * (variance(&ends.first) + variance(&ends.last)).sqrt() {
        return false;
    }
    let level: Vec<(f64, f64)> = points.iter().zip(values).map(|(p, &v)| (p.0, v)).collect();
    let means = periods_of(axis, points)
        .and_then(|(zone, candidates, _)| longest(zone, &level, candidates))
        .map(|found| found.1);
    // Of the periods in between, where there are enough to rank: the two ends
    // are what is being judged, and would vouch for themselves.
    means.is_some_and(|means| {
        let between = match means.len() {
            n if n >= 5 => &means[1..n - 1],
            _ => &means[..],
        };
        ranked(between) * change.signum() >= BORNE_OUT
    })
}

/// Spearman's rank correlation of the values with their order, ties sharing
/// their mean rank.
fn ranked(means: &[(f64, f64)]) -> f64 {
    let n = means.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| means[a].1.total_cmp(&means[b].1));
    let mut rank = vec![0.0; n];
    let mut i = 0;
    while i < n {
        let j = (i..n).find(|&j| means[order[j]].1 != means[order[i]].1).unwrap_or(n);
        for &k in &order[i..j] {
            rank[k] = (i + j - 1) as f64 / 2.0;
        }
        i = j;
    }
    let middle = (n as f64 - 1.0) / 2.0;
    let (mut both, mut time, mut ranks) = (0.0, 0.0, 0.0);
    for (k, r) in rank.iter().enumerate() {
        let (a, b) = (k as f64 - middle, r - middle);
        (both, time, ranks) = (both + a * b, time + a * a, ranks + b * b);
    }
    if time > 0.0 && ranks > 0.0 {
        both / (time * ranks).sqrt()
    } else {
        0.0
    }
}

/// The two ends of a series that are compared, and how a sentence names them.
struct Ends {
    first: Vec<f64>,
    last: Vec<f64>,
    /// `first 10 weeks`
    head: String,
    /// `last 10`
    tail: String,
}

/// A fifth of the span at each end. A time is counted in weeks, months, days or
/// hours; rows only where there is no time.
fn ends(axis: &Axis, x: &str, points: &[(f64, f64)], values: &[f64]) -> Ends {
    let n = points.len();
    let rows = |k: usize, word: &str| {
        let k = k.max(2).min(n / 2);
        Ends {
            first: values[..k].to_vec(),
            last: values[n - k..].to_vec(),
            head: format!("first {k} {word}"),
            tail: format!("last {k}"),
        }
    };
    let Axis::Time { zone, grain, .. } = axis else {
        let named = ["week", "day", "month", "year", "hour"]
            .into_iter()
            .find(|w| x.trim().eq_ignore_ascii_case(w));
        return rows(n / 5, &named.map_or("rows".to_string(), |w| format!("{w}s")));
    };
    let step = usual_step(points);
    let day = DAY_MS as f64;
    match grain {
        Grain::Year => return rows(n / 5, "years"),
        Grain::Month => return rows(n / 5, "months"),
        Grain::Day => {
            let (_, single) = day_single(zone, points);
            if single != "days" {
                return rows(n / 5, single);
            }
        }
        _ => {}
    }
    let (from, to) = (points[0].0, points[n - 1].0);
    let fifth = (to - from + step) / 5.0;
    let units = [(7.0 * day, "week"), (day, "day"), (3_600_000.0, "hour"), (60_000.0, "minute")];
    let Some(&(size, word)) = units.iter().find(|u| fifth >= 2.0 * u.0) else {
        return rows(n / 5, "readings");
    };
    let count = (fifth / size).round();
    let window = count * size;
    let first: Vec<f64> =
        points.iter().zip(values).filter(|p| p.0 .0 < from + window).map(|p| *p.1).collect();
    let last: Vec<f64> =
        points.iter().zip(values).filter(|p| p.0 .0 > to - window).map(|p| *p.1).collect();
    Ends {
        first,
        last,
        head: format!("first {count} {word}s"),
        tail: format!("last {count}"),
    }
}

/// How the two ends of a jumpy series compare: the change from one to the
/// other, or that there is none beyond the noise. The places `left` out, a
/// stretch told by itself, count at neither end.
pub(super) fn trend(
    axis: &Axis,
    points: &[(f64, f64)],
    left: Option<(usize, usize)>,
    words: &Words,
) -> String {
    let flat = level_values(axis, points);
    let kept: Vec<usize> =
        (0..points.len()).filter(|&i| left.is_none_or(|(a, b)| i < a || i >= b)).collect();
    let at: Vec<(f64, f64)> = kept.iter().map(|&i| points[i]).collect();
    let values: Vec<f64> = at.iter().map(|p| p.1).collect();
    let level: Vec<f64> = kept.iter().map(|&i| flat[i]).collect();
    let x = words.counted.as_str();
    let periods = end_periods(axis, &at);
    let (mut told, mut judged) = (ends(axis, x, &at, &values), ends(axis, x, &at, &level));
    if let Some([a, b]) = &periods {
        (told.first, told.last) = (values[a.0.clone()].to_vec(), values[b.0.clone()].to_vec());
        (judged.first, judged.last) = (level[a.0.clone()].to_vec(), level[b.0.clone()].to_vec());
    }
    let (first, last) = (mean(&told.first), mean(&told.last));
    // A mean is no finer than one decimal past the values, and has three
    // figures where it is large.
    let finest = 1 + decimals(&values);
    // Money is written to the cent, so it is rounded to one.
    let cents = tenth(1.234, words.value).contains("1.23");
    let round = |v: f64| match cents && v.abs() < 1000.0 {
        true => (v * 100.0).round() / 100.0,
        false => figures(v, 3, finest),
    };
    let shown = |v: f64| words.amount(round(v));
    // The unit is said with the change, and not again with each level.
    let level_of = |v: f64, again: bool| match again && !words.percent {
        true => (words.value)(round(v)),
        false => shown(v),
    };
    let both = |join: &str, again: bool| {
        let (a, b) = (level_of(first, again), level_of(last, true));
        match &periods {
            Some([head, tail]) => format!("{a} {}{join} {b} {}", head.1, tail.1),
            None => format!("{a} in the {}{join} {b} in the {}", told.head, told.tail),
        }
    };
    let number = |v: f64| crate::summary::printed(round(v), words.value);
    let size = (number(last) - number(first)).abs();
    let clear = match periods {
        Some(_) => borne_out(axis, &at, &level, &judged),
        None => apart(&judged.first, &judged.last),
    };
    if !clear || size == 0.0 {
        return meant(format!("no clear change: {}", both(",", false)), "no clear change: ", words);
    }
    let up = last > first;
    let verb = if up { "rose" } else { "fell" };
    // The difference of the two as they are printed, no rounder than they are.
    let size = (size * 1e6).round() / 1e6;
    let by = match words.percent {
        true => {
            let text = (words.value)(size);
            format!("{} point{}", text.trim_end_matches('%'), if size == 1.0 { "" } else { "s" })
        }
        false => words.amount(size),
    };
    // Of the two numbers as they stand in the sentence.
    let (first, last) = (number(first), number(last));
    let share = match !words.percent && first > 0.0 && last >= 0.0 {
        // From three times on, as many times as much reads better.
        true if last >= 3.0 * first => format!(" ({})", super::words::times(last / first)),
        true => format!(" ({})", super::words::percent((last - first).abs() / first * 100.0)),
        false => String::new(),
    };
    let judged = words.better.map_or("", |higher| if up == higher { ": better" } else { ": worse" });
    let name = &words.name;
    // Between two periods the share alone says the size.
    let size = match share.strip_prefix(" (").and_then(|s| s.strip_suffix(')')) {
        Some(share) if periods.is_some() => share.to_string(),
        _ => format!("{by}{share}"),
    };
    let said = format!("{name} {verb} {size}, from {}{judged}", both(" to", true));
    meant(said.trim_start().to_string(), ", from ", words)
}

/// Two means called so, after `lead`: `from mean 117 in Jan to 154 in Jun`. A
/// headline too long for the word keeps its figures.
fn meant(said: String, lead: &str, words: &Words) -> String {
    match words.means && said.chars().count() + 5 <= super::HEADLINE {
        true => said.replacen(lead, &format!("{lead}mean "), 1),
        false => said,
    }
}

/// The most decimals any of the values is written with, to four.
pub(super) fn decimals(values: &[f64]) -> i32 {
    let of = |v: f64| (0..4).find(|&d| (v * 10f64.powi(d) - (v * 10f64.powi(d)).round()).abs() < 1e-6);
    values.iter().map(|&v| of(v).unwrap_or(4)).max().unwrap_or(0)
}

/// A mean to a tenth, as `value` writes it: to the cent where it writes cents,
/// for `$7.10` of a mean of $7.14 is no such amount.
pub(super) fn tenth(v: f64, value: &dyn Fn(f64) -> String) -> String {
    // Written whole at this size: rounded once, or 27,033.45 becomes 27,034.
    let whole = value(v);
    if !whole.contains('.') {
        return whole;
    }
    let text = value((v * 10.0).round() / 10.0);
    let number = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    match number.rsplit_once('.').is_some_and(|(_, cents)| cents.len() == 2) {
        true => value((v * 100.0).round() / 100.0),
        false => text,
    }
}

/// `v` to `count` significant figures, with at most `finest` decimals.
pub(super) fn figures(v: f64, count: i32, finest: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let places = (count - 1 - v.abs().log10().floor() as i32).min(finest);
    match places >= 0 {
        true => (v * 10f64.powi(places)).round() / 10f64.powi(places),
        false => (v / 10f64.powi(-places)).round() * 10f64.powi(-places),
    }
}

/// [`trend`] of a series long enough to be told by its first and last periods.
pub(super) fn between_periods(axis: &Axis, points: &[(f64, f64)], words: &Words) -> Option<String> {
    end_periods(axis, points).map(|_| trend(axis, points, None, words))
}

/// The means before `at` and from it on, and whether noise explains them.
pub(super) fn split(axis: &Axis, points: &[(f64, f64)], at: f64, label: &str, words: &Words) -> Option<String> {
    let cut = points.partition_point(|p| p.0 < at);
    if cut == 0 || cut == points.len() {
        return None;
    }
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let (b, a) = (mean(&values[..cut]), mean(&values[cut..]));
    let x = (words.x)(at);
    let name = if label == x || label.is_empty() { String::new() } else { format!(" ({label})") };
    let shown = |v: f64| {
        let text = tenth(v, words.value);
        match words.percent && !text.ends_with('%') {
            true => format!("{text}%"),
            false => format!("{text}{}", words.unit),
        }
    };
    let flat = level_values(axis, points);
    // Within what the day-to-day noise explains, or as the numbers print.
    if !apart(&flat[..cut], &flat[cut..]) || shown(b) == shown(a) {
        let (b, a) = (shown(b), shown(a));
        let led = if words.name.is_empty() { String::new() } else { format!("{}: ", words.name) };
        return Some(format!("{led}no clear change at {x}{name}: averaged {b} before, {a} after"));
    }
    let said = format!(
        "{} averaged {} before {x}{name} and {} from then on: {}",
        words.name,
        shown(b),
        shown(a),
        words.apart(b, a, "more", "less")
    );
    Some(said.trim_start().to_string())
}

/// What a smoothed series has to say: a change of level on its day; else how
/// its two ends compare, and a stretch at another level.
pub(super) fn sentence(axis: &Axis, points: &[(f64, f64)], smooth: &Smooth, words: &Words, log: bool) -> String {
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let per = match smooth.single {
        // `114 signups a day` says the period itself.
        _ if rate_free(&words.unit).1 => "",
        // A wait or a rate is not so much a day: only what adds up is.
        _ if ![&words.name, &words.unit].into_iter().any(|n| super::line::flow(n)) => "",
        "days" => " a day",
        "weeks" => " a week",
        "months" => " a month",
        _ => "",
    };
    if let Some(k) = step(axis, points, log) {
        let (before, after) = (mean(&values[..k]), mean(&values[k..]));
        let verb = if after > before { "rose" } else { "dropped" };
        let x = (words.x)(points[k].0);
        let when = crate::summary::on_day(&x);
        let judged = words.better.map_or("", |higher| {
            if (after > before) == higher { ": better" } else { ": worse" }
        });
        let said = format!(
            "{} {verb} from about {}{}{per} to about {} {when} {x}, {}{judged}",
            words.name,
            words.about(before),
            // `about 114 a day`, where the series is named by its unit.
            if words.unit.trim() == words.name { "" } else { words.unit.as_str() },
            words.about(after),
            words.apart(before, after, "higher", "lower")
        );
        return said.trim_start().to_string();
    }
    // A short stretch at another level is told by itself: the rise or fall is
    // judged by the rest.
    let stretch = crate::stats::stretch(&values).filter(|(a, b)| (b - a) * 4 < values.len());
    let trend = trend(axis, points, stretch, words);
    let fine = if values.iter().all(|v| v.fract() == 0.0) { 10.0 } else { 100.0 };
    let shown = |v: f64| words.amount((v * fine).round() / fine);
    match stretch {
        Some((a, b)) => {
            let inside = mean(&values[a..b]);
            let outside: Vec<f64> = values[..a].iter().chain(&values[b..]).copied().collect();
            format!(
                "{trend}; {} from {} to {}, {} before and after",
                shown(inside),
                (words.x)(points[a].0),
                (words.x)(points[b - 1].0),
                shown(mean(&outside))
            )
        }
        _ => trend,
    }
}

/// The mark of a change of level found in a jumpy series: its x, and the
/// change with its sign and day.
pub(super) fn step_mark(axis: &Axis, points: &[(f64, f64)], words: &Words, log: bool) -> Option<(f64, String)> {
    let k = step(axis, points, log)?;
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let (before, after) = (mean(&values[..k]), mean(&values[k..]));
    let sign = if after > before { "+" } else { "−" };
    let size = words.about((after - before).abs());
    // A unit that is a phrase stands in the heading alone.
    let unit = Some(&words.unit).filter(|u| !u.trim().contains(' ')).map_or("", |u| u.as_str());
    Some((points[k].0, format!("{sign}{size}{unit}, {}", (words.x)(points[k].0))))
}

/// A unit without the period it is a rate by, and whether it had one:
/// `kWh per week`, `signups a day`, `km/day`.
pub(super) fn rate_free(unit: &str) -> (&str, bool) {
    for period in ["second", "minute", "hour", "day", "week", "month", "quarter", "year"] {
        for before in [" a ", " an ", " per ", "/"] {
            if let Some(base) = unit.strip_suffix(&format!("{before}{period}")) {
                return (base.trim_end(), true);
            }
        }
    }
    (unit, false)
}

/// The x as a day, for marks.
pub(super) fn day_of(axis: &Axis, range: (f64, f64), x: f64) -> String {
    let text = line::short_x(axis, range, x);
    match text.split_once(", ") {
        Some((day, rest)) if rest.contains(':') => day.to_string(),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise from -1 to 1 that is the same in every run.
    fn noise(i: usize) -> f64 {
        let x = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        ((x ^ (x >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 40) as f64 / 8_388_608.0 - 1.0
    }

    #[test]
    fn noise_and_waves_hold_no_spike_and_one_put_there_is_found() {
        for seed in 0..200 {
            let n = 200 + seed * 37 % 1800;
            let e = |i: usize| (0..4).map(|k| noise(i + k * 3001 + seed * 10_007)).sum::<f64>();
            let mut points: Vec<(f64, f64)> = (0..n)
                .map(|i| {
                    let shape = match seed % 4 {
                        0 => 0.0,
                        1 => 20.0 * (i as f64 / 45.0).sin(),
                        2 => i as f64 / 20.0,
                        _ => 25.0 * (i % 144) as f64 / 144.0,
                    };
                    (i as f64, 50.0 + shape + 2.0 * e(i))
                })
                .collect();
            assert!(spikes(&points).1.is_empty(), "series {seed}: {:?}", spikes(&points));
            let at = n / 3 + seed % 50;
            for p in &mut points[at..=at + seed % 6] {
                p.1 += 60.0;
            }
            let found = spikes(&points).1;
            assert_eq!(found.len(), 1, "series {seed}: {found:?}");
            assert_eq!(found[0].run, (at, at + seed % 6), "series {seed}");
        }
    }
}
