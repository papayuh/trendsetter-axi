//! Whether names have an order of their own.
//!
//! Months, weekdays, sizes, versions, ranges and numbered names do. Cities and
//! endpoints do not, and their bars are easier to read largest first.

use crate::time::{days_from_civil, month_len};

const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december",
];
const DAYS: [&str; 7] = [
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
];
/// Words that belong together, each with its place. Names must all come from
/// one list.
const SCALES: [&[(&str, u32)]; 5] = [
    &[
        ("xxs", 0), ("xs", 1), ("s", 2), ("small", 2), ("m", 3), ("medium", 3), ("l", 4),
        ("large", 4), ("xl", 5), ("xxl", 6), ("xxxl", 7),
    ],
    &[
        ("none", 0), ("info", 1), ("very low", 1), ("low", 2), ("moderate", 3), ("medium", 3),
        ("high", 4), ("very high", 5), ("critical", 6),
    ],
    &[
        ("trace", 0), ("debug", 1), ("info", 2), ("notice", 3), ("warn", 4), ("warning", 4),
        ("error", 5), ("critical", 6), ("fatal", 7),
    ],
    &[
        ("strongly disagree", 0), ("disagree", 1), ("neutral", 2), ("agree", 3),
        ("strongly agree", 4),
    ],
    &[("morning", 0), ("noon", 1), ("afternoon", 2), ("evening", 3), ("night", 4)],
];

/// A full name or its first three letters or more (`Sep`, `Sept`, `Tues.`).
fn calendar(name: &str, list: &[&str]) -> Option<f64> {
    let name = name.trim_end_matches('.');
    if name.len() < 3 {
        return None;
    }
    list.iter()
        .position(|full| full.starts_with(name))
        .map(|i| i as f64)
}

/// Whether the names are all months, or all weekdays.
pub fn is_calendar(names: &[String]) -> bool {
    !names.is_empty() && calendar_order(names).is_some()
}

/// The names in calendar order, Monday or January first, when all are weekdays
/// or all are months; `None` otherwise. Names of one day or month keep the
/// order they came in.
pub fn calendar_order(names: &[String]) -> Option<Vec<usize>> {
    let ranks = |list: &[&str]| -> Option<Vec<f64>> {
        names.iter().map(|n| calendar(&n.trim().to_lowercase(), list)).collect()
    };
    let ranks = ranks(&DAYS).or_else(|| ranks(&MONTHS))?;
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&a, &b| ranks[a].total_cmp(&ranks[b]));
    Some(order)
}

/// The numbers in a name and the text around them, letters lowered:
/// `v1.12.0` gives `("v.." , [1, 12, 0])`.
fn split_numbers(name: &str) -> (String, Vec<f64>) {
    let mut shape = String::new();
    let mut numbers = Vec::new();
    let mut digits = String::new();
    for c in name.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            numbers.push(digits.parse().unwrap_or(f64::INFINITY));
            digits.clear();
            shape.push('#');
        }
        // `1,000` is one number to a reader and two here; the order is the
        // same either way.
        if c != '\0' && !c.is_whitespace() {
            shape.extend(c.to_lowercase());
        }
    }
    (shape, numbers)
}

/// What a numbered name is of, without the marks a range uses.
fn stem(shape: &str) -> String {
    shape
        .chars()
        .filter(|c| !"#.,-–—_+<>=≤≥~()[]".contains(*c))
        .collect::<String>()
        .replace("to", "")
}

/// Compared left to right: `[1, 2]` before `[1, 10]`.
type Key = Vec<f64>;

