//! `--gap`, and a close race of running totals unasked: lines that run
//! together, drawn as each one's distance behind
//! whichever is highest at that x. A race of running totals is a bundle of
//! lines on its own axis; the distances between them are what it is about.

use super::line::{Axis, Data, Series};
use crate::scale::Grain;

/// A race, told from its values before they became distances.
pub(super) struct Race {
    /// The name and last value of the one that ends first.
    pub first: (String, f64),
    /// The next one and how far behind it ends.
    pub second: (String, f64),
    /// How often one takes the lead from another. A tie leaves it where it was.
    pub changes: usize,
    /// Who was alone in front at the most xs, at how many, and out of how
    /// many.
    pub longest: (String, usize, usize),
    /// The xs at which two or more share the lead, and what an x is.
    pub tied: usize,
    pub each: &'static str,
    /// Series far behind the rest and never in the lead, left out of the plot,
    /// and the least of their final distances.
    pub dropped: Vec<String>,
    pub beyond: f64,
    /// A running total without a row at some x was taken to stand where it
    /// stood before.
    pub carried: bool,
    /// Xs left out because a line has no value there, and all xs.
    pub unknown: (usize, usize),
}

/// One x that two or more series stand at.
struct Lead {
    x: f64,
    /// The highest value there, and the highest of another series.
    high: f64,
    next: f64,
    /// Who holds it: the holder before, if it is among them.
    leader: usize,
    /// What each series stands at there, if it stands anywhere.
    at: Vec<Option<f64>>,
}

/// The xs of a race, and what it took to tell them.
struct Leads {
    list: Vec<Lead>,
    /// A running total without a row at an x was taken to stand where it stood.
    carried: bool,
    /// Xs left out, as a line that is not a total has no value there but has
    /// one on both sides: who leads there is not known. And all xs with a value.
    unknown: usize,
    xs: usize,
}

/// Whether every series is a running total: two values or more that never
/// decrease. Such a one stands at its last value where it has no row.
fn totals(series: &[Series]) -> bool {
    series.iter().all(|s| {
        let values: Vec<f64> = s.drawn().map(|p| p.1).collect();
        values.len() >= 2 && values.windows(2).all(|w| w[0] <= w[1])
    })
}

/// The last value of each run of points at one x.
fn stands(series: &Series) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for point in series.drawn() {
        match out.last_mut() {
            Some(last) if last.0 == point.0 => *last = point,
            _ => out.push(point),
        }
    }
    out
}

fn leads(series: &[Series]) -> Leads {
    let totals = totals(series);
    let own: Vec<Vec<(f64, f64)>> = series.iter().map(stands).collect();
    let mut xs: Vec<f64> = own.iter().flatten().map(|p| p.0).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let mut next = vec![0usize; series.len()];
    let mut out = Leads { list: Vec::new(), carried: false, unknown: 0, xs: xs.len() };
    for &x in &xs {
        let (mut unknown, mut carried) = (false, false);
        let at: Vec<Option<f64>> = (0..series.len())
            .map(|i| {
                let (points, k) = (&own[i], &mut next[i]);
                if points.get(*k).is_some_and(|p| p.0 == x) {
                    *k += 1;
                    return Some(points[*k - 1].1);
                }
                // Before its first value a series is not in the race yet.
                let before = k.checked_sub(1).map(|b| points[b].1);
                if totals {
                    carried |= before.is_some();
                    return before;
                }
                unknown |= before.is_some() && *k < points.len();
                None
            })
            .collect();
        if unknown {
            out.unknown += 1;
            continue;
        }
        if at.iter().flatten().count() < 2 {
            continue;
        }
        let high = at.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max);
        out.carried |= carried;
        out.list.push(Lead { x, high, next: high, leader: 0, at });
    }
    hold(&mut out.list);
    out
}

