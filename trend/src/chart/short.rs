//! A short series asked as a line: a few years or months are not a curve, so
//! they are upright columns with every value on them. The sentence is the line
//! chart's; `--mark` and a column of notes are labels over their columns.

use super::annotate::{self, Axis, Named, Scene};
use super::column::{self, At, ColumnSpec, Marked};
use super::line::{self, LineSpec};
use super::{rows, Options};
use crate::canvas::Role;
use crate::data::{Column, Kind, Table, Value};
use crate::error::Result;
use crate::frame::{Frame, Surface};
use crate::num::Unit;
use crate::scale::Grain;
use crate::time::{DateTime, Zone, MONTHS};

/// The most points drawn as columns.
const MOST: usize = 15;
/// A column of notes: its names, the most of its rows it fills (one in this
/// many) and the least length of its middle note.
const NOTE_COLUMNS: [&str; 9] =
    ["note", "notes", "comment", "comments", "event", "events", "remark", "annotation", "whathappened"];
const NOTE_SHARE: usize = 5;
const NOTE_LEAST: usize = 6;

/// The columns of one series of a few points, or `None` where a line is to
/// draw it.
pub fn render(table: &Table, spec: &LineSpec, opts: &Options) -> Result<Option<Frame>> {
    let ([y], None) = (&spec.ys[..], spec.by) else {
        return Ok(None);
    };
    let columns = ColumnSpec { name: spec.x, value: Some(*y) };
    let y = &table.columns[*y];
    let present = y.values.iter().filter(|v| matches!(v, Value::Num(_))).count();
    if present > MOST || column::slots(table, &columns, opts).is_none_or(|n| n > MOST) {
        return Ok(None);
    }
    if slow_level(y) {
        return Ok(None);
    }
    // The line chart is drawn for its sentence, and refuses what it refuses.
    let mut plain = opts.clone();
    plain.surface = Surface::Plain;
    let drawn = line::render(table, spec, &plain)?;
    let canvas = &drawn.canvas;
    let mut said = Vec::new();
    for row in 0..canvas.height {
        let text: String = (0..canvas.width)
            .map(|x| canvas.get(x, row))
            .filter(|c| c.role == Role::Summary && !c.continuation)
            .map(|c| c.ch)
            .collect();
        if !text.trim().is_empty() {
            said.push(text.trim().to_string());
        }
    }

    let x = &table.columns[spec.x];
    let mut marks = asked(table, x, y, opts)?;
    let mut note = None;
    if !opts.annotations.iter().any(|a| a == "none") {
        if let Some(column) = notes_column(table, spec.x) {
            for row in 0..table.row_count {
                let Some(text) = text_of(column, row) else { continue };
                let Some(at) = at_row(x, row) else { continue };
                match marks.iter_mut().find(|m| m.0 == at) {
                    Some(mark) if mark.1.contains(&text) => {}
                    Some(mark) => mark.1 = format!("{} · {text}", mark.1),
                    None => marks.push((at, text)),
                }
                note = Some(format!("marks: the {} column", column.name.replace(char::is_control, " ")));
            }
        }
    }
    let marked = Marked {
        summary: said.join(" "),
        marks,
        note,
    };
    // The exact numbers are those of the series, as the line chart gives them.
    Ok(column::render_marked(table, &columns, &marked, opts).map(|mut frame| {
        frame.meta.stats = drawn.meta.stats.clone();
        frame
    }))
}

/// The least values that show a course, and the part of their height that a
/// level has to move by for columns from zero to show it.
const COURSE: usize = 5;
const MOVES: f64 = 0.25;

/// A level that moves little, such as a water table from 42.1 to 40.9 m: its
/// columns from zero would all look alike, so it is a line on an axis of its
/// own. Values that are all the same stay columns, which say so.
fn slow_level(y: &Column) -> bool {
    let values: Vec<f64> = y.values.iter().filter_map(|v| if let Value::Num(n) = v { Some(*n) } else { None }).collect();
    let (lo, hi) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    values.len() >= COURSE && lo * hi > 0.0 && lo < hi && hi - lo < MOVES * lo.abs().max(hi.abs())
}

