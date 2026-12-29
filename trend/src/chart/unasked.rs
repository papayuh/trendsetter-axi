//! The column of values where nobody named one. Rows that fall together are
//! counted, as bars and heatmaps do: a sum of a column that was not asked for
//! answers another question. A kind that has nothing to count refuses.

use std::collections::HashSet;
use std::hash::Hash;

use super::bar::holds_counts;
use super::forms::{clean, columns_here, of_kind};
use super::{Combine, Options};
use crate::cli::quote_arg;
use crate::data::{numbering, Kind, Table};
use crate::error::{Error, Result};

/// The number columns that may hold values, without ids and running numbers.
pub(super) fn open(table: &Table, taken: &[usize]) -> Vec<usize> {
    of_kind(table, Kind::Number, taken).into_iter().filter(|&c| numbering(&table.columns[c]).is_none()).collect()
}

/// Whether two rows or more fall in one place.
pub(super) fn meet<K: Eq + Hash>(places: impl Iterator<Item = K>) -> bool {
    let mut seen = HashSet::new();
    let mut places = places;
    places.any(|p| !seen.insert(p))
}

/// Which of `open` a chart shows, `None` for the rows counted. `shared` says
/// that several rows fall in one place; `kind` is given where the chart adds
/// all rows up anyway, so that it takes no first of several columns.
pub(super) fn value(table: &Table, open: &[usize], shared: bool, kind: Option<&str>, flag: &str, opts: &Options) -> Result<Option<usize>> {
    let told = opts.combine != Combine::Auto;
    match open {
        [] => Ok(None),
        &[one] if !shared || told || holds_counts(&table.columns[one].name) => Ok(Some(one)),
        [_] => Ok(None),
        _ if shared && !told => Ok(None),
        [first, ..] => match kind.or(told.then_some("--sum or --mean")) {
            None => Ok(Some(*first)),
            Some(kind) => Err(Error::new(format!("{kind} takes one column of values, found {}: {}", open.len(), names(table, open)))
                .hint(format!("pass one: {flag} {}", quote_arg(&clean(&table.columns[*first].name))))),
        },
    }
}

/// Said under a chart of counted rows that could have shown values.
pub(super) fn note(table: &Table, open: &[usize], flag: &str) -> Option<String> {
    match open {
        [] => None,
        [one] => {
            let name = quote_arg(&clean(&table.columns[*one].name));
            Some(format!("rows are counted, as no column of values is named: {flag} {name} takes that"))
        }
        _ => Some(format!("rows are counted, as no column of values is named: {flag} takes one of {}", names(table, open))),
    }
}

/// The refusal of a kind that cannot count: `what` is where rows meet.
pub(super) fn refused(table: &Table, open: &[usize], (kind, what): (&str, &str), flag: &str) -> Error {
    let e = Error::new(format!("{kind}: several rows share {what}, and no column of values is named"));
    match open {
        [] => e.hint(columns_here(table)),
        [one] => e.hint(format!("name it: {flag} {}", quote_arg(&clean(&table.columns[*one].name)))),
        _ => e.hint(format!("name one with {flag}: {}", names(table, open))),
    }
}

fn names(table: &Table, open: &[usize]) -> String {
    let some: Vec<String> = open.iter().take(6).map(|&c| clean(&table.columns[c].name)).collect();
    let more = open.len().saturating_sub(6);
    some.join(", ") + &if more > 0 { format!(" and {more} more") } else { String::new() }
}
