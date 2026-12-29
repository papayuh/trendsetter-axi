//! What the kinds with one row per name share: the column of names, columns of
//! numbers, and the header and notes around the rows.

use super::{draw_summary, wrap_notes, Options};
use crate::canvas::{Canvas, Role};
use crate::frame::{Frame, Meta, Surface};
use crate::width::{char_width, str_width, truncate};

/// Names no longer than this never take room from the marks.
const NAME_CELLS: usize = 28;
const LEAST_NAME: usize = 4;
/// Beyond this many rows a long name is cut, not wrapped.
const WRAP_ROWS: usize = 16;

/// The names as drawn, right-aligned in `cells` columns.
#[derive(Debug, Clone)]
pub(super) struct Names {
    pub cells: usize,
    /// One or two lines each.
    pub lines: Vec<Vec<String>>,
}

impl Names {
    /// The rows name `i` takes.
    pub fn rows(&self, i: usize) -> usize {
        self.lines[i].len()
    }

    /// The name as drawn, its lines joined.
    pub fn shown(&self, i: usize) -> String {
        self.lines[i].join(" ")
    }

    pub fn draw(&self, canvas: &mut Canvas, i: usize, x: usize, row: usize) {
        for (k, line) in self.lines[i].iter().enumerate() {
            let at = x + self.cells.saturating_sub(str_width(line));
            // A second line is quieter, so that rows are told apart.
            let role = if k == 0 { Role::Empty } else { Role::Subtitle };
            canvas.text(at, row + k, line, role, None);
        }
    }
}

/// The longest start of `s` within `cells` columns that ends at a good place
/// to break, and what is left. `None` when there is no such place.
fn break_at(s: &str, cells: usize) -> Option<(String, String)> {
    let mut used = 0;
    let mut cut = None;
    for (i, c) in s.char_indices() {
        // A blank may fall off the end of the line.
        if c == ' ' && used <= cells {
            cut = Some(i);
        }
        used += char_width(c);
        if used > cells {
            break;
        }
        if matches!(c, '/' | '-' | '_' | ',' | ';' | ':' | '.') {
            cut = Some(i + c.len_utf8());
        }
    }
    let (head, tail) = s.split_at(cut?);
    let (head, tail) = (head.trim_end(), tail.trim_start());
    // A stub on the first line reads as a name of its own.
    let enough = str_width(head) * 3 >= cells;
    (enough && !tail.is_empty()).then(|| (head.to_string(), tail.to_string()))
}

/// The start and the end of a name around an ellipsis, for names that only
/// differ at their ends.
fn cut_middle(s: &str, cells: usize) -> String {
    if str_width(s) <= cells || cells < 5 {
        return truncate(s, cells);
    }
    let tail_cells = (cells - 1) / 2;
    let mut tail: Vec<char> = Vec::new();
    let mut used = 0;
    for c in s.chars().rev() {
        if used + char_width(c) > tail_cells {
            break;
        }
        used += char_width(c);
        tail.push(c);
    }
    let head = truncate(s, cells - used);
    let tail: String = tail.iter().rev().collect();
    format!("{head}{tail}")
}

/// Cut names to `cells`, keeping any two that differ apart where it can.
fn cut(names: &[String], cells: usize) -> Vec<String> {
    let cut: Vec<String> = names.iter().map(|n| truncate(n, cells)).collect();
    let mut seen = std::collections::HashSet::new();
    if cut.iter().all(|n| seen.insert(n.as_str())) {
        cut
    } else {
        names.iter().map(|n| cut_middle(n, cells)).collect()
    }
}

/// Fit names beside marks that need `rest` of `width` columns. Long names
/// first take up to half the width, then a second line if `wrap`, and only
/// then are cut.
pub(super) fn names(names: &[String], width: usize, rest: usize, wrap: bool) -> Names {
    let one_line = |cells: usize| Names {
        cells,
        lines: cut(names, cells).into_iter().map(|n| vec![n]).collect(),
    };
    let longest = names.iter().map(|n| str_width(n)).max().unwrap_or(0);
    let room = width.saturating_sub(rest).max(LEAST_NAME);
    let usual = longest.min(NAME_CELLS).min(width * 2 / 5).min(room);
    if longest <= usual {
        return one_line(usual);
    }
    let most = longest.min(width / 2).min(room).max(usual);
    if longest <= most {
        return one_line(most);
    }
    if wrap && names.len() <= WRAP_ROWS {
        for cells in usual..=most {
            let lines: Option<Vec<Vec<String>>> = names
                .iter()
                .map(|n| {
                    if str_width(n) <= cells {
                        return Some(vec![n.clone()]);
                    }
                    let (head, tail) = break_at(n, cells)?;
                    (str_width(&tail) <= cells).then(|| vec![head, tail])
                })
                .collect();
            if let Some(lines) = lines {
                let cells = lines.iter().flatten().map(|l| str_width(l)).max().unwrap_or(cells);
                return Names { cells, lines };
            }
        }
    }
    one_line(most)
}