/// Say who holds the lead at each x. A tie leaves it where it was; when the
/// holder is not among those level, it goes to the one of them that is in
/// front the longest from there, so that no change of hands is counted that
/// sharing the lead would not need.
fn hold(leads: &mut [Lead]) {
    let level = |lead: &Lead, i: usize| lead.at[i] == Some(lead.high);
    let mut holder: Option<usize> = None;
    for k in 0..leads.len() {
        if !holder.is_some_and(|i| level(&leads[k], i)) {
            let mut among: Vec<usize> = (0..leads[k].at.len()).filter(|&i| level(&leads[k], i)).collect();
            for later in &leads[k + 1..] {
                if among.len() < 2 {
                    break;
                }
                let still: Vec<usize> = among.iter().copied().filter(|&i| level(later, i)).collect();
                if still.is_empty() {
                    break;
                }
                among = still;
            }
            holder = among.first().copied();
        }
        let lead = &mut leads[k];
        lead.leader = holder.unwrap_or(0);
        let rest = lead.at.iter().enumerate().filter(|(i, _)| *i != lead.leader);
        lead.next = rest.filter_map(|(_, v)| *v).fold(f64::NEG_INFINITY, f64::max);
    }
}

/// What each series stands at where the race ends, the highest first.
fn finish(end: &Lead) -> Vec<(usize, f64)> {
    let mut ends: Vec<(usize, f64)> =
        end.at.iter().enumerate().filter_map(|(i, v)| Some((i, (*v)?))).collect();
    ends.sort_by(|a, b| b.1.total_cmp(&a.1));
    ends
}

/// How many of the `gaps`, rising from zero, are in the race: all, unless one
/// step between two of them is more than half of the whole spread.
fn contenders(gaps: &[f64]) -> usize {
    let spread = gaps.last().copied().unwrap_or(0.0);
    (2..gaps.len()).find(|&i| (gaps[i] - gaps[i - 1]) * 2.0 > spread).unwrap_or(gaps.len())
}

/// The points of `one`, series `i`, as distances behind the leader at every x
/// of the race it stands at. A blank cell stays blank.
fn distances(one: &Series, i: usize, leads: &[Lead]) -> Vec<(f64, Option<f64>)> {
    let mut blank: Vec<f64> = one.points.iter().filter(|p| p.1.is_none()).map(|p| p.0).collect();
    blank.sort_by(f64::total_cmp);
    let own = stands(one);
    let has = |x: f64| own.binary_search_by(|p| p.0.total_cmp(&x)).is_ok();
    let leads = leads.iter().filter_map(|l| {
        if !has(l.x) && blank.binary_search_by(|b| b.total_cmp(&l.x)).is_ok() {
            return Some((l.x, None));
        }
        Some((l.x, Some(l.at[i]? - l.high)))
    });
    leads.collect()
}

/// The points of running totals as a race draws them: one at every x from
/// their first on, the last total standing where there is no row. `None` where
/// no series lacks a row, or where they are not totals.
pub(super) fn carried(series: &[Series]) -> Option<Vec<Vec<(f64, f64)>>> {
    if !totals(series) {
        return None;
    }
    let leads = leads(series);
    let at = |i: usize| leads.list.iter().filter_map(|l| Some((l.x, l.at[i]?))).collect();
    leads.carried.then(|| (0..series.len()).map(at).collect())
}

