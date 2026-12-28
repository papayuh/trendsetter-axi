//! Read a chart back from its plain text. `Meta` is used only to know where
//! the plot is and how values map into it.
#![allow(dead_code)]

use std::collections::HashSet;

use trend::canvas::Resolution;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::data::Table;
use trend::frame::{Frame, PlotMeta};
use trend::width::char_width;

/// xorshift64*: small, seeded, good enough to vary test cases.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn between(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }

    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

/// Whether the single values of a series say little about the ones beside them,
/// worked out here from the rule: 20 values or more, the usual step at least a
/// fortieth of `range`, that of all the series drawn with it, and the ranks of
/// the steps correlating at -0.25 or less each with the next.
pub fn noisy(values: &[f64], (low, high): (f64, f64)) -> bool {
    if values.len() < 20 {
        return false;
    }
    let steps: Vec<f64> = values.windows(2).map(|w| w[1] / 2.0 - w[0] / 2.0).collect();
    let mut sizes: Vec<f64> = steps.iter().map(|s| s.abs()).collect();
    sizes.sort_by(f64::total_cmp);
    if sizes[sizes.len() / 2] < (high / 2.0 - low / 2.0) / 40.0 {
        return false;
    }
    // A step's rank, equal steps sharing the middle one, about the middle.
    let ranks: Vec<f64> = steps
        .iter()
        .map(|s| {
            let under = steps.iter().filter(|&t| t < s).count();
            let equal = steps.iter().filter(|&t| t == s).count();
            under as f64 + (equal - 1) as f64 / 2.0 - (steps.len() - 1) as f64 / 2.0
        })
        .collect();
    let square: f64 = ranks.iter().map(|r| r * r).sum();
    let cross: f64 = ranks.windows(2).map(|w| w[0] * w[1]).sum();
    square > 0.0 && cross / square <= -0.25
}

/// The lowest and highest of some values.
pub fn range<'a>(values: impl IntoIterator<Item = &'a f64>) -> (f64, f64) {
    let start = (f64::INFINITY, f64::NEG_INFINITY);
    values.into_iter().fold(start, |r, &v| (r.0.min(v), r.1.max(v)))
}

pub fn table(csv: &str) -> Table {
    parse_str(csv, "test.csv").expect("test data parses")
}

