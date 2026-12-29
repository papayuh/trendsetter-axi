//! What `trend explore` puts on the screen: the chart with the cross on it, a
//! list over it, and the lines under it.

use std::io::Write;

use super::menu::Menu;
use super::rows::{self, moment, short, Cond};
use super::term::Terminal;
use super::{App, Ask, Mode, Picked, View, NO_READOUT};

use crate::data::Value;
use crate::frame::ascii;
use crate::num::group_thousands;
use crate::under::Spot;
use crate::theme::{rgb, Style, Theme, Tone};
use crate::width::{char_width, is_combining, str_width, truncate};

/// The grounds of the cross, of a picked range and of a list, by theme.
pub(super) struct Inks {
    pub(super) cross: u8,
    pub(super) picked: u8,
    /// The cross where it runs through a picked range.
    pub(super) both: u8,
    list: u8,
    /// The line of a list that is chosen: ground and ink.
    line: (u8, u8),
}

pub(super) fn inks(theme: Theme) -> Inks {
    match theme.light() {
        false => Inks { cross: 239, picked: 240, both: 243, list: 237, line: (214, 234) },
        true => Inks { cross: 252, picked: 250, both: 248, list: 253, line: (67, 255) },
    }
}

/// One cell of the screen.
#[derive(Clone, PartialEq, Default)]
struct Cell {
    /// Empty behind a wide character.
    text: String,
    style: Style,
    under: bool,
    reverse: bool,
}

type Line = Vec<Cell>;

/// Text as cells, cut at `width`.
fn cells(text: &str, style: Style, width: usize) -> Line {
    let mut out: Line = Vec::new();
    for c in text.chars() {
        if is_combining(c) {
            if let Some(cell) = out.iter_mut().rev().find(|c| !c.text.is_empty()) {
                cell.text.push(c);
            }
            continue;
        }
        let w = char_width(c);
        if w == 0 || c.is_control() {
            continue;
        }
        if out.len() + w > width {
            break;
        }
        out.push(Cell { text: c.to_string(), style, ..Cell::default() });
        if w == 2 {
            out.push(Cell { style, ..Cell::default() });
        }
    }
    out
}

fn codes(cell: &Cell, colour: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    if cell.reverse {
        out.push("7".to_string());
    }
    if colour {
        out.extend(cell.style.bold.then(|| "1".to_string()));
        out.extend(cell.under.then(|| "4".to_string()));
        out.extend(cell.style.fg.map(|c| format!("38;5;{c}")));
        out.extend(cell.style.bg.map(|c| format!("48;5;{c}")));
    }
    out.join(";")
}

fn written(line: &Line, colour: bool, plain: bool) -> String {
    let mut out = String::new();
    let mut last = String::new();
    for cell in line {
        let now = codes(cell, colour);
        if now != last {
            out.push_str("\x1b[0m");
            if !now.is_empty() {
                out.push_str(&format!("\x1b[{now}m"));
            }
            last = now;
        }
        match plain {
            true => out.push_str(&ascii(&cell.text)),
            false => out.push_str(&cell.text),
        }
    }
    if !last.is_empty() {
        out.push_str("\x1b[0m");
    }
    out
}

/// The cells of the chart, as wide as the canvas.
fn chart(view: &View, colour: bool) -> Vec<Line> {
    let frame = &view.drawn.frame;
    (0..frame.canvas.height)
        .map(|row| {
            let mut line: Line = Vec::new();
            for run in frame.runs(row, if colour { frame.surface } else { Default::default() }) {
                let from = line.len();
                line.extend(cells(&run.text, run.style, usize::MAX));
                line[from..].iter_mut().for_each(|c| c.under = run.under);
            }
            line.resize(frame.canvas.width.max(line.len()), Cell { text: " ".to_string(), ..Cell::default() });
            line
        })
        .collect()
}

/// Black or white, whichever is read on a colour.
fn on(bg: u8) -> u8 {
    let (r, g, b) = rgb(bg);
    if 3 * u32::from(r) + 6 * u32::from(g) + u32::from(b) > 1280 { 16 } else { 231 }
}

