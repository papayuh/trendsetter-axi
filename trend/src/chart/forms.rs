//! The kinds that come only when asked for by name: their list, what the
//! command line hands them, and what they share: finding columns, a colour
//! ramp with its key, and the page around a drawing.

use super::rows;
use super::{wrap_notes, Options};
use crate::canvas::{Canvas, Role};
use crate::chart::heat::capped;
use crate::data::{id_name, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{format_value, group_thousands};
use crate::theme::{Tone, HEAT_DARK};
use crate::width::str_width;

pub const KINDS: [&str; 18] = [
    "calendar", "corr", "density", "candle", "waterfall", "bump", "flow", "treemap", "contour", "cluster", "network", "map",
    "surface", "fit", "qq", "overview", "pairs", "survival",
];

/// Degrees a surface is turned by unless told.
pub const TURN: f64 = super::surface::TURN;

/// What the command line was given for one of [`KINDS`].
#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub x: Option<usize>,
    pub ys: Vec<usize>,
    pub z: Option<usize>,
    pub by: Option<usize>,
    /// Plain ASCII is wanted: shades are told apart in it too.
    pub ascii: bool,
    /// Degrees a surface is turned by.
    pub turn: Option<f64>,
}

pub fn render(kind: &str, table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let inner = opts.content();
    let draw = match kind {
        "calendar" => super::calendar::draw,
        "corr" => super::corr::draw,
        "density" => super::density::draw,
        "candle" => super::candle::draw,
        "waterfall" => super::waterfall::draw,
        "bump" => super::bump::draw,
        "flow" => super::flow::draw,
        "treemap" => super::treemap::draw,
        "contour" => super::contour::draw,
        "cluster" => super::cluster::draw,
        "network" => super::network::draw,
        "map" => super::map::draw,
        "surface" => super::surface::draw,
        "fit" => super::fit::draw,
        "qq" => super::qq::draw,
        "overview" => super::overview::draw,
        "pairs" => super::pairs::draw,
        "survival" => super::survival::draw,
        _ => return Err(Error::new(format!("unknown chart kind '{kind}'"))),
    };
    let mut frame = draw(table, ask, &inner)?;
    opts.card(&mut frame);
    Ok(frame)
}

/// The columns whose values a chart shows.
pub fn values(kind: &str, table: &Table, ask: &Ask, opts: &Options) -> Vec<usize> {
    match kind {
        "calendar" if ask.ys.is_empty() => ask.z.or_else(|| super::calendar::unnamed(table, ask.x, opts)).into_iter().collect(),
        _ => ask.ys.clone(),
    }
}

/// Beyond this a value is no longer drawn: sums of such would overflow.
pub(super) const HUGE: f64 = 1e300;

/// A name from the data, safe to draw.
pub(super) fn clean(name: &str) -> String {
    name.replace(char::is_control, " ")
}

/// `1,204`
pub(super) fn count(n: usize) -> String {
    group_thousands(&n.to_string())
}

/// `1 row`, `1,204 rows`
pub(super) fn many(n: usize, one: &str, more: &str) -> String {
    format!("{} {}", count(n), if n == 1 { one } else { more })
}

/// `column names here: a, b, c`
pub(super) fn columns_here(table: &Table) -> String {
    let names: Vec<String> = table.columns.iter().take(12).map(|c| clean(&c.name)).collect();
    let more = table.columns.len().saturating_sub(12);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    format!("columns here: {}{more}", names.join(", "))
}

/// The columns of one kind, but not those in `skip`; ids last of all numbers.
pub(super) fn of_kind(table: &Table, kind: Kind, skip: &[usize]) -> Vec<usize> {
    let mut found: Vec<usize> = (0..table.columns.len())
        .filter(|i| table.columns[*i].kind == kind && !skip.contains(i) && !table.columns[*i].is_empty())
        .collect();
    found.sort_by_key(|&i| kind == Kind::Number && id_name(&table.columns[i].name).is_some());
    found
}

/// The column of numbers asked for, or an error that says what it holds.
pub(super) fn numeric(table: &Table, column: usize, flag: &str) -> Result<usize> {
    let held = &table.columns[column];
    if held.kind == Kind::Number {
        return Ok(column);
    }
    Err(Error::new(format!(
        "{flag} {}: a column of numbers is needed, it holds {}",
        clean(&held.name),
        if held.kind == Kind::Time { "times" } else { "text" }
    ))
    .hint(columns_here(table)))
}

/// A number that can be drawn.
pub(super) fn number(table: &Table, column: usize, row: usize) -> Option<f64> {
    match table.columns[column].values[row] {
        Value::Num(v) if v.abs() <= HUGE => Some(v),
        _ => None,
    }
}