fn text_of(column: &Column, row: usize) -> Option<String> {
    match &column.values[row] {
        Value::Text(s) if !s.trim().is_empty() => Some(s.trim().replace(char::is_control, " ")),
        _ => None,
    }
}

fn at_row(x: &Column, row: usize) -> Option<At> {
    match &x.values[row] {
        Value::Num(n) => Some(At::Number(*n)),
        Value::Time { ms, .. } => Some(At::Time(*ms)),
        Value::Text(s) => Some(At::Name(s.trim().to_string())),
        _ => None,
    }
}

/// A sparse column of notes, told by its name.
fn notes_column(table: &Table, x: usize) -> Option<&Column> {
    table.columns.iter().enumerate().find_map(|(i, c)| {
        let name: String =
            c.name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
        if i == x || !NOTE_COLUMNS.contains(&name.as_str()) {
            return None;
        }
        let mut lengths: Vec<usize> =
            (0..table.row_count).filter_map(|r| Some(text_of(c, r)?.chars().count())).collect();
        lengths.sort_unstable();
        let fits = lengths.get(lengths.len() / 2).is_some_and(|&l| l >= NOTE_LEAST)
            && lengths.len() * NOTE_SHARE <= table.row_count;
        fits.then_some(c)
    })
}

/// The `--mark`s, each at its x.
fn asked(table: &Table, x: &Column, y: &Column, opts: &Options) -> Result<Vec<(At, String)>> {
    if opts.annotations.iter().all(|a| a == "none") {
        return Ok(Vec::new());
    }
    let names: Vec<String> = match x.kind {
        Kind::Number | Kind::Time => Vec::new(),
        _ => x
            .values
            .iter()
            .map(|v| match v {
                Value::Text(s) => s.clone(),
                _ => String::new(),
            })
            .collect(),
    };
    let mut points: Vec<(f64, Option<f64>)> = (0..table.row_count)
        .filter_map(|row| {
            let at = match &x.values[row] {
                Value::Num(n) => *n,
                Value::Time { ms, .. } => *ms as f64,
                Value::Text(_) => row as f64,
                _ => return None,
            };
            let value = match y.values[row] {
                Value::Num(v) => Some(v),
                _ => None,
            };
            Some((at, value))
        })
        .collect();
    if matches!(x.kind, Kind::Time | Kind::Number) {
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Ok(Vec::new());
    };
    let naive = x.values.iter().all(|v| !matches!(v, Value::Time { naive: false, .. }));
    let zone = if naive { &Zone::Utc } else { &opts.zone };
    let time = x.kind == Kind::Time;
    let unit = opts.unit.as_deref().and_then(Unit::from_symbol).or(y.unit);
    let value = |v: f64| column::exact(v, unit, None);
    let times = x.values.iter().filter_map(|v| match v {
        Value::Time { ms, .. } => Some(*ms),
        _ => None,
    });
    let grain = Grain::of(times, zone);
    let form = x.written();
    let written = |v: f64| {
        if let Some((name, year)) = form.period(zone.wall_ms(v as i64)).filter(|_| time) {
            format!("{name} {year}")
        } else if time {
            let day = DateTime::from_ms(zone.wall_ms(v as i64));
            let month = MONTHS[day.month as usize - 1];
            match grain {
                Grain::Year => day.year.to_string(),
                Grain::Month => format!("{month} {}", day.year),
                _ => format!("{month} {}, {}", day.day, day.year),
            }
        } else if names.is_empty() {
            v.to_string()
        } else {
            names.get(v as usize).cloned().unwrap_or_default()
        }
    };
    let range = (first.0, last.0);
    let axis = Axis {
        points: &points,
        zone: time.then_some(zone),
        names: (!names.is_empty()).then_some(&names[..]),
        range,
        range_text: format!("{} to {}", written(range.0), written(range.1)),
        value: &value,
        x: &written,
    };
    let series = [Named { name: &y.name, points: &points }];
    let none = |_: f64| None;
    let word = opts.unit.as_deref().filter(|u| Unit::from_symbol(u).is_none() && !u.is_empty());
    let scene = Scene {
        year: x.name.to_lowercase().ends_with("year"),
        series: &series,
        word,
        value: &value,
        x: &written,
        day: &written,
        id: &none,
        log: false,
        percent: unit == Some(Unit::Percent),
    };
    let found = annotate::resolve_scene(&opts.annotations, &axis, &scene)?;
    Ok(found
        .into_iter()
        .filter_map(|m| {
            let at = match x.kind {
                Kind::Number => At::Number(m.x),
                Kind::Time => At::Time(m.x as i64),
                _ => At::Name(names.get(m.x as usize)?.trim().to_string()),
            };
            // The column has its value over it: the mark does not repeat it.
            let value = points.iter().find(|p| p.0 == m.x).and_then(|p| p.1).map(value);
            Some((at, told_once(m.label, value, word, &opts.annotations)))
        })
        .collect())
}