/// Turn the values of `data` into distances behind the leader, in the order
/// they end. `None`, and `data` as it was, when no two series share an x.
pub(super) fn behind(data: &mut Data, top: Option<usize>) -> Option<Race> {
    let Leads { list: leads, carried, unknown, xs } = leads(&data.series);
    let last = leads.last()?;
    let high = last.high;
    let ends = finish(last);
    let gaps: Vec<f64> = ends.iter().map(|e| high - e.1).collect();
    // The values of a group column stay as they are written.
    let grouped = data.is_grouped();
    let name = |i: usize| match grouped {
        true => data.series[i].name.replace(char::is_control, " "),
        false => super::words::spaced(&data.series[i].name, None),
    };
    let led = |i: usize| leads.iter().filter(|l| l.leader == i).count();
    // Who is alone in front at each x, where one is.
    let alone: Vec<usize> = leads.iter().filter(|l| l.next < l.high).map(|l| l.leader).collect();
    let days = |i: usize| alone.iter().filter(|&&a| a == i).count();
    let longest = (0..data.series.len()).rev().max_by_key(|&i| days(i))?;
    let first = ends.first()?.0;
    let mut race = Race {
        first: (name(first), high),
        second: (name(ends.get(1)?.0), gaps[1]),
        changes: alone.windows(2).filter(|w| w[0] != w[1]).count(),
        longest: (name(longest), days(longest), leads.len()),
        tied: leads.len() - alone.len(),
        each: match &data.axis {
            Axis::Time { grain: Grain::Day, .. } => "days",
            Axis::Time { grain: Grain::Month, .. } => "months",
            Axis::Time { grain: Grain::Year, .. } => "years",
            Axis::Time { .. } => "times",
            _ => "x values",
        },
        dropped: Vec::new(),
        beyond: f64::INFINITY,
        carried,
        unknown: (unknown, xs),
    };
    let cut = top.unwrap_or_else(|| contenders(&gaps)).max(2);
    let mut order: Vec<usize> = Vec::new();
    for (place, &(i, _)) in ends.iter().enumerate() {
        if place < cut || (top.is_none() && led(i) > 0) {
            order.push(i);
        } else {
            race.dropped.push(name(i));
            race.beyond = race.beyond.min(gaps[place]);
        }
    }
    // One that stopped before the end is kept, after those that did not.
    let stopped = (0..data.series.len()).filter(|i| ends.iter().all(|e| e.0 != *i));
    order.extend(stopped.take(cut.saturating_sub(ends.len())));
    for (i, one) in data.series.iter_mut().enumerate() {
        let rows = stands(one).len();
        one.points = distances(one, i, &leads);
        // What carried totals added to the rows.
        one.carried = one.drawn().count().saturating_sub(rows);
    }
    let mut series: Vec<Option<Series>> = data.series.drain(..).map(Some).collect();
    data.series = order.into_iter().filter_map(|i| series[i].take()).collect();
    Some(race)
}

impl Race {
    /// The sentence: who won, by how much, and how the lead went.
    pub fn sentence(&self, value: &dyn Fn(f64) -> String) -> String {
        let ((first, total), (second, gap)) = (&self.first, &self.second);
        let end = if *gap == 0.0 {
            format!("{first} and {second} end level at {}", value(*total))
        } else {
            format!("{first} ends first at {}, {} ahead of {second}", value(*total), value(*gap))
        };
        let (leader, at, of) = &self.longest;
        let (each, tied) = (self.each, self.tied);
        let ties = match tied {
            0 => String::new(),
            1 => format!("; 1 {} tied", each.strip_suffix('s').unwrap_or(each)),
            n => format!("; {n} {each} tied"),
        };
        let longest = format!("{leader} led longest ({at} of {of} {each}{ties})");
        let lead = match self.changes {
            _ if *at == 0 => "the lead was always shared".to_string(),
            0 if tied == 0 => format!("{leader} led throughout"),
            0 => format!("only {leader} ever led alone ({at} of {of} {each}{ties})"),
            1 => format!("the lead changed hands once, {longest}"),
            n => format!("the lead changed hands {n} times, {longest}"),
        };
        format!("{end}; {lead}")
    }

    /// What was done to tell the race, where the rows alone did not.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.carried {
            notes.push("where a line has no row, its last total stands".to_string());
        }
        if let (left @ 1.., of) = self.unknown {
            notes.push(format!("{left} of {of} x values left out: a line has no value there"));
        }
        notes
    }
}

/// Whether every series of `data` is a running total: it never decreases, over
/// as many points as a race has or more.
pub(super) fn running(data: &Data) -> bool {
    data.series.iter().all(|s| {
        let values: Vec<f64> = s.drawn().map(|p| p.1).collect();
        values.len() >= RACE && values.windows(2).all(|w| w[0] <= w[1])
    })
}

/// The least xs a race has.
const RACE: usize = 8;

/// Whether the lines of `data` are a race a reader cannot follow on their own
/// axis, where a row is worth `row`: the lead changes hands, and the first two
/// are within a row of each other at half of the xs or more.
pub(super) fn close(data: &Data, row: f64) -> bool {
    let leads = leads(&data.series).list;
    let near = leads.iter().filter(|l| l.high - l.next < row).count();
    let changes = leads.windows(2).any(|w| w[0].leader != w[1].leader);
    leads.len() >= RACE && near * 2 >= leads.len() && changes
}
