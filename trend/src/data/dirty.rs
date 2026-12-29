//! Cells that stand for nothing in a column of numbers: codes the user names
//! (`--na -999`), a few words among many numbers, and codes nobody named.

use super::{build_column, Kind, Raw, Table, Value};
use crate::num::{group_thousands, parse_number};

/// A column is numbers with a few bad cells from this many numbers on, where
/// at most one present cell in [`BAD_IN`] is not one.
const FEWEST: usize = 9;
const BAD_IN: usize = 10;
/// The most bad cells a note names.
const SHOWN: usize = 5;
/// Numbers that files write for a missing value.
const CODES: [f64; 3] = [-99.0, -999.0, -9999.0];

/// Empty every cell that is one of `codes`, as text or as a number, and give a
/// column that has only numbers left its kind. A note says how many there were.
pub fn name_missing(table: &mut Table, codes: &[String]) {
    for code in codes {
        let code = code.trim();
        let number: Option<f64> = code.parse().ok();
        let mut found = 0;
        for i in 0..table.columns.len() {
            let mut here = 0;
            for value in &mut table.columns[i].values {
                let same = match value {
                    Value::Num(v) => Some(*v) == number,
                    Value::Text(s) => s.trim() == code,
                    _ => false,
                };
                if same {
                    *value = Value::Null;
                    here += 1;
                }
            }
            if here > 0 {
                retype(table, i);
            }
            found += here;
        }
        table.notes.push(match found {
            0 => format!("no cell is {code}"),
            1 => format!("1 cell is {code}: read as missing"),
            n => format!("{} cells are {code}: read as missing", group_thousands(&n.to_string())),
        });
    }
}

/// Read a column again from what its cells hold now.
fn retype(table: &mut Table, i: usize) {
    let column = &table.columns[i];
    let cells: Vec<Raw> = column
        .values
        .iter()
        .map(|v| match v {
            Value::Num(n) => Raw::Num(*n),
            Value::Text(s) => Raw::Str(s.clone()),
            _ => Raw::Missing,
        })
        .collect();
    let name = column.name.clone();
    let mut notes = Vec::new();
    let read = build_column(&name, cells, &mut notes);
    // One that keeps its kind keeps its unit too.
    if !read.is_empty() && read.kind != column.kind {
        table.columns[i] = read;
        table.notes.extend(notes);
    }
}

/// A cell that is no number, and where it stands.
pub struct Bad {
    text: String,
    place: String,
}

impl Bad {
    /// The cell of a row; `None` where it holds nothing.
    pub fn at(table: &Table, column: usize, row: usize) -> Option<Bad> {
        let text = match &table.columns[column].values[row] {
            Value::Null => return None,
            Value::Text(s) => s.clone(),
            Value::Num(v) => v.to_string(),
            Value::Time { .. } => table.columns[column].label(row)?,
        };
        let place = match table.lines.get(row) {
            Some(line) => format!("line {line}"),
            None => format!("row {}", row + 1),
        };
        Some(Bad { text: crate::width::truncate(&text.replace(char::is_control, " "), 30), place })
    }
}

impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "'{}' ({})", self.text, self.place)
    }
}

/// Make a column of text one of numbers where nearly all of it is, and return
/// the cells that were left out for that.
pub fn mostly_numbers(table: &mut Table, i: usize) -> Option<Vec<Bad>> {
    let column = &table.columns[i];
    if column.kind != Kind::Text {
        return None;
    }
    let (mut cells, mut bad, mut good) = (Vec::with_capacity(column.values.len()), Vec::new(), 0);
    for (row, value) in column.values.iter().enumerate() {
        let Value::Text(s) = value else {
            cells.push(Raw::Missing);
            continue;
        };
        if parse_number(s).is_some() {
            good += 1;
            cells.push(Raw::Str(s.clone()));
            continue;
        }
        cells.push(Raw::Missing);
        bad.extend(Bad::at(table, i, row));
    }
    if good < FEWEST || bad.is_empty() || bad.len() * BAD_IN > good + bad.len() {
        return None;
    }
    let read = build_column(&column.name, cells, &mut Vec::new());
    if read.kind == Kind::Text {
        return None;
    }
    table.columns[i] = read;
    Some(bad)
}

/// `2 cells are not numbers, left out: 'sixty' (line 10), ' 66 F' (line 14)`,
/// with the name of the column where several have such cells.
pub fn left_out(bad: &[Bad], column: Option<&str>) -> String {
    let of = column.map_or(String::new(), |c| format!(" of {}", c.replace(char::is_control, " ")));
    let cells = match bad.len() {
        1 => format!("1 cell{of} is not a number"),
        n => format!("{} cells{of} are not numbers", group_thousands(&n.to_string())),
    };
    let shown: Vec<String> = bad.iter().take(SHOWN).map(Bad::to_string).collect();
    let more = match bad.len().saturating_sub(SHOWN) {
        0 => String::new(),
        n => format!(", and {} more", group_thousands(&n.to_string())),
    };
    format!("{cells}, left out: {}{more}", shown.join(", "))
}

/// A note on a number that looks like a code for missing: one of [`CODES`] far
/// below all other values. It stays in.
pub fn code_note(table: &Table, i: usize) -> Option<String> {
    let column = &table.columns[i];
    let values: Vec<f64> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Num(v) => Some(*v),
            _ => None,
        })
        .collect();
    let others: Vec<f64> = values.iter().copied().filter(|v| !CODES.contains(v)).collect();
    if column.kind != Kind::Number || others.len() < 5 {
        return None;
    }
    let (low, high) = crate::stats::range(others.iter().copied());
    let far = |code: f64| code < low && (low >= 0.0 || low - code > high - low);
    let found: Vec<String> = CODES
        .iter()
        .filter(|&&code| far(code))
        .filter_map(|&code| {
            let n = values.iter().filter(|&&v| v == code).count();
            let rows = if n == 1 { "row" } else { "rows" };
            (n > 0).then(|| format!("{code} in {} {rows}", group_thousands(&n.to_string())))
        })
        .collect();
    let first = found.first()?.split(' ').next()?.to_string();
    let name = column.name.replace(char::is_control, " ");
    Some(format!(
        "{name} is {}, far below its other values: if that means missing, add --na {first}",
        found.join(" and ")
    ))
}