/// Where a chart stands on the canvas of a range: its rows and columns.
fn held(view: &View, picked: &Picked) -> Option<((usize, usize), (usize, usize))> {
    let canvas = &view.drawn.frame.canvas;
    let area = canvas.areas.iter().find(|a| a.at(picked.from.0, picked.from.1).is_some())?;
    // A direction that has no meaning is picked whole.
    let same = |a: (usize, usize), b: (usize, usize)| {
        let spans = |at: (usize, usize)| area.at(at.0, at.1).map(|s| s.spans);
        spans(a) == spans(b)
    };
    let (left, right) = (area.x, area.x + area.w - 1);
    let (top, low) = (area.y, area.y + area.h - 1);
    let (from, to) = (picked.from, picked.to);
    let across = same((left, from.1), (right, from.1)) && area.w > 1;
    let up = same((from.0, top), (from.0, low)) && area.h > 1;
    let xs = if across { (left, right) } else { (from.0.min(to.0), from.0.max(to.0)) };
    let ys = if up { (top, low) } else { (from.1.min(to.1), from.1.max(to.1)) };
    Some((xs, ys))
}

/// The lines of the screen, from the top.
pub fn lines(app: &App) -> Vec<String> {
    let (width, height) = app.size;
    if width < super::LEAST.0 || height < super::LEAST.1 {
        let said = format!("this needs {} columns and {} rows; q leaves", super::LEAST.0, super::LEAST.1);
        return vec![truncate(&said, width)];
    }
    if matches!(app.mode, Mode::Columns) {
        return super::columns::lines(app);
    }
    let Some(view) = &app.view else {
        if let Mode::Menu(menu) = &app.mode {
            let mut lines: Vec<_> = menu_lines(menu, Theme::Ember, height, width).iter().map(|line| written(line, true, false)).collect();
            lines.push(truncate(menu.keys, width));
            return lines;
        }
        return vec!["drawing …".to_string()];
    };
    let colour = matches!(view.drawn.format, super::super::Format::Ansi);
    let plain = view.args.ascii;
    let theme = view.drawn.frame.theme;
    let ink = inks(theme);
    let mut all = chart(view, colour);

    let areas = &view.drawn.frame.canvas.areas;
    // Bars and columns are paint: only the ground between them changes, or a
    // range would hide what is picked.
    let grounds = [None, Some(theme.tone(Tone::Ground)), Some(theme.tone(Tone::Panel))];
    // On paint that fills its cell a mark stands in ink that shows there.
    let mark = |cell: &mut Cell, mark: &str| {
        let Some(bg) = cell.style.bg.filter(|_| cell.text.trim().is_empty() || cell.style.fg == cell.style.bg) else { return };
        cell.text = mark.to_string();
        cell.style.fg = Some(on(bg));
    };
    if let Some(picked) = &app.picked {
        let area = areas.iter().find(|a| a.covers(picked.from.0, picked.from.1));
        let exact = area.filter(|a| a.under.is_exact());
        let touched = exact.map(|a| rows::touched(a, picked.from, picked.to));
        let tiled = area.is_some_and(|a| a.under.is_tiled());
        let run = area.filter(|a| a.under.is_run());
        let place = match run.or(exact) {
            Some(a) => Some(((a.x, a.x + a.w - 1), (a.y, a.y + a.h - 1))),
            None => held(view, picked),
        };
        let within = |x: usize, y: usize| match (exact, &touched) {
            // Whole things are picked, not the part of them in the rectangle.
            (Some(a), Some(touched)) => a.hit(x, y).is_some_and(|hit| touched.contains(&hit)),
            _ => run.is_none_or(|a| a.at(x, y).is_some_and(|s| rows::covers(&picked.conds, &s.spans))),
        };
        if let Some((xs, ys)) = place {
            for (y, line) in all.iter_mut().enumerate().take(ys.1 + 1).skip(ys.0) {
                for (x, cell) in line.iter_mut().enumerate().take(xs.1 + 1).skip(xs.0) {
                    match colour {
                        _ if !within(x, y) => {}
                        true if grounds.contains(&cell.style.bg) => cell.style.bg = Some(ink.picked),
                        true if tiled => mark(cell, "·"),
                        true => {}
                        false => cell.reverse = true,
                    }
                }
            }
        }
    }
    let (cx, cy) = app.cursor;
    if let Some(area) = areas.iter().find(|a| a.covers(cx, cy)) {
        let ground = |cell: &mut Cell| {
            if colour && grounds.contains(&cell.style.bg) {
                cell.style.bg = Some(ink.cross);
            } else if colour && cell.style.bg == Some(ink.picked) {
                cell.style.bg = Some(ink.both);
            }
        };
        // A day is one place: lines through it would cross names and other months.
        if !area.under.is_run() {
            for line in all.iter_mut().skip(area.y).take(area.h) {
                line.get_mut(cx).map(ground);
            }
            for cell in all[cy].iter_mut().skip(area.x).take(area.w) {
                ground(cell);
            }
        }
        if let Some(cell) = all[cy].get_mut(cx) {
            if colour && area.under.is_tiled() && !grounds.contains(&cell.style.bg) {
                cell.text = " ".to_string();
                mark(cell, "+");
            }
            cell.reverse = true;
            if cell.text.trim().is_empty() {
                cell.text = "+".to_string();
                cell.style.fg = Some(theme.tone(Tone::Title));
            }
        }
    }

    let rows = app.rows();
    let mut out: Vec<Line> = all.into_iter().skip(app.offset).take(rows).collect();
    out.resize(rows, Line::new());
    let list = |lines: Vec<Line>, out: &mut Vec<Line>| {
        let wide = lines.iter().map(Vec::len).max().unwrap_or(0).min(width);
        let left = (width - wide) / 2;
        let top = rows.saturating_sub(lines.len()) / 3;
        for (at, mut line) in lines.into_iter().enumerate().take(rows) {
            let ground = Style { bg: Some(ink.list), ..Style::default() };
            line.resize(wide, Cell { text: " ".to_string(), style: ground, ..Cell::default() });
            let under = &mut out[top + at];
            if under.len() < left + wide {
                under.resize(left + wide, Cell { text: " ".to_string(), ..Cell::default() });
            }
            // Half a wide character left beside the list would shift the line.
            if under[left].text.is_empty() && left > 0 {
                under[left - 1].text = " ".to_string();
            }
            if under.get(left + wide).is_some_and(|c| c.text.is_empty()) {
                under[left + wide].text = " ".to_string();
            }
            under.splice(left..left + wide, line);
        }
    };
    match &app.mode {
        Mode::Menu(menu) => list(menu_lines(menu, theme, rows, width), &mut out),
        Mode::Help => list(help_lines(theme, width), &mut out),
        _ => {}
    }

    let text = Style { fg: Some(theme.tone(Tone::Text)), ..Style::default() };
    let bright = Style { fg: Some(theme.tone(Tone::Summary)), ..Style::default() };
    // On the terminal's own ground, whose colour is not known, plain ink.
    let _ = bright;
    let strong = Style { bold: true, ..Style::default() };
    out.push(cells(&readout(app, view, width), strong, width));
    let second = match (&app.mode, &app.message, &app.picked) {
        (Mode::Ask { what, text }, message, _) => {
            let asked = match what {
                Ask::Condition(i) => {
                    let name = app.base.columns[*i].name.replace(char::is_control, " ");
                    format!("keep rows where {name} (>5, <=20, 5..20, !=5): {text}▏")
                }
                Ask::File => format!("write the picked rows to: {text}▏"),
                Ask::Over(path) => format!("{path} is there already. Write over it? y or n"),
            };
            match message {
                Some(m) => format!("{asked}  {m}"),
                None => asked,
            }
        }
        (_, Some(message), _) => message.clone(),
        (_, None, Some(picked)) => picked_said(view, picked),
        (_, None, None) => super::command::line(&app.good),
    };
    let wrapped = wrap_detail(&second, width);
    for i in 0..super::FOOT - 2 {
        let line = wrapped.get(i).map_or("", String::as_str);
        let line = if i == super::FOOT - 3 && wrapped.len() > super::FOOT - 2 {
            truncate(&format!("{line}…"), width)
        } else {
            line.to_string()
        };
        out.push(cells(&line, Style::default(), width));
    }
    let keys = match &app.mode {
        Mode::Menu(menu) => menu.keys,
        Mode::Ask { .. } => "enter done · esc leave it",
        Mode::Help => "any key closes this",
        Mode::Chart if app.waiting => "drawing …",
        Mode::Chart if app.picked.as_ref().is_some_and(|p| p.conds.is_empty()) => "w write these rows · esc let go · ? help · q leave",
        Mode::Chart if app.picked.is_some() => "enter zoom to these · w write them · esc let go · ? help · q leave",
        Mode::Chart => KEYS.iter().copied().find(|k| str_width(k) <= width).unwrap_or("? help · q leave"),
        Mode::Columns => unreachable!(),
    };
    out.push(cells(keys, text, width));
    out.iter().map(|l| written(l, colour, plain)).collect()
}

