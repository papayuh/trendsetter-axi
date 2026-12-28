//! What a chart says of the series it has no room for: their names and what
//! they come to. Nothing is left out in silence.

use super::Options;
use crate::num::Unit;
use crate::width::{str_width, truncate};

/// Names listed before the rest are only counted.
const NAMED: usize = 4;
/// A name longer than this is cut.
const NAME_CELLS: usize = 24;

/// `not drawn: nat, dns (sum $947)` in at most `room` cells, naming as many as
/// that allows; `what` is what is in the brackets.
pub fn note(names: &[&str], what: Option<&str>, room: usize) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let what = what.map_or(String::new(), |w| format!(" ({w})"));
    let all: Vec<String> = names
        .iter()
        .take(NAMED + 1)
        .map(|n| truncate(&n.replace(char::is_control, " "), NAME_CELLS))
        .collect();
    let most = if names.len() > NAMED + 1 { NAMED } else { names.len() };
    (1..=most)
        .rev()
        .map(|k| {
            let mut list = all[..k].to_vec();
            if names.len() > k {
                list.push(format!("{} more", names.len() - k));
            }
            format!("not drawn: {}{what}", list.join(", "))
        })
        .find(|t| str_width(t) <= room)
}

/// The notes on rows that did not fit, after `notes`: how many are shown, and
/// the names of the rest where they are few and whole. A few names of many, or
/// names cut short, tell a reader nothing. Under `--height` the names are only
/// given where they need no further line.
pub(super) fn rows(names: &[&str], shown: usize, what: &str, notes: &[String], opts: &Options) -> Vec<String> {
    if shown >= names.len() {
        return Vec::new();
    }
    let count = format!("showing {shown} of {} {what}", names.len());
    let used: usize = notes.iter().map(|n| str_width(n) + 3).sum::<usize>() + str_width(&count) + 3;
    let room = match opts.height {
        Some(_) => opts.width.saturating_sub(used),
        None => opts.width,
    };
    let rest = &names[shown..];
    let whole = rest.len() <= NAMED + 1 && rest.iter().all(|n| str_width(n) <= NAME_CELLS);
    let named = note(rest, None, room).filter(|n| whole && !n.ends_with(" more"));
    std::iter::once(count).chain(named).collect()
}

/// Whether values of this name or unit add up: money and counts do, latencies
/// and rates do not.
pub fn adds_up(name: &str, unit: Option<Unit>) -> bool {
    const PARTS: [&str; 22] = [
        "usd", "eur", "gbp", "cost", "costs", "spend", "price", "revenue", "sales", "profit", "amount",
        "bytes", "requests", "errors", "hits", "visits", "orders", "commits", "count", "counts", "total", "n",
    ];
    // An average of money is not money that adds up.
    const NOT: [&str; 9] = ["avg", "mean", "median", "per", "rate", "pct", "percent", "ratio", "p95"];
    // A computed ratio, `a / b`, is no amount.
    if name.contains(" / ") {
        return false;
    }
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    match unit {
        Some(Unit::Percent) => false,
        _ if words.iter().any(|w| NOT.contains(w)) => false,
        Some(Unit::Prefix(_)) => true,
        None => words.iter().any(|w| PARTS.contains(w)),
    }
}

/// Whether values of this name or unit surely do not add up: percents,
/// ratios, and the names of rates, percentiles, times taken and levels. Time
/// spent in seconds, minutes or hours does add up, and so does a count.
pub fn never_adds(name: &str, unit: Option<Unit>) -> bool {
    const WORDS: [&str; 33] = [
        "avg", "average", "mean", "median", "per", "rate", "pct", "percent", "ratio", "share",
        "p50", "p75", "p90", "p95", "p99", "p999", "latency", "duration", "elapsed", "ms", "sec",
        "secs", "temp", "temperature", "celsius", "fahrenheit", "price", "score", "rating",
        "age", "height", "weight", "speed",
    ];
    const MORE: [&str; 2] = ["level", "size"];
    // `−` is the sign of a time between two columns: a time taken.
    if unit == Some(Unit::Percent) || name.contains(" / ") || name.contains(" − ") {
        return true;
    }
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    if matches!(words.last(), Some(&("count" | "counts" | "total"))) {
        return false;
    }
    words.iter().any(|w| WORDS.contains(w) || MORE.contains(w))
}

