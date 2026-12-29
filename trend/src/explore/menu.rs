//! The lists of `trend explore`: kinds, columns, the values of a column.

use std::collections::HashMap;

use super::super::{more, KINDS};
use crate::chart::forms;
use super::term::Key;
use crate::data::Table;
use crate::num::group_thousands;

/// What a line of a list does.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Kind(String),
    X(Option<usize>),
    Y(Vec<usize>),
    By(Option<usize>),
    /// Filter this column.
    Column(usize),
    /// Take away the filter of this place.
    Drop(usize),
    Value { column: usize, value: String, not: bool },
}

pub struct Item {
    pub text: String,
    /// Quieter, after the text.
    pub hint: String,
    pub on: bool,
    pick: Pick,
}

pub struct Menu {
    pub title: String,
    /// What the keys do here.
    pub keys: &'static str,
    items: Vec<Item>,
    /// The place in the lines that are left.
    pub at: usize,
    /// Typed so far: only lines that hold it are left.
    pub typed: String,
    shortlist: Option<usize>,
}

pub enum Did {
    Open,
    Closed,
    Chose(Pick),
}

const KEYS: &str = "↑↓ move · enter choose · type to search · esc close";

impl Menu {
    fn new(title: String, items: Vec<Item>) -> Menu {
        let at = items.iter().position(|i| i.on).unwrap_or(0);
        Menu { title, keys: KEYS, items, at, typed: String::new(), shortlist: None }
    }

    pub fn left(&self) -> Vec<&Item> {
        let typed = self.typed.to_lowercase();
        let limit = if typed.is_empty() { self.shortlist.unwrap_or(self.items.len()) } else { self.items.len() };
        self.items.iter().take(limit).filter(|i| i.text.to_lowercase().contains(&typed)).collect()
    }

    pub fn step(&mut self, by: isize) {
        let n = self.left().len() as isize;
        self.at = (self.at as isize + by).clamp(0, (n - 1).max(0)) as usize;
    }

    pub fn key(&mut self, key: Key) -> Did {
        let several = matches!(self.items.first().map(|i| &i.pick), Some(Pick::Y(_)));
        match key {
            Key::Esc => return Did::Closed,
            Key::Up => self.step(-1),
            Key::Down | Key::Tab => self.step(1),
            Key::PageUp => self.step(-10),
            Key::PageDown => self.step(10),
            Key::Home => self.at = 0,
            Key::End => self.step(isize::MAX / 2),
            Key::Char(' ') if several => {
                let chosen = self.left().get(self.at).map(|i| i.pick.clone());
                if let Some(item) = self.items.iter_mut().find(|i| Some(&i.pick) == chosen.as_ref()) {
                    item.on = !item.on;
                }
            }
            Key::Char('*') if self.shortlist.is_some() => {
                self.shortlist = None;
                self.typed.clear();
                self.at = 0;
                self.title = "All chart kinds".to_string();
                self.keys = KEYS;
            }
            Key::Char('!') => {
                // All but this value.
                if let Some(Pick::Value { column, value, .. }) = self.chosen() {
                    return Did::Chose(Pick::Value { column, value, not: true });
                }
            }
            Key::Backspace => {
                self.typed.pop();
                self.at = 0;
            }
            Key::Char(c) => {
                self.typed.push(c);
                self.at = 0;
            }
            Key::Enter => {
                let one = self.chosen();
                let Some(Pick::Y(one)) = one else {
                    return one.map_or(Did::Closed, Did::Chose);
                };
                // Those marked with a space, else the one the line is on.
                let marked = |i: &Item| match &i.pick {
                    Pick::Y(y) if i.on => y.clone(),
                    _ => Vec::new(),
                };
                let was = self.items.iter().filter(|i| i.on).count();
                let on_it = self.left().get(self.at).is_some_and(|i| i.on);
                return Did::Chose(Pick::Y(match was > 1 && on_it {
                    true => self.items.iter().flat_map(marked).collect(),
                    false => one,
                }));
            }
            _ => {}
        }
        Did::Open
    }

    fn chosen(&self) -> Option<Pick> {
        self.left().get(self.at).map(|i| i.pick.clone())
    }
}

