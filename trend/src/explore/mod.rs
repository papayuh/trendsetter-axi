//! `trend explore FILE`: the still chart, full screen, with hands on it.
//!
//! What is on the screen is always the chart that one `trend` command draws:
//! every change is a change of its flags ([`command`]), so what is seen can be
//! copied, undone and drawn again. Keys are answered here at once; charts are
//! drawn on a thread of their own, the last one asked for first.
//!
//! What a cell stands for comes from the chart ([`crate::under`]), so a new
//! kind needs nothing here.

mod columns;
mod command;
mod live;
mod menu;
mod rows;
mod screen;
mod term;

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use super::{
    clean, draw_table, load, more, narrow, parse_args, print, resolve_ys, Args, Drawn, Input, Output, KINDS,
};
use crate::chart::forms;
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::theme::Theme;
use crate::time::Zone;
pub use live::live;
use menu::{Menu, Pick as Choice};
use rows::Cond;
use term::{Event, Key, Mouse, Terminal};

/// The rows of the screen under the chart.
const FOOT: usize = 5;
/// The smallest screen a chart is drawn on.
const LEAST: (usize, usize) = (40, 12);

/// The arguments after `explore`, where that is what was asked for. A file of
/// that name with nothing else said is still drawn.
pub fn asked(args: &[String]) -> Option<Vec<String>> {
    let (first, rest) = args.split_first()?;
    let a_file = rest.iter().all(|a| a.starts_with('-')) && std::path::Path::new("explore").exists();
    (first == "explore" && !a_file).then(|| {
        // The kind may come after the file too.
        let mut rest = rest.to_vec();
        let kind = |w: &String| {
            let w = w.as_str();
            KINDS.contains(&w) || more::KINDS.contains(&w) || forms::KINDS.contains(&w)
        };
        if rest.len() > 1 && !kind(&rest[0]) && !rest[0].starts_with('-') && kind(&rest[1]) {
            rest.swap(0, 1);
        }
        rest
    })
}

/// A chart as drawn, and the rows it was drawn from.
struct View {
    args: Args,
    drawn: Drawn,
    /// The rows the flags left, with the columns computed for `-y`.
    table: Table,
    /// The row of the file each of them is.
    origin: Vec<usize>,
    zone: Zone,
}

/// Draw what `args` ask of the whole table on a screen of this size.
fn view(base: &Table, args: &Args, size: (usize, usize)) -> Result<View> {
    let mut fitted = args.clone();
    fitted.exploring = true;
    fitted.width = fitted.width.or(Some(size.0.clamp(40, 200)));
    fitted.height = fitted.height.or(Some(size.1.saturating_sub(FOOT).max(8)));
    look(base, args, &fitted, true)
}

/// The chart that `fitted` asks for, which is `args` at the size of the place
/// it is drawn in.
fn look(base: &Table, args: &Args, fitted: &Args, tty: bool) -> Result<View> {
    let mut table = base.clone();
    clean(args, &mut table);
    // The filters carry the line numbers along: for a moment they are those
    // of the rows.
    table.lines = (0..table.row_count).collect();
    let zones = narrow(args, &mut table)?;
    let origin = table.lines.clone();
    table.lines = match base.lines.len() == base.row_count {
        true => origin.iter().map(|&r| base.lines[r]).collect(),
        false => Vec::new(),
    };
    let zone = zones.1.clone();
    let mut kept = table.clone();
    let drawn = draw_table(fitted, table, zones, tty)?;
    if !args.y.is_empty() {
        let percent = args.unit.as_deref().is_some_and(|u| {
            ["%", "percent", "pct"].contains(&u.trim().to_lowercase().as_str())
        });
        resolve_ys(&mut kept, &args.y, percent, args.unit.as_deref())?;
    }
    Ok(View { args: args.clone(), drawn, table: kept, origin, zone })
}

/// What the loop waits for.
enum News {
    Event(Event),
    Drawn { asked: u64, result: Box<Result<View>> },
}

impl From<Event> for News {
    fn from(event: Event) -> News {
        News::Event(event)
    }
}

struct Order {
    asked: u64,
    args: Args,
    size: (usize, usize),
}

/// Draw orders as they come; of several that wait, only the last.
fn draw_on(base: Arc<Table>, orders: Receiver<Order>, news: Sender<News>) {
    std::thread::spawn(move || {
        while let Ok(mut order) = orders.recv() {
            while let Ok(later) = orders.try_recv() {
                order = later;
            }
            let result = Box::new(view(&base, &order.args, order.size));
            if news.send(News::Drawn { asked: order.asked, result }).is_err() {
                return;
            }
        }
    });
}

/// The rows picked, and the corners of the range on the canvas.
struct Picked {
    from: (usize, usize),
    to: (usize, usize),
    conds: Vec<Cond>,
    rows: Vec<usize>,
    /// The other corner still moves.
    open: bool,
}