/// What the brackets of [`note`] say of values left out: their sum where they
/// add up, else that none is over the largest.
pub fn size(values: impl Iterator<Item = f64>, adds: bool, show: &dyn Fn(f64) -> String) -> Option<String> {
    let all: Vec<f64> = values.collect();
    let most = all.iter().copied().reduce(f64::max)?;
    let sum: f64 = all.iter().sum();
    Some(if adds && sum.is_finite() {
        format!("sum {}", show(sum))
    } else {
        format!("none over {}", show(most))
    })
}

/// Which `most` of the series to keep, in their own order: those with the
/// largest `size`, the earlier of two alike.
pub fn keep(sizes: &[f64], most: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|&a, &b| sizes[b].total_cmp(&sizes[a]));
    order.truncate(most);
    order.sort_unstable();
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_then_a_count() {
        assert_eq!(note(&[], None, 80), None);
        assert_eq!(note(&["a"], None, 80).unwrap(), "not drawn: a");
        assert_eq!(
            note(&["a", "b", "c", "d", "e"], Some("together 9"), 80).unwrap(),
            "not drawn: a, b, c, d, e (together 9)"
        );
        assert_eq!(note(&["a", "b", "c", "d", "e", "f"], None, 80).unwrap(), "not drawn: a, b, c, d, 2 more");
        assert_eq!(note(&["alpha", "beta", "gamma"], None, 26).unwrap(), "not drawn: alpha, 2 more");
        assert_eq!(note(&["alpha", "beta", "gamma"], None, 12), None);
    }

    #[test]
    fn what_adds_up() {
        for (name, unit, want) in [
            ("usd", None, true),
            ("error_count", None, true),
            ("latency_ms", None, false),
            ("cost per user", None, false),
            ("value", Some(Unit::Prefix('$')), true),
            ("avg_price", Some(Unit::Prefix('$')), false),
            ("errors", Some(Unit::Percent), false),
        ] {
            assert_eq!(adds_up(name, unit), want, "{name}");
        }
        let show = |v: f64| v.to_string();
        assert_eq!(size([1.0, 4.0].into_iter(), true, &show).unwrap(), "sum 5");
        assert_eq!(size([1.0, 4.0].into_iter(), false, &show).unwrap(), "none over 4");
        assert_eq!(size(std::iter::empty(), false, &show), None);
    }

    #[test]
    fn what_never_adds_up() {
        for (name, unit, want) in [
            ("p95_ms", None, true),
            ("latency", None, true),
            ("avg_seconds", None, true),
            ("seconds", None, false),
            ("build_minutes", None, false),
            ("hours", None, false),
            ("cpu-percent", None, true),
            ("conversion rate", None, true),
            ("failures / runs, in percent", None, true),
            ("uptime", Some(Unit::Percent), true),
            ("temp_c", None, true),
            ("unit_price", Some(Unit::Prefix('$')), true),
            ("size", None, true),
            ("size_count", None, false),
            ("price_total", None, false),
            ("revenue", None, false),
            ("errors", None, false),
            ("usage", None, false),
            ("messages", None, false),
            ("separator", None, false),
        ] {
            assert_eq!(never_adds(name, unit), want, "{name}");
        }
    }

    #[test]
    fn the_largest_are_kept_in_their_order() {
        assert_eq!(keep(&[1.0, 9.0, 3.0, 9.0], 3), [1, 2, 3]);
        assert_eq!(keep(&[5.0, 5.0, 5.0], 2), [0, 1]);
        assert_eq!(keep(&[2.0], 8), [0]);
    }
}
