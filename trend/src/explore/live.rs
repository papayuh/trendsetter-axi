//! `--format live`: what lies under the cells of a chart, as JSON, so that a
//! chat which drew the chart (`--format runs`, the same flags and width) can
//! read it out under the mouse without asking again.
//!
//! ```text
//! {"width","height",
//!  "areas":  [[x, y, w, h, how], ..]       where a read-out is; how: 1 painted
//!                                          whole, 2 a run of units in order,
//!                                          4 read only: units share rows, so a
//!                                          range would count them twice, 8 a
//!                                          range marks whole units
//!  "words":  ["day 2026-03-01", ..]        parts of read-outs, each said once
//!  "ys":     ["revenue", ..]               the columns summed up
//!  "units":  [[area, x, y, w, h, [word, ..], rows, sums, ..], ..]
//!  "more":   [[unit, x, y, w, h], ..]      further boxes of a unit in pieces
//!  "ground": ["#303030", ..]               what a mark may paint over
//!  "ink":    {"cross", "picked", "both"}
//!  "thin":   true                          not every value is given
//!  "note":   "why there is no read-out"}
//! ```
//!
//! A unit is the cells that stand for the same rows. Its sums, one for each of
//! `ys`, are `[0, value, ..]` with every value, or `[count, mean, min, max,
//! value, ..]` with a few of them, evenly taken from the sorted ones.

use std::collections::HashMap;

use super::rows::{self, Cond};
use super::{look, screen, View};
use crate::cli::{Args, Format};
use crate::data::json::escape;
use crate::data::{Table, Value};
use crate::error::Result;
use crate::num::full;
use crate::theme::{rgb, Tone};
use crate::under::{Area, Span, Spot};

/// A chat takes 100,000 characters at most.
const MOST: usize = 95_000;
/// The columns a range is summed up by.
const SUMMED: usize = 3;

struct Unit {
    area: usize,
    /// Left, top, right and bottom cell.
    cells: (usize, usize, usize, usize),
    spot: Spot,
    rows: Vec<usize>,
    /// The other boxes of a unit whose cells make no one box.
    more: Vec<(usize, usize, usize, usize)>,
}