enum Mode {
    Chart,
    Columns,
    Menu(Menu),
    /// A line to be written: what for, and the text so far.
    Ask { what: Ask, text: String },
    Help,
}

enum Ask {
    /// A condition on this column.
    Condition(usize),
    File,
    /// This file is there already: may it be written over?
    Over(String),
}

enum Next {
    Go,
    Stop,
    /// Leave, printing the last chart.
    Leave,
}

pub struct App {
    base: Arc<Table>,
    columns: columns::Columns,
    args: Args,
    first: Args,
    undo: Vec<Args>,
    redo: Vec<Args>,
    view: Option<View>,
    size: (usize, usize),
    /// The cell of the canvas the cross is on.
    cursor: (usize, usize),
    /// Whether the cursor was ever put somewhere.
    placed: bool,
    /// Canvas rows scrolled off the top.
    offset: usize,
    picked: Option<Picked>,
    pan_from: Option<(usize, usize)>,
    mode: Mode,
    message: Option<String>,
    orders: Sender<Order>,
    asked: u64,
    waiting: bool,
    /// The last key turned the chart: the next turn is undone with it.
    turning: bool,
    /// The flags last drawn without an error.
    good: Args,
    /// Set by a change of kind: what may be dropped so that it draws.
    lenient: bool,
}

impl App {
    fn new(base: Arc<Table>, args: Args, size: (usize, usize), orders: Sender<Order>) -> App {
        let mode = if columns::first(&args) { Mode::Columns } else { Mode::Chart };
        App {
            columns: columns::Columns::new(&base),
            base,
            first: args.clone(),
            good: args.clone(),
            args,
            undo: Vec::new(),
            redo: Vec::new(),
            view: None,
            size,
            cursor: (0, 0),
            placed: false,
            offset: 0,
            picked: None,
            pan_from: None,
            mode,
            message: None,
            orders,
            asked: 0,
            waiting: false,
            turning: false,
            lenient: false,
        }
    }

    fn draw(&mut self) {
        self.asked += 1;
        if columns::first(&self.args) {
            self.columns.clear_anchor();
            self.good = self.args.clone();
            self.view = None;
            self.picked = None;
            self.waiting = false;
            self.mode = Mode::Columns;
            return;
        }
        self.waiting = true;
        let _ = self.orders.send(Order { asked: self.asked, args: self.args.clone(), size: self.size });
    }

