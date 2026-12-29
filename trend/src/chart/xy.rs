//! A linear point plot with an optional straight guide over a supplied domain.

use super::board::{draw_key, Key};
use super::forms::{ink, rows_left, Sheet, Units, HUGE};
use super::{default_rows, draw_plot, draw_x_axis, paint_panel, y_gutter, Options};
use crate::canvas::{Pixels, Resolution};
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{power_text, Unit};
use crate::scale::{x_cells, y_linear};
use crate::theme::Tone;

/// With more points than this, a cell each would draw steps and hide the guide.
const DENSE: usize = 40;

pub(super) type Point = (f64, f64);

pub(super) fn finite(table: &Table, column: usize, row: usize) -> Option<f64> {
    match table.columns[column].values[row] {
        Value::Num(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

pub(super) struct PointPlot<'a> {
    pub points: &'a [Point],
    pub guide: Option<([Point; 2], &'a str)>,
    pub title: String,
    pub subtitle: Vec<String>,
    pub notes: Vec<String>,
    pub stats: Vec<String>,
}

impl PointPlot<'_> {
    pub fn draw(mut self, table: &Table, y: usize, ascii: bool, opts: &Options) -> Result<Frame> {
        let units = Units::of(table, Some(y), opts);
        self.subtitle.extend(units.word().map(str::to_string));
        let all = self.points.iter().copied().chain(self.guide.into_iter().flat_map(|g| g.0));
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for (x, y) in all {
            if !(x.abs() <= HUGE && y.abs() <= HUGE) {
                return Err(Error::new("values outside the drawable numeric range"));
            }
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        let width = opts.width;
        // One row for the key and one for the x ticks.
        let available = rows_left(opts, &self.subtitle, &self.notes, default_rows(width) + 2);
        let mut up = y_linear(y0, y1, available.saturating_sub(2).max(3), false).with_marks(Resolution::Braille);
        if let Some(unit) = opts.unit.as_deref().and_then(Unit::from_symbol).or(table.columns[y].unit) {
            up.apply_unit(unit);
        }
        if let Some(power) = up.power {
            self.subtitle.push(format!("y ticks {}", power_text(power)));
        }
        let left = y_gutter(&up);
        let room = width - left;
        let across = x_cells(x0, x1, room.saturating_sub(8));
        let (w, h) = (across.cells(), up.rows());
        let position = |(x, y)| (across.dot(x), up.dot(y));
        let mut marks = Pixels::new(w, h);
        // A dense sample is drawn in blocks of four dots, thicker than the guide.
        let dense = self.points.len() > DENSE && !ascii;
        if dense {
            for &p in self.points {
                let (px, py) = position(p);
                for (dx, dy) in [(px, py), (px ^ 1, py), (px, py ^ 1), (px ^ 1, py ^ 1)] {
                    marks.set(dx, dy, 0);
                }
            }
        }
        if let Some(([a, b], _)) = self.guide {
            marks.line(position(a), position(b), 1);
        }
        let mut sheet = Sheet::new(&self.title, &self.subtitle, String::new, h + 2, self.notes, opts);
        let top = sheet.top + 1;
        let canvas = &mut sheet.canvas;
        draw_plot(canvas, &up, &marks, left, top);
        if opts.surface == Surface::Colour {
            paint_panel(canvas, (left, top), w, h, false);
        }
        let glyph = if ascii { 'o' } else if dense { '⠶' } else { '•' };
        let tone = Tone::Series(0);
        for &p in self.points.iter().filter(|_| !dense) {
            let (px, py) = position(p);
            canvas.put(left + px / 2, top + py / 4, glyph, ink(opts, tone, true), Some(0));
        }
        let mut keys = vec![Key { glyph, tone, text: "observations".into() }];
        if let Some((_, name)) = self.guide {
            keys.push(Key { glyph: '⠒', tone: Tone::Series(1), text: name.into() });
        }
        draw_key(canvas, &keys, (left, width), sheet.top, opts.surface);
        draw_x_axis(canvas, &across.flags(room), left, top + h);
        Ok(sheet.done(self.stats, opts))
    }
}
