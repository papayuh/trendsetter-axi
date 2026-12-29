//! Names ranked by a count beside the column it is a part of: the one with the
//! most failures may only be the one with the most runs.

use super::number;
use crate::chart::{words, Better, End, Options, HEADLINE};
use crate::data::Table;

/// Columns that hold all there were of something.
const WHOLES: [&str; 28] = [
    "runs", "total", "attempts", "visits", "requests", "orders", "tests", "trials", "sent", "calls", "sessions",
    "patients", "games", "flights", "rides", "population", "views", "jobs", "builds", "shipments", "deliveries",
    "impressions", "users", "customers", "trips", "applications", "applicants", "students",
];
/// A share of fewer than this says little.
const FEW: f64 = 20.0;

/// The one column that `value` counts a part of, where every row has both.
fn whole_of(table: &Table, name: usize, value: usize) -> Option<usize> {
    let rows = 0..table.row_count;
    let at = |c: usize, row: usize| number(&table.columns[c].values[row]);
    let count = |v: f64| v >= 0.0 && v.fract() == 0.0;
    let is_whole = |c: usize| {
        let header = table.columns[c].name.to_lowercase();
        let named = header.split(['_', ' ', '-']).any(|w| WHOLES.contains(&w));
        named
            && rows.clone().all(|r| match (at(value, r), at(c, r)) {
                (Some(part), Some(all)) => count(part) && count(all) && part <= all && all >= FEW,
                _ => false,
            })
    };
    let mut found = (0..table.columns.len()).filter(|&c| c != name && c != value && is_whole(c));
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// The headline of bars of a count, with who leads by the share it is, where
/// that is another name than who leads by the count.
pub(super) fn told(said: &str, table: &Table, name: usize, value: usize, opts: &Options) -> Option<String> {
    if table.row_count < 2 || table.columns[value].unit.is_some() {
        return None;
    }
    let whole = whole_of(table, name, value)?;
    let mut rows: Vec<(String, f64, f64)> = Vec::new();
    for row in 0..table.row_count {
        let who = crate::chart::bar::name_of(&table.columns[name], row);
        // The shares of several rows of one name are not what was drawn.
        if rows.iter().any(|r| r.0 == who) {
            return None;
        }
        rows.push((who, number(&table.columns[value].values[row])?, number(&table.columns[whole].values[row])?));
    }
    let highest = opts.leading() == End::Highest;
    let first = |of: &dyn Fn(&(String, f64, f64)) -> f64| {
        let sign = if highest { 1.0 } else { -1.0 };
        let most = rows.iter().map(|r| of(r) * sign).fold(f64::NEG_INFINITY, f64::max);
        let held: Vec<usize> = (0..rows.len()).filter(|&i| of(&rows[i]) * sign == most).collect();
        held
    };
    let (by_count, by_share) = (first(&|r| r.1), first(&|r| r.1 / r.2));
    let [one] = by_share[..] else {
        return None;
    };
    if by_count.contains(&one) {
        return None;
    }
    let (who, part, all) = &rows[one];
    let word = match (opts.better, highest) {
        (Some(Better::Higher), true) | (Some(Better::Lower), false) => "best",
        (Some(_), _) => "worst",
        (None, true) => "highest",
        (None, false) => "lowest",
    };
    let of = words::spaced(&words::for_people(&table.columns[whole].name, None), None);
    let share = words::percent(part / all * 100.0);
    let lead = said.split("; ").next().unwrap_or_default();
    let by_rate = format!("as a share of {of}, {who} is {word}: {share}");
    let fits = |s: &String| s.chars().count() <= HEADLINE;
    [format!("{lead}; {by_rate}"), format!("{by_rate} ({part} of {all})"), by_rate].into_iter().find(fits)
}
