//! The file's column picker, before committing to axes.

use super::{Args, App, Mode};
use super::term::{Key, Mouse};
use crate::data::{Kind, Table, Value};
use crate::num::group_thousands;
use crate::width::{str_width, truncate};

pub(super) struct Columns {
    at: usize,
    anchor: Option<usize>,
    missing: Vec<usize>,
}

impl Columns {
    pub fn clear_anchor(&mut self) {
        self.anchor = None;
    }

    pub fn new(table: &Table) -> Self {
        Self {
            at: 0,
            anchor: None,
            missing: table.columns.iter().map(|c| c.values.iter().filter(|v| **v == Value::Null).count()).collect(),
        }
    }
}

pub(super) fn first(args: &Args) -> bool {
    args.kind.is_none() && super::super::forms::alone(args)
}

fn position(app: &App) -> usize {
    let room = app.size.1.saturating_sub(6).max(1);
    app.columns.at.saturating_sub(room - 1)
}

pub(super) fn key(app: &mut App, key: Key) {
    let last = app.base.columns.len().saturating_sub(1);
    let at = &mut app.columns.at;
    match key {
        Key::Up => *at = at.saturating_sub(1),
        Key::Down => *at = (*at + 1).min(last),
        Key::Home => *at = 0,
        Key::End => *at = last,
        Key::PageUp => *at = at.saturating_sub(app.size.1.saturating_sub(6)),
        Key::PageDown => *at = (*at + app.size.1.saturating_sub(6)).min(last),
        Key::Enter if app.base.columns.get(*at).is_some() => select(app),
        Key::Esc | Key::Tab if app.view.is_some() => app.mode = Mode::Chart,
        Key::Char(' ') => app.columns.anchor = None,
        Key::Char('u') => app.step(true),
        Key::Char('U') => app.step(false),
        Key::Char('c') => app.message = Some(super::screen::copy(&super::command::line(&app.good))),
        _ => {}
    }
}

pub(super) fn mouse(app: &mut App, what: Mouse, y: usize) {
    match what {
        Mouse::WheelUp => key(app, Key::Up),
        Mouse::WheelDown => key(app, Key::Down),
        Mouse::Press if (4..app.size.1.saturating_sub(2)).contains(&y) => {
            let at = position(app) + y - 4;
            if at < app.base.columns.len() {
                app.columns.at = at;
                select(app);
            }
        }
        _ => {}
    }
}

fn select(app: &mut App) {
    let at = app.columns.at;
    let anchor = app.columns.anchor.filter(|&i| i != at);
    let mut args = app.args.clone();
    args.title = None;
    args.x = None;
    args.y.clear();
    args.z = None;
    let column = |i: usize| &app.base.columns[i];
    let mut x = anchor;
    let mut y = Some(at);
    let kind = match anchor.map(|a| (column(a).kind, column(at).kind)) {
        None if column(at).kind == Kind::Number => "hist",
        None => {
            (x, y) = (Some(at), None);
            "bar"
        }
        Some((Kind::Number, Kind::Number)) => "scatter",
        Some((Kind::Text, Kind::Number)) => "box",
        Some((Kind::Number, Kind::Text)) => {
            (x, y) = (Some(at), anchor);
            "box"
        }
        Some((Kind::Time, Kind::Number)) => "line",
        Some((Kind::Number, Kind::Time)) => {
            (x, y) = (Some(at), anchor);
            "line"
        }
        Some(_) => "heat",
    };
    args.kind = Some(kind.to_string());
    let reference = |i: usize| column(i).name.clone();
    args.x = x.map(reference);
    args.y = y.map(reference).into_iter().collect();
    app.columns.anchor = anchor.or(Some(at));
    app.mode = Mode::Chart;
    app.change(args);
}

pub(super) fn lines(app: &App) -> Vec<String> {
    let (width, height) = app.size;
    let name = |i: usize| app.base.columns[i].name.replace(char::is_control, " ");
    let title = app.base.source_name.replace(char::is_control, " ");
    let count = |n: usize| group_thousands(&n.to_string());
    let rows = format!("{} rows · {} columns", count(app.base.row_count), count(app.base.columns.len()));
    let hint = match app.columns.anchor {
        Some(i) => format!("Compare {} with another column · Space clears", name(i)),
        None => "Choose a column to see its distribution".to_string(),
    };
    let room = width.saturating_sub(26).max(1);
    let field = |s: &str| {
        let s = truncate(s, room);
        format!("{s}{}", " ".repeat(room.saturating_sub(str_width(&s))))
    };
    let mut out = vec![title, rows, hint, format!("  {}  {:<8}  {:>10}", field("Column"), "Type", "Missing")];
    for (i, column) in app.base.columns.iter().enumerate().skip(position(app)).take(height.saturating_sub(6)) {
        let marker = if i == app.columns.at { '>' } else if app.columns.anchor == Some(i) { '*' } else { ' ' };
        out.push(format!("{marker} {}  {:<8}  {:>10}", field(&name(i)), column.kind.name(), count(app.columns.missing[i])));
    }
    out.resize(height.saturating_sub(2), String::new());
    out.push(app.message.clone().unwrap_or_default());
    out.push("↑↓ move · Enter or click to plot · Esc back · q leave".to_string());
    out.into_iter().map(|s| truncate(&s, width)).collect()
}
