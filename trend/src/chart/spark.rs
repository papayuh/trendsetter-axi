//! Sparklines: one text row per series.

use std::collections::HashMap;

use super::line::{stats_line, Axis};
use super::{time_range, wrap_notes, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};
use crate::num::{format_value, group_thousands, Unit};
use crate::scale::Grain;
use crate::time::Zone;
use crate::width::{str_width, truncate};

#[derive(Debug, Clone)]
pub struct SparkSpec {
    pub ys: Vec<usize>,
    /// One row per value of this column, all on one scale.
    pub by: Option<usize>,
    /// Orders the points and gives the footer its range.
    pub x: Option<usize>,
    /// The y columns were chosen for the caller, so `--top` applies by default.
    pub auto_ys: bool,
}

#[derive(Debug, Clone)]
pub struct SparkRow {
    pub name: String,
    /// One per cell, 1 to 8; `None` is a gap.
    pub levels: Vec<Option<u8>>,
    /// The ends of the row's scale.
    pub lo: f64,
    pub hi: f64,
    /// `(last, smallest, largest)` of the row's own values.
    pub values: Option<(f64, f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct SparkMeta {
    pub rows: Vec<SparkRow>,
    /// Positions along each row, before bucketing.
    pub points: usize,
    /// The most points one cell stands for.
    pub bucket: usize,
    /// Where the sparklines start.
    pub x: usize,
    pub y: usize,
    pub cells: usize,
    pub name_cells: usize,
    pub shared: bool,
    /// The `min – max` column is dropped when the width cannot hold it.
    pub range_shown: bool,
}

pub const GLYPHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

const DEFAULT_TOP: usize = 12;
const NAME_CELLS: usize = 16;
const MIN_NAME: usize = 6;
const MIN_SPARK: usize = 8;
/// Larger magnitudes would overflow the range arithmetic.
const HUGE: f64 = 1e300;

struct Series {
    name: String,
    /// One value per position.
    points: Vec<Option<f64>>,
    /// `(smallest, largest)` of the raw values.
    extent: Option<(f64, f64)>,
    /// `(x, value)` as read, in x order; x is a row number without an x column.
    raw: Vec<(f64, f64)>,
    unit: Option<Unit>,
}

struct Data {
    series: Vec<Series>,
    total: usize,
    positions: usize,
    rows_without_x: usize,
    x_range: Option<String>,
    axis: Option<Axis>,
}

fn number(column: &Column, row: usize) -> Option<f64> {
    match column.values[row] {
        Value::Num(v) if v.abs() <= HUGE => Some(v),
        _ => None,
    }
}

fn widen(extent: &mut Option<(f64, f64)>, v: f64) {
    *extent = Some(extent.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))));
}

type Keys = (Vec<Option<f64>>, Option<String>, Option<Axis>);

/// The sort key of each row, the footer text for the whole range, and how
/// stats write an x.
fn x_keys(table: &Table, x: usize, opts: &Options) -> Keys {
    let column = &table.columns[x];
    let mut texts: HashMap<&str, usize> = HashMap::new();
    let mut in_order: Vec<&str> = Vec::new();
    let keys: Vec<Option<f64>> = column
        .values
        .iter()
        .map(|v| match v {
            Value::Num(n) if n.abs() <= HUGE => Some(*n),
            Value::Time { ms, .. } => Some(*ms as f64),
            Value::Text(s) => Some(*texts.entry(s).or_insert_with(|| {
                in_order.push(s);
                in_order.len() - 1
            }) as f64),
            _ => None,
        })
        .collect();
    let present = || keys.iter().flatten().copied();
    if present().next().is_none() {
        return (keys, None, None);
    }
    let min = present().fold(f64::INFINITY, f64::min);
    let max = present().fold(f64::NEG_INFINITY, f64::max);
    let pair = |a: String, b: String| {
        if a == b {
            a
        } else {
            format!("{a} – {b}")
        }
    };
    let (range, axis) = match column.kind {
        Kind::Time => {
            // Naive times are shown as written; zoned ones in --tz.
            let naive = column
                .values
                .iter()
                .all(|v| !matches!(v, Value::Time { naive: false, .. }));
            let zone = if naive { Zone::Utc } else { opts.zone.clone() };
            let grain = Grain::of(present().map(|v| v as i64), &zone);
            (
                match column.written().period(zone.wall_ms(min as i64)).zip(column.written().period(zone.wall_ms(max as i64))) {
                    Some(((a, from), (b, to))) => pair(format!("{a} {from}"), format!("{b} {to}")),
                    None => time_range(min as i64, max as i64, grain, &zone),
                },
                Axis::Time { zone, grain, written: column.written() },
            )
        }
        Kind::Number => (pair(min.to_string(), max.to_string()), Axis::Number),
        Kind::Text => (
            pair(
                truncate(in_order[min as usize], 24),
                truncate(in_order[max as usize], 24),
            ),
            Axis::Text(in_order.iter().map(|s| s.to_string()).collect()),
        ),
    };
    (keys, Some(range), Some(axis))
}

