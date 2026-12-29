//! Numbers that are moments: a date written as `20260131`, seconds or
//! milliseconds since 1970. They are known by their values, never by the name
//! of their column; `--time COL` says so where the values do not.

use super::{dirty, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::time::{self, month_len, DateTime};

/// 2001 to 2039 in seconds since 1970: under it amounts are common, over it no
/// file has rows yet.
const SECONDS: (f64, f64) = (1e9, 2.2e9);
/// Fewer rows than this may be in order by chance.
const LEAST: usize = 3;

/// The time of a whole number `YYYYMMDD` that is a day of 1900 to 2100.
fn compact(v: f64) -> Option<i64> {
    if v.fract() != 0.0 || !(19_000_101.0..=21_001_231.0).contains(&v) {
        return None;
    }
    let n = v as i64;
    let (year, month, day) = (n / 10_000, (n / 100 % 100) as u32, (n % 100) as u32);
    ((1..=12).contains(&month) && day >= 1 && day <= month_len(year, month)).then(|| DateTime::date(year, month, day).to_ms())
}

/// How many of these make a millisecond, for a number the size of a moment
/// since 1970.
fn scale(v: f64) -> Option<f64> {
    [(1.0, 1e3), (1e3, 1.0), (1e6, 1e-3), (1e9, 1e-6)]
        .into_iter()
        .find(|(times, _)| (SECONDS.0 * times..=SECONDS.1 * times).contains(&v))
        .map(|s| s.1)
}

fn since_1970(v: f64) -> Option<i64> {
    scale(v).map(|s| (v * s).round() as i64)
}

fn value(ms: i64, naive: bool) -> Value {
    Value::Time { ms, naive, offset: None, written: time::Written::Date }
}

/// A column of numbers that can only be days, or that run in order as moments
/// since 1970 do. With the words for a note where they are the second.
pub(super) fn of(numbers: &[Option<f64>]) -> Option<(Vec<Value>, Option<&'static str>)> {
    let present: Vec<f64> = numbers.iter().flatten().copied().collect();
    if present.is_empty() {
        return None;
    }
    if let Some(days) = numbers.iter().map(|v| v.map(compact)).map(|d| match d {
        None => Some(Value::Null),
        Some(day) => day.map(|ms| value(ms, true)),
    }).collect::<Option<Vec<Value>>>() {
        return Some((days, None));
    }
    let by = scale(present[0])?;
    let one = present.iter().all(|&v| scale(v) == Some(by) && (v.fract() == 0.0 || by == 1e3));
    let ordered = present.windows(2).all(|w| w[0] <= w[1]) || present.windows(2).all(|w| w[0] >= w[1]);
    if !one || !ordered || present.len() < LEAST || present[0] == present[present.len() - 1] {
        return None;
    }
    let unit = match by {
        1e3 => "seconds",
        1.0 => "milliseconds",
        1e-3 => "microseconds",
        _ => "nanoseconds",
    };
    let times = numbers.iter().map(|v| v.and_then(since_1970).map_or(Value::Null, |ms| value(ms, false))).collect();
    Some((times, Some(unit)))
}

/// `--time COL`: the column as times, whatever its values looked like. Cells
/// that are none become missing, and a note names them.
pub fn read_as_time(table: &mut Table, i: usize) -> Result<()> {
    if table.columns[i].kind == Kind::Time {
        return Ok(());
    }
    let name = table.columns[i].name.replace(char::is_control, " ");
    let read = |v: &Value| match v {
        Value::Num(n) => compact(*n)
            .map(|ms| value(ms, true))
            .or_else(|| since_1970(*n).map(|ms| value(ms, false)))
            .or_else(|| ((1000.0..3000.0).contains(n) && n.fract() == 0.0).then(|| value(DateTime::date(*n as i64, 1, 1).to_ms(), true))),
        Value::Text(s) => time::parse_time(s, false).or_else(|| time::parse_time(s, true)).map(|t| Value::Time {
            ms: t.ms,
            naive: t.naive,
            offset: t.offset,
            written: time::written(s),
        }),
        _ => None,
    };
    let times: Vec<Option<Value>> = table.columns[i].values.iter().map(read).collect();
    let bad: Vec<dirty::Bad> = (0..table.row_count)
        .filter(|&row| times[row].is_none())
        .filter_map(|row| dirty::Bad::at(table, i, row))
        .collect();
    let good = times.iter().flatten().count();
    if good == 0 {
        let mut e = Error::new(format!("--time {name}: no cell of it can be read as a time"));
        if let Some(first) = bad.first() {
            e = e.hint(format!("the first is {first}; read are 2026-01-31, 20260131, and seconds or milliseconds since 1970"));
        }
        return Err(e);
    }
    if !bad.is_empty() {
        let shown: Vec<String> = bad.iter().take(5).map(|b| b.to_string()).collect();
        let more = if bad.len() > 5 { format!(", and {} more", bad.len() - 5) } else { String::new() };
        let s = if bad.len() == 1 { " is" } else { "s are" };
        table.notes.push(format!("{} cell{s} of {name} no times, left out: {}{more}", bad.len(), shown.join(", ")));
    }
    let column = &mut table.columns[i];
    column.values = times.into_iter().map(|t| t.unwrap_or(Value::Null)).collect();
    (column.kind, column.unit) = (Kind::Time, None);
    Ok(())
}

/// The moment a number of a filter stands for, as [`of`] reads a column.
pub(super) fn asked(text: &str) -> Option<(i64, i64, bool)> {
    let v: f64 = text.trim().parse().ok()?;
    if let Some(ms) = compact(v) {
        return Some((ms, ms + 86_400_000, true));
    }
    let by = scale(v)?;
    let ms = (v * by).round() as i64;
    Some((ms, ms + if by == 1e3 { 1000 } else { 1 }, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(v: &[f64]) -> Option<Option<&'static str>> {
        of(&v.iter().copied().map(Some).collect::<Vec<_>>()).map(|r| r.1)
    }

    #[test]
    fn days_and_moments_by_their_values() {
        assert_eq!(read(&[20260131.0, 20260201.0]), Some(None));
        // The 32nd is no day: these are amounts.
        assert_eq!(read(&[20260131.0, 20260132.0]), None);
        assert_eq!(read(&[1767225600.0, 1767484800.0, 1767484900.0]), Some(Some("seconds")));
        assert_eq!(read(&[1767225600000.0, 1767484800000.0, 1767484900000.0]), Some(Some("milliseconds")));
        // Out of order: revenue in a table of countries, not a clock.
        assert_eq!(read(&[1767225600.0, 1267484800.0, 1567484900.0]), None);
        assert_eq!(read(&[1.0, 2.0, 3.0]), None);
    }
}
