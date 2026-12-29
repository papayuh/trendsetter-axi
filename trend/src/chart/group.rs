//! Which group a row is in: a name the file gives, or none. A blank cell is
//! not a name, so it stays apart from a cell that says `(none)`, and the
//! chart counts the rows that have none.

use super::words::for_people;
use crate::data::{Column, Table};
use crate::num::group_thousands;

/// Whom a row is grouped with.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum GroupLabel {
    Named(String),
    Missing,
}

impl GroupLabel {
    pub(crate) fn of(column: &Column, row: usize) -> Self {
        column.label(row).map_or(Self::Missing, Self::Named)
    }

    /// What a key, a label and a read-out call the group.
    pub(crate) fn caption(self, column: &Column) -> String {
        match self {
            Self::Named(name) => name,
            Self::Missing => missing(column),
        }
    }
}

/// The caption of the rows with nothing in `column`.
pub(crate) fn missing(column: &Column) -> String {
    format!("(no {})", for_people(&column.name, None))
}

/// Columns that say what a row is about, where no two rows are about the same.
const THINGS: [(&str, &str); 7] = [
    ("country", "countries"),
    ("city", "cities"),
    ("county", "counties"),
    ("state", "states"),
    ("company", "companies"),
    ("player", "players"),
    ("school", "schools"),
];

/// `7 countries have no region`, of those `plotted` rows with nothing in the
/// column `by`. Rows are called rows unless a column shows each is one thing.
pub(crate) fn missing_note(table: &Table, by: usize, plotted: &[usize]) -> Option<String> {
    let column = &table.columns[by];
    let without: Vec<usize> = plotted.iter().copied().filter(|&r| column.label(r).is_none()).collect();
    let n = without.len();
    if n == 0 {
        return None;
    }
    let each_its_own = |c: &Column| {
        let mut seen = std::collections::HashSet::new();
        (0..table.row_count).all(|r| c.label(r).is_none_or(|name| seen.insert(name)))
            && without.iter().all(|&r| c.label(r).is_some())
    };
    let (one, many) = THINGS
        .into_iter()
        .find(|(one, _)| {
            table.columns.iter().any(|c| c.name.eq_ignore_ascii_case(one) && c.name != column.name && each_its_own(c))
        })
        .unwrap_or(("row", "rows"));
    let (what, have) = if n == 1 { (one, "has") } else { (many, "have") };
    Some(format!("{} {what} {have} no {}", group_thousands(&n.to_string()), for_people(&column.name, None)))
}