pub fn live(args: &Args, base: &Table) -> Result<String> {
    let mut fitted = args.clone();
    fitted.format = Some(Format::Runs);
    let view = look(base, args, &fitted, false)?;
    let canvas = &view.drawn.frame.canvas;
    let theme = view.drawn.frame.theme;
    let hex = |index: u8| {
        let (r, g, b) = rgb(index);
        format!("\"#{r:02x}{g:02x}{b:02x}\"")
    };
    let ink = screen::inks(theme);
    let head = format!(
        "{{\"width\":{},\"height\":{},\"ground\":[{},{}],\"ink\":{{\"cross\":{},\"picked\":{},\"both\":{}}}",
        canvas.width, canvas.height,
        hex(theme.tone(Tone::Ground)), hex(theme.tone(Tone::Panel)),
        hex(ink.cross), hex(ink.picked), hex(ink.both),
    );
    let none = |why: &str| format!("{head},\"areas\":[],\"units\":[],\"note\":{}}}\n", escape(why));
    if !view.drawn.own || canvas.areas.is_empty() {
        return Ok(none(super::NO_READOUT));
    }
    let units: Vec<Unit> =
        canvas.areas.iter().enumerate().flat_map(|(i, area)| units(&view.table, i, area)).collect();
    let first = units.iter().find(|u| !u.spot.spans.is_empty());
    let conds: Vec<Cond> = first.iter().flat_map(|u| &u.spot.spans).map(Cond::from).collect();
    let mut ys = if first.is_some() || canvas.areas.iter().any(|a| a.under.is_exact()) { screen::summed(&view, &conds) } else { Vec::new() };
    ys.truncate(SUMMED);

    let (mut words, mut place) = (Vec::new(), HashMap::new());
    let labels: Vec<String> = units
        .iter()
        .map(|unit| {
            let ids = said(&view, base, unit).into_iter().map(|part| {
                let next = words.len();
                let id = *place.entry(part.clone()).or_insert(next);
                if id == next {
                    words.push(part);
                }
                id.to_string()
            });
            format!("[{}]", ids.collect::<Vec<_>>().join(","))
        })
        .collect();
    let list = |all: &[String]| all.iter().map(|w| escape(w)).collect::<Vec<_>>().join(",");
    let names: Vec<String> = ys.iter().map(|&y| view.table.columns[y].name.replace(char::is_control, " ")).collect();
    let areas: Vec<String> =
        canvas.areas.iter().map(|a| {
            let how = u8::from(a.under.is_tiled()) + 2 * u8::from(a.under.is_run())
                + 4 * u8::from(!a.under.can_pick()) + 8 * u8::from(a.under.is_exact());
            let how = if how > 0 { format!(",{how}") } else { String::new() };
            format!("[{},{},{},{}{how}]", a.x, a.y, a.w, a.h)
        }).collect();
    let head = format!(
        "{head},\"areas\":[{}],\"words\":[{}],\"ys\":[{}]",
        areas.join(","), list(&words), list(&names)
    );
    let more: Vec<String> = units
        .iter()
        .enumerate()
        .flat_map(|(i, unit)| {
            unit.more.iter().map(move |b| format!("[{i},{},{},{},{}]", b.0, b.1, b.2 + 1 - b.0, b.3 + 1 - b.1))
        })
        .collect();
    let head = if more.is_empty() { head } else { format!("{head},\"more\":[{}]", more.join(",")) };
    let held: Vec<Vec<Vec<f64>>> =
        units.iter().map(|u| ys.iter().map(|&y| sorted(&view.table, y, &u.rows)).collect()).collect();
    // Every value where they fit, else ever fewer of each unit.
    for most in [usize::MAX, 200, 100, 50, 25, 12, 6, 3, 1, 0] {
        let mut out = head.clone();
        let mut thin = false;
        out.push_str(",\"units\":[");
        for (i, unit) in units.iter().enumerate() {
            let (left, top, right, bottom) = unit.cells;
            let comma = if i > 0 { "," } else { "" };
            out.push_str(&format!(
                "{comma}[{},{left},{top},{},{},{},{}",
                unit.area, right + 1 - left, bottom + 1 - top, labels[i], unit.rows.len()
            ));
            for values in &held[i] {
                out.push(',');
                out.push_str(&sums(values, most));
                thin |= values.len() > most.max(1);
            }
            out.push(']');
            if out.len() > MOST {
                break;
            }
        }
        out.push(']');
        if thin {
            out.push_str(",\"thin\":true");
        }
        out.push_str("}\n");
        if out.chars().count() <= MOST {
            return Ok(out);
        }
    }
    Ok(none("too much lies under this chart to read it out here"))
}