fn gather(table: &Table, spec: &SparkSpec, opts: &Options) -> Result<Data> {
    let (keys, x_range, axis) = match spec.x {
        Some(x) => {
            let (keys, range, axis) = x_keys(table, x, opts);
            (Some(keys), range, axis)
        }
        None => (None, None, None),
    };
    // Rows in x order; those without an x cannot be placed.
    let mut order: Vec<usize> = (0..table.row_count).collect();
    let mut rows_without_x = 0;
    if let Some(keys) = &keys {
        order.retain(|&r| keys[r].is_some());
        rows_without_x = table.row_count - order.len();
        order.sort_by(|&a, &b| {
            keys[a]
                .unwrap_or(0.0)
                .total_cmp(&keys[b].unwrap_or(0.0))
        });
    }
    let default_top = (spec.auto_ys || spec.by.is_some()).then_some(DEFAULT_TOP);
    let cap = opts.top.or(default_top).unwrap_or(usize::MAX).max(1);
    let unit_of = |y: usize| match &opts.unit {
        Some(u) => Unit::from_symbol(u),
        None => table.columns[y].unit,
    };

    let x_of = |row: usize| {
        keys.as_ref()
            .and_then(|k| k[row])
            .unwrap_or((row + 1) as f64)
    };
    let mut series = Vec::new();
    let (total, positions);
    if let Some(by) = spec.by {
        let y = spec.ys[0];
        let names = &table.columns[by];
        // The position each row falls on: its x, or its turn within its group.
        let mut position = vec![0usize; table.row_count];
        if let Some(keys) = &keys {
            let mut at = 0;
            for pair in order.windows(2) {
                if keys[pair[0]] != keys[pair[1]] {
                    at += 1;
                }
                position[pair[1]] = at;
            }
        }
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for &row in &order {
            let key = names.label(row).unwrap_or_else(|| "(none)".to_string());
            let i = *index.entry(key.clone()).or_insert_with(|| {
                groups.push((key, Vec::new()));
                groups.len() - 1
            });
            if keys.is_none() {
                position[row] = groups[i].1.len();
            }
            groups[i].1.push(row);
        }
        total = groups.len();
        positions = order.iter().map(|&r| position[r] + 1).max().unwrap_or(0);
        // Largest last value first; groups with no value go to the bottom.
        // The sorting key is the mean of the valid values at the group's
        // largest valid position, found without a dense per-group allocation.
        let key_of = |rows: &Vec<usize>| -> Option<f64> {
            let column = &table.columns[y];
            let mut best: Option<(usize, f64, usize)> = None;
            for &row in rows {
                let v = match number(column, row) {
                    Some(v) => v,
                    None => continue,
                };
                let slot = position[row];
                match best {
                    Some((at, ..)) if at > slot => {}
                    Some((at, mean, n)) if at == slot => best = Some((slot, mean + (v - mean) / (n + 1) as f64, n + 1)),
                    _ => best = Some((slot, v, 1)),
                }
            }
            best.map(|(_, mean, _)| mean)
        };
        let mut keys_of: Vec<Option<f64>> = Vec::with_capacity(groups.len());
        for (_, rows) in &groups {
            keys_of.push(key_of(rows));
        }
        let mut rank: Vec<usize> = (0..groups.len()).collect();
        rank.sort_by(|&a, &b| match (keys_of[a], keys_of[b]) {
            (Some(a), Some(b)) => b.total_cmp(&a),
            (a, b) => b.is_some().cmp(&a.is_some()),
        });
        rank.truncate(cap);
        let groups = std::mem::take(&mut groups);
        for i in rank {
            let (name, rows) = groups[i].clone();
            let mut raw = Vec::new();
            let mut sums: Vec<(f64, usize)> = vec![(0.0, 0); positions];
            let mut extent = None;
            for row in rows {
                if let Some(v) = number(&table.columns[y], row) {
                    let slot = &mut sums[position[row]];
                    slot.1 += 1;
                    // A running mean, which cannot overflow.
                    slot.0 += (v - slot.0) / slot.1 as f64;
                    widen(&mut extent, v);
                    raw.push((x_of(row), v));
                }
            }
            series.push(Series {
                name,
                points: sums
                    .into_iter()
                    .map(|(mean, n)| (n > 0).then_some(mean))
                    .collect(),
                extent,
                raw,
                unit: unit_of(y),
            });
        }
    } else {
        total = spec.ys.len();
        positions = order.len();
        for &y in spec.ys.iter().take(cap) {
            let column = &table.columns[y];
            let points: Vec<Option<f64>> = order.iter().map(|&r| number(column, r)).collect();
            let mut extent = None;
            points.iter().flatten().for_each(|&v| widen(&mut extent, v));
            let raw = order
                .iter()
                .filter_map(|&r| Some((x_of(r), number(column, r)?)))
                .collect();
            series.push(Series {
                name: column.name.clone(),
                points,
                extent,
                raw,
                unit: unit_of(y),
            });
        }
    }
    if series.iter().all(|s| s.extent.is_none()) {
        return Err(Error::new("no values to plot")
            .hint("pick a number column with -y, and check that x has values"));
    }
    Ok(Data {
        series,
        total,
        positions,
        rows_without_x,
        x_range,
        axis,
    })
}