/// Keep the usual short labels unless two become the same when drawn.
/// Numbering all labels in that case keeps the key distinct from real names.
pub(super) fn panel_labels(
    names: &[String], cells: usize, opts: &Options, notes: &mut Vec<String>,
) -> Vec<String> {
    let short: Vec<_> = names.iter().map(|name| truncate(name, cells)).collect();
    let mut seen = std::collections::HashSet::new();
    if short.iter().all(|name| seen.insert(if opts.ascii { crate::frame::ascii(name) } else { name.clone() })) {
        return short;
    }
    names.iter().enumerate().map(|(i, name)| {
        let label = format!("[{}]", i + 1);
        notes.push(format!("{label} = {}", key_name(name, opts.width, opts.ascii)));
        label
    }).collect()
}

/// A key keeps even a long unbroken word: `\` at a break continues the word.
/// With `ascii`, letters it would lose are written as escapes.
pub(super) fn key_name(name: &str, width: usize, ascii: bool) -> String {
    let lost = |s: &str| ascii && crate::frame::ascii(s) != s;
    if str_width(name) <= width && !lost(name) && !name.contains(['\\', '\t', '\n', '\r']) {
        return name.to_string();
    }
    let mut out = String::new();
    let mut run = 0;
    for ch in name.chars() {
        let plain = ch.to_string();
        let text = if ch == '\\' || ch.is_control() || lost(&plain) {
            ch.escape_default().to_string()
        } else {
            plain
        };
        if text == " " {
            run = 0;
        } else {
            let cells = str_width(&text);
            if run + cells > width.saturating_sub(1).max(10) {
                out.push_str("\\ ");
                run = 0;
            }
            run += cells;
        }
        out.push_str(&text);
    }
    out
}

/// The lines header parts or notes take.
pub(super) fn lines(parts: &[String], width: usize) -> usize {
    wrap_notes(parts, width).len()
}

/// Title, subtitle, sentence, a blank, then the rows, a blank and the notes.
pub(super) struct Page {
    pub canvas: Canvas,
    /// The first row under the header.
    pub top: usize,
}

/// The longest label of a mark over a column.
pub(super) const MARK_CELLS: usize = 32;

pub(super) fn page(
    title: &str,
    subtitle: &[String],
    summary: &[String],
    rows: usize,
    notes: &[String],
    width: usize,
) -> Page {
    let subtitle = wrap_notes(subtitle, width);
    let notes = wrap_notes(notes, width);
    let top = 1 + subtitle.len() + summary.len() + 1;
    let after = top + rows;
    let below = if notes.is_empty() { 0 } else { 1 + notes.len() };
    let mut canvas = Canvas::new(width, after + below);
    canvas.text(0, 0, &truncate(title, width), Role::Title, None);
    for (i, line) in subtitle.iter().enumerate() {
        canvas.text(0, 1 + i, line, Role::Subtitle, None);
    }
    draw_summary(&mut canvas, summary, 1 + subtitle.len());
    for (i, line) in notes.iter().enumerate() {
        canvas.text(0, after + 1 + i, line, Role::Note, None);
    }
    Page { canvas, top }
}

/// The finished chart, before its card.
pub(super) fn frame(canvas: Canvas, notes: Vec<String>, stats: Vec<String>, opts: &Options) -> Frame {
    Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta: Meta {
            notes,
            stats,
            ..Meta::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(list: &[&str], width: usize, rest: usize, wrap: bool) -> Names {
        let list: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        names(&list, width, rest, wrap)
    }

    #[test]
    fn long_names_widen_then_wrap_then_cut() {
        assert_eq!(fit(&["a", "bcd"], 80, 10, true).cells, 3);
        let wide = "x".repeat(36);
        assert_eq!(fit(&[&wide], 80, 10, true).lines, [[wide.clone()]]);
        let error = "ConnectionResetError: upstream closed the socket before headers";
        let got = fit(&[error, "KeyError"], 72, 16, true);
        assert_eq!(got.lines[0].len(), 2, "{got:?}");
        assert_eq!(got.shown(0), error);
        assert!(got.cells <= 36);
        let got = fit(&[error, "KeyError"], 72, 16, false);
        assert_eq!(got.lines[0], [truncate(error, 36)]);
    }

    #[test]
    fn names_that_differ_at_the_end_stay_apart() {
        let a = format!("{}/users", "svc".repeat(20));
        let b = format!("{}/orders", "svc".repeat(20));
        let got = fit(&[&a, &b], 80, 10, false);
        assert!(got.lines[0][0].ends_with("/users"), "{got:?}");
        assert!(got.lines[1][0].ends_with("/orders"), "{got:?}");
        assert!(got.lines.iter().all(|l| str_width(&l[0]) <= got.cells));
    }
}
