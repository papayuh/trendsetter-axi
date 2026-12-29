//! The grid of styled cells a chart is drawn on, and the sub-cell pixel layer.

use std::sync::Arc;

use crate::theme::Tone;
use crate::under::{Area, Under};
use crate::width::{char_width, is_combining};

/// What a cell is, which decides how it is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Empty,
    Title,
    Subtitle,
    /// The summary sentence under the subtitle.
    Summary,
    /// The label of a `--mark`, above the plot.
    MarkLabel,
    /// Its leader down through the plot.
    MarkLine,
    TickLabel,
    Rule,
    /// The rule at value 0 when the range spans both signs.
    ZeroRule,
    XTick,
    /// Data ink; the cell carries its series index.
    Mark,
    /// A direct label; the cell carries its series index.
    Label,
    /// The label of a series drawn as an area, in its tone.
    AreaLabel,
    Note,
    /// Reserved for heatmaps: level on the colour ramp.
    HeatCell(u8),
    /// Data ink toned by how many points it stands for, 0 the fewest.
    Density(u8),
    /// A painted cell of a card: the theme decides both colours.
    Paint { fg: Tone, bg: Tone },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    /// Combining marks drawn on top of `ch`.
    pub marks: String,
    pub role: Role,
    pub series: Option<usize>,
    /// The second column of a wide character.
    pub continuation: bool,
    /// A rule cell that plain text shows (plain rules are dashed).
    pub dash: bool,
    /// Underlined in its own colour. Apple Terminal leaves a line of background
    /// under a block glyph; the underline fills it.
    pub under: bool,
    /// What plain text shows instead of `ch`: a glyph that only reads right
    /// over its paint, as the hanging lower half of a violin.
    pub plain: Option<char>,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            marks: String::new(),
            role: Role::Empty,
            series: None,
            continuation: false,
            dash: false,
            under: false,
            plain: None,
        }
    }
}

/// Plain text shows a rule in every `PLAIN_RULE_SPACING`th plot column.
pub const PLAIN_RULE_SPACING: usize = 4;