/// One value for each of `cells` runs of equal count: the last value in the
/// last run that has one, the largest and the smallest in the first run that
/// holds them, so that the numbers beside a row are found in it; else the
/// run's median, half way between the middle two of an even count.
fn buckets(points: &[Option<f64>], cells: usize) -> Vec<Option<f64>> {
    let n = points.len();
    let present = || points.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v)));
    let last = points.iter().rposition(Option::is_some);
    let last = last.and_then(|i| points[i].map(|v| (i, v)));
    let most = present().reduce(|a, b| if b.1 > a.1 { b } else { a });
    let least = present().reduce(|a, b| if b.1 < a.1 { b } else { a });
    (0..cells)
        .map(|c| {
            let run = c * n / cells..(c + 1) * n / cells;
            let kept = [last, most, least]
                .into_iter()
                .flatten()
                .find(|(i, _)| run.contains(i));
            if let Some((_, v)) = kept {
                return Some(v);
            }
            let mut held: Vec<f64> = points[run].iter().flatten().copied().collect();
            held.sort_by(f64::total_cmp);
            let upper = held.get(held.len() / 2).copied()?;
            Some((held[(held.len() - 1) / 2] + upper) / 2.0)
        })
        .collect()
}

fn level(v: f64, lo: f64, hi: f64) -> u8 {
    if hi <= lo {
        return 4;
    }
    1 + ((v - lo) / (hi - lo) * 7.0).round().clamp(0.0, 7.0) as u8
}

pub fn render(table: &Table, spec: &SparkSpec, opts: &Options) -> Result<(Frame, SparkMeta)> {
    let (mut frame, mut meta) = draw(table, spec, &opts.content())?;
    let by = opts.card(&mut frame);
    meta.x += by;
    meta.y += by;
    Ok((frame, meta))
}

