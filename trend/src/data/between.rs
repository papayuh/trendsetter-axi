//! `--from X` and `--to X`: keep the rows whose x lies in a range, ends
//! included. A time given to the year, month, quarter or day means all of it.

use super::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::num::parse_number;
use crate::time::{parse_time, DateTime, Zone};

/// The time a bound covers: from `start` up to, not with, `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: i64,
    end: i64,
    /// The text named no zone: it is compared as the clock shows it.
    naive: bool,
}

fn months_on(d: DateTime, months: i64) -> i64 {
    let at = d.year * 12 + i64::from(d.month) - 1 + months;
    DateTime::date(at.div_euclid(12), at.rem_euclid(12) as u32 + 1, 1).to_ms()
}

fn span(text: &str) -> Option<Span> {
    let text = text.trim();
    if text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()) {
        let year: i64 = text.parse().ok().filter(|&y| y > 0)?;
        let start = DateTime::date(year, 1, 1).to_ms();
        let end = DateTime::date(year + 1, 1, 1).to_ms();
        return Some(Span { start, end, naive: true });
    }
    // Whether 3/4/1950 is March or April is not to be guessed.
    if text.find('/').is_some_and(|at| at != 4) {
        return None;
    }
    let stamp = parse_time(text, false)?;
    let d = DateTime::from_ms(stamp.ms);
    let digits = text.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty()).count();
    let word = text.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w.len() >= 3);
    let end = match text.matches(':').count() {
        0 if text.contains('Q') || text.contains('q') => months_on(d, 3),
        0 if text.contains('W') || text.contains('w') => stamp.ms + 7 * 86_400_000,
        0 if digits == if word { 1 } else { 2 } => months_on(d, 1),
        0 => stamp.ms + 86_400_000,
        // An offset such as +01:00 has a colon of its own.
        _ => {
            let clock = text.split(['T', 't', ' ']).find(|p| p.contains(':')).unwrap_or(text);
            let clock = clock.split(['+', '-', 'Z', 'z']).next().unwrap_or(clock);
            stamp.ms + if clock.matches(':').count() > 1 { 1000 } else { 60_000 }
        }
    };
    Some(Span { start: stamp.ms, end, naive: stamp.naive })
}

/// The first and last x of the file, as they are best written.
fn runs(table: &Table, x: usize) -> Option<(String, String)> {
    let column = &table.columns[x];
    let at = |row: &usize| match column.values[*row] {
        Value::Num(v) => Some(v),
        Value::Time { ms, .. } => Some(ms as f64),
        _ => None,
    };
    let rows = || (0..table.row_count).filter(|r| at(r).is_some());
    let order = |a: &usize, b: &usize| at(a).unwrap_or(0.0).total_cmp(&at(b).unwrap_or(0.0));
    let (low, high) = (rows().min_by(order)?, rows().max_by(order)?);
    let year = super::year_name(&column.name);
    let text = |row: usize| {
        let label = column.label(row).unwrap_or_default();
        match column.values[row] {
            Value::Time { .. } if year => label.chars().take(4).collect(),
            _ => label,
        }
    };
    Some((text(low), text(high)))
}

fn asked(from: Option<&str>, to: Option<&str>) -> String {
    match (from, to) {
        (Some(a), Some(b)) => format!("from {a} to {b}"),
        (Some(a), None) => format!("from {a}"),
        (None, Some(b)) => format!("to {b}"),
        (None, None) => String::new(),
    }
}

/// Keep the rows whose `x` is at or after `from` and at or before `to`. Rows
/// with no x are in no range.
/// The last x at or before `text`, read as `--to` reads it: `None` when every
/// row comes after it.
pub fn last_by(table: &Table, x: usize, text: &str, zone: &Zone) -> Result<Option<f64>> {
    let mut upto = table.clone();
    if let Err(e) = keep_between(&mut upto, x, None, Some(text), zone) {
        let message = e.to_string();
        return if message.contains("no row") { Ok(None) } else { Err(e) };
    }
    let values = upto.columns[x].values.iter();
    let at = |v: &Value| match *v {
        Value::Num(n) => Some(n),
        Value::Time { ms, .. } => Some(ms as f64),
        _ => None,
    };
    Ok(values.filter_map(at).max_by(f64::total_cmp))
}

pub fn keep_between(
    table: &mut Table,
    x: usize,
    from: Option<&str>,
    to: Option<&str>,
    zone: &Zone,
) -> Result<()> {
    let total = table.row_count;
    let column = &table.columns[x];
    let name = column.name.clone();
    let after = || {
        Error::new(format!(
            "--from {} is after --to {}",
            from.unwrap_or_default(),
            to.unwrap_or_default()
        ))
        .hint("give the earlier one to --from")
    };
    let keep: Vec<bool> = match column.kind {
        Kind::Text => {
            let flag = if from.is_some() { "--from" } else { "--to" };
            return Err(Error::new(format!("{flag} needs a time or number x"))
                .hint(format!("'{name}' is text; pass another column with -x, or use --where")));
        }
        Kind::Number => {
            let read = |text: Option<&str>| {
                text.map(|t| {
                    parse_number(t).map(|n| n.0).ok_or_else(|| {
                        Error::new(format!("cannot read '{t}' as a number"))
                            .hint(format!("'{name}' holds numbers; write it like 1950 or 2.5"))
                    })
                })
                .transpose()
            };
            let (low, high) = (read(from)?, read(to)?);
            if low.zip(high).is_some_and(|(a, b)| a > b) {
                return Err(after());
            }
            column
                .values
                .iter()
                .map(|v| match v {
                    Value::Num(v) => low.is_none_or(|a| *v >= a) && high.is_none_or(|b| *v <= b),
                    _ => false,
                })
                .collect()
        }
        Kind::Time => {
            let read = |text: Option<&str>| {
                text.map(|t| {
                    span(t).ok_or_else(|| {
                        Error::new(format!("cannot read '{t}' as a time"))
                            .hint("write it like 1950 or 1950-03-01")
                    })
                })
                .transpose()
            };
            let (low, high) = (read(from)?, read(to)?);
            if low.zip(high).is_some_and(|(a, b)| a.start >= b.end) {
                return Err(after());
            }
            column
                .values
                .iter()
                .map(|v| match *v {
                    Value::Time { ms, naive, .. } => {
                        let at = |s: Span| match (s.naive, naive) {
                            (true, false) => zone.wall_ms(ms),
                            _ => ms,
                        };
                        low.is_none_or(|a| at(a) >= a.start) && high.is_none_or(|b| at(b) < b.end)
                    }
                    _ => false,
                })
                .collect()
        }
    };
    let kept: Vec<usize> = (0..total).filter(|&row| keep[row]).collect();
    let range = asked(from, to);
    if kept.is_empty() {
        let mut e = Error::new(format!("no row {range}"));
        if let Some((a, b)) = runs(table, x) {
            e = e.hint(format!("{name} runs from {a} to {b}"));
        }
        return Err(e);
    }
    if kept.len() == total {
        return Ok(());
    }
    for column in &mut table.columns {
        column.values = kept.iter().map(|&row| column.values[row].clone()).collect();
    }
    if table.lines.len() == total {
        table.lines = kept.iter().map(|&row| table.lines[row]).collect();
    }
    table.row_count = kept.len();
    table.notes.push(format!("rows {range} only: {} of {total}", kept.len()));
    Ok(())
}
