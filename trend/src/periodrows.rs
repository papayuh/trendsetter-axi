//! Rows of events counted, totalled or averaged by period, and by group where
//! one is named, as a table of its own that is drawn as lines.

use crate::chart::bar::ratio_of;
use crate::data::load::parse_str;
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::num::group_thousands;
use crate::scale::Grain;
use crate::time::{DateTime, Per, Zone};
use std::collections::HashMap;

/// The most groups that each have a line; with more, one of them is the rest.
const GROUPS: usize = 6;
/// The most periods that are drawn.
const MOST_PERIODS: i64 = 2000;
const DAY: i64 = 86_400_000;

/// What is made of the rows of a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Count,
    Sum,
    Mean,
}

/// What one period and group hold: the total of the values, how many rows
/// gave one, and the two sums of a ratio.
#[derive(Default)]
struct Held {
    sum: f64,
    seen: usize,
    over: f64,
    under: f64,
}

/// One row per period (and group) of `table`, with the number of its rows, or
/// the total or mean of `value`. A first or last period that the rows do not
/// fill is left out, and a note says so.
///
/// A period without rows counts 0. Without a value to average or total it is
/// left empty; only the totals of groups are 0 there, as they always were.
pub fn by_period(
    table: &Table,
    time: usize,
    group: Option<usize>,
    value: Option<usize>,
    measure: Measure,
    per: Per,
    zone: &Zone,
) -> Result<Table> {
    let column = &table.columns[time];
    // Naive times are counted as written; zoned ones in --tz.
    let naive = |v: &Value| matches!(v, Value::Time { naive: true, .. });
    let zone = if column.values.iter().any(naive) { &Zone::Utc } else { zone };
    // A ratio's mean is one sum over the other, as for bars.
    let ratio = value.filter(|_| measure == Measure::Mean).and_then(|y| ratio_of(table, y));
    // The time and group of each row that has both, and what it adds.
    let rows: Vec<(i64, String, f64, usize)> = column
        .values
        .iter()
        .enumerate()
        .filter_map(|(row, v)| {
            let Value::Time { ms, .. } = v else {
                return None;
            };
            let name = group.map_or_else(String::new, |g| {
                table.columns[g].label(row).unwrap_or_else(|| "(blank)".to_string())
            });
            let adds = match value {
                None => 1.0,
                Some(y) => match table.columns[y].values[row] {
                    Value::Num(n) => n,
                    _ => return None,
                },
            };
            Some((zone.wall_ms(*ms), name, adds, row))
        })
        .collect();
    let mut times: Vec<i64> = rows.iter().map(|r| r.0).collect();
    times.sort_unstable();
    times.dedup();
    let (Some(&min), Some(&max)) = (times.first(), times.last()) else {
        return Err(Error::new(format!("column '{}' has no times", column.name))
            .hint("pass a column of times with -x"));
    };
    let (mut from, mut to) = (per.index(min), per.index(max));
    if to - from >= MOST_PERIODS {
        return Err(Error::new(format!("--per {}: too many periods to draw", per.name()))
            .hint("pick a longer period"));
    }
    // A period at either end is part of one where the rows stop short of its
    // end by more than their usual step and more than a tenth of it (a week
    // at most): a day or two without an event is no part period.
    let dated: Vec<i64> = {
        let mut days: Vec<i64> = times.iter().map(|t| t.div_euclid(DAY) * DAY).collect();
        days.dedup();
        if per == Per::Day { times.clone() } else { days }
    };
    let (mut first_part, mut last_part) = (None, None);
    if per != Per::Day && dated.len() > 1 {
        let mut gaps: Vec<i64> = dated.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_unstable();
        let step = gaps[(gaps.len() - 1) / 2];
        let monthly = matches!(Grain::of(dated.iter().copied(), &Zone::Utc), Grain::Month | Grain::Year);
        // Dates of months and years name whole periods.
        if !monthly {
            let start = per.start(from).to_ms();
            let end = per.start(to + 1).to_ms();
            let held = |i: i64| rows.iter().filter(|r| per.index(r.0) == i).count();
            let name = per.name();
            let short = |length: i64| step.max((length / 10).min(7 * DAY));
            if to > from && dated[0] - start > short(per.start(from + 1).to_ms() - start) {
                first_part = Some(format!("the first {name} is not whole ({} rows)", group_thousands(&held(from).to_string())));
            }
            let began = per.start(to).to_ms();
            if to > from && end - DAY - dated[dated.len() - 1] > short(end - began) {
                last_part = Some(format!("the last {name} is not whole ({} rows)", group_thousands(&held(to).to_string())));
            }
        }
    }
    from += i64::from(first_part.is_some());
    to -= i64::from(last_part.is_some());
    if from > to {
        return Err(Error::new(format!("no whole {} of rows to draw", per.name()))
            .hint("pick a shorter period"));
    }
    let kept: Vec<&(i64, String, f64, usize)> =
        rows.iter().filter(|r| (from..=to).contains(&per.index(r.0))).collect();
    // The groups by what they come to, the largest first.
    let mut totals: Vec<(String, f64, usize)> = Vec::new();
    let mut where_in: HashMap<&str, usize> = HashMap::new();
    for (i, r) in kept.iter().enumerate() {
        // Means do not add up: their groups are ranked by their rows.
        let adds = if measure == Measure::Mean { 1.0 } else { r.2 };
        match where_in.get(r.1.as_str()) {
            Some(&k) => totals[k].1 += adds,
            None => {
                where_in.insert(&r.1, totals.len());
                totals.push((r.1.clone(), adds, i));
            },
        }
    }
    totals.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then(a.2.cmp(&b.2)));
    let pooled = totals.len() > GROUPS;
    let own = if pooled { GROUPS - 1 } else { totals.len() };
    let mut names: Vec<String> = totals.iter().take(own).map(|t| t.0.clone()).collect();
    // Two groups stand in the order they first appear, as a file of them does.
    if totals.len() == 2 && totals[1].2 < totals[0].2 {
        names.swap(0, 1);
    }
    if pooled {
        names.push("other".to_string());
    }
    let mut sums: HashMap<(i64, usize), Held> = HashMap::new();
    for r in &kept {
        let k = names.iter().position(|n| *n == r.1).unwrap_or(names.len() - 1);
        let held = sums.entry((per.index(r.0), k)).or_default();
        held.sum += r.2;
        held.seen += 1;
        if let Some((over, under)) = ratio.and_then(|ratio| ratio.parts(table, r.3)) {
            held.over += over;
            held.under += under;
        }
    }
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let y_name = value.map_or("count", |y| &table.columns[y].name);
    let x_name = match per {
        Per::Year | Per::Decade => "year",
        _ => &column.name,
    };
    let group_head = group.map_or_else(String::new, |g| format!("{},", quote(&table.columns[g].name)));
    let mut csv = format!("{},{group_head}{}\n", quote(x_name), quote(y_name));
    let zero = measure == Measure::Count || measure == Measure::Sum && group.is_some();
    let mut gaps = 0;
    for i in from..=to {
        let d: DateTime = per.start(i);
        let written = match per {
            Per::Day | Per::Week => format!("{:04}-{:02}-{:02}", d.year, d.month, d.day),
            Per::Month => format!("{:04}-{:02}", d.year, d.month),
            Per::Quarter => format!("{:04}-Q{}", d.year, (d.month - 1) / 3 + 1),
            Per::Year | Per::Decade => d.year.to_string(),
        };
        for (k, name) in names.iter().enumerate() {
            let held = sums.get(&(i, k));
            let v = match (measure, held) {
                (Measure::Mean, Some(h)) => match ratio {
                    Some(ratio) => ratio.of((h.over, h.under)),
                    None => Some(h.sum / h.seen as f64),
                },
                (_, Some(h)) => Some(h.sum),
                (_, None) => zero.then_some(0.0),
            };
            gaps += usize::from(v.is_none());
            let v = v.map_or_else(String::new, |v| crate::num::tidy(v).to_string());
            let name = group.map_or_else(String::new, |_| format!("{},", quote(name)));
            csv.push_str(&format!("{written},{name}{v}\n"));
        }
    }
    // The generated text is CSV whatever the original file's extension was.
    let mut out = parse_str(&csv, "periodrows.csv")?;
    out.source_name = table.source_name.clone();
    let y_at = out.columns.len() - 1;
    out.columns[y_at].unit = value.and_then(|y| table.columns[y].unit);
    out.lines = Vec::new();
    let what = match value {
        None => "rows counted".to_string(),
        Some(y) => {
            let made = if measure == Measure::Mean { "averaged" } else { "totalled" };
            format!("{} {made}", table.columns[y].name)
        }
    };
    let weeks = if per == Per::Week { ", each dated by its Monday" } else { "" };
    let mut note = format!("{what} by {}{weeks}", per.name());
    if pooled {
        note += &format!("; other is {} groups together", totals.len() - own);
    }
    for part in [first_part, last_part].into_iter().flatten() {
        note += &format!("; {part} and is left out");
    }
    let without = table.row_count - rows.len();
    if without > 0 {
        note += &format!("; {} rows without a time or a value are left out", group_thousands(&without.to_string()));
    }
    if gaps > 0 {
        let s = if gaps == 1 { "" } else { "s" };
        note += &format!("; {gaps} empty value{s} where a {} has none", per.name());
    }
    out.notes = table.notes.clone();
    out.notes.push(note);
    Ok(out)
}