/// The place of every name when all of them share one natural order.
pub fn keys(names: &[String]) -> Option<Vec<Key>> {
    if names.len() < 2 {
        return None;
    }
    let low: Vec<String> = names.iter().map(|n| n.trim().to_lowercase()).collect();
    let all = |of: &dyn Fn(&str) -> Option<f64>| -> Option<Vec<Key>> {
        low.iter().map(|n| of(n).map(|v| vec![v])).collect()
    };
    let list = |words: &[(&str, u32)], n: &str| {
        words.iter().find(|w| w.0 == n).map(|w| f64::from(w.1))
    };
    if let Some(k) = all(&|n| calendar(n, &MONTHS)).or_else(|| all(&|n| calendar(n, &DAYS))) {
        return Some(k);
    }
    for words in SCALES {
        if let Some(k) = all(&|n| list(words, n)) {
            return Some(k);
        }
    }
    // Years with optional notes (`2021`, `2024 (to Nov)`, `2024 YTD`).
    let year_of = |n: &str| -> Option<f64> {
        let digits: String = n.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() != 4 {
            return None;
        }
        let rest = &n[4..];
        if !rest.is_empty() && !rest.starts_with([' ', '-', '/', '(', '[']) {
            return None;
        }
        let year: u32 = digits.parse().ok()?;
        (1000..=2999).contains(&year).then_some(f64::from(year))
    };
    if low.iter().all(|n| year_of(n).is_some()) {
        return Some(
            low.iter()
                .enumerate()
                .map(|(i, n)| vec![year_of(n).unwrap_or(0.0), i as f64])
                .collect(),
        );
    }
    // Month + day with optional trailing tag (`Apr 22`, `May 20 SALE`).
    let month_day = |n: &str| -> Option<f64> {
        let mut parts = n.split_whitespace();
        let m = calendar(parts.next()?, &MONTHS)?;
        let day_token = parts.next()?.trim_end_matches([',', '.']);
        if day_token.is_empty() || !day_token.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let day: u32 = day_token.parse().ok()?;
        (1..=31).contains(&day).then(|| m * 100.0 + f64::from(day))
    };
    if low.iter().all(|n| month_day(n).is_some()) {
        return Some(
            low.iter()
                .enumerate()
                .map(|(i, n)| vec![month_day(n).unwrap_or(0.0), i as f64])
                .collect(),
        );
    }
    // Numbered names: the same words around the numbers (`Q1`, `week 3`,
    // `v1.2.0`, `10–20 ms`), and a number near the front or the end.
    let parts: Vec<(String, Vec<f64>)> = low.iter().map(|n| split_numbers(n)).collect();
    if parts.iter().any(|p| p.1.is_empty()) {
        return None;
    }
    let first = stem(&parts[0].0);
    // Long shared text around a number is an address or an id, not a step.
    if first.chars().count() > 12 || parts.iter().any(|p| stem(&p.0) != first) {
        return None;
    }
    Some(
        parts
            .into_iter()
            .map(|(shape, mut numbers)| {
                // `<10` comes before `10–20`, and `100+` after `100`.
                if shape.starts_with(['<', '≤']) {
                    numbers.insert(0, f64::NEG_INFINITY);
                }
                if shape.ends_with('+') || shape.starts_with(['>', '≥']) {
                    numbers.push(f64::INFINITY);
                }
                numbers
            })
            .collect(),
    )
}

fn compare(a: &Key, b: &Key) -> std::cmp::Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.total_cmp(y))
        .find(|o| o.is_ne())
        .unwrap_or(a.len().cmp(&b.len()))
}

/// Units whose names say how much, each with its size in the first. A name is
/// a number and one of them; a bare number counts where the list holds `""`.
const UNITS: [&[(&str, f64)]; 4] = [
    &[
        ("b", 1.0), ("kb", 1024.0), ("kib", 1024.0), ("mb", 1_048_576.0), ("mib", 1_048_576.0),
        ("gb", 1_073_741_824.0), ("gib", 1_073_741_824.0), ("tb", 1_099_511_627_776.0),
        ("tib", 1_099_511_627_776.0),
    ],
    &[
        ("ms", 0.001), ("s", 1.0), ("sec", 1.0), ("m", 60.0), ("min", 60.0), ("h", 3600.0),
        ("hr", 3600.0), ("d", 86_400.0),
    ],
    &[("", 1.0), ("k", 1e3), ("m", 1e6), ("g", 1e9), ("b", 1e9)],
    &[("%", 1.0)],
];

