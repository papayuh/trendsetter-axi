//! A row per name, a panel with one x axis, and columns of exact numbers.
//!
//! The panel shows where the values lie, to the nearest cell. The columns
//! print them, so nothing has to be read off the panel.

use super::rows::{self, Names};
use super::Options;
use crate::canvas::{Canvas, Role};
use crate::frame::Surface;
use crate::num::{format_value, Unit};
use crate::scale::{number_ticks, place_ticks, XScale, XTick};
use crate::theme::Tone;
use crate::width::str_width;

/// The panel gives way to numbers no further than this.
const LEAST_PANEL: usize = 10;
const GAP: usize = 2;

/// Numbers under a heading, right-aligned.
#[derive(Debug, Clone)]
pub(super) struct Column {
    pub head: String,
    pub cells: Vec<String>,
    pub role: Role,
    /// When there is no room the lowest goes first.
    pub rank: u8,
    /// The hue of each number, if not `role`; may be empty.
    pub series: Vec<Option<usize>>,
}

impl Column {
    pub fn width(&self) -> usize {
        self.cells
            .iter()
            .chain(std::iter::once(&self.head))
            .map(|s| str_width(s))
            .max()
            .unwrap_or(0)
    }
}

/// The x axis of a board.
#[derive(Debug, Clone)]
pub struct Reach {
    /// Over the values, or over their powers of ten.
    pub scale: XScale,
    pub log: bool,
}

impl Reach {
    /// The cell a value falls in.
    pub fn cell(&self, v: f64) -> usize {
        let v = if self.log { v.log10() } else { v };
        self.scale.dot(v) / 2
    }
}

/// What the axis has to cover.
#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    pub lo: f64,
    pub hi: f64,
    pub log: bool,
}

impl Span {
    /// From zero unless the values sit in a narrow band far from it.
    pub fn of(values: impl Iterator<Item = f64>, log: bool) -> Span {
        let (mut lo, mut hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
        if log {
            return Span { lo, hi, log };
        }
        if lo >= 0.0 && lo < 0.7 * hi {
            lo = 0.0;
        } else if hi <= 0.0 && hi > 0.7 * lo {
            hi = 0.0;
        } else {
            return Span::tight([lo, hi].into_iter());
        }
        if lo == hi {
            (lo, hi) = (-1.0, 1.0);
        }
        Span { lo, hi, log }
    }

    /// Just around the values, wherever zero is: for dots, whose distance
    /// from the edge means nothing.
    pub fn tight(values: impl Iterator<Item = f64>) -> Span {
        let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
        // A little air: a mark on the very edge looks cut.
        let air = match () {
            () if lo < hi => (hi - lo) * 0.04,
            () if lo == 0.0 => 1.0,
            () => lo.abs() * 0.1,
        };
        Span {
            lo: lo - air,
            hi: hi + air,
            log: false,
        }
    }

    pub(super) fn reach(&self, cells: usize) -> Reach {
        let (min, max) = if self.log {
            let (a, b) = (self.lo.log10(), self.hi.log10());
            // Under a third of a decade a log axis has no tick to show.
            if b - a < 0.35 {
                ((a - 0.2), (b + 0.2))
            } else {
                (a, b)
            }
        } else {
            (self.lo, self.hi)
        };
        Reach {
            scale: XScale { min, max, cells },
            log: self.log,
        }
    }

    pub(super) fn ticks(&self, reach: &Reach, limit: usize, unit: Option<Unit>) -> Vec<XTick> {
        let named = |label: String| unit.map_or(label.clone(), |u| u.apply(&label));
        if !self.log {
            let mut ticks: Vec<XTick> = number_ticks(&reach.scale, limit)
                .into_iter()
                .map(|t| XTick::plain(t.value, named(t.label)))
                .collect();
            // Labels grow by their unit. Where two then touch, every second
            // tick goes, never one in the middle.
            while ticks.len() > 1 && !crate::scale::ticks_fit(&ticks, &reach.scale, limit) {
                let step = ticks[1].value - ticks[0].value;
                let round = |v: f64| {
                    let at = v / (2.0 * step);
                    (at - at.round()).abs() < 1e-6
                };
                let from = match ticks.len() % 2 {
                    1 => 0,
                    _ => usize::from(!round(ticks[0].value)),
                };
                ticks = ticks.into_iter().skip(from).step_by(2).collect();
            }
            return ticks;
        }
        let (a, b) = (reach.scale.min, reach.scale.max);
        let steps = |mantissas: &[f64]| -> Vec<XTick> {
            (a.floor() as i32..=b.ceil() as i32)
                .flat_map(|e| mantissas.iter().map(move |m| m * 10f64.powi(e)))
                .filter(|v| (a - 1e-9..=b + 1e-9).contains(&v.log10()))
                .map(|v| XTick::plain(v.log10(), named(format_value(v))))
                .collect()
        };
        // The finest set whose labels all fit.
        let decades = |step: i32| -> Vec<XTick> {
            (a.floor() as i32..=b.ceil() as i32)
                .filter(|e| e.rem_euclid(step) == 0)
                .map(|e| 10f64.powi(e))
                .filter(|v| (a - 1e-9..=b + 1e-9).contains(&v.log10()))
                .map(|v| XTick::plain(v.log10(), named(format_value(v))))
                .collect()
        };
        [&[1.0, 2.0, 5.0][..], &[1.0, 3.0], &[1.0]]
            .into_iter()
            .map(steps)
            .chain([2, 3, 5, 10, 20, 50, 100].into_iter().map(decades))
            .find(|t| t.len() >= 2 && crate::scale::ticks_fit(t, &reach.scale, limit))
            .unwrap_or_else(|| steps(&[1.0]))
    }
}

/// Makes the ticks of an axis whose labels fit in so many cells.
pub(super) type Ticks<'a> = &'a dyn Fn(&XScale, usize) -> Vec<XTick>;

/// A piece of the key over the panel.
pub(super) struct Key {
    pub glyph: char,
    pub tone: Tone,
    pub text: String,
}

/// A board before its cells are known.
pub(super) struct Plan<'a> {
    pub title: String,
    pub subtitle: Vec<String>,
    pub summary: Vec<String>,
    pub notes: Vec<String>,
    pub names: Vec<String>,
    pub columns: Vec<Column>,
    pub key: Vec<Key>,
    pub span: Span,
    /// The unit on the axis labels.
    pub unit: Option<Unit>,
    /// For an axis of times; `None` for one of numbers.
    pub ticks: Option<Ticks<'a>>,
    /// How many of the cells there is room for the panel takes; `None`: all.
    pub fit: Option<&'a dyn Fn(usize) -> usize>,
    pub width: usize,
    pub wrap: bool,
}