fn draw(table: &Table, spec: &SparkSpec, opts: &Options) -> Result<(Frame, SparkMeta)> {
    let data = gather(table, spec, opts)?;
    let width = opts.width;
    let shared = spec.by.is_some();
    let both = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
    let whole = data.series.iter().filter_map(|s| s.extent).reduce(both);

    // Last value and `smallest – largest` of each row, as text.
    let text: Vec<[String; 2]> = data
        .series
        .iter()
        .map(|s| {
            let Some((lo, hi)) = s.extent else {
                return Default::default();
            };
            let last = s.points.iter().rev().flatten().next().copied();
            let write = |v: f64| {
                let t = format_value(v);
                s.unit.map_or(t.clone(), |u| u.apply(&t))
            };
            let tight = lo != hi && format_value(lo) == format_value(hi);
            if tight {
                let most = lo.abs().max(hi.abs());
                let fixed = (1e-4..1e15).contains(&most);
                let fmt = |v: f64, d: usize| {
                    let raw = if fixed {
                        let s = format!("{:.*}", d, v.abs());
                        let trimmed = if s.contains('.') {
                            s.trim_end_matches('0').trim_end_matches('.')
                        } else {
                            &s
                        };
                        group_thousands(trimmed)
                    } else {
                        let s = format!("{:.*}e", d, v.abs());
                        match s.split_once('e') {
                            Some((m, e)) => {
                                let trimmed = if m.contains('.') {
                                    m.trim_end_matches('0').trim_end_matches('.')
                                } else {
                                    m
                                };
                                format!("{trimmed}e{e}")
                            }
                            None => s,
                        }
                    };
                    let t = if v < 0.0 && raw.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
                        format!("-{raw}")
                    } else {
                        raw
                    };
                    s.unit.map_or(t.clone(), |u| u.apply(&t))
                };
                let decimals = (0..=12)
                    .find(|&d| fmt(lo, d) != fmt(hi, d))
                    .unwrap_or(12);
                [
                    last.map_or(String::new(), |v| fmt(v, decimals)),
                    format!("{} – {}", fmt(lo, decimals), fmt(hi, decimals)),
                ]
            } else {
                [
                    last.map_or(String::new(), write),
                    format!("{} – {}", write(lo), write(hi)),
                ]
            }
        })
        .collect();
    let widest = |i: usize| text.iter().map(|t| str_width(&t[i])).max().unwrap_or(0);
    let (last_w, range_w) = (widest(0), widest(1));

    let need = MIN_SPARK.min(data.positions);
    // A unit that does not attach to numbers joins the footer, or else
    // follows the values on the sparkline row, where it needs its own room.
    let word = opts
        .unit
        .as_deref()
        .filter(|u| !u.is_empty() && Unit::from_symbol(u).is_none());
    // The word prints inline only when the footer would say nothing else.
    let inline_unit = word.is_some()
        && data.series.len() == 1
        && data.x_range.is_none()
        && data.total == 1
        && data.rows_without_x == 0
        && table.notes.is_empty();
    let unit_w = if inline_unit { 1 + str_width(word.unwrap()) } else { 0 };
    let mut name_w = data
        .series
        .iter()
        .map(|s| str_width(&s.name))
        .max()
        .unwrap_or(0)
        .min(NAME_CELLS);
    // name, 2, sparkline, 3, last, 3, "min – max"
    let fixed = |name: usize, range: bool| {
        name + 2 + 3 + last_w + unit_w + if range { 3 + range_w } else { 0 }
    };
    while name_w > MIN_NAME && fixed(name_w, true) + need > width {
        name_w -= 1;
    }
    let range_shown = fixed(name_w, true) + need <= width;
    let cells = width
        .saturating_sub(fixed(name_w, range_shown))
        .min(data.positions);
    let bucket = data.positions.div_ceil(cells.max(1)).max(1);

    let rows: Vec<SparkRow> = data
        .series
        .iter()
        .map(|s| {
            let (lo, hi) = if shared { whole } else { s.extent }.unwrap_or((0.0, 0.0));
            let levels = buckets(&s.points, cells)
                .into_iter()
                .map(|v| v.map(|v| level(v, lo, hi)))
                .collect();
            let values = s.extent.and_then(|(min, max)| {
                Some((*s.points.iter().rev().flatten().next()?, min, max))
            });
            SparkRow {
                name: s.name.clone(),
                levels,
                lo,
                hi,
                values,
            }
        })
        .collect();

    // What the footer has to say; a lone plain row says nothing.
    let mut notes = Vec::new();
    let bucketed = bucket > 1;
    if data.series.len() > 1 || bucketed || data.x_range.is_some() {
        notes.extend(data.x_range.clone());
        let points = group_thousands(&data.positions.to_string());
        let plural = if data.positions == 1 { "" } else { "s" };
        notes.push(format!("{points} point{plural}"));
        if data.series.len() > 1 {
            notes.push(if shared {
                "shared scale".to_string()
            } else {
                "each row on its own scale".to_string()
            });
        }
        if bucketed {
            let low = data.positions / cells.max(1);
            let size = if low == bucket {
                bucket.to_string()
            } else {
                format!("{low}–{bucket}")
            };
            notes.push(format!("cells hold {size} points: medians, high and low kept"));
        }
    }
    if data.series.len() < data.total {
        notes.push(format!(
            "showing {} of {} series",
            data.series.len(),
            data.total
        ));
    }
    if data.rows_without_x > 0 {
        notes.push(format!("{} rows with no x value not shown", data.rows_without_x));
    }
    if !range_shown {
        notes.push("min – max left out for width".to_string());
    }
    notes.extend(table.notes.iter().cloned());
    if !notes.is_empty() {
        notes.extend(word.map(str::to_string));
    }

    // The title and `live`, when there are any, then a blank row.
    let heading = usize::from(opts.title.is_some()) + usize::from(opts.live);
    let top = if heading > 0 { heading + 1 } else { 0 };
    let note_lines = wrap_notes(&notes, width);
    let height = top
        + rows.len()
        + if note_lines.is_empty() {
            0
        } else {
            1 + note_lines.len()
        };
    let mut canvas = Canvas::new(width, height);
    if let Some(title) = &opts.title {
        canvas.text(0, 0, &truncate(title, width), Role::Title, None);
    }
    if opts.live {
        canvas.text(0, heading - 1, "live", Role::Subtitle, None);
    }
    let spark_x = name_w + 2;
    for (i, (row, t)) in rows.iter().zip(&text).enumerate() {
        let y = top + i;
        canvas.text(0, y, &truncate(&row.name, name_w), Role::Empty, None);
        for (k, level) in row.levels.iter().enumerate() {
            if let Some(l) = level {
                let glyph = GLYPHS[usize::from(l - 1)];
                canvas.put(spark_x + k, y, glyph, Role::Mark, Some(0));
            }
        }
        let mut at = spark_x + cells + 3;
        canvas.text(at + last_w - str_width(&t[0]), y, &t[0], Role::Empty, None);
        at += last_w;
        if range_shown && row.values.is_some() {
            canvas.text(at + 3, y, &t[1], Role::Note, None);
            at += 3 + str_width(&t[1]);
        }
        if let (true, Some(word)) = (notes.is_empty(), word) {
            canvas.text(at + 1, y, word, Role::Note, None);
        }
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, top + rows.len() + 1 + i, line, Role::Note, None);
    }

    let meta = Meta {
        plots: Vec::new(),
        merged_cells: 0,
        marks: Vec::new(),
        notes,
        stats: if opts.stats {
            data.series
                .iter()
                .map(|s| {
                    stats_line(&s.name, &s.raw, data.axis.as_ref(), s.unit == Some(Unit::Percent))
                })
                .collect()
        } else {
            Vec::new()
        },
    };
    let frame = Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta,
    };
    let spark = SparkMeta {
        rows,
        points: data.positions,
        bucket,
        x: spark_x,
        y: top,
        cells,
        name_cells: name_w,
        shared,
        range_shown,
    };
    Ok((frame, spark))
}