#[derive(Debug, Clone)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    cells: Vec<Cell>,
    /// What the cells stand for, where a kind says so ([`crate::under`]).
    pub areas: Vec<Area>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Canvas {
            width,
            height,
            cells: vec![Cell::default(); width * height],
            areas: Vec::new(),
        }
    }

    pub fn get(&self, x: usize, y: usize) -> &Cell {
        &self.cells[y * self.width + x]
    }

    pub fn row(&self, y: usize) -> &[Cell] {
        &self.cells[y * self.width..(y + 1) * self.width]
    }

    /// A blank row before row `y`.
    pub fn insert_row(&mut self, y: usize) {
        let at = y * self.width;
        self.cells.splice(at..at, vec![Cell::default(); self.width]);
        self.height += 1;
        for area in self.areas.iter_mut().filter(|a| a.y >= y) {
            area.y += 1;
        }
    }

    /// Say what the `w` by `h` cells from `(x, y)` stand for.
    pub fn lies_under(&mut self, (x, y, w, h): (usize, usize, usize, usize), under: impl Under + 'static) {
        self.areas.push(Area { x, y, w, h, under: Arc::new(under) });
    }

    /// The first `rows` rows of `from`, put down from row `at`.
    pub fn paste(&mut self, from: &Canvas, rows: usize, at: usize) {
        let width = self.width.min(from.width);
        for y in 0..rows.min(from.height).min(self.height.saturating_sub(at)) {
            for x in 0..width {
                self.cells[(at + y) * self.width + x] = from.cells[y * from.width + x].clone();
            }
        }
        let held = from.areas.iter().filter(|a| a.y < rows).cloned();
        self.areas.extend(held.map(|a| Area { y: a.y + at, ..a }));
    }

    /// Blank a cell, and the other half of a wide character that used it.
    fn clear(&mut self, x: usize, y: usize) {
        let i = y * self.width + x;
        if self.cells[i].continuation && x > 0 {
            self.cells[i - 1] = Cell::default();
        }
        if x + 1 < self.width && self.cells[i + 1].continuation {
            self.cells[i + 1] = Cell::default();
        }
        self.cells[i] = Cell::default();
    }

    /// Place one character. Nothing is drawn if it does not fit.
    pub fn put(&mut self, x: usize, y: usize, ch: char, role: Role, series: Option<usize>) {
        let w = char_width(ch);
        if w == 0 || y >= self.height || x + w > self.width {
            return;
        }
        for k in 0..w {
            self.clear(x + k, y);
        }
        let cell = Cell {
            ch,
            role,
            series,
            ..Cell::default()
        };
        if w == 2 {
            self.cells[y * self.width + x + 1] = Cell {
                continuation: true,
                ..cell.clone()
            };
        }
        self.cells[y * self.width + x] = cell;
    }

    /// Give a cell another role and leave what it shows.
    pub fn repaint(&mut self, x: usize, y: usize, role: Role) {
        if x < self.width && y < self.height {
            self.cells[y * self.width + x].role = role;
        }
    }

    /// Underline a cell in its own colour, until something else is put there.
    pub fn underline(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            self.cells[y * self.width + x].under = true;
        }
    }

    /// What plain text shows in this cell, until something else is put there.
    pub fn in_plain(&mut self, x: usize, y: usize, ch: char) {
        if x < self.width && y < self.height {
            self.cells[y * self.width + x].plain = Some(ch);
        }
    }

    /// Place text from column `x`, by display width, clipped at the edge.
    /// Control and invisible characters never reach the canvas.
    pub fn text(&mut self, x: usize, y: usize, s: &str, role: Role, series: Option<usize>) {
        let mut at = x;
        let mut last = None;
        for ch in s.chars() {
            let ch = if ch.is_control() { ' ' } else { ch };
            if is_combining(ch) {
                if let Some(i) = last {
                    let cell: &mut Cell = &mut self.cells[i];
                    if cell.marks.chars().count() < 4 {
                        cell.marks.push(ch);
                    }
                }
                continue;
            }
            let w = char_width(ch);
            if w == 0 {
                continue;
            }
            if y >= self.height || at + w > self.width {
                break;
            }
            self.put(at, y, ch, role, series);
            last = Some(y * self.width + at);
            at += w;
        }
    }

    /// The same cells with a blank margin of one cell on every side.
    pub fn card(&self) -> Canvas {
        let mut card = Canvas::new(self.width + 2, self.height + 2);
        for y in 0..self.height {
            let at = (y + 1) * card.width + 1;
            card.cells[at..at + self.width].clone_from_slice(self.row(y));
        }
        card.areas = self.areas.iter().map(|a| Area { x: a.x + 1, y: a.y + 1, ..a.clone() }).collect();
        card
    }

    /// A rule cell; `column` counts from the left edge of its plot.
    pub fn rule(&mut self, x: usize, y: usize, column: usize, role: Role) {
        self.rule_of('▁', x, y, column, role);
    }

    /// [`Self::rule`] drawn with another glyph.
    pub fn rule_of(&mut self, ch: char, x: usize, y: usize, column: usize, role: Role) {
        self.put(x, y, ch, role, None);
        if x < self.width && y < self.height {
            self.cells[y * self.width + x].dash = column.is_multiple_of(PLAIN_RULE_SPACING);
        }
    }
}

/// How many pixels a cell is split into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    /// Two across and two down, the default: a scatter point is placed in half
    /// a row. It is not a pixel layer; lines and scatter draw whole glyphs.
    #[default]
    Quadrant,
    /// Braille dots, 2 across and 4 down (`--fine`).
    Braille,
    /// Eighths of a row, 1 across and 8 down: what ribbons and strokes are
    /// placed on. Not a pixel layer.
    Eighth,
}

impl Resolution {
    pub const fn columns(self) -> usize {
        match self {
            Resolution::Quadrant | Resolution::Braille => 2,
            Resolution::Eighth => 1,
        }
    }

    pub const fn rows(self) -> usize {
        match self {
            Resolution::Quadrant => 2,
            Resolution::Braille => 4,
            Resolution::Eighth => 8,
        }
    }
}

const UNLIT: usize = usize::MAX;

