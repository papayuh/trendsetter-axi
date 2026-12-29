//! The rows of a table counted for each pair of two columns' values: what a
//! heatmap shows when both of its axes are named and no value is.

use std::collections::{HashMap, HashSet};

use super::heat::HeatSpec;
use crate::data::{Column, Kind, Table, Value};
use crate::num::group_thousands;

/// Past this many pairs those without rows are left empty, not written as 0.
const MOST_CELLS: usize = 200_000;

/// The rows that have a value in both columns, each with those two values.
fn placed(table: &Table, x: usize, y: usize) -> impl Iterator<Item = (usize, String, String)> + '_ {
    let label = |column: usize, row: usize| table.columns[column].label(row);
    (0..table.row_count).filter_map(move |row| Some((row, label(x, row)?, label(y, row)?)))
}

/// Whether two rows or more fall in one cell.
pub fn shares_cells(table: &Table, x: usize, y: usize) -> bool {
    let mut seen = HashSet::new();
    placed(table, x, y).any(|(_, a, b)| !seen.insert((a, b)))
}

/// One row for each cell of the grid, with the rows counted in it, and for each
/// of those rows which rows of `table` they are.
pub fn counted(table: &Table, x: usize, y: usize) -> (Table, HeatSpec, Vec<Vec<usize>>) {
    // A row that holds each name, in the order the file has them.
    let (mut xs, mut ys): (Vec<usize>, Vec<usize>) = Default::default();
    let (mut x_at, mut y_at): (HashMap<String, usize>, HashMap<String, usize>) = Default::default();
    let mut cells: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut held = 0;
    for (row, a, b) in placed(table, x, y) {
        let a = *x_at.entry(a).or_insert_with(|| {
            xs.push(row);
            xs.len() - 1
        });
        let b = *y_at.entry(b).or_insert_with(|| {
            ys.push(row);
            ys.len() - 1
        });
        cells.entry((b, a)).or_default().push(row);
        held += 1;
    }
    let full = xs.len().saturating_mul(ys.len()) <= MOST_CELLS;
    let axis = |of: usize| Column { values: Vec::new(), ..table.columns[of].clone() };
    let rows = Column { name: "rows".to_string(), kind: Kind::Number, values: Vec::new(), unit: None };
    let mut columns = vec![axis(x), axis(y), rows];
    let mut behind = Vec::new();
    for (b, &y_row) in ys.iter().enumerate() {
        for (a, &x_row) in xs.iter().enumerate() {
            let rows = cells.remove(&(b, a));
            if rows.is_none() && !full {
                continue;
            }
            columns[0].values.push(table.columns[x].values[x_row].clone());
            columns[1].values.push(table.columns[y].values[y_row].clone());
            let rows = rows.unwrap_or_default();
            columns[2].values.push(Value::Num(rows.len() as f64));
            behind.push(rows);
        }
    }
    let mut notes = Vec::new();
    let without = table.row_count - held;
    if without > 0 {
        let what = if without == 1 { "row" } else { "rows" };
        let names = [x, y].map(|c| table.columns[c].name.replace(char::is_control, " "));
        notes.push(format!(
            "{} {what} with no {} or no {} left out",
            group_thousands(&without.to_string()),
            names[0],
            names[1]
        ));
    }
    notes.extend(table.notes.iter().cloned());
    let grid = Table {
        row_count: columns[0].values.len(),
        columns,
        source_name: table.source_name.clone(),
        notes,
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    (grid, HeatSpec { x: 0, y: 1, z: 2 }, behind)
}