/// The unit as it stands beside a number: `$`, `%`, or a word after it.
#[derive(Debug, Clone, Default)]
pub(super) struct Units(String);

impl Units {
    pub fn of(table: &Table, column: Option<usize>, opts: &Options) -> Units {
        let own = || column.and_then(|c| table.columns[c].unit).map(|u| u.symbol());
        // Counted rows are no dollars and no percent.
        let given = opts.unit.clone().filter(|u| column.is_some() || crate::num::Unit::from_symbol(u.trim()).is_none());
        Units(given.or_else(own).unwrap_or_default().trim().to_string())
    }

    /// A number with its unit.
    pub fn say(&self, number: &str) -> String {
        match crate::num::Unit::from_symbol(&self.0) {
            _ if self.0.is_empty() => number.to_string(),
            Some(unit) => unit.apply(number),
            None => format!("{number} {}", self.0),
        }
    }

    /// The unit where it is not part of every number: a word.
    pub fn word(&self) -> Option<&str> {
        let sign = crate::num::Unit::from_symbol(&self.0).is_some();
        (!self.0.is_empty() && !sign).then_some(self.0.as_str())
    }

    /// The short form for a label: a sign stays, a word is left to the title.
    pub fn sign(&self, number: &str) -> String {
        match self.word() {
            Some(_) => number.to_string(),
            None => self.say(number),
        }
    }
}

/// Values as steps of the heat colours, from pale to strong; both ways from
/// zero where they have both signs.
#[derive(Debug, Clone)]
pub(super) struct Ramp {
    lo: f64,
    hi: f64,
    /// The value from which all are the top colour.
    pub cap: Option<f64>,
    pub both: bool,
    ascii: bool,
}

const SHADES: [char; 5] = ['·', '░', '▒', '▓', '█'];
const ASCII: [char; 5] = ['.', ':', 'o', '#', '@'];
/// Steps on the ramp, on each side of zero where it has two.
pub(super) const STEPS: usize = HEAT_DARK.len();

impl Ramp {
    pub fn over(values: &[f64], ascii: bool) -> Ramp {
        let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (lo, hi) = if values.is_empty() { (0.0, 0.0) } else { (lo, hi) };
        let both = lo < 0.0 && hi > 0.0;
        let cap = if lo >= 0.0 { capped(values) } else { None };
        // Amounts that come near nothing start at nothing.
        let lo = if lo > 0.0 && lo < 0.3 * hi { 0.0 } else { lo };
        Ramp { lo, hi, cap, both, ascii }
    }

    /// A ramp with both its ends given.
    pub fn between(lo: f64, hi: f64, ascii: bool) -> Ramp {
        Ramp { lo, hi, cap: None, both: lo < 0.0 && hi > 0.0, ascii }
    }

    /// 0 to 1 along the ramp; for both signs 0.5 is zero.
    fn place(&self, v: f64) -> f64 {
        if self.both {
            let most = self.hi.max(-self.lo);
            return (v / most + 1.0) / 2.0;
        }
        let hi = self.cap.unwrap_or(self.hi);
        if hi <= self.lo {
            return 0.5;
        }
        ((v - self.lo) / (hi - self.lo)).clamp(0.0, 1.0)
    }

    /// The step of a value: `0..STEPS`, or for both signs `-STEPS..=STEPS`,
    /// where only zero itself is 0.
    pub fn step(&self, v: f64) -> i32 {
        let steps = STEPS as f64;
        if self.both {
            let t = (self.place(v) - 0.5) * 2.0 * steps;
            let k = ((t.abs() - 1e-9).ceil() as i32).clamp(1, STEPS as i32);
            return if v == 0.0 { 0 } else { k * v.signum() as i32 };
        }
        ((self.place(v) * steps + 1e-9).floor() as i32).clamp(0, STEPS as i32 - 1)
    }

    /// The role and series of a cell of this step.
    pub fn cell(&self, step: i32) -> (Role, Option<usize>) {
        let (index, last) = match self.both {
            true => (step + STEPS as i32, 2 * STEPS as i32),
            false => (step, STEPS as i32 - 1),
        };
        (Role::HeatCell(((index * 255 + last / 2) / last) as u8), Some(usize::from(self.both)))
    }

    /// The colour of a step, for ink or for half a cell.
    pub fn tone(&self, step: i32) -> Tone {
        match self.cell(step).0 {
            Role::HeatCell(level) => Tone::Heat(level, self.both),
            _ => Tone::Text,
        }
    }

    /// The glyph that stands for a step where there is no colour: its size.
    pub fn shade(&self, step: i32) -> char {
        let last = if self.both { STEPS } else { STEPS - 1 };
        let at = step.unsigned_abs() as usize * (SHADES.len() - 1) / last;
        if self.ascii { ASCII[at] } else { SHADES[at] }
    }

