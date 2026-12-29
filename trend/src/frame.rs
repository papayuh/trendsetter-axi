//! A finished chart: the cells, the scales used, and the three printed forms.

use crate::canvas::{Canvas, Cell, Role};
use crate::chart::heat::SHADES;
use crate::data::json;
use crate::scale::{PlacedTick, XScale, YScale};
use crate::theme::{rgb, Style, Theme, Tone};
use crate::width::str_width;

#[derive(Debug, Clone)]
pub struct SeriesMeta {
    pub name: String,
    /// xterm-256 index.
    pub color: u8,
}

/// Where one plot is on the canvas and how values map into it.
#[derive(Debug, Clone)]
pub struct PlotMeta {
    /// The dot area, in cells. The top rule is on row `y - 1`.
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub x_scale: XScale,
    pub y_scale: YScale,
    /// Tick positions; `cell` is relative to `x`.
    pub x_ticks: Vec<PlacedTick>,
    pub axis_row: usize,
    pub series: Vec<SeriesMeta>,
}

/// What a chart is drawn for, and what a frame is printed as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Surface {
    /// Characters only, or colour as foreground on the terminal's own ground.
    #[default]
    Plain,
    /// A painted card: every cell has a background colour.
    Colour,
}

/// A `--mark` as drawn.
#[derive(Debug, Clone)]
pub struct MarkMeta {
    /// The x value, as the axis writes it.
    pub x: String,
    /// The canvas column of its leader.
    pub column: usize,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub plots: Vec<PlotMeta>,
    pub notes: Vec<String>,
    /// One line per series, filled when stats were asked for.
    pub stats: Vec<String>,
    /// Ribbon cells with three or more owners, two of which had to be merged.
    pub merged_cells: usize,
    /// One for each `--mark`.
    pub marks: Vec<MarkMeta>,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub canvas: Canvas,
    pub theme: Theme,
    /// What the chart was laid out for.
    pub surface: Surface,
    pub meta: Meta,
}

/// Cells side by side that print alike.
pub(crate) struct Run {
    pub(crate) style: Style,
    pub(crate) under: bool,
    pub(crate) text: String,
}

impl Frame {
    /// End the subtitle with `zone` (or other words), before ` · live`; on a row of its own
    /// where the last one has no room, or where there is no subtitle.
    pub fn name_zone(&mut self, zone: &str) {
        const LIVE: &str = " · live";
        // The card of the colour surface is a margin of one cell.
        let margin = usize::from(self.surface == Surface::Colour);
        let canvas = &self.canvas;
        let subtitle = |y: &usize| *y < canvas.height && canvas.get(margin, *y).role == Role::Subtitle;
        let Some(row) = (margin + 1..).take_while(subtitle).last() else {
            self.zone_row(margin, margin + 1, zone);
            return;
        };
        let canvas = &mut self.canvas;
        let text: String = canvas.row(row)[margin..]
            .iter()
            .filter(|c| !c.continuation)
            .map(|c| format!("{}{}", c.ch, c.marks))
            .collect();
        let text = text.trim_end();
        let (text, live) = text.strip_suffix(LIVE).map_or((text, ""), |t| (t, LIVE));
        let named = format!("{text} · {zone}{live}");
        if margin + str_width(&named) <= canvas.width - margin {
            canvas.text(margin, row, &named, Role::Subtitle, None);
            return;
        }
        self.zone_row(margin, row + 1, zone);
    }

    /// One more line under the chart.
    pub fn end_note(&mut self, note: &str) {
        let margin = usize::from(self.surface == Surface::Colour);
        let width = self.canvas.width.saturating_sub(2 * margin);
        let rows = crate::chart::wrap_notes(&[note.to_string()], width);
        let y = self.canvas.height.saturating_sub(margin);
        for (i, row) in rows.iter().enumerate() {
            self.canvas.insert_row(y + i);
            self.canvas.text(margin, y + i, row, Role::Note, None);
        }
        self.meta.notes.push(note.to_string());
    }