const KEYS: [&str; 3] = [
    "Tab columns/compare · + - zoom · space pick · k kind · g group · f filter · u undo · c copy · p PNG · ? help · q leave",
    "Tab columns · + - zoom · k kind · g group · f filter · u undo · c copy · q leave",
    "Tab columns · c copy · ? help · q leave",
];

fn menu_lines(menu: &Menu, theme: Theme, rows: usize, width: usize) -> Vec<Line> {
    let ink = inks(theme);
    let ground = |fg: Tone| Style { fg: Some(theme.tone(fg)), bg: Some(ink.list), bold: false };
    let left = menu.left();
    let room = rows.saturating_sub(4).max(1);
    let from = menu.at.saturating_sub(room / 2).min(left.len().saturating_sub(room));
    let shown = &left[from..(from + room).min(left.len())];
    let hint = left.iter().map(|i| str_width(&i.hint)).max().unwrap_or(0);
    let most = width.saturating_sub(hint + 10).max(12);
    let text = left.iter().map(|i| str_width(&i.text)).max().unwrap_or(0).clamp(12, most);
    let wide = (text + hint + 8).max(str_width(&menu.title) + 4).min(width);
    let mut title = ground(Tone::Title);
    title.bold = true;
    let mut out = vec![cells(&format!("  {}", menu.title), title, wide)];
    if !menu.typed.is_empty() {
        out.push(cells(&format!("  search: {}▏", menu.typed), ground(Tone::Summary), wide));
    }
    for (i, item) in shown.iter().enumerate() {
        let on = from + i == menu.at;
        let mark = if item.on { "●" } else { " " };
        let name = truncate(&item.text, text);
        let pad = " ".repeat(text - str_width(&name));
        let start = format!("{}{mark} {name}{pad}  ", if on { "› " } else { "  " });
        let fill = " ".repeat(hint - str_width(&item.hint));
        let (a, b) = match on {
            true => {
                let s = Style { fg: Some(ink.line.1), bg: Some(ink.line.0), bold: true };
                (s, s)
            }
            false => (ground(Tone::Summary), ground(Tone::Text)),
        };
        let mut line = cells(&start, a, wide);
        line.extend(cells(&format!("{fill}{}  ", item.hint), b, wide.saturating_sub(line.len())));
        line.resize(wide, Cell { text: " ".to_string(), style: a, ..Cell::default() });
        out.push(line);
    }
    if left.len() > shown.len() {
        let said = format!("  {} of {}", menu.at + 1, group_thousands(&left.len().to_string()));
        out.push(cells(&said, ground(Tone::Text), wide));
    } else if left.is_empty() {
        out.push(cells("  nothing like that", ground(Tone::Text), wide));
    }
    out
}