    /// Fill `cells` cells with a value's colour, `text` in the middle.
    pub fn fill(&self, canvas: &mut Canvas, at: (usize, usize), cells: usize, step: i32, text: &str) {
        let (role, series) = self.cell(step);
        let glyph = if text.is_empty() { self.shade(step) } else { ' ' };
        for k in 0..cells {
            canvas.put(at.0 + k, at.1, glyph, role, series);
        }
        let from = at.0 + cells.saturating_sub(str_width(text)) / 2;
        canvas.text(from, at.1, text, role, series);
    }

    /// The key from `x` on: the least value, every step, the greatest. The
    /// strip is as wide as `room` allows. Returns the column after it.
    pub fn key(&self, canvas: &mut Canvas, (x, y): (usize, usize), room: usize, say: &dyn Fn(f64) -> String) -> usize {
        let (low, high) = (say(self.lo), say(self.cap.unwrap_or(self.hi)));
        let high = if self.cap.is_some() { format!("{high} and over") } else { high };
        let steps: Vec<i32> = match self.both {
            // Only as far as the values go on either side.
            true => (self.step(self.lo)..=self.step(self.hi)).collect(),
            false => (0..STEPS as i32).collect(),
        };
        let left = room.saturating_sub(str_width(&low) + str_width(&high) + 2);
        // Fewer steps than there are colours where it is narrow.
        let skip = steps.len().div_ceil(left.max(1));
        let shown: Vec<i32> = steps.iter().copied().step_by(skip.max(1)).collect();
        let each = if self.both { 1 } else { (left / shown.len()).clamp(1, 2) };
        canvas.text(x, y, &low, Role::TickLabel, None);
        let mut at = x + str_width(&low) + 1;
        for step in shown {
            self.fill(canvas, (at, y), each, step, "");
            at += each;
        }
        canvas.text(at + 1, y, &high, Role::TickLabel, None);
        at + 1 + str_width(&high)
    }
}

/// The line glyph that leaves a cell upwards, downwards, left and right.
pub(super) fn joined(up: bool, down: bool, left: bool, right: bool) -> char {
    match (up, down, left, right) {
        (true, true, true, true) => '┼',
        (true, true, true, false) => '┤',
        (true, true, false, true) => '├',
        (true, false, true, true) => '┴',
        (false, true, true, true) => '┬',
        (true, false, true, false) => '┘',
        (true, false, false, true) => '└',
        (false, true, true, false) => '┐',
        (false, true, false, true) => '┌',
        (_, _, false, false) => '│',
        _ => '─',
    }
}

/// A value as a label.
pub(super) fn label(v: f64) -> String {
    format_value(v)
}

/// The page of a kind: header, `rows` rows for the drawing, notes.
pub(super) struct Sheet {
    pub canvas: Canvas,
    pub top: usize,
    pub notes: Vec<String>,
}

impl Sheet {
    pub fn new(
        title: &str,
        subtitle: &[String],
        summary: impl FnOnce() -> String,
        rows: usize,
        notes: Vec<String>,
        opts: &Options,
    ) -> Sheet {
        let subtitle = vec![opts.live_subtitle(&subtitle.join(" · "))];
        let summary = opts.summary_lines(summary);
        let page = rows::page(title, &subtitle, &summary, rows, &notes, opts.width);
        Sheet { canvas: page.canvas, top: page.top, notes }
    }

    pub fn done(self, stats: Vec<String>, opts: &Options) -> Frame {
        rows::frame(self.canvas, self.notes, stats, opts)
    }
}

/// The rows left for a drawing under `--height`.
pub(super) fn rows_left(opts: &Options, subtitle: &[String], notes: &[String], usual: usize) -> usize {
    let Some(height) = opts.height else { return usual };
    let notes = wrap_notes(notes, opts.width).len();
    let above = 2 + wrap_notes(subtitle, opts.width).len() + usize::from(opts.summary);
    height.saturating_sub(above + notes + usize::from(notes > 0))
}

/// A mark that is drawn in `tone` on the card, or on the painted panel.
pub(super) fn ink(opts: &Options, tone: Tone, panel: bool) -> Role {
    match opts.surface {
        Surface::Colour => Role::Paint { fg: tone, bg: if panel { Tone::Panel } else { Tone::Ground } },
        Surface::Plain => Role::Mark,
    }
}

/// The role of `eighths` of a block standing on the card: a whole one is
/// paint, as ink leaves a line of background under it in Apple's Terminal.
pub(super) fn block(opts: &Options, tone: Tone, eighths: usize) -> Role {
    match (opts.surface, eighths) {
        (Surface::Colour, 8) => Role::Paint { fg: tone, bg: tone },
        _ => ink(opts, tone, false),
    }
}