/// A mark asked for by a word of this tool, `last` or `max`, is that word
/// alone: the column has its value over it and its name under it, so `max 40,
/// Jan 2, 2026` says both twice. What the column cannot say stays, as in `min
/// 83.3 kg (3 times), first on Dec 5`, and so does a label of the reader's own.
fn told_once(label: String, value: Option<String>, unit: Option<&str>, asked: &[String]) -> String {
    let Some(value) = value else { return label };
    // Nothing but the unit and, after a comma, the column's name.
    let bare = |rest: &str| {
        let rest = unit.and_then(|u| rest.strip_prefix(' ')?.strip_prefix(u)).unwrap_or(rest);
        rest.is_empty() || rest.starts_with(',')
    };
    let word = asked.iter().find(|a| {
        label
            .strip_prefix(a.as_str())
            .and_then(|rest| rest.strip_prefix(' '))
            .and_then(|rest| rest.strip_prefix(value.as_str()))
            .is_some_and(bare)
    });
    word.cloned().unwrap_or(label)
}

/// Rows of the labels over the columns, and where each stands: `(row, start)`.
/// A label stands over its column's middle, and no other label crosses the line
/// down to it; `None` where two rows have no such room.
pub(super) fn place(middles: &[(usize, usize)], width: usize) -> Vec<Option<(usize, usize)>> {
    let mut placed: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut out = Vec::new();
    for &(middle, cells) in middles {
        let found = (cells <= width.min(rows::MARK_CELLS)).then(|| {
            let ideal = middle.saturating_sub(cells / 2).min(width - cells);
            // Every start that keeps the label over its column, nearest first.
            let low = (middle + 1).saturating_sub(cells);
            let mut starts: Vec<usize> = (low..=middle.min(width - cells)).collect();
            starts.sort_by_key(|&s| s.abs_diff(ideal));
            (0..2).find_map(|row| {
                let free = |&s: &usize| {
                    placed.iter().all(|&(r, from, to, at)| {
                        let apart = r != row || s + cells < from || s > to;
                        // The line down from a label of the upper row passes
                        // the lower one.
                        let covers = |from: usize, to: usize, x: usize| from <= x + 1 && x <= to;
                        let crossed = (r == 1 && row == 0 && covers(from, to, middle))
                            || (r == 0 && row == 1 && covers(s, s + cells, at));
                        apart && !crossed
                    })
                };
                starts.iter().copied().find(free).map(|s| (row, s))
            })
        });
        let found = found.flatten();
        if let Some((row, s)) = found {
            placed.push((row, s, s + cells, middle));
        }
        out.push(found);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn labels_never_cross_a_line() {
        let got = place(&[(10, 12), (16, 12), (40, 80)], 60);
        assert_eq!(got[2], None);
        let (a, b) = (got[0].unwrap(), got[1].unwrap());
        assert!(a.0 != b.0, "{got:?}");
    }
}