pub fn kinds(now: &str, table: &Table) -> Menu {
    let nums = table.columns.iter().filter(|c| c.kind == crate::data::Kind::Number).count();
    let text = table.columns.iter().any(|c| c.kind == crate::data::Kind::Text);
    let time = table.columns.iter().any(|c| c.kind == crate::data::Kind::Time);
    let mut suggested = Vec::new();
    if nums >= 2 {
        suggested.push(("scatter", "compare two numbers"));
    }
    if nums > 0 {
        suggested.extend([("hist", "see a distribution"), ("ecdf", "read percentiles")]);
    }
    if text {
        if nums > 0 {
            suggested.push(("box", "compare distributions by group"));
        }
        suggested.push(("bar", "compare categories"));
    }
    if nums > 0 && (time || nums >= 2) {
        suggested.push(("line", "follow an ordered series"));
    }
    if suggested.len() < 6 {
        suggested.push(("overview", "inspect columns and missing data"));
    }
    let shown = suggested.len();
    let rest: Vec<_> = KINDS.into_iter().chain(more::KINDS).chain(forms::KINDS)
        .filter(|k| !suggested.iter().any(|(s, _)| s == k)).map(|k| (k, "")).collect();
    suggested.extend(rest);
    let items = suggested.into_iter().map(|(k, hint)| Item {
        text: k.to_string(),
        hint: hint.to_string(),
        on: k == now,
        pick: Pick::Kind(k.to_string()),
    }).collect();
    let mut menu = Menu::new("kind of chart · suggested".to_string(), items);
    menu.shortlist = Some(shown);
    menu.at = menu.at.min(shown - 1);
    menu.keys = "↑↓ move · Enter choose · type to search all · * show all · Esc close";
    menu
}

pub fn columns(table: &Table, what: Pick, now: &[usize]) -> Menu {
    let (title, none) = match what {
        Pick::X(_) => ("x: across", Some(Pick::X(None))),
        Pick::Y(_) => ("y: the values (space marks several)", None),
        _ => ("one series for each value of", Some(Pick::By(None))),
    };
    let numbers = matches!(what, Pick::Y(_));
    let mut items: Vec<Item> = Vec::new();
    for (i, column) in table.columns.iter().enumerate() {
        let pick = match what {
            Pick::X(_) => Pick::X(Some(i)),
            Pick::Y(_) => Pick::Y(vec![i]),
            _ => Pick::By(Some(i)),
        };
        items.push(Item {
            text: column.name.replace(char::is_control, " "),
            hint: column.kind.name().to_string(),
            on: now.contains(&i),
            pick,
        });
    }
    if numbers {
        items.sort_by_key(|i| i.hint != "number");
    }
    items.extend(none.map(|pick| Item {
        text: if matches!(pick, Pick::X(_)) { "(let trend choose)" } else { "(no groups)" }.to_string(),
        hint: String::new(),
        on: false,
        pick,
    }));
    Menu::new(title.to_string(), items)
}

pub fn filters(table: &Table, wheres: &[String]) -> Menu {
    let mut items: Vec<Item> = wheres
        .iter()
        .enumerate()
        .map(|(i, spec)| Item {
            text: format!("take away {spec}"),
            hint: String::new(),
            on: false,
            pick: Pick::Drop(i),
        })
        .collect();
    items.extend(table.columns.iter().enumerate().map(|(i, column)| Item {
        text: column.name.replace(char::is_control, " "),
        hint: column.kind.name().to_string(),
        on: false,
        pick: Pick::Column(i),
    }));
    Menu::new("keep only rows by".to_string(), items)
}

/// The values of a column, the most common first.
pub fn values(table: &Table, column: usize) -> Menu {
    let mut count: HashMap<String, usize> = HashMap::new();
    for row in 0..table.row_count {
        *count.entry(table.columns[column].label(row).unwrap_or_default()).or_default() += 1;
    }
    let mut all: Vec<(String, usize)> = count.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let items = all
        .into_iter()
        .map(|(value, n)| Item {
            text: match value.trim() {
                "" => "(no value)".to_string(),
                v => v.replace(char::is_control, " "),
            },
            hint: group_thousands(&n.to_string()),
            on: false,
            pick: Pick::Value { column, value: value.trim().to_string(), not: false },
        })
        .collect();
    let mut menu = Menu::new(table.columns[column].name.replace(char::is_control, " "), items);
    menu.keys = "enter keep only · ! leave out · type to search · esc close";
    menu
}