/// A board with its frame, grid and numbers drawn and its panel still empty.
pub(super) struct Board {
    pub canvas: Canvas,
    pub notes: Vec<String>,
    pub reach: Reach,
    /// The panel's first column.
    pub x: usize,
    /// The canvas row of each name.
    pub rows: Vec<usize>,
    /// The names as drawn.
    pub names: Names,
    pub surface: Surface,
}

fn taken(columns: &[Column]) -> usize {
    columns.iter().map(|c| c.width() + GAP).sum()
}

/// Drop columns, the least needed first, until the names and a panel of
/// `panel` cells fit beside the rest; the note says which went.
pub(super) fn make_room(
    columns: &mut Vec<Column>,
    names: &[String],
    width: usize,
    panel: usize,
) -> Option<String> {
    let most = names.iter().map(|n| str_width(n)).max().unwrap_or(0);
    let need = most.min(12).min(width / 3) + GAP + panel;
    let mut dropped: Vec<String> = Vec::new();
    while !columns.is_empty() && taken(columns) + need > width {
        let lowest = (0..columns.len()).min_by_key(|&i| columns[i].rank).unwrap_or(0);
        dropped.push(columns.remove(lowest).head);
    }
    (!dropped.is_empty()).then(|| format!("a wider chart also prints {}", dropped.join(", ")))
}

/// The key over a panel from column `from` to `to`. Where that is too narrow
/// it starts over the names: half a key would say that the rest is not there.
pub(super) fn draw_key(
    canvas: &mut Canvas,
    keys: &[Key],
    (from, to): (usize, usize),
    row: usize,
    surface: Surface,
) {
    let long = keys.iter().map(|k| 4 + str_width(&k.text)).sum::<usize>();
    let mut at = from.min(to.saturating_sub(long.saturating_sub(2)));
    for key in keys {
        let mark = match surface {
            Surface::Colour => Role::Paint {
                fg: key.tone,
                bg: Tone::Ground,
            },
            Surface::Plain => Role::Subtitle,
        };
        if at + 2 + str_width(&key.text) > to {
            break;
        }
        canvas.put(at, row, key.glyph, mark, None);
        canvas.text(at + 2, row, &key.text, Role::Subtitle, None);
        at += 4 + str_width(&key.text);
    }
}