    /// Change the flags, so that `u` brings back what was.
    fn change(&mut self, to: Args) {
        if format!("{to:?}") == format!("{:?}", self.args) {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.args, to));
        self.redo.clear();
        self.message = None;
        self.draw();
    }

    fn step(&mut self, back: bool) {
        let (from, to) = match back {
            true => (&mut self.undo, &mut self.redo),
            false => (&mut self.redo, &mut self.undo),
        };
        match from.pop() {
            Some(args) => {
                to.push(std::mem::replace(&mut self.args, args));
                self.message = None;
                if !columns::first(&self.args) {
                    self.mode = Mode::Chart;
                }
                self.draw();
            }
            None => self.message = Some(if back { "nothing to undo" } else { "nothing to redo" }.to_string()),
        }
    }

    fn drawn(&mut self, asked: u64, result: Result<View>) {
        if asked != self.asked {
            return;
        }
        self.waiting = false;
        match result {
            Ok(view) => {
                self.good = self.args.clone();
                self.lenient = false;
                self.picked = None;
                self.view = Some(view);
                self.place();
            }
            Err(e) => {
                // A kind takes what it can of the flags of the last one.
                if std::mem::take(&mut self.lenient) {
                    let (mut args, mut gone) = (self.args.clone(), None);
                    if args.by.take().is_some() {
                        gone = Some("--by");
                    } else if args.x.take().is_some() {
                        gone = Some("-x");
                    } else if !args.y.is_empty() {
                        args.y.clear();
                        gone = Some("-y");
                    }
                    if let Some(gone) = gone {
                        self.args = args;
                        self.lenient = true;
                        self.draw();
                        self.message = Some(format!("left out {gone}: {}", e.message.replace(char::is_control, " ")));
                        return;
                    }
                }
                self.message = Some(one_line(&e));
                // What is on the screen and what the command says stay one.
                self.args = self.good.clone();
                self.undo.pop();
                if columns::first(&self.args) {
                    self.mode = Mode::Columns;
                }
            }
        }
    }

    /// Put the cursor where a chart has something to say.
    fn place(&mut self) {
        let Some(view) = &self.view else { return };
        let canvas = &view.drawn.frame.canvas;
        self.cursor.0 = self.cursor.0.min(canvas.width.saturating_sub(1));
        self.cursor.1 = self.cursor.1.min(canvas.height.saturating_sub(1));
        let inside = canvas.areas.iter().find(|a| a.at(self.cursor.0, self.cursor.1).is_some());
        match inside.filter(|_| self.placed) {
            Some(area) => {
                self.cursor = rows::nearest(area, self.cursor).unwrap_or(self.cursor);
            }
            None => {
                if let Some(area) = canvas.areas.first() {
                    let middle = (area.x + area.w / 2, area.y + area.h / 2);
                    self.cursor = rows::nearest(area, middle).or_else(|| rows::closest(area, middle)).unwrap_or(middle);
                }
            }
        }
        self.placed = true;
        self.scroll();
    }

    /// Rows of the screen that the chart has.
    fn rows(&self) -> usize {
        self.size.1.saturating_sub(FOOT)
    }

    fn scroll(&mut self) {
        let tall = self.view.as_ref().map_or(0, |v| v.drawn.frame.canvas.height);
        let rows = self.rows().max(1);
        let most = tall.saturating_sub(rows);
        if self.cursor.1 < self.offset {
            self.offset = self.cursor.1;
        } else if self.cursor.1 >= self.offset + rows {
            self.offset = self.cursor.1 + 1 - rows;
        }
        self.offset = self.offset.min(most);
    }

    /// The area under the cursor, else the first.
    fn area(&self) -> Option<&crate::under::Area> {
        let areas = &self.view.as_ref()?.drawn.frame.canvas.areas;
        let (x, y) = self.cursor;
        areas.iter().find(|a| a.covers(x, y)).or(areas.first())
    }

    fn move_by(&mut self, dx: isize, dy: isize) {
        let Some(view) = &self.view else { return };
        let canvas = &view.drawn.frame.canvas;
        let go = |at: usize, by: isize, most: usize| (at as isize + by).clamp(0, most as isize - 1) as usize;
        let (mut x, mut y) = (go(self.cursor.0, dx, canvas.width), go(self.cursor.1, dy, canvas.height));
        // In a chart that says what lies under it the cross stays there.
        if let Some(a) = self.area() {
            x = x.clamp(a.x, a.x + a.w.max(1) - 1);
            let above = canvas.areas.iter().map(|a| a.y).min().unwrap_or(0);
            let below = canvas.areas.iter().map(|a| a.y + a.h.max(1) - 1).max().unwrap_or(0);
            y = y.clamp(above, below);
        }
        self.cursor = (x, y);
        self.scroll();
        self.stretch();
    }

    /// The open corner of a range follows the cursor.
    fn stretch(&mut self) {
        let Some(picked) = self.picked.as_ref().filter(|p| p.open) else { return };
        let from = picked.from;
        self.pick(from, self.cursor, true);
    }

    fn pick(&mut self, from: (usize, usize), to: (usize, usize), open: bool) {
        let Some(view) = &self.view else { return };
        if !view.drawn.own {
            self.message = Some(NO_PICK.to_string());
            return;
        }
        let canvas = &view.drawn.frame.canvas;
        let conds = rows::between(canvas, from, to);
        let exact = canvas.areas.iter().find(|a| a.under.is_exact() && a.covers(from.0, from.1));
        if exact.is_some_and(|a| !a.under.can_pick()) {
            self.message = Some(NO_RANGE.to_string());
            return;
        }
        if conds.is_empty() && exact.is_none() {
            self.message = Some(NO_PICK.to_string());
            return;
        }
        let rows = rows::tallied(canvas, from, to).unwrap_or_else(|| rows::matching(&view.table, &conds));
        self.picked = Some(Picked { from, to, conds, rows, open });
        self.message = None;
    }

    /// Keep only the picked rows, by conditions that say them exactly.
    fn zoom_to_pick(&mut self) {
        let Some(picked) = self.picked.take() else {
            self.message = Some("pick a range first: space, move, space; or drag".to_string());
            return;
        };
        if picked.rows.is_empty() {
            self.message = Some("no rows in that range".to_string());
            return;
        }
        if picked.conds.is_empty() {
            self.message = Some("no condition says exactly these rows: w writes them to a file".to_string());
            self.picked = Some(picked);
            return;
        }
        let Some(view) = &self.view else { return };
        let mut args = self.args.clone();
        for cond in &picked.conds {
            let column = cond.column();
            let Some(name) = self.base.columns.get(column).map(|c| c.name.clone()) else {
                self.message = Some("a computed column cannot be zoomed".to_string());
                return;
            };
            match cond {
                Cond::Between { .. } => {
                    let of = |r: &usize| rows::number(&view.table.columns[column].values[*r]);
                    let low = picked.rows.iter().filter_map(of).fold(f64::INFINITY, f64::min);
                    let high = picked.rows.iter().filter_map(of).fold(f64::NEG_INFINITY, f64::max);
                    set_bounds(&mut args, &name, |up| {
                        let at = if up { high } else { low };
                        Some(rows::bound_text(&view.table, column, at, up, 0.0))
                    });
                }
                Cond::Names { names, .. } => {
                    let all = &view.table.columns[column];
                    let mut held: Vec<String> = Vec::new();
                    for &row in &picked.rows {
                        // The label is what `--where` compares.
                        let label = all.label(row).unwrap_or_default();
                        if !held.contains(&label) {
                            held.push(label);
                        }
                    }
                    if names.is_empty() || held.len() > 40 {
                        self.message = Some("too many names to keep: pick fewer".to_string());
                        return;
                    }
                    args.wheres.retain(|w| !is_equal_on(w, &name));
                    args.wheres.extend(held.iter().map(|h| format!("{name}={}", h.trim())));
                }
            }
        }
        self.change(args);
    }

    /// Zoom by a factor about the cursor: under 1 is closer.
    fn zoom(&mut self, factor: f64) {
        self.window(|low, high, at| {
            let left = at - (at - low) * factor;
            (left, left + (high - low) * factor)
        }, "nothing to zoom here: the x and y of this chart are names. Pick with space, keep with enter");
    }

    /// Move the window by a part of its width or height.
    fn pan(&mut self, across: f64, up: f64) {
        let mut turn = 0;
        self.window(|low, high, _| {
            turn += 1;
            let by = if turn == 1 { across } else { up } * (high - low);
            (low + by, high + by)
        }, "nothing to move here: the x and y of this chart are names");
    }

    /// Give every direction that has numbers a new range, made from the one
    /// it shows and the value under the cursor.
    fn window(&mut self, mut new: impl FnMut(f64, f64, f64) -> (f64, f64), none: &str) {
        let Some(view) = self.view.as_ref().filter(|v| v.drawn.own) else {
            self.message = Some(NO_PICK.to_string());
            return;
        };
        let Some(area) = self.area() else {
            self.message = Some(NO_PICK.to_string());
            return;
        };
        if area.under.is_exact() {
            self.message = Some(NO_ZOOM.to_string());
            return;
        }
        let canvas = &view.drawn.frame.canvas;
        let last = (area.x + area.w - 1, area.y + area.h - 1);
        let whole = rows::between(canvas, (area.x, area.y), last);
        let here = rows::between(canvas, self.cursor, self.cursor);
        let mut args = self.args.clone();
        let mut some = false;
        for cond in &whole {
            let Cond::Between { column, from, to, .. } = *cond else { continue };
            let Some(name) = self.base.columns.get(column).map(|c| c.name.clone()) else { continue };
            // Closer than the ends of the axis: the rows themselves.
            let at = here
                .iter()
                .find_map(|c| match c {
                    Cond::Between { column: c, from, to, .. } if *c == column => Some((from + to) / 2.0),
                    _ => None,
                })
                .unwrap_or((from + to) / 2.0);
            let log = self.args.log && from > 0.0 || view.args.logx && from > 0.0 && Some(column) == view.drawn.x;
            let (low, high) = match log {
                true => {
                    let (a, b) = new(from.ln(), to.ln(), at.max(f64::MIN_POSITIVE).ln());
                    (a.exp(), b.exp())
                }
                false => new(from, to, at),
            };
            some = true;
            let ends = self.base.columns[column].values.iter().filter_map(rows::number);
            let ends = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |e, v| (e.0.min(v), e.1.max(v)));
            // The whole of the data needs no bound; past its end nothing does.
            let wide = high - low;
            let (low, high) = match () {
                _ if wide >= ends.1 - ends.0 => ends,
                _ if low < ends.0 => (ends.0, ends.0 + wide),
                _ if high > ends.1 => (ends.1 - wide, ends.1),
                _ => (low, high),
            };
            set_bounds(&mut args, &name, |up| {
                let (at, end) = if up { (high, ends.1) } else { (low, ends.0) };
                (at != end).then(|| rows::bound_text(&self.base, column, at, up, wide))
            });
        }
        match some {
            true => self.change(args),
            false => self.message = Some(none.to_string()),
        }
    }

    fn event(&mut self, event: Event) -> Next {
        match event {
            Event::Closed => return Next::Stop,
            Event::Mouse { what, x, y } => self.mouse(what, x, y),
            Event::Key { key, shift } => {
                if key == Key::Ctrl('c') {
                    return Next::Stop;
                }
                match std::mem::replace(&mut self.mode, Mode::Chart) {
                    Mode::Chart => return self.key(key, shift),
                    Mode::Columns => {
                        self.mode = Mode::Columns;
                        if key == Key::Char('q') {
                            return Next::Leave;
                        }
                        if key == Key::Char('k') {
                            self.open(menu::kinds("", &self.base));
                        } else {
                            columns::key(self, key);
                        }
                    }
                    Mode::Help => {}
                    Mode::Menu(mut menu) => match menu.key(key) {
                        menu::Did::Open => self.mode = Mode::Menu(menu),
                        menu::Did::Closed => {
                            if columns::first(&self.args) {
                                self.mode = Mode::Columns;
                            }
                        }
                        menu::Did::Chose(choice) => self.chose(choice),
                    },
                    Mode::Ask { what, text } => self.typed(what, text, key),
                }
            }
        }
        Next::Go
    }

    fn mouse(&mut self, what: Mouse, x: usize, y: usize) {
        match &mut self.mode {
            Mode::Menu(menu) => {
                match what {
                    Mouse::WheelUp => menu.step(-1),
                    Mouse::WheelDown => menu.step(1),
                    _ => {}
                }
                return;
            }
            Mode::Chart => {}
            Mode::Columns => return columns::mouse(self, what, y),
            _ => return,
        }
        let to = (x, y + self.offset);
        let on_chart = y < self.rows();
        match what {
            Mouse::Move if on_chart => {
                if self.picked.as_ref().is_none_or(|p| !p.open) {
                    self.cursor = self.view.as_ref().and_then(|v| {
                        let area = v.drawn.frame.canvas.areas.iter().find(|a| a.covers(to.0, to.1))?;
                        rows::nearest(area, to)
                    }).unwrap_or(to);
                    self.move_by(0, 0);
                }
            }
            Mouse::Press if on_chart => {
                let over = |a: &crate::under::Area| y + self.offset >= a.y + a.h;
                self.picked = None;
                self.cursor = to;
                // Along the axis under the plot a drag moves the chart.
                if self.area().is_some_and(over) {
                    self.pan_from = Some(to);
                } else {
                    self.move_by(0, 0);
                    self.pick(self.cursor, self.cursor, true);
                }
            }
            Mouse::PanPress => self.pan_from = Some(to),
            Mouse::Drag if self.pan_from.is_none() => {
                self.cursor = (x, y.min(self.rows().saturating_sub(1)) + self.offset);
                self.move_by(0, 0);
            }
            Mouse::Release => {
                if let Some(from) = self.pan_from.take() {
                    let size = self.area().map(|a| (a.w.max(1) as f64, a.h.max(1) as f64));
                    if let Some((w, h)) = size.filter(|_| from != to) {
                        let part = |a: usize, b: usize, of: f64| (a as f64 - b as f64) / of;
                        self.pan(part(from.0, to.0, w), part(to.1, from.1, h));
                    }
                } else if let Some(p) = &mut self.picked {
                    p.open = false;
                    // A click is no range.
                    if p.from == p.to {
                        self.picked = None;
                    }
                }
            }
            Mouse::WheelUp | Mouse::WheelDown if on_chart => {
                self.cursor = to;
                self.move_by(0, 0);
                self.zoom(if what == Mouse::WheelUp { 0.8 } else { 1.25 });
            }
            Mouse::WheelLeft => self.pan(-0.1, 0.0),
            Mouse::WheelRight => self.pan(0.1, 0.0),
            _ => {}
        }
    }

    fn key(&mut self, key: Key, shift: bool) -> Next {
        let tall = self.rows() as isize / 2;
        let way = match key {
            Key::Left => Some((-1, 0)),
            Key::Right => Some((1, 0)),
            Key::Up => Some((0, -1)),
            Key::Down => Some((0, 1)),
            _ => None,
        };
        let turned = std::mem::take(&mut self.turning);
        if let Some((dx, _)) = way.filter(|w| w.0 != 0 && self.kind() == "surface") {
            let mut args = self.args.clone();
            let by = if shift { 45.0 } else { 10.0 };
            args.turn = Some((args.turn.unwrap_or(forms::TURN) + by * dx as f64).rem_euclid(360.0));
            match turned {
                true => {
                    self.args = args;
                    self.draw();
                }
                false => self.change(args),
            }
            self.turning = true;
            return Next::Go;
        }
        if let Some((dx, dy)) = way {
            match shift {
                true => self.pan(dx as f64 * 0.2, -dy as f64 * 0.2),
                false => self.move_by(dx, dy),
            }
            return Next::Go;
        }
        match key {
            Key::PageUp => self.move_by(0, -tall),
            Key::PageDown => self.move_by(0, tall),
            Key::Home => self.move_by(-10_000, 0),
            Key::End => self.move_by(10_000, 0),
            Key::Char('H') => self.move_by(-10, 0),
            Key::Char('L') => self.move_by(10, 0),
            Key::Char('[') => self.pan(-0.2, 0.0),
            Key::Char(']') => self.pan(0.2, 0.0),
            Key::Char('+' | '=') => self.zoom(0.5),
            Key::Char('-' | '_') => self.zoom(2.0),
            Key::Char(' ') => match &mut self.picked {
                Some(p) if p.open => p.open = false,
                _ => self.pick(self.cursor, self.cursor, true),
            },
            Key::Enter => self.zoom_to_pick(),
            Key::Esc => {
                self.picked = None;
                self.message = None;
            }
            Key::Char('u') => self.step(true),
            Key::Char('U') | Key::Ctrl('r') => self.step(false),
            Key::Char('r') => self.change(self.first.clone()),
            Key::Tab => self.mode = Mode::Columns,
            Key::Char('k') => self.open(menu::kinds(&self.kind(), &self.base)),
            Key::Char('x') => self.open_columns(Choice::X(None)),
            Key::Char('y') => self.open_columns(Choice::Y(Vec::new())),
            Key::Char('g') => self.open_columns(Choice::By(None)),
            Key::Char('f') => self.open(menu::filters(&self.base, &self.args.wheres)),
            Key::Char('l') => {
                let mut args = self.args.clone();
                args.log = !args.log;
                if args.log {
                    (args.linear, args.logx, args.logy) = (false, false, false);
                }
                self.change(args);
            }
            Key::Char('t') => {
                let mut args = self.args.clone();
                args.theme = Some(match args.theme.unwrap_or(Theme::Ember) {
                    Theme::Ember => Theme::Ink,
                    Theme::Ink => Theme::Paper,
                    Theme::Paper => Theme::Ember,
                });
                self.change(args);
            }
            Key::Char('c') => {
                let line = command::line(&self.good);
                self.message = Some(screen::copy(&line));
            }
            Key::Char('p' | 'P') => {
                self.message = Some(match &self.view {
                    Some(view) => {
                        use crate::export::Image;
                        let image = if key == Key::Char('p') { Image::Png } else { Image::Svg };
                        match image.save_next(&view.drawn.frame) {
                            Ok(name) => format!("saved {name}"),
                            Err(err) => one_line(&err),
                        }
                    }
                    None => "wait for a chart before saving".to_string(),
                });
            }
            Key::Char('w') => match &self.picked {
                Some(p) if !p.rows.is_empty() => {
                    let stem = self.args.file.as_deref().filter(|f| *f != "-").and_then(|f| {
                        Some(std::path::Path::new(f).file_stem()?.to_string_lossy().into_owned())
                    });
                    let text = format!("{}-picked.csv", stem.unwrap_or_else(|| "rows".to_string()));
                    self.mode = Mode::Ask { what: Ask::File, text };
                }
                _ => self.message = Some("pick rows first: space, move, space; or drag".to_string()),
            },
            Key::Char('?' | 'h') => self.mode = Mode::Help,
            Key::Char('q') => return Next::Leave,
            // For the test that the terminal comes back after a fault.
            #[cfg(debug_assertions)]
            Key::Ctrl('p') if std::env::var_os("TREND_TEST_PANIC").is_some() => panic!("a test fault"),
            _ => {}
        }
        Next::Go
    }

    fn kind(&self) -> String {
        self.view.as_ref().map_or_else(String::new, |v| v.drawn.kind.clone())
    }

    fn open(&mut self, menu: Menu) {
        self.message = None;
        self.mode = Mode::Menu(menu);
    }

    fn open_columns(&mut self, what: Choice) {
        let Some(view) = &self.view else { return };
        let (x, ys, by) = (view.drawn.x, &view.drawn.ys, view.drawn.by);
        let now: Vec<usize> = match what {
            Choice::X(_) => x.into_iter().collect(),
            Choice::Y(_) => ys.clone(),
            _ => by.into_iter().collect(),
        };
        let menu = menu::columns(&self.base, what, &now);
        self.open(menu);
    }

    fn chose(&mut self, choice: Choice) {
        let mut args = self.args.clone();
        let name = |i: usize| self.base.columns[i].name.clone();
        match choice {
            Choice::Kind(kind) => {
                // The columns on the screen stay those of the next chart.
                if let Some(view) = self.view.as_ref().filter(|v| v.drawn.own) {
                    let known = |i: &usize| *i < self.base.columns.len();
                    if args.y.is_empty() {
                        args.y = view.drawn.ys.iter().filter(|i| known(i)).map(|&i| name(i)).collect();
                    }
                    if args.x.is_none() && kind != "hist" {
                        args.x = view.drawn.x.filter(known).map(name);
                    }
                }
                if kind == "hist" {
                    args.x = None;
                }
                args.kind = Some(kind);
                self.lenient = true;
            }
            Choice::X(i) => args.x = i.map(name),
            Choice::Y(ys) => args.y = ys.into_iter().map(name).collect(),
            Choice::By(i) => args.by = i.map(name),
            Choice::Column(i) => {
                let column = &self.base.columns[i];
                match column.kind {
                    Kind::Text => self.open(menu::values(&self.base, i)),
                    _ => self.mode = Mode::Ask { what: Ask::Condition(i), text: String::new() },
                }
                return;
            }
            Choice::Drop(i) => {
                args.wheres.remove(i);
            }
            Choice::Value { column, value, not } => {
                let spec = format!("{}{}{value}", name(column), if not { "!=" } else { "=" });
                match args.wheres.iter().position(|w| *w == spec) {
                    Some(at) => {
                        args.wheres.remove(at);
                    }
                    None => args.wheres.push(spec),
                }
            }
        }
        if args.kind != self.args.kind || args.x != self.args.x || args.y != self.args.y || args.by != self.args.by {
            args.title = None;
        }
        self.change(args);
    }

    fn typed(&mut self, what: Ask, mut text: String, key: Key) {
        if let Ask::Over(path) = &what {
            match key {
                Key::Char('y' | 'Y') => self.write(path.clone()),
                _ => self.message = Some(format!("{path} was left as it is")),
            }
            return;
        }
        match key {
            Key::Esc => return,
            Key::Backspace => {
                text.pop();
            }
            Key::Ctrl('u') => text.clear(),
            Key::Char(c) => text.push(c),
            Key::Enter if text.trim().is_empty() => return,
            Key::Enter => {
                match what {
                    Ask::Condition(column) => match condition(&self.base.columns[column].name, &text) {
                        Some(specs) => {
                            let mut args = self.args.clone();
                            args.wheres.extend(specs);
                            self.change(args);
                        }
                        None => {
                            self.message = Some("write >5, <=20, 5..20, =5 or !=5".to_string());
                            self.mode = Mode::Ask { what: Ask::Condition(column), text };
                        }
                    },
                    _ => {
                        let path = text.trim().to_string();
                        match std::path::Path::new(&path).exists() {
                            true => self.mode = Mode::Ask { what: Ask::Over(path), text },
                            false => self.write(path),
                        }
                    }
                }
                return;
            }
            _ => {}
        }
        self.mode = Mode::Ask { what, text };
    }

    fn write(&mut self, path: String) {
        let (Some(view), Some(picked)) = (&self.view, &self.picked) else { return };
        let rows: Vec<usize> = picked.rows.iter().map(|&r| view.origin[r]).collect();
        // The file the rows come from is never written over: the rest of it
        // would be gone.
        let same = |a: &str| std::fs::canonicalize(a).ok();
        let source = self.args.file.as_deref();
        if source.and_then(same).is_some_and(|s| same(&path) == Some(s)) {
            self.message = Some(format!("{path} is the file on the screen: give another name"));
            return;
        }
        let text = rows::to_csv(&self.base, &rows, source);
        self.message = Some(match std::fs::write(&path, text) {
            Ok(()) => format!("wrote {} to {path}", rows::rows_said(rows.len())),
            Err(e) => format!("could not write {path}: {e}"),
        });
    }
}