    /// New row(s) at `y` that name the zone, wrapped inside the margins.
    fn zone_row(&mut self, margin: usize, y: usize, zone: &str) {
        let width = self.canvas.width.saturating_sub(2 * margin);
        let rows = crate::chart::wrap_notes(&[zone.to_string()], width);
        for (i, row) in rows.iter().enumerate() {
            self.canvas.insert_row(y + i);
            self.canvas.text(margin, y + i, row, Role::Subtitle, None);
        }
        let added = rows.len();
        for plot in &mut self.meta.plots {
            if plot.y >= y {
                plot.y += added;
                plot.axis_row += added;
            }
        }
    }

    pub(crate) fn visible(cell: &Cell, surface: Surface) -> Option<char> {
        let rule = matches!(cell.role, Role::Rule | Role::ZeroRule);
        // With colour, a heat cell's shade glyph gives way to its background.
        let shade = matches!(cell.role, Role::HeatCell(_)) && SHADES.contains(&cell.ch);
        // So does a full block on its own colour: ink and paint of one colour
        // are two tones in Apple Terminal, and the block leaves a stripe of
        // paint over every row. Paint alone is solid.
        let solid = cell.ch == '█' && matches!(cell.role, Role::Paint { fg, bg } if fg == bg);
        if (surface == Surface::Plain && rule && !cell.dash)
            || (surface == Surface::Colour && (shade || solid))
        {
            Some(' ')
        } else if let (Surface::Plain, Some(ch)) = (surface, cell.plain) {
            Some(ch)
        } else {
            Some(cell.ch)
        }
        .filter(|_| !cell.continuation)
    }

    /// The styled runs of one row. Trailing blanks are removed, unless they
    /// are painted card.
    pub(crate) fn runs(&self, row: usize, surface: Surface) -> Vec<Run> {
        let cells = self.canvas.row(row);
        let card = surface == Surface::Colour && self.surface == Surface::Colour;
        let end = if card {
            cells.len()
        } else {
            cells
                .iter()
                .rposition(|c| {
                    c.continuation
                        || (surface == Surface::Colour && matches!(c.role, Role::HeatCell(_)))
                        || Self::visible(c, surface).is_some_and(|ch| ch != ' ')
                })
                .map_or(0, |i| i + 1)
        };
        let mut runs: Vec<Run> = Vec::new();
        for cell in &cells[..end] {
            let Some(ch) = Self::visible(cell, surface) else {
                continue;
            };
            let mut style = self.theme.style(cell.role, cell.series);
            if card {
                style.bg = style.bg.or(Some(self.theme.tone(Tone::Ground)));
                if ch != ' ' {
                    style.fg = style.fg.or(Some(self.theme.tone(Tone::Title)));
                }
            }
            // A blank has no visible foreground: let it join the run before it
            // when the background is the same.
            if ch == ' ' {
                style = match runs.last() {
                    Some(run) if run.style.bg == style.bg && !run.under => run.style,
                    _ => Style {
                        bg: style.bg,
                        ..Style::default()
                    },
                };
            }
            let under = cell.under && ch != ' ';
            match runs.last_mut() {
                Some(run) if run.style == style && run.under == under => run.text.push(ch),
                _ => runs.push(Run { style, under, text: ch.to_string() }),
            }
            if let Some(run) = runs.last_mut() {
                run.text.push_str(&cell.marks);
            }
        }
        runs
    }

    /// Characters only, one line per row.
    pub fn to_plain(&self) -> String {
        let mut out = String::new();
        for row in 0..self.canvas.height {
            for run in self.runs(row, Surface::Plain) {
                out.push_str(&run.text);
            }
            out.push('\n');
        }
        out
    }

    /// With SGR 256-colour escapes; every line ends reset.
    pub fn to_ansi(&self) -> String {
        let mut out = String::new();
        for row in 0..self.canvas.height {
            for Run { style, under, text } in self.runs(row, Surface::Colour) {
                let mut codes = Vec::new();
                if style.bold {
                    codes.push("1".to_string());
                }
                if under {
                    codes.push("4".to_string());
                }
                if let Some(c) = style.fg {
                    codes.push(format!("38;5;{c}"));
                }
                if let Some(c) = style.bg {
                    codes.push(format!("48;5;{c}"));
                }
                if codes.is_empty() {
                    out.push_str(&text);
                } else {
                    out.push_str(&format!("\x1b[{}m{text}\x1b[0m", codes.join(";")));
                }
            }
            out.push('\n');
        }
        out
    }