impl Plan<'_> {
    pub fn lay_out(mut self, opts: &Options) -> Board {
        let width = self.width;
        self.notes.extend(make_room(&mut self.columns, &self.names, width, LEAST_PANEL));
        let right = taken(&self.columns);
        let least = LEAST_PANEL.max(width / 4);
        let names = rows::names(&self.names, width, GAP + least + right, self.wrap);
        let x = names.cells + GAP;
        let cells = width.saturating_sub(x + right).max(1);
        let cells = self.fit.map_or(cells, |fit| fit(cells).clamp(1, cells));
        let reach = self.span.reach(cells);
        // A label may run on under the numbers: nothing else is in that row.
        let limit = width - x;
        let ticks = match self.ticks {
            Some(make) => make(&reach.scale, limit),
            None => self.span.ticks(&reach, limit, self.unit),
        };
        let ticks = place_ticks(&ticks, &reach.scale, limit);

        let body: usize = (0..self.names.len()).map(|i| names.rows(i)).sum();
        let axis = 1 + usize::from(ticks.iter().any(|t| t.group.is_some()));
        let rows::Page { mut canvas, top } = rows::page(
            &self.title,
            &self.subtitle,
            &self.summary,
            1 + body + axis,
            &self.notes,
            width,
        );

        // The key, over the panel, and the headings, over their numbers.
        draw_key(&mut canvas, &self.key, (x, x + cells), top, opts.surface);
        let mut edge = x + cells;
        for column in &self.columns {
            edge += column.width() + GAP;
            let at = edge - str_width(&column.head);
            canvas.text(at, top, &column.head, Role::Subtitle, None);
        }

        let first = top + 1;
        let bottom = first + body;
        for y in first..bottom {
            for cell in 0..cells {
                let grid = ticks.iter().any(|t| t.cell == cell);
                let (ch, role) = match (opts.surface, grid) {
                    (Surface::Colour, true) => ('│', Role::Paint { fg: Tone::Rule, bg: Tone::Panel }),
                    (Surface::Colour, false) => (' ', Role::Paint { fg: Tone::Panel, bg: Tone::Panel }),
                    (Surface::Plain, true) => ('·', Role::Rule),
                    (Surface::Plain, false) => continue,
                };
                canvas.put(x + cell, y, ch, role, None);
                if opts.surface == Surface::Plain {
                    // Plain text shows rules by column; the first is shown.
                    canvas.rule_of(ch, x + cell, y, 0, role);
                }
            }
        }
        for t in &ticks {
            canvas.put(x + t.cell, bottom, '│', Role::XTick, None);
            canvas.text(x + t.cell + 1, bottom, &t.label, Role::XTick, None);
            if let Some((text, start)) = &t.group {
                canvas.text(x + start, bottom + 1, text, Role::XTick, None);
            }
        }

        let mut rows = Vec::with_capacity(self.names.len());
        let mut y = first;
        for i in 0..self.names.len() {
            names.draw(&mut canvas, i, 0, y);
            let mut edge = x + cells;
            for column in &self.columns {
                edge += column.width() + GAP;
                let at = edge - str_width(&column.cells[i]);
                let hue = column.series.get(i).copied().flatten();
                let role = if hue.is_some() { Role::Label } else { column.role };
                canvas.text(at, y, &column.cells[i], role, hue);
            }
            rows.push(y);
            y += names.rows(i);
        }
        Board {
            canvas,
            notes: self.notes,
            reach,
            x,
            rows,
            names,
            surface: opts.surface,
        }
    }
}

impl Board {
    /// Put a mark in the panel.
    pub fn put(&mut self, cell: usize, row: usize, ch: char, tone: Tone) {
        let role = match self.surface {
            Surface::Colour => Role::Paint {
                fg: tone,
                bg: Tone::Panel,
            },
            Surface::Plain => Role::Mark,
        };
        let series = match tone {
            Tone::Series(s) => s,
            _ => 0,
        };
        self.canvas.put(self.x + cell, row, ch, role, Some(series));
    }

    /// Leave a panel cell empty.
    pub fn clear(&mut self, cell: usize, row: usize) {
        self.put(cell, row, ' ', Tone::Panel);
    }

    /// Whether a panel cell shows this glyph.
    pub fn holds(&self, cell: usize, row: usize, ch: char) -> bool {
        self.canvas.get(self.x + cell, row).ch == ch
    }

    /// A stroke through the cells `from..=to`.
    pub fn stroke(&mut self, from: usize, to: usize, row: usize, ch: char, tone: Tone) {
        for cell in from..=to {
            self.put(cell, row, ch, tone);
        }
    }
}
