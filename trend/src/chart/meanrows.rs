//! Lines over an x that several rows share, with no column that parts them: the
//! rows of each x become one, their mean, and the chart says so.

use std::collections::HashMap;

use crate::data::{Table, Value};
use crate::num::{group_thousands, tidy};

/// Put the mean of every one of `ys` in place of the rows that share an x.
/// Returns what the chart says of it: `mean of 12 rows at each year`.
pub fn apply(table: &mut Table, x: usize, ys: &[usize]) -> String {
    let mut spots: Vec<Vec<usize>> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    let mut unplaced = Vec::new();
    for (row, value) in table.columns[x].values.iter().enumerate() {
        let key = match value {
            Value::Null => {
                unplaced.push(vec![row]);
                continue;
            }
            Value::Num(v) => (v + 0.0).to_string(),
            Value::Time { ms, .. } => ms.to_string(),
            Value::Text(s) => s.clone(),
        };
        let at = *place.entry(key).or_insert_with(|| {
            spots.push(Vec::new());
            spots.len() - 1
        });
        spots[at].push(row);
    }
    let least = spots.iter().map(Vec::len).min().unwrap_or(0);
    let most = spots.iter().map(Vec::len).max().unwrap_or(0);
    let count = |n: usize| group_thousands(&n.to_string());
    let of = if least == most { count(most) } else { format!("{} to {}", count(least), count(most)) };
    let name = table.columns[x].name.replace(char::is_control, " ");

    spots.extend(unplaced);
    spots.sort_by_key(|s| s[0]);
    let rows = table.row_count;
    for (i, column) in table.columns.iter_mut().enumerate() {
        column.values = spots
            .iter()
            .map(|spot| match &spot[..] {
                &[row] => column.values[row].clone(),
                _ if ys.contains(&i) => {
                    let held: Vec<f64> = spot
                        .iter()
                        .filter_map(|&row| match column.values[row] {
                            Value::Num(v) => Some(v),
                            _ => None,
                        })
                        .collect();
                    match held.len() {
                        0 => Value::Null,
                        n => Value::Num(tidy(held.iter().map(|v| v / n as f64).sum())),
                    }
                }
                _ if i == x => column.values[spot[0]].clone(),
                // What one row says is not said by the mean of several.
                _ => Value::Null,
            })
            .collect();
    }
    if table.lines.len() == rows {
        table.lines = spots.iter().map(|s| table.lines[s[0]]).collect();
    }
    table.row_count = spots.len();
    format!("mean of {of} rows at each {name}")
}