    /// Styled runs as JSON, for the Claude Code mod. When stats were asked
    /// for they are under `"stats"`, so the output stays one JSON value.
    pub fn to_runs_json(&self) -> String {
        let hex = |index: u8| {
            let (r, g, b) = rgb(index);
            format!("\"#{r:02x}{g:02x}{b:02x}\"")
        };
        let lines: Vec<String> = (0..self.canvas.height)
            .map(|row| {
                let runs: Vec<String> = self
                    .runs(row, Surface::Colour)
                    .iter()
                    .map(|Run { style, under, text }| {
                        let mut run = format!("{{\"t\":{}", json::escape(text));
                        if let Some(c) = style.fg {
                            run.push_str(&format!(",\"fg\":{}", hex(c)));
                        }
                        if let Some(c) = style.bg {
                            run.push_str(&format!(",\"bg\":{}", hex(c)));
                        }
                        if style.bold {
                            run.push_str(",\"b\":true");
                        }
                        if *under {
                            run.push_str(",\"u\":true");
                        }
                        run.push('}');
                        run
                    })
                    .collect();
                format!("[{}]", runs.join(","))
            })
            .collect();
        let stats = if self.meta.stats.is_empty() {
            String::new()
        } else {
            let s: Vec<String> = self.meta.stats.iter().map(|s| json::escape(s)).collect();
            format!(",\"stats\":[{}]", s.join(","))
        };
        let marks = if self.meta.marks.is_empty() {
            String::new()
        } else {
            let m: Vec<String> = self
                .meta
                .marks
                .iter()
                .map(|m| {
                    format!(
                        "{{\"x\":{},\"column\":{},\"label\":{}}}",
                        json::escape(&m.x),
                        m.column,
                        json::escape(&m.label)
                    )
                })
                .collect();
            format!(",\"marks\":[{}]", m.join(","))
        };
        format!(
            "{{\"width\":{},\"height\":{},\"lines\":[{}]{stats}{marks}}}\n",
            self.canvas.width,
            lines.len(),
            lines.join(",")
        )
    }
}

/// One character in, one character out: plain ASCII only, same width.
pub fn ascii(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        // ×10 followed by superscript digits -> x1e<digits>
        if chars[i] == '×' && chars.get(i + 1) == Some(&'1') && chars.get(i + 2) == Some(&'0') {
            let mut exp = String::new();
            let mut j = i + 3;
            while let Some(&d) = chars.get(j) {
                match super_digit(d) {
                    Some(a) => { exp.push(a); j += 1; }
                    None => break,
                }
            }
            if !exp.is_empty() {
                out.push_str("x1e");
                out.push_str(&exp);
                i = j;
                continue;
            }
        }
        out.push(match chars[i] {
            '▁' | '▂' | '▎' | '▏' => '.',
            '▔' => '\'',
            '\u{2580}'..='\u{259f}' => '#',
            '\u{2801}'..='\u{28ff}' => '*',
            '\u{2800}' => ' ',
            '─' | '━' | '╌' | '╍' | '┄' | '┈' | '⎺' | '⎻' | '⎼' | '⎽' => '-',
            '│' | '┃' | '┆' | '┊' => '|',
            '\u{2500}'..='\u{257f}' => '+',
            '·' | '•' => '.',
            '−' | '–' | '—' => '-',
            '…' => '~',
            '\u{00a0}' | '\u{202f}' => ' ',
            '×' => 'x',
            'µ' | 'μ' => 'u',
            c if super_digit(c).is_some() => super_digit(c).unwrap(),
            c if !c.is_alphanumeric() && !c.is_ascii() => '*',
            c => c,
        });
        i += 1;
    }
    out
}

fn super_digit(c: char) -> Option<char> {
    match c {
        '⁻' => Some('-'),
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        _ => None,
    }
}