/// `64 MB` as `(64, "mb")`.
fn measured(name: &str) -> Option<(f64, &str)> {
    let end = name
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')))
        .unwrap_or(name.len());
    let (number, unit) = name.split_at(end);
    let number: f64 = number.replace(',', "").parse().ok()?;
    Some((number, unit.trim()))
}

/// Whether every name is an amount in units of one kind and the amounts run
/// one way, up or down, in the order given: `512 MB`, `1 GB`, `2 GB`.
fn amounts_run(names: &[String]) -> bool {
    let low: Vec<String> = names.iter().map(|n| n.trim().to_lowercase()).collect();
    UNITS.iter().any(|units| {
        let amounts: Option<Vec<f64>> = low
            .iter()
            .map(|n| {
                let (number, unit) = measured(n)?;
                let size = units.iter().find(|u| u.0 == unit)?.1;
                Some(number * size)
            })
            .collect();
        amounts.is_some_and(|a| {
            a.windows(2).all(|w| w[0] < w[1]) || a.windows(2).all(|w| w[0] > w[1])
        })
    })
}

/// The order to draw names with a natural order in: as they came when that
/// runs one way already (up, down, or a week that starts on Sunday), else
/// rising. `None` when the names have no order.
pub fn natural(names: &[String]) -> Option<Vec<usize>> {
    if names.len() >= 2 && amounts_run(names) {
        return Some((0..names.len()).collect());
    }
    let keys = keys(names)?;
    let falling: Vec<&[Key]> = keys
        .windows(2)
        .filter(|w| compare(&w[0], &w[1]).is_gt())
        .collect();
    let falls = falling.len();
    // Over the end of the year or the week, once.
    let of = |list: &[&str]| names.iter().all(|n| calendar(&n.trim().to_lowercase(), list).is_some());
    let last = if of(&MONTHS) {
        Some(11.0)
    } else {
        of(&DAYS).then_some(6.0)
    };
    let wraps = matches!((falling.as_slice(), last), ([pair], Some(last))
        if pair[0] == [last] && pair[1] == [0.0]);
    let mut order: Vec<usize> = (0..names.len()).collect();
    if falls != 0 && falls != names.len() - 1 && !wraps {
        order.sort_by(|&a, &b| compare(&keys[a], &keys[b]));
    }
    Some(order)
}

/// Rows whose names `--order` lists go first, as listed; the rest follow as
/// they are.
pub(super) fn listed<T>(rows: &mut [T], order: &[String], name: impl Fn(&T) -> &str) {
    if !order.is_empty() {
        rows.sort_by_key(|row| order.iter().position(|o| o == name(row)).unwrap_or(order.len()));
    }
}

/// [`listed`], for the places of `names`.
pub(super) fn places_listed(places: &mut [usize], order: &[String], names: &[String]) {
    if !order.is_empty() {
        places.sort_by_key(|&i| order.iter().position(|o| *o == names[i]).unwrap_or(order.len()));
    }
}

