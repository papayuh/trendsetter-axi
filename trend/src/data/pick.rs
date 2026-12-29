//! `--where COL=VALUE`: keep the rows that match.

use super::{Table, Value};
use crate::error::{Error, Result};

/// Distinct values named when a condition matches no row.
const NAMED: usize = 8;

/// `COL=VALUE` or `COL!=VALUE` as the column's name, the value, and whether
/// the rows kept are those that have it. `None` without an `=`.
pub fn split(spec: &str) -> Option<(&str, &str, bool)> {
    let at = spec.find('=')?;
    let (name, value) = (&spec[..at], spec[at + 1..].trim());
    Some(match name.strip_suffix('!') {
        Some(name) => (name.trim(), value, false),
        None => (name.trim(), value, true),
    })
}

/// `COL>=V`, `COL<=V`, `COL>V` or `COL<V` as the column's name, the bound and
/// how it is written. `None` for the other conditions.
pub fn split_bound(spec: &str) -> Option<(&str, &str, &str)> {
    let at = spec.find(['=', '<', '>'])?;
    let long = spec[at..].starts_with(">=") || spec[at..].starts_with("<=");
    if spec[at..].starts_with('=') {
        return None;
    }
    let (sign, value) = spec[at..].split_at(if long { 2 } else { 1 });
    Some((spec[..at].trim(), sign, value.trim()))
}

/// Keep the rows whose `column` is one of `all` (`equal`) or is anything else. A
/// number is compared as a number, text without regard to case, and an empty
/// one is a missing value. A condition that keeps no row is an error that
/// names the values the column holds.
///
/// Gives what the rows kept are, `Day and Night`, or `None` where all are kept.
pub fn keep_any(table: &mut Table, column: usize, all: &[&str], equal: bool) -> Result<Option<String>> {
    let total = table.row_count;
    let cells = &table.columns[column];
    let numbers: Vec<_> = all.iter().map(|w| crate::num::parse_number(w)).collect();
    // A time is matched as the file writes it, and by the year, month or day.
    let moments: Vec<Vec<bool>> = match cells.kind {
        super::Kind::Time => all.iter().map(|w| super::between::moments(table, column, w)).collect::<Result<_>>()?,
        _ => Vec::new(),
    };
    let cells = &table.columns[column];
    let is_one = |row: usize, wanted: &str, number: Option<(f64, Option<crate::num::Unit>)>| match &cells.values[row] {
        Value::Null => wanted.is_empty(),
        Value::Num(v) => number.is_some_and(|(n, unit)| n == *v && (unit.is_none() || unit == cells.unit)),
        Value::Time { ms, .. } => match crate::time::parse_time(wanted, false) {
            Some(stamp) => stamp.ms == *ms,
            None => cells.label(row).is_some_and(|l| l.trim().eq_ignore_ascii_case(wanted)),
        },
        _ => cells.label(row).is_some_and(|l| l.trim().eq_ignore_ascii_case(wanted)),
    };
    let is = |row: usize| {
        all.iter().zip(&numbers).any(|(w, n)| is_one(row, w, *n)) || moments.iter().any(|m| m.get(row) == Some(&true))
    };
    let kept: Vec<usize> = (0..total).filter(|&row| is(row) == equal).collect();
    let wanted = &all.join(" or ")[..];
    let name = cells.name.clone();
    let how = if equal { "is" } else { "is not" };
    let shown = if wanted.is_empty() { "missing" } else { wanted };
    if kept.is_empty() {
        let mut held: Vec<String> = Vec::new();
        for row in 0..total {
            let label = cells
                .as_filed(row)
                .map(|l| crate::width::truncate(&l, 30))
                .unwrap_or_else(|| "(missing)".to_string());
            if !held.contains(&label) {
                held.push(label);
            }
            if held.len() > NAMED {
                break;
            }
        }
        let mut e = Error::new(format!("no row where {name} {how} {shown}"));
        e = match super::between::ends(table, column).filter(|_| held.len() > NAMED) {
            // Of many numbers or times the ends say more than the first few.
            Some((a, b)) => e.hint(format!("{name} runs from {a} to {b}")),
            None => {
                let more = if held.len() > NAMED { ", ..." } else { "" };
                held.truncate(NAMED);
                e.hint(format!("{name} holds: {}{more}", held.join(", ")))
            }
        };
        return Err(e);
    }
    if kept.len() == total {
        return Ok(None);
    }
    let left = match all.len() {
        0..=LEFT => left(cells, &kept, wanted, equal),
        n => format!("{n} values of {}", cells.name.replace('_', " ")),
    };
    keep_rows(table, &kept);
    Ok(Some(left))
}