/// The cells of an area that stand for the same rows, those with none left out.
fn units(table: &Table, index: usize, area: &Area) -> Vec<Unit> {
    if area.under.is_exact() {
        // By number: the order the chart made them in.
        let mut cells: std::collections::BTreeMap<usize, Vec<(usize, usize)>> = Default::default();
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                if let Some(hit) = area.hit(x, y) {
                    cells.entry(hit).or_default().push((x, y));
                }
            }
        }
        let unit = |cells: Vec<(usize, usize)>| {
            let mut boxes = crate::hits::boxes(&cells);
            let first = boxes.remove(0);
            let spot = area.at(first.0, first.1)?;
            let rows = area.row_ids(first.0, first.1).unwrap_or_default().to_vec();
            Some(Unit { area: index, cells: first, spot, rows, more: boxes })
        };
        return cells.into_values().filter_map(unit).collect();
    }
    if area.row_ids(area.x, area.y).is_some() {
        let mut out = Vec::new();
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                if let Some(rows) = area.row_ids(x, y).filter(|rows| !rows.is_empty()) {
                    if let Some(spot) = area.at(x, y) {
                        out.push(Unit { area: index, cells: (x, y, x, y), spot, rows: rows.to_vec(), more: Vec::new() });
                    }
                }
            }
        }
        return out;
    }
    // Each span of a spot is a direction of its own: the rows are sorted into
    // the spans of each, and the units are what they have in common.
    let mut spans: Vec<Vec<Span>> = Vec::new();
    let mut found: HashMap<(Vec<usize>, String), usize> = HashMap::new();
    let mut out: Vec<Unit> = Vec::new();
    let mut keys: Vec<Vec<usize>> = Vec::new();
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let Some(spot) = area.at(x, y) else { continue };
            spans.resize_with(spans.len().max(spot.spans.len()), Vec::new);
            let key: Vec<usize> = spot
                .spans
                .iter()
                .zip(&mut spans)
                .map(|(span, all)| {
                    all.iter().position(|s| s == span).unwrap_or_else(|| {
                        all.push(span.clone());
                        all.len() - 1
                    })
                })
                .collect();
            // What is said tells units without a condition apart.
            let said = if key.is_empty() { spot.said.clone() } else { String::new() };
            match found.get(&(key.clone(), said.clone())) {
                Some(&at) => {
                    let c = &mut out[at].cells;
                    *c = (c.0.min(x), c.1.min(y), c.2.max(x), c.3.max(y));
                }
                None => {
                    found.insert((key.clone(), said), out.len());
                    keys.push(key);
                    out.push(Unit { area: index, cells: (x, y, x, y), spot, rows: Vec::new(), more: Vec::new() });
                }
            }
        }
    }
    let of_row: Vec<Vec<Option<usize>>> = spans
        .iter()
        .map(|all| {
            let mut of = vec![None; table.row_count];
            for (i, span) in all.iter().enumerate() {
                for row in rows::matching(table, &[Cond::from(span)]) {
                    of[row].get_or_insert(i);
                }
            }
            of
        })
        .collect();
    let by_key: HashMap<&[usize], usize> =
        keys.iter().enumerate().filter(|(_, k)| !k.is_empty()).map(|(i, k)| (k.as_slice(), i)).collect();
    let mut key = Vec::new();
    for row in 0..table.row_count {
        key.clear();
        key.extend(of_row.iter().map_while(|of| of[row]));
        if let Some(&at) = by_key.get(key.as_slice()) {
            out[at].rows.push(row);
        }
    }
    if area.under.is_run() {
        let from = |u: &Unit| match u.spot.spans.first() {
            Some(Span::Between { from, .. }) => *from,
            _ => 0.0,
        };
        out.sort_by(|a, b| from(a).total_cmp(&from(b)));
    }
    out.retain(|u| !u.rows.is_empty() || u.spot.spans.is_empty());
    out
}

/// The parts of what a unit reads as.
fn said(view: &View, base: &Table, unit: &Unit) -> Vec<String> {
    let conds: Vec<Cond> = unit.spot.spans.iter().map(Cond::from).collect();
    let text = screen::read(view, base.columns.len(), &unit.spot, &conds, &unit.rows);
    text.split(" · ").map(str::to_string).collect()
}

fn sorted(table: &Table, column: usize, rows: &[usize]) -> Vec<f64> {
    let mut held: Vec<f64> = rows
        .iter()
        .filter_map(|&r| match table.columns[column].values[r] {
            Value::Num(v) if v.is_finite() => Some(v),
            _ => None,
        })
        .collect();
    held.sort_by(f64::total_cmp);
    held
}

/// The values of a unit, at most `most` of them.
fn sums(values: &[f64], most: usize) -> String {
    let n = values.len();
    if n <= most.max(1) {
        let all: Vec<String> = values.iter().map(|&v| full(v)).collect();
        return format!("[{}]", std::iter::once("0".to_string()).chain(all).collect::<Vec<_>>().join(","));
    }
    let mean = values.iter().map(|v| v / n as f64).sum::<f64>();
    let mut out = format!("[{n},{},{},{}", rough(mean), full(values[0]), full(values[n - 1]));
    for i in 0..most {
        // The middle of each of `most` equal parts.
        out.push_str(&format!(",{}", full(values[(2 * i + 1) * n / (2 * most)])));
    }
    out.push(']');
    out
}

/// To seven digits.
fn rough(v: f64) -> String {
    full(format!("{v:.6e}").parse().unwrap_or(v))
}