/// Column 0 is x, every other column a series.
pub fn draw(csv: &str, options: &Options) -> Frame {
    let table = table(csv);
    let spec = LineSpec {
        x: 0,
        ys: (1..table.columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

/// A line as one entry per display column.
pub fn columns(line: &str) -> Vec<char> {
    let mut out = Vec::new();
    for c in line.chars() {
        match char_width(c) {
            0 => {}
            1 => out.push(c),
            _ => out.extend([c, '\0']),
        }
    }
    out
}

pub fn grid(plain: &str) -> Vec<Vec<char>> {
    plain.lines().map(columns).collect()
}

pub fn at(grid: &[Vec<char>], x: usize, y: usize) -> char {
    grid.get(y)
        .and_then(|r| r.get(x))
        .copied()
        .unwrap_or(' ')
}

pub const BOTH: [Resolution; 2] = [Resolution::Quadrant, Resolution::Braille];

/// The pixels one glyph lights, as `(dx, dy)`; none for any other character.
fn pixels(c: char, marks: Resolution) -> Vec<(usize, usize)> {
    match marks {
        // A stroke glyph is one mark for the whole cell.
        Resolution::Eighth => (c == '●' || FINE.contains(c) || STROKES.iter().any(|style| style.contains(&c)))
            .then_some((0, 0))
            .into_iter()
            .collect(),
        // Lines are never drawn on this grid.
        Resolution::Quadrant => Vec::new(),
        Resolution::Braille => {
            const BITS: [(u32, usize, usize); 8] = [
                (0x01, 0, 0),
                (0x02, 0, 1),
                (0x04, 0, 2),
                (0x40, 0, 3),
                (0x08, 1, 0),
                (0x10, 1, 1),
                (0x20, 1, 2),
                (0x80, 1, 3),
            ];
            let code = u32::from(c);
            if !(0x2800..0x2900).contains(&code) {
                return Vec::new();
            }
            BITS.iter()
                .filter(|b| (code - 0x2800) & b.0 != 0)
                .map(|b| (b.1, b.2))
                .collect()
        }
    }
}

/// The pieces of a fine stroke that have no arms.
pub const FINE: &str = "⎺⎻─⎼⎽▁╱╲";

/// Whether a chart's strokes are placed inside their rows.
pub fn is_fine(frame: &Frame) -> bool {
    let inside = |c: char| c != '─' && FINE.contains(c);
    let canvas = &frame.canvas;
    (0..canvas.height)
        .flat_map(|y| canvas.row(y))
        .any(|cell| cell.series.is_some() && inside(cell.ch))
}

/// Stroke glyphs by arms: left 1, right 2, up 4, down 8.
pub const STROKES: [[char; 16]; 4] = [
    [
        '─', '╴', '╶', '─', '╵', '╯', '╰', '┴', '╷', '╮', '╭', '┬', '│', '┤', '├', '┼',
    ],
    [
        '━', '╸', '╺', '━', '╹', '┛', '┗', '┻', '╻', '┓', '┏', '┳', '┃', '┫', '┣', '╋',
    ],
    [
        '═', '═', '═', '═', '║', '╝', '╚', '╩', '║', '╗', '╔', '╦', '║', '╣', '╠', '╬',
    ],
    [
        '┄', '╴', '╶', '┄', '╵', '╯', '╰', '┴', '╷', '╮', '╭', '┬', '┆', '┤', '├', '┼',
    ],
];

/// The lit `(pixel column, pixel row)` pairs inside the plot; for strokes,
/// the `(column, row)` of the cells drawn.
pub fn dots(grid: &[Vec<char>], plot: &PlotMeta) -> HashSet<(usize, usize)> {
    let marks = plot.y_scale.marks;
    let mut lit = HashSet::new();
    // From the top rule's row, which holds values on the top tick.
    for cy in 0..=plot.h {
        for cx in 0..plot.w {
            for (dx, dy) in pixels(at(grid, plot.x + cx, plot.y - 1 + cy), marks) {
                let rows = if marks == Resolution::Eighth {
                    1
                } else {
                    marks.rows()
                };
                lit.insert((cx * marks.columns() + dx, cy * rows + dy));
            }
        }
    }
    lit
}

/// `1,500`, `2.5k`, `1.2e-7`, `-$3k`, `40%`, correctly rounded.
pub fn parse_label(label: &str) -> Option<f64> {
    let s = label.replace([',', '$', '€', '£', '¥', '%'], "");
    let (body, exp) = match s.chars().last()? {
        'k' => (&s[..s.len() - 1], "e3"),
        'M' => (&s[..s.len() - 1], "e6"),
        'B' => (&s[..s.len() - 1], "e9"),
        'T' => (&s[..s.len() - 1], "e12"),
        _ => (&s[..], ""),
    };
    format!("{body}{exp}").parse().ok()
}

/// `(rows below the top rule, value)` for each y tick label in the text.
pub fn y_labels(grid: &[Vec<char>], plot: &PlotMeta) -> Vec<(usize, f64)> {
    let top = plot.y - 1;
    (0..=plot.h)
        .filter_map(|row| {
            let text: String = (0..plot.x).map(|x| at(grid, x, top + row)).collect();
            let text = text.trim();
            (!text.is_empty()).then(|| {
                let mut v = parse_label(text).unwrap_or_else(|| panic!("bad tick label {text:?}"));
                if let Some(p) = plot.y_scale.power {
                    // Exactly: the label is a mantissa of the shared power.
                    let mantissa = text.replace([',', '$', '€', '£', '¥', '%'], "");
                    v = format!("{mantissa}e{p}").parse().expect("mantissa");
                }
                (row, v)
            })
        })
        .collect()
}

/// `(position in cells from the plot's left, label)` for each x tick mark.
pub fn x_marks(grid: &[Vec<char>], plot: &PlotMeta) -> Vec<(f64, String)> {
    let row: &[char] = &grid[plot.axis_row];
    let marks: Vec<usize> = (0..row.len())
        .filter(|&i| row[i] == '▏' || row[i] == '│')
        .collect();
    marks
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let end = marks.get(k + 1).copied().unwrap_or(row.len());
            let label: String = row[i + 1..end].iter().filter(|&&c| c != '\0').collect();
            let offset = if row[i] == '│' { 0.5 } else { 0.0 };
            (
                i as f64 - plot.x as f64 + offset,
                label.trim_end().to_string(),
            )
        })
        .collect()
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for e in chars.by_ref() {
                if e == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
