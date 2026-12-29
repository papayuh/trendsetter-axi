//! The rows under a cell or a range of cells: which they are, what they come
//! to, and writing them to a file.

use crate::chart::group;
use std::collections::HashSet;

use crate::canvas::Canvas;
use crate::chart::bar::name_of;
use crate::data::{csv, Kind, Table, Value};
use crate::num::{derived, full, full_grouped, group_thousands, tidy};
use crate::time::{DateTime, Zone};
use crate::under::{Area, Span};

/// A condition on a column, of one cell or of many together.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    Between { column: usize, from: f64, to: f64, closed: bool },
    Names { column: usize, names: HashSet<String> },
}

impl Cond {
    pub fn column(&self) -> usize {
        match self {
            Cond::Between { column, .. } | Cond::Names { column, .. } => *column,
        }
    }

    fn add(&mut self, span: &Span) {
        match (self, span) {
            (Cond::Between { from, to, closed, .. }, Span::Between { from: a, to: b, closed: c, .. }) => {
                *closed = if *b > *to { *c } else { *closed || (*b == *to && *c) };
                *from = from.min(*a);
                *to = to.max(*b);
            }
            (Cond::Names { names, .. }, Span::Names { names: more, .. }) => {
                names.extend(more.iter().cloned());
            }
            _ => {}
        }
    }
}

impl From<&Span> for Cond {
    fn from(span: &Span) -> Cond {
        match span {
            Span::Between { column, from, to, closed } => {
                Cond::Between { column: *column, from: *from, to: *to, closed: *closed }
            }
            Span::Names { column, names } => {
                Cond::Names { column: *column, names: names.iter().cloned().collect() }
            }
        }
    }
}

/// What the cells between two corners stand for together, corners included, in
/// the one area of the chart that `a` lies in.
pub fn between(canvas: &Canvas, a: (usize, usize), b: (usize, usize)) -> Vec<Cond> {
    let Some(area) = canvas.areas.iter().find(|r| r.at(a.0, a.1).is_some()) else {
        return Vec::new();
    };
    let mut out: Vec<Cond> = Vec::new();
    if area.under.is_run() {
        for span in [Some(a), closest(area, b)].into_iter().flatten().filter_map(|c| area.at(c.0, c.1)).flat_map(|s| s.spans) {
            match out.first_mut() {
                Some(held) => held.add(&span),
                None => out.push((&span).into()),
            }
        }
        return out;
    }
    for y in a.1.min(b.1)..=a.1.max(b.1) {
        for x in a.0.min(b.0)..=a.0.max(b.0) {
            for span in area.at(x, y).iter().flat_map(|s| &s.spans) {
                let column = Cond::from(span).column();
                match out.iter_mut().find(|c| c.column() == column) {
                    Some(held) => held.add(span),
                    None => out.push(span.into()),
                }
            }
        }
    }
    out
}

/// The tallied rows in a rectangle of one area, when that area tracks them.
pub fn tallied(canvas: &Canvas, a: (usize, usize), b: (usize, usize)) -> Option<Vec<usize>> {
    let area = canvas.areas.iter().find(|area| area.covers(a.0, a.1))?;
    if !area.under.is_exact() {
        area.row_ids(a.0, a.1)?;
    }
    let mut rows = Vec::new();
    for y in a.1.min(b.1).max(area.y)..=a.1.max(b.1).min(area.y + area.h - 1) {
        for x in a.0.min(b.0).max(area.x)..=a.0.max(b.0).min(area.x + area.w - 1) {
            rows.extend(area.row_ids(x, y).unwrap_or_default());
        }
    }
    rows.sort_unstable();
    rows.dedup();
    Some(rows)
}

/// The things of an exact area that a rectangle touches, by number.
pub fn touched(area: &Area, a: (usize, usize), b: (usize, usize)) -> HashSet<usize> {
    let rows = a.1.min(b.1)..=a.1.max(b.1);
    rows.flat_map(|y| (a.0.min(b.0)..=a.0.max(b.0)).filter_map(move |x| area.hit(x, y))).collect()
}

/// Whether the conditions of a range hold all of a cell.
pub fn covers(conds: &[Cond], spans: &[Span]) -> bool {
    spans.iter().all(|span| conds.iter().any(|cond| match (cond, span) {
        (Cond::Between { column, from, to, .. }, Span::Between { column: c, from: a, to: b, .. }) => {
            column == c && from <= a && b <= to
        }
        _ => false,
    }))
}