const NO_PICK: &str = "nothing to pick or zoom here: k changes the kind";
/// Marks that share rows: a range of them would count those twice.
const NO_RANGE: &str = "these marks share rows, so no range is picked here: read them one at a time";
const NO_ZOOM: &str = "this chart does not zoom: f keeps some of the rows";
const NO_READOUT: &str = "this form of the chart cannot say which rows lie under a cell";

fn one_line(e: &Error) -> String {
    let mut out = e.message.clone();
    if let Some(hint) = e.hints.first() {
        out.push_str(&format!(" ({hint})"));
    }
    out.replace(char::is_control, " ")
}

fn is_equal_on(spec: &str, name: &str) -> bool {
    crate::data::pick::split_bound(spec).is_none()
        && crate::data::pick::split(spec).is_some_and(|w| w.2 && w.0 == name)
}

/// Take the bounds of a column out of the flags and put new ones in. `text`
/// gives the lower one and, for `true`, the upper.
fn set_bounds(args: &mut Args, name: &str, mut text: impl FnMut(bool) -> Option<String>) {
    args.wheres.retain(|w| {
        !crate::data::pick::split_bound(w).is_some_and(|b| b.0 == name && b.1.len() == 2)
    });
    for (up, sign) in [(false, ">="), (true, "<=")] {
        args.wheres.extend(text(up).map(|t| format!("{name}{sign}{t}")));
    }
}

