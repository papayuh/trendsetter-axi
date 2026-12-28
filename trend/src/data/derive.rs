//! `-y 'A/B'`: a column computed row by row from two others, or from one and a
//! number.

use super::{Column, Kind, Table, Value};
use crate::num::{parse_number, Unit};

/// One side of a computation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Term {
    Column(usize),
    Number(f64),
}

/// `left op right`, `op` one of `/ * + -`, times `times`: the plain number of
/// `100*a/b`, or the 100 of a ratio asked for in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Computation {
    pub left: Term,
    pub op: char,
    pub right: Term,
    pub times: f64,
}

/// Why a row has no value.
#[derive(Debug, Clone, Copy)]
struct Lack {
    zero: bool,
    missing: bool,
    text: bool,
}

const NONE: Lack = Lack {
    zero: false,
    missing: false,
    text: false,
};

fn name_of(table: &Table, term: Term) -> String {
    match term {
        Term::Column(i) => table.columns[i].name.clone(),
        Term::Number(v) => v.to_string(),
    }
}

/// The number a side has in `row`, else what it lacks.
fn number(table: &Table, term: Term, row: usize, lack: &mut Lack) -> Option<f64> {
    let value = match term {
        Term::Number(v) => return Some(v),
        Term::Column(i) => &table.columns[i].values[row],
    };
    let found = match value {
        Value::Num(v) => Some(*v),
        Value::Text(s) => parse_number(s).map(|n| n.0),
        _ => None,
    };
    if found.is_none() {
        match value {
            Value::Null => lack.missing = true,
            _ => lack.text = true,
        }
    }
    found
}

/// A sum or difference is measured as its columns are; a product or a ratio
/// is not.
fn unit(table: &Table, c: Computation) -> Option<Unit> {
    let of = |t: Term| match t {
        Term::Column(i) => Some(table.columns[i].unit),
        Term::Number(_) => None,
    };
    if !matches!(c.op, '+' | '-') {
        return None;
    }
    match (of(c.left), of(c.right)) {
        (Some(a), Some(b)) => a.filter(|_| a == b),
        (a, b) => a.or(b).flatten(),
    }
}

/// The seconds in one of a `--unit` of time.
fn time_unit(word: &str) -> Option<f64> {
    Some(match word.trim().to_lowercase().as_str() {
        "ms" => 0.001,
        "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => 86_400.0,
        _ => return None,
    })
}

/// What a computed time between two columns is measured in.
#[derive(Debug, Clone)]
pub struct Elapsed {
    pub column: usize,
    /// As `--unit` gave it, else as chosen: written after a value.
    pub unit: String,
}

/// Append the time from column `earlier` to column `later`. Without a `unit`
/// it is the first of seconds, minutes, hours and days in which the median is
/// at most 600. `None` is a unit that is no unit of time.
pub fn elapsed(table: &mut Table, later: usize, earlier: usize, unit: Option<&str>) -> Option<Elapsed> {
    let ms = |table: &Table, c: usize, row: usize| match table.columns[c].values[row] {
        Value::Time { ms, .. } => Some(ms),
        _ => None,
    };
    let seconds: Vec<Option<f64>> = (0..table.row_count)
        .map(|row| Some((ms(table, later, row)? - ms(table, earlier, row)?) as f64 / 1000.0))
        .collect();
    let (per, word) = match unit {
        Some(word) => {
            let per = time_unit(word)?;
            (per, word.to_string())
        }
        None => {
            let mut sorted: Vec<f64> = seconds.iter().flatten().map(|s| s.abs()).collect();
            sorted.sort_by(f64::total_cmp);
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
            let fits = |per: f64| median / per <= 600.0;
            let (per, long) = [(1.0, "seconds"), (60.0, "minutes"), (3600.0, "hours")]
            .into_iter()
            .find(|u| fits(u.0))
            .unwrap_or((86_400.0, "days"));
            (per, long.to_string())
        }
    };
    // Fine enough that a second stays on its side of a target.
    let step = 10f64.powi(match per {
        p if p < 60.0 => 3,
        p if p < 3600.0 => 2,
        p if p < 86_400.0 => 4,
        _ => 5,
    });
    let values = seconds
        .iter()
        .map(|s| s.map_or(Value::Null, |s| Value::Num((s / per * step).round() / step)))
        .collect();
    let (a, b) = (&table.columns[later].name, &table.columns[earlier].name);
    let name = format!("{a} − {b}");
    table.columns.push(Column {
        name,
        kind: Kind::Number,
        values,
        unit: None,
    });
    Some(Elapsed {
        column: table.columns.len() - 1,
        unit: word,
    })
}

/// Append the computed column, unless it is there already, and return its
/// place. A row where a side is missing or not a number, or that divides by
/// zero, has no value, and a note counts such rows.
pub fn append(table: &mut Table, c: Computation, name: Option<String>) -> usize {
    let (a, b) = (name_of(table, c.left), name_of(table, c.right));
    let name = name.unwrap_or_else(|| format!("{a} {} {b}", c.op));
    let (mut left, mut right, mut large, mut out) = (NONE, NONE, false, 0usize);
    let values: Vec<Value> = (0..table.row_count)
        .map(|row| {
            let x = number(table, c.left, row, &mut left);
            let mut y = number(table, c.right, row, &mut right);
            if c.op == '/' && y == Some(0.0) {
                right.zero = true;
                y = None;
            }
            let value = x.zip(y).map(|(x, y)| match c.op {
                // A ratio is divided, so it is kept as every divided number
                // is: to 6 significant digits. 34.9 / 5 then reads 6.98.
                '/' => crate::num::derived(x * c.times / y),
                '*' => crate::num::tidy(x * y),
                '+' => crate::num::tidy(x + y),
                // Written with the decimals of its sides: 0.3 - 0.1 is 0.2.
                _ => crate::stats::difference(y, x),
            });
            large |= value.is_some_and(|v| !v.is_finite());
            match value.filter(|v| v.is_finite()) {
                Some(v) => Value::Num(v),
                None => {
                    out += 1;
                    Value::Null
                }
            }
        })
        .collect();
    if let Some(i) = table.columns.iter().position(|col| col.name == name && col.values == values) {
        return i;
    }
    if out > 0 {
        let mut why: Vec<String> = [(&a, left), (&b, right)]
            .into_iter()
            .filter_map(|(side, lack)| {
                let all = [(lack.zero, "0"), (lack.missing, "missing"), (lack.text, "not a number")];
                let said: Vec<&str> = all.iter().filter(|w| w.0).map(|w| w.1).collect();
                (!said.is_empty()).then(|| format!("{side} is {}", said.join(" or ")))
            })
            .collect();
        if large {
            why.push("the result is too large".to_string());
        }
        let s = if out == 1 { "" } else { "s" };
        let count = crate::num::group_thousands(&out.to_string());
        table.notes.push(format!("{count} row{s} left out: {}", why.join(" or ")));
    }
    let unit = unit(table, c);
    table.columns.push(Column {
        name,
        kind: Kind::Number,
        values,
        unit,
    });
    table.columns.len() - 1
}