/// The cell nearest to one that stands for something.
pub fn closest(area: &Area, to: (usize, usize)) -> Option<(usize, usize)> {
    let cells = (area.y..area.y + area.h).flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)));
    cells.filter(|c| area.at(c.0, c.1).is_some()).min_by_key(|c| c.0.abs_diff(to.0).pow(2) + (2 * c.1.abs_diff(to.1)).pow(2))
}

/// Find the nearest occupied cell in a scatter, without scanning the table.
pub fn nearest(area: &Area, to: (usize, usize)) -> Option<(usize, usize)> {
    if area.under.is_exact() {
        return None;
    }
    let rows = area.row_ids(to.0, to.1)?;
    if !rows.is_empty() {
        return Some(to);
    }
    // A terminal row is as tall as two columns are wide.
    let cells = (area.y..area.y + area.h).flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)));
    cells.filter(|&(x, y)| area.row_ids(x, y).is_some_and(|r| !r.is_empty()))
        .min_by_key(|&(x, y)| x.abs_diff(to.0).pow(2) + (2 * y.abs_diff(to.1)).pow(2))
}

pub fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Num(v) => Some(*v),
        Value::Time { ms, .. } => Some(*ms as f64),
        _ => None,
    }
}

/// The rows that meet every condition, in the order of the table.
pub fn matching(table: &Table, conds: &[Cond]) -> Vec<usize> {
    // Hours of the day are drawn as the clock shows them.
    let hours: Vec<bool> = conds.iter().map(|c| table.columns[c.column()].is_hours()).collect();
    let meets = |row: usize| {
        conds.iter().zip(&hours).all(|(cond, &hours)| match cond {
            Cond::Between { column, from, to, closed } => number(&table.columns[*column].values[row])
                .is_some_and(|v| v >= *from && (v < *to || *closed && v <= *to)),
            Cond::Names { column, names } => {
                let column = &table.columns[*column];
                match &column.values[row] {
                    // A blank cell goes by the caption of its group; a cell
                    // that says `(none)` is a name like any other.
                    Value::Null if names.contains(&group::missing(column)) => true,
                    Value::Null if column.values.iter().any(|v| matches!(v, Value::Text(s) if s == "(none)")) => false,
                    Value::Text(s) if names.contains(s) => true,
                    // Only a name with control characters is drawn as another.
                    Value::Text(s) if !s.contains(char::is_control) => false,
                    Value::Num(v) if names.contains(&full(*v)) => true,
                    Value::Num(h) if hours && names.contains(&format!("{h:02}:00")) => true,
                    _ => names.contains(&name_of(column, row)),
                }
            }
        })
    };
    if conds.is_empty() {
        return Vec::new();
    }
    (0..table.row_count).filter(|&row| meets(row)).collect()
}

/// A time as a person reads it, no finer than it is.
pub fn moment(ms: f64, naive: bool, zone: &Zone) -> String {
    let ms = ms as i64;
    let d = DateTime::from_ms(if naive { ms } else { zone.wall_ms(ms) });
    let day = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
    match (d.hour, d.minute, d.second) {
        (0, 0, 0) => day,
        (h, m, 0) => format!("{day} {h:02}:{m:02}"),
        (h, m, s) => format!("{day} {h:02}:{m:02}:{s:02}"),
    }
}

pub fn cell(table: &Table, column: usize, row: usize, zone: &Zone) -> String {
    match &table.columns[column].values[row] {
        Value::Null => "no value".to_string(),
        Value::Num(v) => full_grouped(*v),
        Value::Time { ms, naive, .. } => moment(*ms as f64, *naive, zone),
        Value::Text(s) => s.replace(char::is_control, " "),
    }
}

pub fn rows_said(n: usize) -> String {
    match n {
        1 => "1 row".to_string(),
        n => format!("{} rows", group_thousands(&n.to_string())),
    }
}

pub use crate::hits::short;

/// Count, mean, median and spread of the numbers of one column.
#[derive(Debug, Clone, PartialEq)]
pub struct Sums {
    pub count: usize,
    pub mean: f64,
    pub median: f64,
    /// The standard deviation of a sample (n − 1); `None` for one value.
    pub sd: Option<f64>,
    pub min: f64,
    pub max: f64,
}