/// What was typed about a column as conditions of `--where`.
fn condition(name: &str, text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    if let Some((from, to)) = text.split_once("..") {
        let (from, to) = (from.trim(), to.trim());
        let mut out = Vec::new();
        out.extend((!from.is_empty()).then(|| format!("{name}>={from}")));
        out.extend((!to.is_empty()).then(|| format!("{name}<={to}")));
        return (!out.is_empty()).then_some(out);
    }
    let signs = [">=", "<=", "!=", ">", "<", "="];
    let (sign, value) = match signs.iter().find(|s| text.starts_with(**s)) {
        Some(sign) => (*sign, text[sign.len()..].trim()),
        None => ("=", text),
    };
    (!value.is_empty()).then(|| vec![format!("{name}{sign}{value}")])
}

/// Run the command line after `explore`. Returns the exit code.
pub fn run(
    args: &[String],
    input: Input<'_>,
    output: Output<'_>,
    stderr: &mut dyn std::io::Write,
) -> i32 {
    match start(args, input, output, stderr) {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(stderr, "{e}");
            2
        }
    }
}

fn start(
    words: &[String],
    input: Input<'_>,
    output: Output<'_>,
    stderr: &mut dyn std::io::Write,
) -> Result<i32> {
    let mut args = parse_args(words)?;
    if args.help {
        let _ = output.writer.write_all(HELP.as_bytes());
        return Ok(0);
    }
    if args.out.is_some() {
        return Err(Error::new("explore saves the displayed chart with p (PNG) or P (SVG)")
            .hint("drop explore to use --out PATH"));
    }
    if args.stats_only {
        return Err(Error::new("explore draws a chart: --stats-only does not apply")
            .hint("drop explore, or drop --stats-only"));
    }
    if args.follow {
        return Err(Error::new("explore reads the file once: --follow does not apply")
            .hint("drop --follow, or drop explore"));
    }
    if args.file.is_none() && input.is_terminal {
        return Err(Error::new("no input file").hint("trend explore data.csv"));
    }
    let base = load::read(args.file.as_deref(), input.reader)?;
    if args.file.is_none() {
        args.file = Some("-".to_string());
    }
    let still = |args: &Args, base: &Table, tty: bool| -> Result<String> {
        let mut table = base.clone();
        clean(args, &mut table);
        let zones = narrow(args, &mut table)?;
        Ok(print(args, &draw_table(args, table, zones, tty)?))
    };
    // A chart specified up front must draw. The column picker needs no plot.
    let text = if columns::first(&args) { None } else { Some(still(&args, &base, output.is_terminal)?) };
    let terminal = match output.is_terminal && args.format.is_none() {
        true => Terminal::take(),
        false => None,
    };
    let Some(mut terminal) = terminal else {
        let text = match text {
            Some(text) => text,
            None => still(&args, &base, output.is_terminal)?,
        };
        let _ = output.writer.write_all(text.as_bytes());
        let why = match args.format {
            Some(_) => "--format writes a chart to be read elsewhere",
            None => "explore needs a terminal",
        };
        let _ = writeln!(stderr, "{why}: drew the still chart");
        return Ok(0);
    };
    let base = Arc::new(base);
    let (news, inbox) = channel::<News>();
    let (orders, waiting) = channel::<Order>();
    draw_on(Arc::clone(&base), waiting, news.clone());
    let size = terminal.size();
    let mut app = App::new(Arc::clone(&base), args, size, orders);
    app.draw();
    terminal.listen(news);
    let end = turn(&mut app, &mut terminal, &inbox);
    drop(terminal);
    match end {
        End::Left => {
            let text = still(&app.good, &base, true)?;
            let _ = output.writer.write_all(text.as_bytes());
            let _ = writeln!(stderr, "{}", command::line(&app.good));
            Ok(0)
        }
        End::Signal(n) => Ok(128 + n),
    }
}

