//! The last look: a finished chart is read once more before it is printed, from
//! its own cells and from the rows, never by the code that drew or wrote it.
//! What a reader would trip over is drawn again in a better form, and a sentence
//! that does not hold is written anew or left out.
//!
//! [`sight`] looks at the cells, [`words`] and [`share`] at the sentences.

mod share;
mod sight;
mod words;

use super::facet::{self, FacetSpec};
use super::line::LineSpec;
use super::{calm, subject, Better, Options};
use crate::data::{Kind, Table, Value};
use crate::error::Result;
use crate::frame::Frame;

pub(crate) use sight::readable;
pub(crate) use words::tidy;

/// What a second drawing is asked to do otherwise than the first.
#[derive(Debug, Clone, Default)]
pub struct Again {
    /// Lines as means of whole periods, whatever their length: 1 for the
    /// shortest period there is, one more for each longer one.
    pub calm: usize,
    /// The series that is put first and lit.
    pub first: Option<String>,
    /// The headline, in place of the chart's own.
    pub said: Option<String>,
}

/// The values of one line, read from the rows.
struct Line {
    name: String,
    points: Vec<(f64, f64)>,
}

impl Line {
    fn values(&self) -> Vec<f64> {
        self.points.iter().map(|p| p.1).collect()
    }
}

/// More rows than this are not read a second time.
const MOST_ROWS: usize = 20_000;
/// More lines than this are never told apart by name.
const MOST_LINES: usize = 24;

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Num(v) if v.is_finite() => Some(*v),
        Value::Time { ms, .. } => Some(*ms as f64),
        _ => None,
    }
}

/// The lines of a chart, in the order of x; `None` where the rows are not one
/// value for each x and line.
fn lines_of(table: &Table, spec: &LineSpec) -> Option<Vec<Line>> {
    if table.row_count > MOST_ROWS || table.columns[spec.x].kind == Kind::Text {
        return None;
    }
    let xs = &table.columns[spec.x].values;
    let mut lines: Vec<Line> = Vec::new();
    match (spec.by, &spec.ys[..]) {
        (Some(by), &[y]) => {
            let mut at = std::collections::HashMap::new();
            for row in 0..table.row_count {
                let name = match &table.columns[by].values[row] {
                    Value::Text(s) => s.clone(),
                    Value::Num(v) => crate::num::format_value(*v),
                    _ => return None,
                };
                let (Some(x), Some(v)) = (number(&xs[row]), number(&table.columns[y].values[row])) else {
                    continue;
                };
                let i = *at.entry(name.clone()).or_insert_with(|| {
                    lines.push(Line { name, points: Vec::new() });
                    lines.len() - 1
                });
                if i >= MOST_LINES {
                    return None;
                }
                lines[i].points.push((x, v));
            }
        }
        (None, ys) => {
            for &y in ys {
                let column = &table.columns[y];
                let held = xs.iter().zip(&column.values);
                let points = held.filter_map(|(x, v)| Some((number(x)?, number(v)?))).collect();
                lines.push(Line { name: column.name.clone(), points });
            }
        }
        _ => return None,
    }
    for line in &mut lines {
        line.points.sort_by(|a, b| a.0.total_cmp(&b.0));
        if line.points.windows(2).any(|w| w[0].0 == w[1].0) {
            return None;
        }
    }
    lines.retain(|l| !l.points.is_empty());
    (!lines.is_empty()).then_some(lines)
}

/// Whether the caller settled how the lines are drawn, so that no other form is
/// put in place of it.
fn settled(opts: &Options) -> bool {
    opts.raw || opts.versus || opts.pooled || opts.index || opts.cumulative || opts.diagonal || opts.panel.is_some()
        || opts.rows.is_some() || opts.level.is_some() || !opts.bands.is_empty() || opts.live
}

/// Whether the title asks about something else than what got worse: a line by
/// its name, an end, or what got better.
fn elsewhere(opts: &Options, held: &[Line]) -> bool {
    let Some(better) = opts.better else {
        return false;
    };
    let title = opts.title.as_deref();
    let names: Vec<&str> = held.iter().map(|l| l.name.as_str()).collect();
    subject::named(title, &names).is_some()
        || subject::end(title, better).is_some()
        || subject::way(title, Some(better)).is_some_and(|up| up != (better == Better::Lower))
}