/// The braille dots of one cell, by column then row.
const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
/// Dot rows in a cell.
const DOT_ROWS: usize = 4;

/// The dot row lit with a lone one in a [thick](Pixels::thicken) line.
pub const fn thickened_with(dy: usize) -> usize {
    if dy + 1 < DOT_ROWS { dy + 1 } else { dy - 1 }
}

/// A layer of braille dots, each owned by the top-most series lighting it
/// (the lowest index).
#[derive(Debug, Clone)]
pub struct Pixels {
    pub cells_wide: usize,
    pub cells_high: usize,
    owner: Vec<usize>,
}

impl Pixels {
    pub fn new(cells_wide: usize, cells_high: usize) -> Self {
        let pixels = cells_wide * 2 * cells_high * DOT_ROWS;
        Pixels {
            cells_wide,
            cells_high,
            owner: vec![UNLIT; pixels],
        }
    }

    fn width(&self) -> usize {
        self.cells_wide * 2
    }

    /// Light one pixel.
    pub fn set(&mut self, px: usize, py: usize, series: usize) {
        if px >= self.width() || py >= self.cells_high * DOT_ROWS {
            return;
        }
        let i = py * self.width() + px;
        self.owner[i] = self.owner[i].min(series);
    }

    /// Make thin runs two dots thick: where a dot column of a cell has one lit
    /// dot, the one below is lit too, or the one above it in the cell's last
    /// row. Never across cells: between two rows there is a band without dots,
    /// and the halves would look like two lines.
    pub fn thicken(&mut self) {
        let width = self.width();
        for cy in 0..self.cells_high {
            for px in 0..width {
                let at = |dy: usize| (cy * DOT_ROWS + dy) * width + px;
                let mut lit = (0..DOT_ROWS).filter(|&dy| self.owner[at(dy)] != UNLIT);
                if let (Some(dy), None) = (lit.next(), lit.next()) {
                    self.owner[at(thickened_with(dy))] = self.owner[at(dy)];
                }
            }
        }
    }

    /// Add the pixels of another layer of the same size: a pixel both light is
    /// the top-most series'.
    pub fn absorb(&mut self, other: &Pixels) {
        for (own, theirs) in self.owner.iter_mut().zip(&other.owner) {
            *own = (*own).min(*theirs);
        }
    }

    /// A lone point, made wide enough to see: the 2×2 dots of the half cell
    /// holding it.
    pub fn dash(&mut self, px: usize, py: usize, series: usize) {
        for (x, y) in [(px, py), (px ^ 1, py), (px, py ^ 1), (px ^ 1, py ^ 1)] {
            self.set(x, y, series);
        }
    }