/// The period of time a name is, as its kind and its first and last day:
/// `2026-12-24`, `2026-12`, `Dec 2026`, `December 2026` or `2026`.
fn period(name: &str) -> Option<(u8, i64, i64)> {
    let number = |s: &str, digits: std::ops::RangeInclusive<usize>| {
        (digits.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let year = |s: &str| number(s, 4..=4).filter(|y| (1900..=2200).contains(y)).map(i64::from);
    let month = |y: i64, m: u32| {
        (1..=12)
            .contains(&m)
            .then(|| (days_from_civil(y, m, 1), days_from_civil(y, m, month_len(y, m))))
    };
    let name = name.trim().to_lowercase();
    if let Some(y) = year(&name) {
        return Some((0, days_from_civil(y, 1, 1), days_from_civil(y, 12, 31)));
    }
    if let Some((word, y)) = name.split_once(' ') {
        let m = calendar(word.trim_end_matches(','), &MONTHS)? as u32 + 1;
        let (from, to) = month(year(y.trim())?, m)?;
        return Some((1, from, to));
    }
    let mut parts = name.split('-');
    let y = year(parts.next()?)?;
    let m = number(parts.next()?, 2..=2)?;
    let (from, to) = month(y, m)?;
    match parts.next() {
        None => Some((1, from, to)),
        Some(d) => {
            let day = from + i64::from(number(d, 2..=2)?) - 1;
            (parts.next().is_none() && (from..=to).contains(&day)).then_some((2, day, day))
        }
    }
}

/// Where every name is a period of one kind (all days, all months or all
/// years), the place of the latest one, when `today` is in it.
pub(super) fn unfinished(names: &[&str], today: i64) -> Option<usize> {
    let all: Vec<(u8, i64, i64)> = names.iter().map(|n| period(n)).collect::<Option<_>>()?;
    if all.len() < 2 || all.iter().any(|p| p.0 != all[0].0) {
        return None;
    }
    let (i, latest) = all.iter().enumerate().max_by_key(|p| p.1 .1)?;
    (latest.1..=latest.2).contains(&today).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(names: &[&str]) -> Option<Vec<String>> {
        let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        natural(&names).map(|o| o.into_iter().map(|i| names[i].clone()).collect())
    }

    #[test]
    fn natural_orders() {
        for (mixed, sorted) in [
            (vec!["Mar", "Jan", "Feb"], vec!["Jan", "Feb", "Mar"]),
            (vec!["Fri", "Mon", "Wed", "Tue"], vec!["Mon", "Tue", "Wed", "Fri"]),
            (vec!["L", "S", "XL", "M"], vec!["S", "M", "L", "XL"]),
            (vec!["Q3", "Q1", "Q2"], vec!["Q1", "Q2", "Q3"]),
            (vec!["v1.10", "v1.2", "v1.9"], vec!["v1.2", "v1.9", "v1.10"]),
            (vec!["100+", "<10", "50-100", "10-50"], vec!["<10", "10-50", "50-100", "100+"]),
            (vec!["error", "debug", "warn", "info"], vec!["debug", "info", "warn", "error"]),
            (vec!["404", "200", "500"], vec!["200", "404", "500"]),
        ] {
            assert_eq!(order(&mixed).unwrap(), sorted);
        }
    }

    #[test]
    fn an_order_that_runs_one_way_is_kept() {
        for names in [
            vec!["Dec", "Nov", "Oct"],
            vec!["Sun", "Mon", "Tue", "Wed"],
            vec!["Oct", "Nov", "Dec", "Jan", "Feb"],
            vec!["v3", "v2", "v1"],
        ] {
            assert_eq!(order(&names).unwrap(), names);
        }
    }

    #[test]
    fn amounts_in_mixed_units_that_run_one_way_are_kept() {
        for names in [
            vec!["512 MB", "1 GB", "2 GB"],
            vec!["1TB", "512GB", "64MB"],
            vec!["500", "1k", "2.5k", "1M"],
            vec!["250ms", "1s", "1min", "2h"],
            vec!["500k", "1m", "2B"],
        ] {
            assert_eq!(order(&names).unwrap(), names);
        }
        assert_eq!(order(&["1 GB", "512 MB", "2 GB"]), None);
    }

    #[test]
    fn plain_names_have_none() {
        for names in [
            vec!["Tokyo", "Delhi", "May"],
            vec!["GET /v1/users", "GET /v1/users/{id}", "POST /v1/orders"],
            vec!["S", "M", "Q"],
            vec!["web-1.example.internal.net", "web-2.example.internal.net"],
            vec!["Market", "Junk"],
            vec!["a"],
        ] {
            assert_eq!(order(&names), None, "{names:?}");
        }
    }
}