/// Lines on one plot, looked at and drawn again where that reads better.
pub(crate) fn lines(
    table: &Table,
    spec: &LineSpec,
    opts: &Options,
    draw: &dyn Fn(&Options) -> Result<Frame>,
) -> Result<Frame> {
    let mut frame = draw(opts)?;
    // A panel for each measure is the form that was picked for them.
    if frame.meta.plots.len() != 1 || opts.pooled || opts.versus || opts.index || opts.rows.is_some() || opts.cumulative {
        return Ok(frame);
    }
    let Some(held) = lines_of(table, spec) else {
        return Ok(frame);
    };
    let mut asked = opts.clone();
    // What the question is about goes first, before anything is judged by it.
    // A light on one line changes no value, so that --raw keeps it.
    let drawn_as = Options { raw: opts.raw && !opts.as_asked, ..opts.clone() };
    let worse = match opts.lead.is_none() && !settled(&drawn_as) && !elsewhere(opts, &held) {
        true => opts.better.and_then(|better| words::worse(&held, better == Better::Lower)),
        false => None,
    };
    let lit = frame.meta.plots.first().and_then(|p| p.series.first()).map(|s| s.name.clone());
    // Past three lines the others are quieter only beside one that was picked here.
    let picked = |name: &str| lit.as_deref() == Some(name) && held.len() <= 3;
    if let Some(worst) = worse.as_ref().filter(|w| lit.is_some() && !picked(&held[w.line].name)) {
        asked.again.first = Some(held[worst.line].name.clone());
        frame = draw(&asked)?;
    }
    let open = held.len() > 1 && !settled(opts);
    let jumbled = open && !opts.overlay && sight::tangled(&frame);
    if jumbled {
        let panels = |opts: &Options| -> Option<Frame> {
            let facet = spec.by?;
            let spec = FacetSpec { x: spec.x, y: spec.ys[0], facet, free: false };
            facet::render(table, &spec, opts).ok()
        };
        let mut clear = None;
        for calm in 1..=calm::LADDER {
            let next = Options { again: Again { calm, ..asked.again.clone() }, ..asked.clone() };
            let drawn = draw(&next)?;
            if !sight::tangled(&drawn) {
                clear = Some((next, drawn));
                break;
            }
        }
        match clear {
            Some(found) => (asked, frame) = found,
            // Marks and an order of the lines need the one plot.
            None if opts.annotations.is_empty() && !opts.asked() => {
                if let Some(drawn) = panels(&asked) {
                    return Ok(drawn);
                }
            }
            None => {}
        }
    } else if open && sight::headline(&frame).contains("(means of the period from") {
        // Lines that end on the mean of a few last values: those join the period
        // before.
        let next = Options { again: Again { calm: 1, ..asked.again.clone() }, ..asked.clone() };
        (frame, asked) = (draw(&next)?, next);
    }
    if opts.summary {
        let said = sight::headline(&frame);
        if let Some(better) = words::better_said(&said, table, spec, &asked, &held, worse.as_ref(), jumbled) {
            asked.again.said = Some(better);
            frame = draw(&asked)?;
        }
    }
    Ok(frame)
}

/// Bars of one value per name: told by the share too, where the count alone
/// ranks another name first.
pub(crate) fn bars(
    table: &Table,
    (name, value): (usize, Option<usize>),
    opts: &Options,
    draw: &dyn Fn(&Options) -> Result<Frame>,
) -> Result<Frame> {
    let frame = draw(opts)?;
    let Some(value) = value.filter(|_| opts.summary) else {
        return Ok(frame);
    };
    match share::told(&sight::headline(&frame), table, name, value, opts) {
        Some(said) => draw(&Options { again: Again { said: Some(said), ..Again::default() }, ..opts.clone() }),
        None => Ok(frame),
    }
}