pub fn sums(table: &Table, column: usize, rows: &[usize]) -> Option<Sums> {
    let values = &table.columns[column].values;
    let mut held: Vec<f64> = rows
        .iter()
        .filter_map(|&r| match values[r] {
            Value::Num(v) if v.is_finite() => Some(v),
            _ => None,
        })
        .collect();
    if held.is_empty() {
        return None;
    }
    let n = held.len() as f64;
    // About the first value, so that large numbers close together keep their
    // digits.
    let first = held[0];
    let mean = first + held.iter().map(|v| v - first).sum::<f64>() / n;
    let square = held.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>();
    let sd = (held.len() > 1).then(|| (square / (n - 1.0)).sqrt());
    let middle = held.len() / 2;
    let upper = *held.select_nth_unstable_by(middle, f64::total_cmp).1;
    let median = match held.len() % 2 {
        1 => upper,
        _ => {
            let lower = held[..middle].iter().copied().fold(f64::NEG_INFINITY, f64::max);
            lower + (upper - lower) / 2.0
        }
    };
    let ends = held.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |e, &v| (e.0.min(v), e.1.max(v)));
    Some(Sums { count: held.len(), mean: derived(mean), median: tidy(median), sd, min: ends.0, max: ends.1 })
}

/// A value of a file, so that reading it back gives the same.
fn written(table: &Table, column: usize, row: usize) -> String {
    match &table.columns[column].values[row] {
        Value::Null => String::new(),
        Value::Num(v) => full(*v),
        Value::Text(s) => s.clone(),
        Value::Time { ms, naive, offset, .. } => {
            let shift = i64::from(offset.unwrap_or(0)) * 1000;
            let d = DateTime::from_ms(ms + shift);
            let day = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
            let part = ms.rem_euclid(1000);
            if *naive && (d.hour, d.minute, d.second, part) == (0, 0, 0, 0) {
                return day;
            }
            let mut out = format!("{day}T{:02}:{:02}:{:02}", d.hour, d.minute, d.second);
            if part > 0 {
                out.push_str(&format!(".{part:03}"));
            }
            match offset {
                Some(0) => out.push('Z'),
                None if !naive => out.push('Z'),
                Some(o) => {
                    let sign = if *o < 0 { '-' } else { '+' };
                    let o = o.unsigned_abs();
                    out.push_str(&format!("{sign}{:02}:{:02}", o / 3600, o / 60 % 60));
                }
                None => {}
            }
            out
        }
    }
}

fn quoted(field: &str) -> String {
    let odd = field.contains([',', '"', '\n', '\r']) || field.trim() != field;
    if odd { format!("\"{}\"", field.replace('"', "\"\"")) } else { field.to_string() }
}

/// The cells of the rows as the file writes them, `None` where the file is not
/// a delimited one, or is no longer the one that was read.
fn as_in_the_file(table: &Table, rows: &[usize], path: &str) -> Option<Vec<Vec<String>>> {
    if table.lines.len() != table.row_count {
        return None;
    }
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    let mut by_line: std::collections::HashMap<usize, Vec<String>> = Default::default();
    let wanted: HashSet<usize> = rows.iter().map(|&r| table.lines[r]).collect();
    for record in csv::Records::new(&text, csv::sniff(&text)) {
        if wanted.contains(&record.line) {
            by_line.insert(record.line, record.fields);
        }
    }
    let mut out = Vec::with_capacity(rows.len());
    for &row in rows {
        let fields = by_line.get(&table.lines[row])?;
        let same = fields.len() == table.columns.len()
            && table.columns.iter().zip(fields).all(|(column, field)| match &column.values[row] {
                Value::Text(s) => s.trim() == field.trim(),
                Value::Num(v) => crate::num::parse_number(field).is_none_or(|n| n.0 == *v),
                _ => true,
            });
        if !same {
            return None;
        }
        out.push(fields.clone());
    }
    Some(out)
}

