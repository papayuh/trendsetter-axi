//! `--last N`: keep the newest rows.

use super::{Kind, Table, Value};

/// Keep the last `n` rows (`n` of at least 1). When `x`, or else the first
/// time column, holds times or numbers, "last" is by that column, stably;
/// rows without it count as oldest.
pub fn keep_last(table: &mut Table, n: usize, x: Option<usize>) {
    let total = table.row_count;
    if n >= total {
        return;
    }
    let mut order: Vec<usize> = (0..total).collect();
    let x = x
        .or_else(|| table.columns.iter().position(|c| c.kind == Kind::Time))
        .filter(|&i| table.columns[i].kind != Kind::Text);
    if let Some(i) = x {
        let at = |row: usize| match table.columns[i].values[row] {
            Value::Num(v) => v,
            Value::Time { ms, .. } => ms as f64,
            _ => f64::NEG_INFINITY,
        };
        order.sort_by(|&a, &b| at(a).total_cmp(&at(b)));
    }
    let kept = &order[total - n..];
    for column in &mut table.columns {
        column.values = kept.iter().map(|&row| column.values[row].clone()).collect();
    }
    if table.lines.len() == total {
        table.lines = kept.iter().map(|&row| table.lines[row]).collect();
    }
    table.row_count = n;
    table.notes.push(format!("last {n} of {total} rows"));
}
