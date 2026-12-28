//! `--vs`: the table that draws a run and the one before it as two series.

use std::collections::HashSet;

use crate::data::{Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::num::Unit;

/// The series names, in series order.
pub const NAMES: [&str; 2] = ["now", "before"];

/// The x and y columns of one of the two files.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    pub table: &'a Table,
    pub x: Option<usize>,
    pub y: usize,
}

/// The unit both files write their values in. Different units cannot be
/// compared; a unit only one of them names is not put on the other's values.
pub fn shared_unit(now: &Column, before: &Column) -> Result<Option<Unit>> {
    match (now.unit, before.unit) {
        (Some(a), Some(b)) if a != b => Err(Error::new(format!(
            "column '{}' is in {} now and in {} before",
            now.name,
            a.symbol(),
            b.symbol()
        ))
        .hint("write both files in one unit")),
        (a, b) => Ok(a.filter(|_| a == b)),
    }
}

/// The x of the rows that have a value.
fn xs<'a>(side: Side<'a>) -> impl Iterator<Item = &'a Value> {
    let x = side.x.map(|x| &side.table.columns[x].values);
    let y = &side.table.columns[side.y].values;
    x.into_iter()
        .flatten()
        .zip(y)
        .filter(|(x, y)| **x != Value::Null && **y != Value::Null)
        .map(|(x, _)| x)
}

/// Whether the two share a stretch of x, or for text any name.
fn overlap(now: Side, before: Side) -> bool {
    let (Some(a), Some(b)) = (now.x, before.x) else {
        return false;
    };
    let kind = now.table.columns[a].kind;
    if kind != before.table.columns[b].kind {
        return false;
    }
    if kind == Kind::Text {
        let names: HashSet<&str> = xs(now)
            .filter_map(|v| match v {
                Value::Text(s) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        return xs(before).any(|v| matches!(v, Value::Text(s) if names.contains(s.as_str())));
    }
    let range = |side| {
        xs(side)
            .filter_map(|v| match *v {
                Value::Num(n) => Some(n),
                Value::Time { ms, .. } => Some(ms as f64),
                _ => None,
            })
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let ((a0, a1), (b0, b1)) = (range(now), range(before));
    a0 <= b1 && b0 <= a1
}

/// Columns x, the value and which file, for `--by` the third: every row of
/// `now`, then every row of `before`. Without an x both share, x is the row
/// number and a note says so.
pub fn table(now: Side, before: Side, before_file: &str) -> Result<Table> {
    let value = &now.table.columns[now.y];
    let unit = shared_unit(value, &before.table.columns[before.y])?;
    let real = overlap(now, before);
    let sides = [now, before];
    let rows: usize = sides.iter().map(|s| s.table.row_count).sum();

    let (mut x, mut y, mut which) = (Vec::new(), Vec::new(), Vec::new());
    for (side, name) in sides.into_iter().zip(NAMES) {
        for row in 0..side.table.row_count {
            x.push(match side.x.filter(|_| real) {
                Some(x) => side.table.columns[x].values[row].clone(),
                None => Value::Num((row + 1) as f64),
            });
            y.push(side.table.columns[side.y].values[row].clone());
            which.push(Value::Text(name.to_string()));
        }
    }
    let (x_name, x_kind) = match now.x.filter(|_| real) {
        Some(x) => (now.table.columns[x].name.clone(), now.table.columns[x].kind),
        None => ("row".to_string(), Kind::Number),
    };

    let mut notes = now.table.notes.clone();
    notes.extend(
        before
            .table
            .notes
            .iter()
            .map(|n| format!("{before_file}: {n}")),
    );
    if !real {
        notes.push(if now.x.is_none() || before.x.is_none() {
            "no x column: drawn by row number".to_string()
        } else {
            "x ranges do not overlap: both drawn by row number".to_string()
        });
    }
    let column = |name: String, kind, values, unit| Column {
        name,
        kind,
        values,
        unit,
    };
    Ok(Table {
        columns: vec![
            column(x_name, x_kind, x, None),
            column(value.name.clone(), Kind::Number, y, unit),
            column("which".to_string(), Kind::Text, which, None),
        ],
        row_count: rows,
        source_name: now.table.source_name.clone(),
        notes,
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    })
}
