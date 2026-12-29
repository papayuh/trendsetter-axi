//! The table a data file becomes: named columns of typed values.

pub mod between;
pub mod csv;
pub mod derive;
pub mod dirty;
pub mod json;
pub mod last;
pub mod load;
pub mod log;
pub mod moments;
pub mod pick;

use crate::num::{self, Unit};
use crate::time;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Num(f64),
    /// Unix milliseconds, UTC. `naive` means the text named no zone.
    Time {
        ms: i64,
        naive: bool,
        /// Seconds east of UTC, where the text named a zone.
        offset: Option<i32>,
        written: time::Written,
    },
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    Time,
    Text,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Time => "time",
            Kind::Text => "text",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub values: Vec<Value>,
    pub unit: Option<Unit>,
}

impl Column {
    /// Hours of the day given as whole numbers, 0 to 23, become `00:00` to
    /// `23:00`: `highest 23 at 55` does not say which of the two is the hour.
    pub fn clock_hours(&mut self) {
        if !self.is_hours() {
            return;
        }
        for value in &mut self.values {
            if let Value::Num(h) = value {
                *value = Value::Text(format!("{h:02}:00"));
            }
        }
        self.kind = Kind::Text;
    }

    /// Whether the numbers of the column are hours of the day, by its name too.
    pub fn is_hours(&self) -> bool {
        let name = self.name.to_lowercase();
        let mut words = name.split(|c: char| !c.is_alphanumeric());
        let hourly = words.clone().any(|w| w == "hour" || w == "hr") && !words.any(|w| w == "per");
        let hour = |v: &Value| match v {
            Value::Num(h) => h.fract() == 0.0 && (0.0..24.0).contains(h),
            other => *other == Value::Null,
        };
        hourly && self.kind == Kind::Number && !self.is_empty() && self.values.iter().all(hour)
    }

    pub fn is_empty(&self) -> bool {
        self.values.iter().all(|v| *v == Value::Null)
    }

    /// The kind of period every time of the column is written as.
    pub fn written(&self) -> time::Written {
        let mut all = self.values.iter().filter_map(|v| match v {
            Value::Time { written, .. } => Some(*written),
            _ => None,
        });
        let first = all.next().unwrap_or(time::Written::Date);
        match all.all(|w| w == first) {
            true => first,
            false => time::Written::Date,
        }
    }

    /// [`Column::label`], but a year of a column of years is `2007`, as its
    /// file has it.
    pub fn as_filed(&self, row: usize) -> Option<String> {
        let label = self.label(row)?;
        let year = matches!(self.values[row], Value::Time { .. }) && year_name(&self.name) && label.ends_with("-01-01");
        Some(if year { label[..label.len() - 6].to_string() } else { label })
    }

