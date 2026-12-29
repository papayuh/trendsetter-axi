//! Lines of a `--by` column with several rows at one x: each group's rows there
//! become one, their mean, before anything is drawn or said.

use std::collections::HashMap;

use super::group::{missing_note, GroupLabel};
use crate::data::{Kind, Table, Value};
use crate::num::{group_thousands, tidy};

/// The rows of one group at one x.
struct Spot {
    /// The first of them, whose place in the file the mean takes.
    row: usize,
    values: Vec<f64>,
}

/// Whether the rows of a group are several at an x as a rule, or at its last
/// one, whose value the end label gives. A few in the middle are still a line.
fn pooled(spots: &[Spot], last: Option<usize>) -> bool {
    let held: Vec<&Spot> = spots.iter().filter(|s| !s.values.is_empty()).collect();
    let several = held.iter().filter(|s| s.values.len() > 1).count();
    several > 0 && (several * 2 >= held.len() || last.is_some_and(|i| spots[i].values.len() > 1))
}

/// Put the mean of `y` in place of the rows that share a group and an x. A note
/// says how many each mean is of. False where no group has such rows: the table
/// is left as it was.
pub fn apply(table: &mut Table, x: usize, by: usize, y: usize) -> bool {
    let mut groups: HashMap<GroupLabel, HashMap<String, usize>> = HashMap::new();
    let mut spots: Vec<Vec<Spot>> = Vec::new();
    let mut place: HashMap<GroupLabel, usize> = HashMap::new();
    let mut unplaced = Vec::new();
    let key = |row: usize| match &table.columns[x].values[row] {
        Value::Null => None,
        Value::Num(v) => Some((v + 0.0).to_string()),
        Value::Time { ms, .. } => Some(ms.to_string()),
        Value::Text(s) => Some(s.clone()),
    };
    for row in 0..table.row_count {
        let Some(at) = key(row) else {
            unplaced.push(row);
            continue;
        };
        let group = GroupLabel::of(&table.columns[by], row);
        let g = *place.entry(group.clone()).or_insert_with(|| {
            spots.push(Vec::new());
            spots.len() - 1
        });
        let s = *groups.entry(group).or_default().entry(at).or_insert_with(|| {
            spots[g].push(Spot { row, values: Vec::new() });
            spots[g].len() - 1
        });
        if let Value::Num(v) = table.columns[y].values[row] {
            spots[g][s].values.push(v);
        }
    }
    // The spot furthest along x; of names there is no last one.
    let last = |spots: &[Spot]| {
        let at = |s: &Spot| match table.columns[x].values[s.row] {
            Value::Num(v) => v,
            Value::Time { ms, .. } => ms as f64,
            _ => f64::NEG_INFINITY,
        };
        let held = (0..spots.len()).filter(|&i| !spots[i].values.is_empty());
        held.max_by(|&a, &b| at(&spots[a]).total_cmp(&at(&spots[b]))).filter(|_| table.columns[x].kind != Kind::Text)
    };
    if !spots.iter().any(|s| pooled(s, last(s))) {
        return false;
    }
    let sizes = || spots.iter().flatten().map(|s| s.values.len()).filter(|&n| n > 0);
    let (least, most) = (sizes().min().unwrap_or(0), sizes().max().unwrap_or(0));
    let count = |n: usize| group_thousands(&n.to_string());
    let of = if least == most { count(most) } else { format!("{} to {}", count(least), count(most)) };
    let name = table.columns[x].name.replace(char::is_control, " ");
    let mut notes = vec![format!("mean of {of} rows at each {name}")];
    // Rows are counted before they become means.
    let drawn: Vec<usize> = (0..table.row_count)
        .filter(|&r| key(r).is_some() && matches!(table.columns[y].values[r], Value::Num(_)))
        .collect();
    notes.extend(missing_note(table, by, &drawn));

    let mut kept: Vec<(usize, Value, bool)> =
        unplaced.into_iter().map(|row| (row, table.columns[y].values[row].clone(), false)).collect();
    for spot in spots.into_iter().flatten() {
        let n = spot.values.len();
        let mean = match n {
            0 => table.columns[y].values[spot.row].clone(),
            1 => Value::Num(spot.values[0]),
            _ => Value::Num(tidy(spot.values.iter().map(|v| v / n as f64).sum())),
        };
        kept.push((spot.row, mean, n > 1));
    }
    kept.sort_by_key(|k| k.0);
    for (i, column) in table.columns.iter_mut().enumerate() {
        column.values = kept
            .iter()
            .map(|(row, mean, several)| match i {
                _ if i == y => mean.clone(),
                // What one row says is not said by the mean of several.
                _ if *several && i != x && i != by => Value::Null,
                _ => column.values[*row].clone(),
            })
            .collect();
    }
    if table.lines.len() == table.row_count {
        table.lines = kept.iter().map(|k| table.lines[k.0]).collect();
    }
    table.row_count = kept.len();
    table.notes.extend(notes);
    true
}