/// The rows as CSV text: each value as the file has it where that can be told,
/// else as it was read.
pub fn to_csv(table: &Table, rows: &[usize], path: Option<&str>) -> String {
    let line = |cells: Vec<String>| {
        cells.iter().map(|c| quoted(c)).collect::<Vec<_>>().join(",") + "\n"
    };
    let mut out = line(table.columns.iter().map(|c| c.name.clone()).collect());
    let original = path.filter(|p| *p != "-").and_then(|p| as_in_the_file(table, rows, p));
    match original {
        Some(cells) => cells.into_iter().for_each(|c| out.push_str(&line(c))),
        None => {
            for &row in rows {
                out.push_str(&line((0..table.columns.len()).map(|c| written(table, c, row)).collect()));
            }
        }
    }
    out
}

/// Whether all values of a time column are whole days that name no zone.
fn days(table: &Table, column: usize) -> bool {
    table.columns[column].values.iter().all(|v| match v {
        Value::Time { ms, naive, .. } => *naive && ms.rem_euclid(86_400_000) == 0,
        _ => true,
    })
}

/// A bound of `--where` on a column, as text that is read back to it. `up`
/// is the higher end, which takes in the second it names.
pub fn bound_text(table: &Table, column: usize, value: f64, up: bool, step: f64) -> String {
    if table.columns[column].kind != Kind::Time {
        // As many digits as tell the range apart, rounded outward.
        if step > 0.0 {
            let power = 10f64.powi(step.log10().floor() as i32 - 2);
            let whole = value / power;
            let whole = if up { (whole - 1e-6).ceil() } else { (whole + 1e-6).floor() };
            return full(tidy(whole * power));
        }
        return full(value);
    }
    let ms = value as i64;
    let naive = !table.columns[column].values.iter().any(|v| matches!(v, Value::Time { naive: false, .. }));
    let d = DateTime::from_ms(ms);
    let day = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
    if days(table, column) {
        // A bound inside a day: that day is out below and in above.
        let inside = ms.rem_euclid(86_400_000) != 0;
        let next = DateTime::from_ms(ms + 86_400_000);
        return match inside && !up {
            true => format!("{:04}-{:02}-{:02}", next.year, next.month, next.day),
            false => day,
        };
    }
    let zone = if naive { "" } else { "Z" };
    format!("{day}T{:02}:{:02}:{:02}{zone}", d.hour, d.minute, d.second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::load::parse_str;

    #[test]
    fn the_numbers_of_a_range() {
        let t = parse_str("a,b\n1,x\n2,y\n4,\n,z\n9,x\n", "t.csv").unwrap();
        let s = sums(&t, 0, &[0, 1, 2, 3, 4]).unwrap();
        // numpy: mean 4.0, median 3.0, std(ddof=1) 3.5590260840104371
        assert_eq!((s.count, s.mean, s.median, s.min, s.max), (4, 4.0, 3.0, 1.0, 9.0));
        assert!((s.sd.unwrap() - 3.559026084010437).abs() < 1e-12);
        assert_eq!(sums(&t, 0, &[0]).unwrap().sd, None);
        assert_eq!(sums(&t, 0, &[3]), None);
        assert_eq!(sums(&t, 1, &[0]), None);
    }

    #[test]
    fn a_blank_group_and_one_named_none_are_picked_apart() {
        let t = parse_str("n,team\n1,\n2,(none)\n3,a\n", "t.csv").unwrap();
        let picked = |name: &str| matching(&t, &[Cond::Names { column: 1, names: [name.to_string()].into() }]);
        assert_eq!(picked("(no team)"), [0]);
        assert_eq!(picked("(none)"), [1]);
    }

    #[test]
    fn rows_are_written_as_the_file_has_them() {
        let text = "id,day,said\n007,2026-01-02,\"a, \"\"b\"\"\"\n008,2026-01-03,plain\n";
        let path = std::env::temp_dir().join(format!("trend-rows-{}.csv", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let t = parse_str(text, "t.csv").unwrap();
        let path = path.to_str().unwrap();
        assert_eq!(to_csv(&t, &[0, 1], Some(path)), text);
        // Without the file the values are those that were read.
        let read = to_csv(&t, &[1], None);
        assert!(read.contains("2026-01-03,plain"), "{read}");
        // Another file in its place is never mixed in.
        std::fs::write(path, "id,day,said\n1,2026-01-02,q\n2,2026-01-03,r\n").unwrap();
        assert!(to_csv(&t, &[1], Some(path)).contains("plain"));
        let _ = std::fs::remove_file(path);
    }
}