    /// The text of one cell, for series names and ordinal labels.
    pub fn label(&self, row: usize) -> Option<String> {
        match &self.values[row] {
            Value::Null => None,
            Value::Text(s) => Some(s.clone()),
            Value::Num(v) => Some(v.to_string()),
            Value::Time { ms, .. } => {
                let d = time::DateTime::from_ms(*ms);
                let mut s = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
                if (d.hour, d.minute, d.second) != (0, 0, 0) {
                    s.push_str(&format!(" {:02}:{:02}", d.hour, d.minute));
                }
                Some(s)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Table {
    pub columns: Vec<Column>,
    pub row_count: usize,
    pub source_name: String,
    pub notes: Vec<String>,
    /// The file line each row starts on (delimited text only).
    pub lines: Vec<usize>,
    /// The x column the log reader chose, for a table it read.
    pub log_x: Option<usize>,
    /// Its column of line numbers, which is never a series of a line chart.
    pub log_line: Option<usize>,
    /// What its lines that hold a time and no value all say, digits aside.
    pub log_blank: Option<String>,
}

/// A cell as read, before its column has a type.
#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Missing,
    Num(f64),
    Str(String),
}

impl Raw {
    /// Apply the spellings of a missing value.
    pub fn from_text(s: &str) -> Raw {
        match s.trim() {
            "" | "NA" | "N/A" | "NaN" | "nan" | "null" | "NULL" | "None" | "-" | "\\N" | "#N/A" | "n/a" => Raw::Missing,
            _ => Raw::Str(s.to_string()),
        }
    }
}

fn epoch_name(lower: &str) -> bool {
    ["time", "date", "epoch"].iter().any(|k| lower.contains(k))
        || lower.ends_with("_at")
        // "ts" only as a whole word, so that "costs" and "units" stay numbers.
        || lower.split(['_', '-', ' ', '.']).any(|w| w == "ts")
}

/// The numbers of a column, `None` for missing, or `None` overall when some
/// cell is not a number.
fn as_numbers(cells: &[Raw]) -> Option<(Vec<Option<f64>>, Option<Unit>)> {
    let mut out = Vec::with_capacity(cells.len());
    let mut unit: Option<Option<Unit>> = None;
    for cell in cells {
        let (v, u) = match cell {
            Raw::Missing => {
                out.push(None);
                continue;
            }
            Raw::Num(v) => (*v, None),
            Raw::Str(s) => num::parse_number(s)?,
        };
        out.push(Some(v));
        unit = Some(match unit {
            None => u,
            Some(prev) if prev == u => u,
            Some(_) => None,
        });
    }
    Some((out, unit.flatten()))
}

/// Whether a column's name says it holds years: `year`, `Fiscal Year`,
/// `model_yr`.
pub(crate) fn year_name(name: &str) -> bool {
    const KINDS: [&str; 14] = [
        "fiscal", "calendar", "school", "academic", "model", "birth", "release", "tax", "start",
        "end", "hire", "join", "publication", "survey",
    ];
    let lower = name.trim().to_lowercase();
    let words: Vec<&str> = lower.split([' ', '_', '-']).filter(|w| !w.is_empty()).collect();
    match words[..] {
        ["year" | "yr" | "fy"] => true,
        [kind, "year" | "yr"] => KINDS.contains(&kind),
        _ => false,
    }
}

/// Year and epoch columns: numbers that the column name says are times.
fn named_time(name: &str, numbers: &[Option<f64>]) -> Option<Vec<Value>> {
    let lower = name.trim().to_lowercase();
    let present: Vec<f64> = numbers.iter().flatten().copied().collect();
    if present.is_empty() || present.iter().any(|v| v.fract() != 0.0) {
        return None;
    }
    let all = |lo: f64, hi: f64| present.iter().all(|&v| v >= lo && v <= hi);
    let convert = |f: &dyn Fn(f64) -> Value| {
        numbers
            .iter()
            .map(|v| v.map_or(Value::Null, f))
            .collect::<Vec<_>>()
    };
    let plain = lower == "year" || lower == "yr";
    if year_name(name) && (plain && all(1000.0, 2999.0) || all(1500.0, 2200.0)) {
        return Some(convert(&|v| Value::Time {
            ms: time::DateTime::date(v as i64, 1, 1).to_ms(),
            naive: true,
            offset: None,
            written: time::Written::Date,
        }));
    }
    if epoch_name(&lower) {
        let scale = if all(1e9, 2e10) {
            1000
        } else if all(1e12, 2e13) {
            1
        } else {
            return None;
        };
        return Some(convert(&|v| Value::Time {
            ms: v as i64 * scale,
            naive: false,
            offset: None,
            written: time::Written::Date,
        }));
    }
    None
}

/// Years with a part for the month, as R writes a series: 1949, 1949.0833,
/// 1949.1667. Only where the name says time and the distinct values are an even
/// run of months, quarters or years; any other numbers stay numbers.
fn decimal_years(name: &str, numbers: &[Option<f64>]) -> Option<Vec<Value>> {
    // Two decimals of a year are up to 0.06 of a month off.
    const OFF: f64 = 0.07;
    if !["time", "date", "year"].contains(&name.trim().to_lowercase().as_str()) {
        return None;
    }
    let month = |v: f64| {
        let months = (v * 12.0).round();
        ((1500.0..=2200.0).contains(&v) && (v * 12.0 - months).abs() <= OFF).then_some(months as i64)
    };
    let mut months: Vec<i64> = numbers.iter().flatten().map(|&v| month(v)).collect::<Option<_>>()?;
    months.sort_unstable();
    months.dedup();
    let step = months.get(1)? - months[0];
    if months.len() < 3 || ![1, 3, 12].contains(&step) || months.windows(2).any(|w| w[1] - w[0] != step) {
        return None;
    }
    let quarterly = step == 3 && months[0] % 3 == 0;
    let time = |v: f64| {
        month(v).map_or(Value::Null, |m| Value::Time {
            ms: time::DateTime::date(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).to_ms(),
            naive: true,
            offset: None,
            written: if quarterly { time::Written::Quarter } else { time::Written::Date },
        })
    };
    Some(numbers.iter().map(|v| v.map_or(Value::Null, time)).collect())
}

/// Whether the `a/b/year` dates of a column are day first, and whether that is
/// only assumed. One order holds for the whole column: a first part over 12
/// says day first, a second part over 12 month first. Where neither says, the
/// order in which the dates never go back down the file and the other does,
/// else month first.
fn slash_order(cells: &[Raw]) -> (bool, bool) {
    let dates: Vec<(&str, u32, u32)> = cells
        .iter()
        .filter_map(|cell| match cell {
            Raw::Str(s) => time::slash_fields(s).map(|(a, b)| (s.as_str(), a, b)),
            _ => None,
        })
        .collect();
    if dates.iter().any(|d| d.1 > 12) {
        return (true, false);
    }
    if dates.iter().any(|d| d.2 > 12) || dates.iter().all(|d| d.1 == d.2) {
        return (false, false);
    }
    let rising = |day_first: bool| {
        let read = dates.iter().filter_map(|d| time::parse_time(d.0, day_first));
        let ms: Vec<i64> = read.map(|t| t.ms).collect();
        ms.windows(2).all(|w| w[0] <= w[1])
    };
    match (rising(false), rising(true)) {
        (true, false) => (false, false),
        (false, true) => (true, false),
        _ => (false, true),
    }
}

/// The year a season, school year or fiscal year starts with: `2011/12`,
/// `2011-12`, `FY2025`, `FY25`.
fn period_year(s: &str) -> Option<u32> {
    let s = s.trim();
    let digits = |d: &str| (!d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).then(|| d.parse::<u32>().ok()).flatten();
    if let Some(rest) = s.strip_prefix("FY").map(str::trim_start) {
        return match rest.len() {
            4 => digits(rest),
            2 => digits(rest).map(|y| if y < 70 { 2000 + y } else { 1900 + y }),
            _ => None,
        };
    }
    let (year, next) = s.split_once(['/', '-'])?;
    if year.len() != 4 || next.len() != 2 {
        return None;
    }
    let (year, next) = (digits(year)?, digits(next)?);
    ((year + 1) % 100 == next).then_some(year)
}

/// Whether a text column holds ordered periods. `2011-12` alone is also
/// December 2011, so dashed ones need a part that is no month, or a name that
/// says they are seasons or years.
pub fn periods(name: &str, values: &[&str]) -> bool {
    if values.is_empty() || !values.iter().all(|v| period_year(v).is_some()) {
        return false;
    }
    let lower = name.to_lowercase();
    let named = ["season", "year", "fy", "fiscal", "period"].iter().any(|w| lower.contains(w));
    let dashed = values.iter().all(|v| v.trim().as_bytes().get(4) == Some(&b'-'));
    let month = |v: &&str| {
        let part = v.trim().get(5..).and_then(|p| p.parse::<u32>().ok());
        part.is_some_and(|p| (1..=12).contains(&p))
    };
    !dashed || named || !values.iter().all(month)
}

/// Whether this column is one of ordered periods, written as the file has them.
pub fn is_period(column: &Column) -> bool {
    let values: Vec<&str> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    column.kind == Kind::Text && periods(&column.name, &values)
}

/// Put the rows in the order of the first column of periods.
pub(crate) fn sort_by_periods(table: &mut Table) {
    let Some(at) = table.columns.iter().position(is_period) else {
        return;
    };
    let year = |v: &Value| match v {
        Value::Text(s) => period_year(s),
        _ => None,
    };
    let mut order: Vec<usize> = (0..table.row_count).collect();
    order.sort_by_key(|&row| year(&table.columns[at].values[row]));
    if order.windows(2).all(|w| w[0] < w[1]) {
        return;
    }
    for column in &mut table.columns {
        column.values = order.iter().map(|&row| column.values[row].clone()).collect();
    }
    if table.lines.len() == order.len() {
        table.lines = order.iter().map(|&row| table.lines[row]).collect();
    }
}

/// A time of day, `06:44` or `06:44:08`, as milliseconds since midnight.
fn clock_ms(s: &str) -> Option<i64> {
    let mut parts = s.trim().split(':');
    let part = |p: &str, most: i64| p.parse::<i64>().ok().filter(|v| p.len() <= 2 && (0..most).contains(v));
    let hour = part(parts.next()?, 24)?;
    let minute = part(parts.next()?, 60)?;
    let second = match parts.next() {
        Some(p) => part(p.split('.').next()?, 60)?,
        None => 0,
    };
    parts.next().is_none().then_some((hour * 3600 + minute * 60 + second) * 1000)
}

/// Where column `date` holds dates alone and a column named for the time of
/// day stands beside it, add the two up. The name of that column, if so.
pub fn join_clock(table: &mut Table, date: usize) -> Option<String> {
    let midnight = |v: &Value| match v {
        Value::Time { ms, .. } => ms.rem_euclid(86_400_000) == 0,
        _ => true,
    };
    if table.columns[date].kind != Kind::Time || !table.columns[date].values.iter().all(midnight) {
        return None;
    }
    let of_day = |v: &Value| match v {
        Value::Text(s) => clock_ms(s),
        _ => None,
    };
    let clock = table.columns.iter().position(|c| {
        ["time", "clock", "hour", "uhrzeit"].contains(&c.name.trim().to_lowercase().as_str())
            && !c.is_empty()
            && c.values.iter().all(|v| *v == Value::Null || of_day(v).is_some())
    })?;
    let added: Vec<Option<i64>> = table.columns[clock].values.iter().map(of_day).collect();
    for (value, add) in table.columns[date].values.iter_mut().zip(added) {
        if let (Value::Time { ms, .. }, Some(add)) = (value, add) {
            *ms += add;
        }
    }
    Some(table.columns[clock].name.clone())
}

/// Two cells of a text column that looks like dates nobody could read: a
/// column of `a/b/c` in no one order.
pub fn unread_dates(column: &Column) -> Option<(String, String)> {
    if column.kind != Kind::Text {
        return None;
    }
    let dated = |s: &str| {
        let parts: Vec<&str> = s.trim().split(['/', '.', '-']).collect();
        parts.len() == 3
            && parts.iter().all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            && parts.iter().any(|p| p.len() != 1)
    };
    let present: Vec<&str> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    let like: Vec<&&str> = present.iter().filter(|s| dated(s)).collect();
    if like.is_empty() || like.len() * 4 < present.len() * 3 {
        return None;
    }
    let first = like[0].to_string();
    let next = like.iter().find(|s| ***s != first).map_or_else(|| first.clone(), |s| s.to_string());
    Some((first, next))
}

/// A column is one of dates where at most one in so many of its values is not.
const BAD_DATES: usize = 5;

/// Give a column of raw cells its type.
pub fn build_column(name: &str, cells: Vec<Raw>, notes: &mut Vec<String>) -> Column {
    let column = |kind, values, unit| Column {
        name: name.to_string(),
        kind,
        values,
        unit,
    };
    if let Some((numbers, unit)) = as_numbers(&cells) {
        if let Some(values) = named_time(name, &numbers) {
            return column(Kind::Time, values, None);
        }
        if let Some(values) = decimal_years(name, &numbers) {
            return column(Kind::Time, values, None);
        }
        if let Some((values, since)) = moments::of(&numbers) {
            if let Some(unit) = since {
                notes.push(format!("{name} read as {unit} since 1970"));
            }
            return column(Kind::Time, values, None);
        }
        let values = numbers
            .into_iter()
            .map(|v| v.map_or(Value::Null, Value::Num))
            .collect();
        return column(Kind::Number, values, unit);
    }

    let written: Vec<&str> = cells
        .iter()
        .filter_map(|c| match c {
            Raw::Str(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    let seasons = periods(name, &written) && cells.iter().all(|c| !matches!(c, Raw::Num(_)));
    let (day_first, unsure) = slash_order(&cells);
    // `1.2.10` in a column of versions is no date.
    let versions = name.split(|c: char| !c.is_alphanumeric()).any(|word| {
        ["version", "ver", "release", "build", "section", "chapter", "clause"]
            .contains(&word.to_lowercase().as_str())
    });
    let dotted = versions && written.iter().any(|s| s.matches('.').count() >= 2);
    let mut bad: Vec<String> = Vec::new();
    let times: Option<Vec<Value>> = cells
        .iter()
        .map(|cell| match cell {
            Raw::Missing => Some(Value::Null),
            Raw::Num(_) => None,
            Raw::Str(s) => time::parse_time(s, day_first)
                .map(|t| Value::Time {
                    ms: t.ms,
                    naive: t.naive,
                    offset: t.offset,
                    written: time::written(s),
                })
                .or_else(|| {
                    bad.push(s.replace(char::is_control, " "));
                    Some(Value::Null)
                }),
        })
        .collect();
    if let Some(values) = times.filter(|_| !seasons && !dotted) {
        let valid = values.iter().filter(|v| matches!(v, Value::Time { .. })).count();
        if bad.is_empty() || (valid >= 2 && bad.len() * BAD_DATES <= valid + bad.len()) {
            if !bad.is_empty() {
                let shown: Vec<String> = bad.iter().take(5).cloned().collect();
                let mut note = format!(
                    "{} bad date{} in {name} left out: {}",
                    bad.len(),
                    if bad.len() == 1 { "" } else { "s" },
                    shown.join(", ")
                );
                if bad.len() > 5 {
                    note.push_str(&format!(", and {} more", bad.len() - 5));
                }
                notes.push(note);
            }
            if unsure {
                notes.push(format!("dates in {name} read as month/day/year"));
            }
            return column(Kind::Time, values, None);
        }
    }

    let values = cells
        .into_iter()
        .map(|cell| match cell {
            Raw::Missing => Value::Null,
            Raw::Num(v) => Value::Text(v.to_string()),
            Raw::Str(s) => Value::Text(s),
        })
        .collect();
    column(Kind::Text, values, None)
}

/// What a column's name says it numbers its rows with: `an id` or `a running
/// number`. Such a column is not a value anybody adds up.
pub fn id_name(name: &str) -> Option<&'static str> {
    let name = name.trim();
    let lower = name.to_lowercase();
    // `ticketId`, `userID`.
    let camel = name
        .strip_suffix("Id")
        .or_else(|| name.strip_suffix("ID"))
        .is_some_and(|head| head.ends_with(char::is_lowercase));
    let id = matches!(lower.as_str(), "id" | "uuid" | "guid" | "key")
        || lower.ends_with("_id")
        || lower.ends_with(" id")
        || camel;
    let running = matches!(lower.as_str(), "index" | "idx" | "seq" | "rownum" | "row")
        || ["_seq", "_no", "_number", "#"].iter().any(|end| lower.ends_with(end));
    if id {
        Some("an id")
    } else {
        running.then_some("a running number")
    }
}

/// [`id_name`], or a running number by its values: three rows or more of
/// whole numbers, each one more than the row before.
pub fn numbering(column: &Column) -> Option<&'static str> {
    if column.kind != Kind::Number {
        return None;
    }
    let counts = || {
        column.values.len() >= 3
            && column.values.windows(2).all(|w| match (&w[0], &w[1]) {
                (Value::Num(a), Value::Num(b)) => a.fract() == 0.0 && b - a == 1.0,
                _ => false,
            })
    };
    id_name(&column.name).or_else(|| counts().then_some("a running number"))
}

/// Those of `columns` that are no id and no running number: what a value is
/// chosen from when nobody named one. All of them where none is left.
pub fn without_ids(table: &Table, columns: Vec<usize>) -> Vec<usize> {
    let kept: Vec<usize> = columns
        .iter()
        .copied()
        .filter(|&c| numbering(&table.columns[c]).is_none())
        .collect();
    if kept.is_empty() {
        columns
    } else {
        kept
    }
}

/// Make column names non-empty and unique.
pub fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    names
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let n = n.trim();
            let base = if n.is_empty() {
                format!("col{}", i + 1)
            } else {
                n.to_string()
            };
            let mut name = base.clone();
            let mut k = 2;
            while !seen.insert(name.clone()) {
                name = format!("{base}_{k}");
                k += 1;
            }
            name
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, cells: &[&str]) -> (Column, Vec<String>) {
        let mut notes = Vec::new();
        let c = build_column(
            name,
            cells.iter().map(|s| Raw::from_text(s)).collect(),
            &mut notes,
        );
        (c, notes)
    }

    #[test]
    fn kinds_and_units() {
        let (c, _) = col("a", &["1", "NA", "-", "3"]);
        assert_eq!(c.kind, Kind::Number);
        assert_eq!(c.values[1], Value::Null);
        assert_eq!(col("a", &["$1", "$2", ""]).0.unit, Some(Unit::Prefix('$')));
        assert_eq!(col("a", &["$1", "2"]).0.unit, None);
        assert_eq!(col("a", &["1%", "2%"]).0.unit, Some(Unit::Percent));
        assert_eq!(col("a", &["1", "x"]).0.kind, Kind::Text);
        assert_eq!(col("d", &["2026-01-01", ""]).0.kind, Kind::Time);
    }

    #[test]
    fn year_and_epoch() {
        assert_eq!(col("Year", &["2000", "2001"]).0.kind, Kind::Time);
        assert_eq!(col("n", &["2000", "2001"]).0.kind, Kind::Number);
        assert_eq!(col("created_at", &["1700000000"]).0.kind, Kind::Time);
        assert_eq!(col("ts", &["1700000000000"]).0.kind, Kind::Time);
        assert_eq!(col("costs", &["1700000000"]).0.kind, Kind::Number);
        assert_eq!(col("time", &["12", "13"]).0.kind, Kind::Number);
    }

    #[test]
    fn slash_order() {
        let (c, notes) = col("d", &["01/02/2026", "03/04/2026"]);
        assert_eq!(c.kind, Kind::Time);
        assert_eq!(notes, ["dates in d read as month/day/year"]);
        let (c, notes) = col("d", &["01/02/2026", "13/02/2026"]);
        assert!(notes.is_empty());
        let feb13 = time::DateTime::date(2026, 2, 13).to_ms();
        assert_eq!(
            c.values[1],
            Value::Time {
                ms: feb13,
                naive: true,
                offset: None,
                written: time::Written::Date,
            }
        );
        assert!(col("d", &["01/13/2026"]).1.is_empty());
    }

    #[test]
    fn names() {
        let n = unique_names(vec!["a".into(), "".into(), "a".into()]);
        assert_eq!(n, ["a", "col2", "a_2"]);
    }
}