/// Keep these rows, in the order of the table: `kept` must rise.
pub fn keep_rows(table: &mut Table, kept: &[usize]) {
    let total = table.row_count;
    let mut keep = vec![false; total];
    for &row in kept {
        keep[row] = true;
    }
    for column in &mut table.columns {
        let mut rows = keep.iter();
        column.values.retain(|_| rows.next() == Some(&true));
    }
    if table.lines.len() == total {
        let mut rows = keep.iter();
        table.lines.retain(|_| rows.next() == Some(&true));
    }
    table.row_count = kept.len();
}

/// The most values named one by one where rows are filtered.
const LEFT: usize = 3;

/// What the `kept` rows of a column are: the names left in it, `Day and Night`,
/// or `all but Rotating` where many are. A number needs its column: `code 2`.
fn left(cells: &super::Column, kept: &[usize], wanted: &str, equal: bool) -> String {
    let name = cells.name.replace('_', " ");
    if wanted.is_empty() {
        return format!("rows {} {name}", if equal { "without" } else { "with" });
    }
    // `code 1 and 2`: the column is named once.
    let of = match cells.kind {
        super::Kind::Text => String::new(),
        _ => format!("{name} "),
    };
    let mut held: Vec<String> = Vec::new();
    for &row in kept {
        let label = cells.as_filed(row).map(|l| l.trim().to_string());
        match label {
            Some(label) if held.iter().any(|h| h.eq_ignore_ascii_case(&label)) => {}
            Some(label) if held.len() < LEFT => held.push(label),
            // Many names, or a row without a value, which is none of them.
            _ => return format!("all but {of}{wanted}"),
        }
    }
    held.sort();
    match held.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{of}{} and {last}", rest.join(", ")),
        _ => format!("{of}{}", held.concat()),
    }
}

/// `--cumulative`: each value of `y` becomes the total of its series (`by`) up
/// to its x. Rows that share an x become one, and a row without a value or an x
/// adds nothing and is left out.
pub fn cumulate(table: &mut Table, x: usize, y: usize, by: Option<usize>) {
    let mut order: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut at = |row: usize| match &table.columns[x].values[row] {
        Value::Time { ms, .. } => Some(*ms as f64),
        Value::Num(v) => Some(*v),
        Value::Text(t) => {
            let next = order.len();
            Some(*order.entry(t.as_str()).or_insert(next) as f64)
        }
        _ => None,
    };
    let mut rows: Vec<(String, f64, usize, f64)> = (0..table.row_count)
        .filter_map(|row| match table.columns[y].values[row] {
            Value::Num(v) => {
                let group = by.and_then(|by| table.columns[by].label(row)).unwrap_or_default();
                Some((group, at(row)?, row, v))
            }
            _ => None,
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // The row that stands for each x of each series, with the total there.
    let mut held: Vec<(usize, f64)> = Vec::new();
    let mut total = 0.0;
    for (i, row) in rows.iter().enumerate() {
        if i == 0 || rows[i - 1].0 != row.0 {
            total = 0.0;
        }
        total += row.3;
        if rows.get(i + 1).is_none_or(|next| next.0 != row.0 || next.1 != row.1) {
            // Sums of decimals keep the decimals the values had.
            held.push((row.2, crate::num::tidy(total)));
        }
    }
    held.sort_by_key(|h| h.0);
    let count = table.row_count;
    for column in &mut table.columns {
        column.values = held.iter().map(|h| column.values[h.0].clone()).collect();
    }
    for (value, h) in table.columns[y].values.iter_mut().zip(&held) {
        *value = Value::Num(h.1);
    }
    if table.lines.len() == count {
        table.lines = held.iter().map(|h| table.lines[h.0]).collect();
    }
    table.row_count = held.len();
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn a_condition_splits_at_its_first_equals_sign() {
        assert_eq!(split("status=passed"), Some(("status", "passed", true)));
        assert_eq!(split("status != failed"), Some(("status", "failed", false)));
        assert_eq!(split("note=a=b"), Some(("note", "a=b", true)));
        assert_eq!(split("status="), Some(("status", "", true)));
        assert_eq!(split("status"), None);
    }
}