enum End {
    Left,
    Signal(i32),
}

fn turn(app: &mut App, terminal: &mut Terminal, inbox: &Receiver<News>) -> End {
    let mut shown = screen::Shown::default();
    loop {
        shown.show(terminal, &screen::lines(app));
        // Whatever has come by now is answered with one picture.
        let mut next = match inbox.recv_timeout(Duration::from_millis(100)) {
            Ok(news) => Some(news),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return End::Signal(1),
        };
        while let Some(news) = next {
            match news {
                News::Event(Event::Key { key: Key::Ctrl('z'), .. }) => {
                    terminal.stop();
                    shown = screen::Shown::default();
                }
                News::Event(event) => match app.event(event) {
                    Next::Go => {}
                    Next::Leave => return End::Left,
                    Next::Stop => return End::Signal(2),
                },
                News::Drawn { asked, result } => app.drawn(asked, *result),
            }
            next = inbox.try_recv().ok();
        }
        if let Some(signal) = term::signalled() {
            return End::Signal(signal);
        }
        let size = terminal.size();
        if size != app.size {
            app.size = size;
            shown = screen::Shown::default();
            app.draw();
        }
    }
}

const HELP: &str = "\
trend explore: the chart full screen, with hands on it

usage: trend explore FILE [KIND] [options]
  every option of trend works; what is on the screen is always the chart of
  one trend command, shown under it

  arrows, mouse     move the cross: what lies under it is read out
  left, right       turn a surface; with shift, further
  + - or wheel      zoom about the cross; shift and arrows, or [ ]: move the chart
                    (or drag along the x axis, or with the right button)
  space, move, space  pick a range, or drag: count, mean, median, spread
  enter             zoom to the picked rows; esc lets them go
  k x y g           change the kind, x, y, the groups
  l f t             log scale, filter a column, theme
  u U r             undo, redo, back to the first chart
  c                 copy the trend command of this chart
  p / P             save the displayed chart as chart.png / chart.svg
  w                 write the picked rows to a CSV file
  q                 leave, printing the chart; ctrl-c leaves without
";