    /// A straight segment with both ends lit (integer Bresenham).
    pub fn line(&mut self, from: (usize, usize), to: (usize, usize), series: usize) {
        let (mut x, mut y) = (from.0 as i64, from.1 as i64);
        let (x1, y1) = (to.0 as i64, to.1 as i64);
        let dx = (x1 - x).abs();
        let dy = -(y1 - y).abs();
        let sx = if x < x1 { 1 } else { -1 };
        let sy = if y < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set(x as usize, y as usize, series);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn at(&self, cx: usize, cy: usize, dx: usize, dy: usize) -> usize {
        let x = cx * 2 + dx;
        let y = cy * DOT_ROWS + dy;
        self.owner[y * self.width() + x]
    }

    /// The series with the most pixels in a cell, ties going to the lowest
    /// index; `None` when the cell is blank.
    fn cell_series(&self, cx: usize, cy: usize) -> Option<usize> {
        self.cell_owner(cx, cy, false)
    }

    /// [`Pixels::cell_series`], with ties going to the highest index when
    /// `last`.
    fn cell_owner(&self, cx: usize, cy: usize, last: bool) -> Option<usize> {
        let mut lit = [UNLIT; 8];
        let mut n = 0;
        for dy in 0..DOT_ROWS {
            for dx in 0..2 {
                let s = self.at(cx, cy, dx, dy);
                if s != UNLIT {
                    lit[n] = s;
                    n += 1;
                }
            }
        }
        let lit = &lit[..n];
        let rank = |s: usize| if last { s } else { UNLIT - s };
        lit.iter()
            .copied()
            .max_by_key(|&s| (lit.iter().filter(|&&o| o == s).count(), rank(s)))
    }

    /// How many pixels of a cell are lit.
    pub fn lit(&self, cx: usize, cy: usize) -> usize {
        (0..DOT_ROWS)
            .flat_map(|dy| (0..2).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| self.at(cx, cy, dx, dy) != UNLIT)
            .count()
    }

    /// The braille character of a cell's lit pixels; `None` when it has none.
    pub fn glyph(&self, cx: usize, cy: usize) -> Option<char> {
        let mut mask = 0;
        for (dx, column) in DOTS.iter().enumerate() {
            for (dy, dot) in column.iter().enumerate() {
                if self.at(cx, cy, dx, dy) != UNLIT {
                    mask |= dot;
                }
            }
        }
        (mask != 0).then(|| char::from_u32(0x2800 + mask).unwrap_or(' '))
    }

    pub fn is_blank(&self, cx: usize, cy: usize) -> bool {
        self.cell_series(cx, cy).is_none()
    }

    /// Copy the lit cells onto the canvas with the top left at `(x, y)`.
    pub fn blit(&self, canvas: &mut Canvas, x: usize, y: usize) {
        self.blit_by(canvas, x, y, false);
    }

    /// [`Pixels::blit`] for lines: where two series have as many pixels in a
    /// cell, the cell is the first one's in even columns and the last one's in
    /// odd ones, so that two lines running together are both seen.
    pub fn blit_in_turns(&self, canvas: &mut Canvas, x: usize, y: usize) {
        self.blit_by(canvas, x, y, true);
    }

    fn blit_by(&self, canvas: &mut Canvas, x: usize, y: usize, turns: bool) {
        for cy in 0..self.cells_high {
            for cx in 0..self.cells_wide {
                if let Some(series) = self.cell_owner(cx, cy, turns && cx % 2 == 1) {
                    let mut mask = 0;
                    for (dx, column) in DOTS.iter().enumerate() {
                        for (dy, dot) in column.iter().enumerate() {
                            if self.at(cx, cy, dx, dy) != UNLIT {
                                mask |= dot;
                            }
                        }
                    }
                    let ch = char::from_u32(0x2800 + mask).unwrap_or(' ');
                    canvas.put(x + cx, y + cy, ch, Role::Mark, Some(series));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_characters_take_two_cells() {
        let mut c = Canvas::new(5, 1);
        c.text(0, 0, "東京都", Role::Title, None);
        assert_eq!(c.get(0, 0).ch, '東');
        assert!(c.get(1, 0).continuation);
        assert_eq!(c.get(4, 0).ch, ' ');
        // Overwriting one half removes the whole character.
        c.put(1, 0, 'x', Role::Note, None);
        assert_eq!(c.get(0, 0).ch, ' ');
        assert_eq!(c.get(1, 0).ch, 'x');
    }

    fn drawn(pixels: &Pixels) -> Cell {
        let mut c = Canvas::new(1, 1);
        pixels.blit(&mut c, 0, 0);
        c.get(0, 0).clone()
    }

    #[test]
    fn glyphs() {
        let mut b = Pixels::new(1, 1);
        b.line((0, 0), (1, 3), 0);
        assert_eq!(drawn(&b).ch, '⢣');
    }

    #[test]
    fn a_lone_point_is_a_dash() {
        let mut b = Pixels::new(1, 1);
        b.dash(0, 2, 0);
        assert_eq!(drawn(&b).ch, '⣤');
    }

    #[test]
    fn a_cell_takes_the_colour_of_most_pixels() {
        let mut p = Pixels::new(1, 1);
        p.set(0, 0, 0);
        p.set(1, 0, 2);
        p.set(1, 1, 2);
        assert_eq!(drawn(&p).series, Some(2));
        p.set(0, 1, 0);
        assert_eq!(drawn(&p).series, Some(0), "a tie goes to the top series");
        // A pixel shared by two series belongs to the top one.
        p.set(1, 1, 1);
        assert_eq!(drawn(&p).series, Some(0));
    }
}