fn help_lines(theme: Theme, width: usize) -> Vec<Line> {
    let ink = inks(theme);
    let style = Style { fg: Some(theme.tone(Tone::Summary)), bg: Some(ink.list), bold: false };
    let from = super::HELP.find("  arrows").unwrap_or(0);
    super::HELP[from..].lines().map(|l| cells(&format!("{l}  "), style, width)).collect()
}

/// Break a command or summary without changing what the clipboard receives.
fn wrap_detail(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for c in text.chars() {
        let cols = char_width(c);
        if c == '\n' || (used + cols > width && !line.is_empty()) {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        if c != '\n' {
            line.push(c);
            used += cols;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// `latency_ms 12 to 40`, for every condition. A time, and a number that all
/// `rows` share, is said as the rows have it, not as the edges of the cell.
fn conds_said(view: &View, conds: &[Cond], rows: &[usize]) -> String {
    let one = |cond: &Cond| {
        let column = &view.table.columns[cond.column()];
        let name = column.name.replace(char::is_control, " ");
        match cond {
            Cond::Between { from, to, .. } => {
                let naive = column.kind != crate::data::Kind::Time || !column.values.iter().any(|v| matches!(v, Value::Time { naive: false, .. }));
                let say = |v: f64| match column.kind {
                    crate::data::Kind::Time => moment((v / 1000.0).round() * 1000.0, naive, &view.zone),
                    _ => short(v),
                };
                let of = rows.iter().filter_map(|&r| rows::number(&column.values[r]));
                let ends = of.fold((f64::INFINITY, f64::NEG_INFINITY), |e, v| (e.0.min(v), e.1.max(v)));
                match () {
                    _ if ends.0 == ends.1 => format!("{name} {}", rows::cell(&view.table, cond.column(), rows[0], &view.zone)),
                    _ if column.kind == crate::data::Kind::Time && !rows.is_empty() => {
                        format!("{name} {} to {}", say(ends.0), say(ends.1))
                    }
                    _ => format!("{name} {} to {}", say(*from), say(*to)),
                }
            }
            Cond::Names { names, .. } => {
                let mut all: Vec<&str> = names.iter().map(String::as_str).collect();
                all.sort_unstable();
                match all.len() {
                    0..=3 => all.join(", "),
                    n => format!("{n} of {name}"),
                }
            }
        }
    };
    conds.iter().map(one).collect::<Vec<_>>().join(" · ")
}

/// The columns whose values the chart shows, else those worth a word.
fn told(view: &View) -> Vec<usize> {
    let known = |i: &usize| *i < view.table.columns.len();
    view.drawn.ys.iter().copied().filter(known).collect()
}

/// What lies under the cross: the one row, or what several come to.
fn readout(app: &App, view: &View, width: usize) -> String {
    let (x, y) = app.cursor;
    let canvas = &view.drawn.frame.canvas;
    if view.drawn.kind == "surface" {
        return "left and right turn it; its exact heights stand under it with --stats".to_string();
    }
    if !view.drawn.own || canvas.areas.is_empty() {
        return NO_READOUT.to_string();
    }
    let spot = canvas.areas.iter().find(|a| a.covers(x, y)).and_then(|a| a.at(x, y));
    let Some(spot) = spot else {
        return String::new();
    };
    let conds = rows::between(canvas, (x, y), (x, y));
    let rows = rows::tallied(canvas, (x, y), (x, y)).unwrap_or_else(|| rows::matching(&view.table, &conds));
    truncate(&read(view, app.base.columns.len(), &spot, &conds, &rows), width)
}

/// What a chart says of a spot and the rows it stands for; `columns` is how
/// many the file has.
pub(super) fn read(view: &View, columns: usize, spot: &Spot, conds: &[Cond], rows: &[usize]) -> String {
    if conds.is_empty() {
        return match rows.len() {
            0 => spot.said.clone(),
            n => format!("{} · {}", spot.said, rows::rows_said(n)),
        };
    }
    let place = conds_said(view, conds, rows);
    let said = if spot.said.is_empty() { String::new() } else { format!(": {}", spot.said) };
    let cell = |column: usize, row: usize| {
        let name = view.table.columns[column].name.replace(char::is_control, " ");
        format!("{name} {}", rows::cell(&view.table, column, row, &view.zone))
    };
    match rows[..] {
        [] => format!("{place}{said} · no rows"),
        [row] => {
            // The chart's own columns first, then the rest of the row.
            let mut order: Vec<usize> = conds.iter().map(Cond::column).collect();
            order.extend(told(view));
            order.extend(view.drawn.by);
            order.extend(0..columns);
            let mut seen = Vec::new();
            order.retain(|c| !seen.contains(c) && { seen.push(*c); true });
            let all: Vec<String> = order.iter().map(|&c| cell(c, row)).collect();
            all.join(" · ")
        }
        _ => {
            let ys = told(view);
            let mut parts = vec![format!("{place}{said}")];
            // A few rows that are a series each say each value.
            let group = |by: usize| rows.iter().map(|&r| view.table.columns[by].label(r)).collect::<std::collections::HashSet<_>>();
            let by = view.drawn.by.filter(|&by| {
                rows.len() <= 8 && ys.len() == 1 && group(by).len() == rows.len()
            });
            match by {
                Some(by) => parts.extend(rows.iter().map(|&r| {
                    let of = rows::cell(&view.table, by, r, &view.zone);
                    format!("{of} {}", rows::cell(&view.table, ys[0], r, &view.zone))
                })),
                None => {
                    parts.push(rows::rows_said(rows.len()));
                    for &y in ys.iter().take(3) {
                        let axis = conds.iter().any(|c| c.column() == y);
                        if let Some(s) = rows::sums(&view.table, y, rows).filter(|_| !axis) {
                            let name = view.table.columns[y].name.replace(char::is_control, " ");
                            let (a, b) = (short(s.min), short(s.max));
                            parts.push(format!("{name} {a} to {b}, mean {}", short(s.mean)));
                        }
                    }
                }
            }
            parts.join(" · ")
        }
    }
}

/// The columns a picked range is summed up by.
pub(super) fn summed(view: &View, conds: &[Cond]) -> Vec<usize> {
    // A chart that knows its rows knows what to sum up too.
    if let Some(area) = view.drawn.frame.canvas.areas.iter().find(|a| a.under.is_exact()) {
        return area.under.values().to_vec();
    }
    let mut ys = told(view);
    if ys.is_empty() {
        // The histogram of a column nobody named: its x is its value.
        let number = |c: &&Cond| matches!(c, Cond::Between { .. });
        ys.extend(conds.iter().filter(number).map(Cond::column));
        ys.retain(|&c| view.table.columns[c].kind == crate::data::Kind::Number);
    }
    ys
}

/// Count, mean, median and spread of what was picked.
fn picked_said(view: &View, picked: &Picked) -> String {
    let mut out = format!("picked {}", rows::rows_said(picked.rows.len()));
    let mut ys = summed(view, &picked.conds);
    if view.drawn.kind == "scatter" {
        if let Some(x) = view.drawn.x.filter(|x| !ys.contains(x)) {
            ys.insert(0, x);
        }
        if let Some(by) = view.drawn.by {
            let mut groups = std::collections::HashMap::<String, usize>::new();
            for &row in &picked.rows {
                let label = view.table.columns[by].label(row).unwrap_or_else(|| "(missing)".to_string());
                *groups.entry(label.replace(char::is_control, " ")).or_default() += 1;
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_unstable_by(|(a, n), (b, m)| m.cmp(n).then_with(|| a.cmp(b)));
            for (label, n) in groups.iter().take(4) {
                out.push_str(&format!(" · {label}: {n}"));
            }
            if groups.len() > 4 {
                out.push_str(&format!(" · +{} groups", groups.len() - 4));
            }
        }
    }
    for &y in ys.iter().take(3) {
        let Some(s) = rows::sums(&view.table, y, &picked.rows) else { continue };
        let name = view.table.columns[y].name.replace(char::is_control, " ");
        let missing = match picked.rows.len() - s.count {
            0 => String::new(),
            _ => format!(" ({} with a value)", group_thousands(&s.count.to_string())),
        };
        let sd = s.sd.map_or(String::new(), |v| format!(", sd {}", short(v)));
        let one = format!(
            " · {name}{missing} mean {}, median {}{sd}, {} to {}",
            short(s.mean), short(s.median), short(s.min), short(s.max)
        );
        out.push_str(&one);
    }
    out
}

/// The lines on the screen: only those that change are written.
#[derive(Default)]
pub struct Shown {
    last: Vec<String>,
}

impl Shown {
    pub fn show(&mut self, terminal: &mut Terminal, lines: &[String]) {
        if self.last == lines {
            return;
        }
        let mut out = String::from("\x1b[?2026h");
        if self.last.is_empty() {
            out.push_str("\x1b[0m\x1b[2J");
        }
        for i in 0..lines.len().max(self.last.len()) {
            let line = lines.get(i);
            if line != self.last.get(i) {
                let text = line.map_or("", String::as_str);
                out.push_str(&format!("\x1b[{};1H\x1b[2K{text}", i + 1));
            }
        }
        out.push_str("\x1b[?2026l");
        terminal.write(&out);
        self.last = lines.to_vec();
    }
}

/// Copy text: by the system's own command where there is one, else by asking
/// the terminal, which may not do it. Says which.
pub fn copy(text: &str) -> String {
    let tools: [(&str, &[&str]); 3] =
        [("pbcopy", &[]), ("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])];
    let remote = std::env::var_os("SSH_TTY").is_some();
    for (tool, args) in tools.iter().filter(|_| !remote) {
        let child = std::process::Command::new(tool)
            .args(*args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = child else { continue };
        let sent = child.stdin.take().is_some_and(|mut i| i.write_all(text.as_bytes()).is_ok());
        if sent && child.wait().is_ok_and(|s| s.success()) {
            return format!("copied: {text}");
        }
    }
    if let Ok(mut tty) = std::fs::OpenOptions::new().write(true).open("/dev/tty") {
        let _ = tty.write_all(format!("\x1b]52;c;{}\x07", base64(text.as_bytes())).as_bytes());
    }
    format!("sent to the terminal to copy: {text}")
}

fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            match i <= three.len() {
                true => out.push(SET[(n >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_everyone_writes_it() {
        assert_eq!(base64(b"trend a"), "dHJlbmQgYQ==");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(base64(b"ab"), "YWI=");
    }
}
