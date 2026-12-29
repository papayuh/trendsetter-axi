//! A heatmap from long-form rows: one column per x category, one text row per
//! y category, the value as a colour on a ramp.
//!
//! With room, every cell prints its value (numbers mode); with a little less,
//! its value rounded to a whole number. Without either, the cells
//! carry a shade glyph that colour output replaces with the background alone
//! (dense mode). Either way the cell's role holds its level on the ramp.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::bar::{name_of, value_labels};
use crate::num::{derived, full_grouped, tidy};
use super::bar::averaged;
use super::order::calendar_order;
use super::{draw_summary, time_range, wrap_notes, Combine, Folded, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};
use crate::hits::{clean, short, Hits};
use crate::scale::Grain;
use crate::summary::{self, Fmt};
use crate::theme::HEAT_DARK;
use crate::time::{weekday, DateTime, Zone, MONTHS};
use crate::width::{str_width, truncate};

/// Which columns to draw.
#[derive(Debug, Clone)]
pub struct HeatSpec {
    pub x: usize,
    pub y: usize,
    pub z: usize,
}

/// The grid as drawn.
#[derive(Debug, Clone)]
pub struct HeatMeta {
    /// Category names of the columns and rows shown.
    pub x_names: Vec<String>,
    pub y_names: Vec<String>,
    /// The first cell's top left corner, and the width of one cell.
    pub x: usize,
    pub y: usize,
    pub cell_width: usize,
    /// `grid[row][column]`; `None` is a missing cell.
    pub grid: Vec<Vec<Option<f64>>>,
    pub min: f64,
    pub max: f64,
    /// Cells print their values.
    pub numbers: bool,
    /// Cells print their values rounded to whole numbers: the full ones do
    /// not fit.
    pub whole: bool,
    /// The ramp is centred on zero.
    pub diverging: bool,
    pub key_row: usize,
    pub key_x: usize,
    pub key_cells: usize,
}

/// Plain-text shades by fifth of the ramp.
pub const SHADES: [char; 5] = ['·', '░', '▒', '▓', '█'];
const MAX_CELL: usize = 8;
const NAME_CELLS: usize = 16;
const NUMBER_COLUMNS: usize = 40;
/// Up to this many columns of names each one is written, cut if it has to be.
const NAMED_COLUMNS: usize = 20;
const DEFAULT_ROWS: usize = 60;
/// Colour steps on each side of zero, or in the whole of a one-sided scale.
const STEPS: i32 = HEAT_DARK.len() as i32;
/// The widest key strip, and the widest step in it.
const KEY_CELLS: usize = 32;
const KEY_STEP: usize = 3;
const HUGE: f64 = 1e300;
/// Whole numbers tell cells apart only across a range this wide.
const WHOLE_RANGE: f64 = 10.0;
const TOP_CELLS: usize = 3;
/// A grid of fewer cells has no few that stand far above the rest.
const CAPPED_FROM: usize = 20;

/// Below this many days `by_hour` has a row for each date, else for each weekday.
const DATED_DAYS: i64 = 14;
const HOUR_MS: i64 = 3_600_000;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// `Mon 11:00 181 · Mon 10:00 174 · Tue 11:00 166`: the three highest cells
/// that hold anything. Cells that tie for the last place are all left out.
fn fullest(
    cells: &HashMap<(usize, usize), (f64, usize)>,
    rows: &[String],
    hours: &[String],
) -> Option<String> {
    let mut held: Vec<((usize, usize), f64)> =
        cells.iter().map(|(&at, s)| (at, s.0)).filter(|c| c.1 != 0.0).collect();
    held.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    if let Some(next) = held.get(3).map(|c| c.1) {
        let tied = held[2].1 == next;
        held.truncate(3);
        held.retain(|c| !tied || c.1 > next);
    }
    let values: Vec<f64> = held.iter().map(|c| c.1).collect();
    let texts = cell_labels(&values);
    let said: Vec<String> = held
        .iter()
        .zip(texts)
        .map(|(&((r, c), _), v)| {
            let hour: u32 = hours[c].parse().unwrap_or(0);
            format!("{} {hour:02}:00 {v}", rows[r])
        })
        .collect();
    (!said.is_empty()).then(|| said.join(" · "))
}

/// The cells of counts in words: `Tue 14:00 is busiest with 312; Sun
/// 04:00 is quietest with 3`. Cells are `(row, column, count)`. `None` where all are alike.
fn busiest(cells: &[(&str, &str, f64)], hours: bool, value: &dyn Fn(f64) -> String) -> Option<String> {
    let cells: Vec<_> = cells.iter().filter(|c| c.2.is_finite()).collect();
    let most = cells.iter().map(|c| c.2).reduce(f64::max)?;
    let least = cells.iter().map(|c| c.2).reduce(f64::min)?;
    if most == least {
        return None;
    }
    let name = |c: &(&str, &str, f64)| {
        let (row, column) = (c.0.replace(char::is_control, " "), c.1.replace(char::is_control, " "));
        match column.parse::<u32>() {
            Ok(hour) if hours && hour < 24 => format!("{row} {hour:02}:00"),
            _ => format!("{row}, {column}"),
        }
    };
    let side = |word: &str, v: f64| {
        let mut held = cells.iter().filter(|c| c.2 == v);
        let first = held.next().map(|c| name(c)).unwrap_or_default();
        // Three or more stand for no one thing.
        match (held.next(), held.next()) {
            (None, _) => Some(format!("{first} is {word} with {}", value(v))),
            (Some(second), None) => Some(format!("{first} and {} are {word} with {}", name(second), value(v))),
            _ => None,
        }
    };
    let quiet = cells.iter().filter(|c| c.2 == least).count();
    let low = if least == 0.0 && quiet > 1 {
        let many = |n: usize| crate::num::group_thousands(&n.to_string());
        format!("{} of {} cells are 0", many(quiet), many(cells.len()))
    } else {
        side("quietest", least).unwrap_or_default()
    };
    let high = side("busiest", most)?;
    Some(if low.is_empty() { high } else { format!("{high}; {low}") })
}

/// The rows of a week, or of each date of a shorter stretch, and where each
/// hour since the epoch falls.
struct Week {
    zone: Zone,
    first: i64,
    days: i64,
    dated: bool,
    names: Vec<String>,
    min: i64,
    max: i64,
}

impl Week {
    fn of(column: &Column, zone: &Zone) -> Result<Week> {
        // Naive times are shown as written; zoned ones in --tz.
        let naive = |v: &Value| matches!(v, Value::Time { naive: true, .. });
        let zone = if column.values.iter().any(naive) {
            Zone::Utc
        } else {
            zone.clone()
        };
        let at = column.values.iter().filter_map(|v| match v {
            Value::Time { ms, .. } => Some(*ms),
            _ => None,
        });
        let (Some(min), Some(max)) = (at.clone().min(), at.max()) else {
            return Err(Error::new(format!("column '{}' has no times", column.name))
                .hint("pass a column of times with -x"));
        };
        let day_of = |ms: i64| zone.wall_ms(ms).div_euclid(HOUR_MS).div_euclid(24);
        let (first, last) = (day_of(min), day_of(max));
        // Zones can set the clock back over midnight.
        let days = (last - first).max(0) + 1;
        let dated = days < DATED_DAYS;
        let names: Vec<String> = if dated {
            (first..first + days)
                .map(|day| {
                    let d = DateTime::from_ms(day * 24 * HOUR_MS);
                    let month = MONTHS[d.month as usize - 1];
                    format!("{} {month} {}", WEEKDAYS[monday(day)], d.day)
                })
                .collect()
        } else {
            WEEKDAYS.map(str::to_string).to_vec()
        };
        Ok(Week { zone, first, days, dated, names, min, max })
    }

    fn hour_of(&self, ms: i64) -> i64 {
        self.zone.wall_ms(ms).div_euclid(HOUR_MS)
    }

    /// `(row, hour of the day)` of an hour since the epoch.
    fn cell(&self, hour: i64) -> (usize, usize) {
        let day = hour.div_euclid(24);
        let row = if self.dated {
            (day - self.first).clamp(0, self.days - 1) as usize
        } else {
            monday(day)
        };
        (row, hour.rem_euclid(24) as usize)
    }

    /// The grid as a table of `(hour, date or weekday, value)`.
    fn table(
        &self,
        table: &Table,
        value: (&str, Option<crate::num::Unit>),
        cells: &[[Value; 24]],
        notes: Vec<String>,
    ) -> (Table, HeatSpec) {
        let mut columns = [
            ("hour", Kind::Number),
            (if self.dated { "date" } else { "weekday" }, Kind::Text),
            (value.0, Kind::Number),
        ]
        .map(|(name, kind)| Column {
            name: name.to_string(),
            kind,
            values: Vec::new(),
            unit: None,
        });
        columns[2].unit = value.1;
        for (name, row) in self.names.iter().zip(cells) {
            for (hour, held) in row.iter().enumerate() {
                columns[0].values.push(Value::Num(hour as f64));
                columns[1].values.push(Value::Text(name.clone()));
                columns[2].values.push(held.clone());
            }
        }
        let grid = Table {
            row_count: columns[0].values.len(),
            columns: columns.into(),
            source_name: table.source_name.clone(),
            notes,
            lines: Vec::new(),
            log_x: None,
            log_line: None,
            log_blank: None,
        };
        (grid, HeatSpec { x: 0, y: 1, z: 2 })
    }

    fn range(&self) -> String {
        let at = [self.min, self.max];
        time_range(self.min, self.max, Grain::of(at.iter().copied(), &self.zone), &self.zone)
    }
}

fn monday(day: i64) -> usize {
    (weekday(day) as usize + 6) % 7
}

pub fn by_hour(table: &Table, time: usize, zone: &Zone) -> Result<(Table, HeatSpec)> {
    counted_by_hour(table, time, zone).map(|(grid, spec, _)| (grid, spec))
}

/// What the rows are where they hold more than one event, by the `event`
/// column: `3,868 cycle_start, 40 other`. A level before the word (`INFO`) is
/// no part of the event.
pub fn several_events(table: &Table) -> Option<String> {
    const LEVELS: [&str; 7] = ["TRACE", "DEBUG", "INFO", "NOTICE", "WARN", "WARNING", "ERROR"];
    let column = table.columns.iter().find(|c| c.name.eq_ignore_ascii_case("event") && c.kind == Kind::Text)?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for row in 0..table.row_count {
        let Some(label) = column.label(row) else {
            *counts.entry(String::new()).or_insert(0) += 1;
            continue;
        };
        let event = match label.split_once(' ') {
            Some((level, rest)) if LEVELS.contains(&level) => rest,
            _ => &label,
        };
        *counts.entry(event.replace(char::is_control, " ")).or_insert(0) += 1;
    }
    let mut kinds: Vec<(String, usize)> = counts.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if kinds.len() < 2 {
        return None;
    }
    let count = |n: usize| crate::num::group_thousands(&n.to_string());
    let (most, held) = &kinds[0];
    let rest = count(table.row_count - held);
    Some(match most.as_str() {
        "" => format!("{} with no event, {rest} other", count(*held)),
        most => format!("{} {most}, {rest} other", count(*held)),
    })
}

/// [`by_hour`], with what its cells hold in words.
pub fn counted_by_hour(table: &Table, time: usize, zone: &Zone) -> Result<(Table, HeatSpec, Folded)> {
    let column = &table.columns[time];
    let week = Week::of(column, zone)?;
    let mut counts = vec![[0u32; 24]; week.names.len()];
    let mut held = vec![Vec::new(); week.names.len() * 24];
    let mut at = Vec::new();
    for (i, v) in column.values.iter().enumerate() {
        if let Value::Time { ms, .. } = v {
            let (row, hour) = week.cell(week.hour_of(*ms));
            counts[row][hour] += 1;
            held[row * 24 + hour].push(i);
            at.push(*ms);
        }
    }
    let grain = Grain::of(at.iter().copied(), &week.zone);
    let mut notes = vec![time_range(week.min, week.max, grain, &week.zone)];
    if !week.dated {
        let (few, many) = (week.days / 7, (week.days + 6) / 7);
        notes.push(if few == many {
            format!("each weekday sums {few} days")
        } else {
            format!("each weekday sums {few} or {many} days")
        });
    }
    let without = table.row_count - at.len();
    if without > 0 {
        let what = if without == 1 { "row" } else { "rows" };
        notes.push(format!("{without} {what} with no time skipped"));
    }
    notes.extend(table.notes.iter().cloned());
    let cells: Vec<[Value; 24]> = counts
        .iter()
        .map(|row| row.map(|n| Value::Num(f64::from(n))))
        .collect();
    let about = match (week.dated, week.days % 7) {
        (true, _) => "rows counted in each hour of each date".to_string(),
        (false, 0) => format!("rows in each hour of the week, added up over {} weeks", week.days / 7),
        (false, _) => format!("rows in each hour of the week, added up over {} days", week.days),
    };
    let (grid, spec) = week.table(table, ("rows", None), &cells, notes);
    let totals = counts.iter().map(|row| Some(f64::from(row.iter().sum::<u32>()))).collect();
    let side = ("total", totals);
    Ok((grid, spec, Folded { about, each: None, side, rows: held, value: None }))
}

/// Column `value` folded by hour: a cell is the plain mean of the rows that
/// fall in it, however many, or with `--sum` their total.
pub fn values_by_hour(
    table: &Table,
    time: usize,
    value: usize,
    opts: &Options,
) -> Result<(Table, HeatSpec, Folded)> {
    let week = Week::of(&table.columns[time], &opts.zone)?;
    let column = &table.columns[value];
    let mut sums = vec![[(0.0f64, 0usize); 24]; week.names.len()];
    let mut rows = vec![Vec::new(); week.names.len() * 24];
    let (mut skipped, mut whole) = (0, true);
    for (i, (t, v)) in table.columns[time].values.iter().zip(&column.values).enumerate() {
        match (t, v) {
            (Value::Time { ms, .. }, Value::Num(v)) if v.abs() <= HUGE => {
                let (row, hour) = week.cell(week.hour_of(*ms));
                let held = &mut sums[row][hour];
                whole &= v.fract() == 0.0;
                held.0 += v;
                held.1 += 1;
                rows[row * 24 + hour].push(i);
            }
            _ => skipped += 1,
        }
    }
    if sums.iter().flatten().all(|c| c.1 == 0) {
        return Err(Error::new(format!("column '{}' has no values to plot", column.name))
            .hint("check that -x and -z name the right columns"));
    }
    let total = opts.combine == Combine::Sum;
    let figure = |sum: f64, n: usize| match total {
        true => tidy(sum),
        false => mean_shown(sum / n as f64, whole),
    };
    let cells: Vec<[Value; 24]> = sums
        .iter()
        .map(|row| {
            row.map(|(sum, n)| match n {
                0 => Value::Null,
                _ => Value::Num(figure(sum, n)),
            })
        })
        .collect();
    let name = column.name.replace(char::is_control, " ");
    let long = match week.days % 7 {
        0 => format!("{} weeks", week.days / 7),
        _ => format!("{} days", week.days),
    };
    let (about, each) = match (week.dated, total) {
        (true, _) => {
            let how = if total { "total" } else { "average" };
            (format!("{how} {name} in each hour of each date"), "")
        }
        (false, true) => (format!("total {name} in that hour of the week, over {long}"), "in total"),
        (false, false) => (
            format!("average {name} in that hour of the week, over {long}"),
            "on average",
        ),
    };
    let mut notes = vec![week.range()];
    let empty = cells.iter().flatten().filter(|v| **v == Value::Null).count();
    if empty > 0 {
        notes.push(format!("{empty} empty cells have no rows"));
    }
    if skipped > 0 {
        let what = if skipped == 1 { "row" } else { "rows" };
        notes.push(format!("{skipped} {what} with a missing value skipped"));
    }
    notes.extend(table.notes.iter().cloned());
    let (grid, spec) = week.table(table, (&column.name, column.unit), &cells, notes);
    // A row's figure is over its rows, not over its cells.
    let figures = sums
        .iter()
        .map(|row| {
            let (sum, n) = row.iter().fold((0.0, 0), |a, c| (a.0 + c.0, a.1 + c.1));
            (n > 0).then(|| figure(sum, n))
        })
        .collect();
    let side = (if total { "total" } else { "mean" }, figures);
    Ok((grid, spec, Folded { about, each: Some(each), side, rows, value: Some(value) }))
}

/// A mean as a cell holds it: beside whole numbers, one decimal at most.
fn mean_shown(v: f64, whole: bool) -> f64 {
    if whole && v.abs() >= 0.95 && v.abs() < 100.0 {
        return (v * 10.0).round() / 10.0;
    }
    three_digits(v)
}

/// [`value_labels`], with no `.0` on a number of 100 or more.
fn cell_labels(values: &[f64]) -> Vec<String> {
    let labels = value_labels(values, None);
    values
        .iter()
        .zip(labels)
        .map(|(v, label)| match label.split_once('.') {
            Some((head, tail)) if v.abs() >= 100.0 && tail.bytes().all(|b| b == b'0') => head.to_string(),
            _ => label,
        })
        .collect()
}

/// A mean to three digits, and never fewer than the whole number.
pub(super) fn three_digits(v: f64) -> f64 {
    if v == 0.0 || v.abs() >= 100.0 {
        return v.round();
    }
    let step = 10f64.powf(2.0 - v.abs().log10().floor());
    (v * step).round() / step
}

/// `Sat 19:00 is highest at 2.31 on average; Tue 04:00 is lowest at 0.21`.
fn extremes(cells: &[(&str, &str, f64)], each: &str, value: &dyn Fn(f64) -> String) -> String {
    let name = |c: &(&str, &str, f64)| match c.1.parse::<u32>() {
        Ok(hour) => format!("{} {hour:02}:00", c.0),
        Err(_) => format!("{}, {}", c.0, c.1),
    };
    let side = |word: &str, v: f64, each: &str| {
        let mut held = cells.iter().filter(|c| c.2 == v);
        let first = held.next().map(name).unwrap_or_default();
        let each = if each.is_empty() { String::new() } else { format!(" {each}") };
        // Three or more stand for no one thing.
        match (held.next(), held.next()) {
            (None, _) => Some(format!("{first} is {word} at {}{each}", value(v))),
            (Some(second), None) => Some(format!("{first} and {} are {word} at {}{each}", name(second), value(v))),
            _ => None,
        }
    };
    let most = cells.iter().map(|c| c.2).fold(f64::NEG_INFINITY, f64::max);
    let least = cells.iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
    if most == least {
        return format!("every cell is {}", value(most));
    }
    let said = [side("highest", most, each), side("lowest", least, "")];
    // Which are lowest says nothing where no one is highest.
    let low = said[1].as_ref().map_or(String::new(), |low| format!("; {low}"));
    said[0].as_ref().map_or(String::new(), |high| format!("{high}{low}"))
}

/// How light or full the plain-text glyph of a value is, of 256. Without
/// colour a diverging cell can only show one of size or sign: the glyph shows
/// the size, so zero is the faintest.
fn strength(v: f64, min: f64, max: f64, diverging: bool) -> usize {
    let t = if diverging {
        (v / max.max(-min) + 1.0) / 2.0
    } else if max > min {
        (v - min) / (max - min)
    } else {
        0.5
    };
    let level = (t * 255.0).round().clamp(0.0, 255.0) as usize;
    if diverging {
        (level * 2).abs_diff(255)
    } else {
        level
    }
}

/// The colour steps of a grid. Steps are equal in value, and a scale of both
/// signs has the same value per step on each side of zero.
///
/// A one-sided scale that starts at exactly zero, or has a cell that prints
/// zero, is stepped as one side of a diverging one: nothing is neutral, and
/// colour starts beyond it.
#[derive(Clone, Copy)]
struct Scale {
    min: f64,
    max: f64,
    diverging: bool,
    /// The least value of the top colour, where a few cells are far above.
    cap: Option<f64>,
}

impl Scale {
    /// The step of a value. Diverging: 0 for zero alone, else up to [`STEPS`]
    /// away from it on the side of its sign. Else 0 to `STEPS - 1`.
    fn step(self, v: f64) -> i32 {
        // A value on the edge of a step stays in it despite rounding.
        const SLACK: f64 = 1e-9;
        // The steps under the top one share the range below the cap.
        if let Some(cap) = self.cap {
            let below = f64::from(STEPS - 1);
            return match self.diverging {
                true if v == 0.0 => 0,
                true if v >= cap - SLACK => STEPS,
                true => ((v / cap * below - SLACK).ceil() as i32).clamp(1, STEPS - 1),
                false if v >= cap - SLACK => STEPS - 1,
                false => (((v - self.min) / (cap - self.min) * below + SLACK).floor() as i32).clamp(0, STEPS - 2),
            };
        }
        if self.diverging {
            let t = v.abs() / self.max.max(-self.min) * f64::from(STEPS);
            let k = ((t - SLACK).ceil() as i32).clamp(1, STEPS);
            match v.partial_cmp(&0.0) {
                Some(Ordering::Greater) => k,
                Some(Ordering::Less) => -k,
                _ => 0,
            }
        } else if self.max > self.min {
            let t = (v - self.min) / (self.max - self.min) * f64::from(STEPS);
            ((t + SLACK).floor() as i32).clamp(0, STEPS - 1)
        } else {
            STEPS / 2
        }
    }

    /// The level that the theme turns into the colour of `step`.
    fn level(self, step: i32) -> u8 {
        let (index, last) = if self.diverging {
            (step + STEPS, 2 * STEPS)
        } else {
            (step, STEPS - 1)
        };
        ((index * 255 + last / 2) / last) as u8
    }

    /// The steps the key shows: from that of the lowest number a cell is
    /// coloured by to that of the highest, with zero between the two signs.
    fn key(self, lowest: f64, highest: f64) -> Vec<i32> {
        (self.step(lowest)..=self.step(highest)).collect()
    }

    /// A value of `step`, for the glyph of its key cell without colour.
    fn within(self, step: i32) -> f64 {
        let (max, steps) = match self.cap {
            Some(cap) => (cap, STEPS - 1),
            None => (self.max, STEPS),
        };
        let middle = if self.diverging {
            let size = max.max(-self.min) / f64::from(steps);
            (f64::from(step) - f64::from(step.signum()) * 0.5) * size
        } else {
            let size = (max - self.min) / f64::from(steps);
            self.min + (f64::from(step) + 0.5) * size
        };
        if step == self.step(self.min) {
            self.min
        } else if step == self.step(self.max) {
            self.max
        } else {
            middle
        }
    }
}

/// Where the top cells are more than twice the 90th percentile, the 95th:
/// the value the top colour starts at.
pub(super) fn capped(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |q: f64| {
        let place = q * (sorted.len() - 1) as f64;
        let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
        low + (high - low) * place.fract()
    };
    if sorted.len() < CAPPED_FROM {
        return None;
    }
    let (most, ninety, cap) = (sorted[sorted.len() - 1], at(0.9), at(0.95).round());
    (ninety > 0.0 && most > 2.0 * ninety && cap > sorted[0] && cap < most).then_some(cap)
}

/// The rows of an axis of hours from the first hour that holds a row to the
/// last, and the note on the hours left out. None where nothing is.
fn open_hours(column: &Column, rows: &[usize], held: &dyn Fn(usize) -> bool) -> Option<(Vec<usize>, String)> {
    if !column.name.eq_ignore_ascii_case("hour") {
        return None;
    }
    let hours: Vec<u32> = rows
        .iter()
        .map(|&r| name_of(column, r).parse().ok().filter(|h| *h < 24))
        .collect::<Option<_>>()?;
    let used = hours.iter().zip(rows).filter(|(_, &r)| held(r)).map(|(&h, _)| h);
    let (first, last) = (used.clone().min()?, used.max()?);
    let (early, late) = (hours.iter().any(|&h| h < first), hours.iter().any(|&h| h > last));
    let before = early.then(|| format!("before {first:02}:00"));
    let after = late.then(|| format!("from {:02}:00 on", last + 1));
    let said: Vec<String> = before.into_iter().chain(after).collect();
    if said.is_empty() {
        return None;
    }
    let kept = hours.iter().zip(rows).filter(|(&h, _)| h >= first && h <= last).map(|(_, &r)| r);
    Some((kept.collect(), format!("no rows {}", said.join(" or "))))
}

/// A value as the nearest whole number; nothing has no sign.
fn whole_label(v: f64) -> String {
    let n = v.round();
    if n < 0.0 {
        format!("−{}", -n)
    } else {
        format!("{}", n.abs())
    }
}

/// The categories of one axis, in drawing order, and each row's category.
/// With `calendar`, text that is all weekdays or all months takes their order.
fn categories(table: &Table, column: usize, rows: &[usize], calendar: bool) -> (Vec<String>, Vec<usize>) {
    let column = &table.columns[column];
    let mut names: Vec<(String, f64)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let of_row: Vec<usize> = rows
        .iter()
        .map(|&row| {
            let name = name_of(column, row);
            *index.entry(name.clone()).or_insert_with(|| {
                let key = match column.values[row] {
                    Value::Num(v) => v,
                    Value::Time { ms, .. } => ms as f64,
                    _ => 0.0,
                };
                names.push((name, key));
                names.len() - 1
            })
        })
        .collect();
    let mut order: Vec<usize> = (0..names.len()).collect();
    if column.kind != Kind::Text {
        order.sort_by(|&a, &b| names[a].1.total_cmp(&names[b].1));
    } else if calendar {
        let text: Vec<String> = names.iter().map(|n| n.0.clone()).collect();
        order = calendar_order(&text).unwrap_or(order);
    }
    let mut place = vec![0; names.len()];
    for (at, &i) in order.iter().enumerate() {
        place[i] = at;
    }
    let sorted = order.iter().map(|&i| names[i].0.clone()).collect();
    (sorted, of_row.iter().map(|&i| place[i]).collect())
}

/// A label over every column, each cut to its cell where names would touch.
/// None where the cut ones could not be told apart.
fn every_label(names: &[String], x: usize, cell: usize) -> Option<Vec<(usize, String)>> {
    let mut seen = std::collections::HashSet::new();
    let texts: Vec<String> = names.iter().map(|n| truncate(n, cell.saturating_sub(1).min(NAME_CELLS))).collect();
    let apart = cell > 3 && texts.iter().all(|t| seen.insert(t));
    apart.then(|| texts.into_iter().enumerate().map(|(i, text)| (x + i * cell, text)).collect())
}

/// Column labels as `(column, text)`: every `k`th, the smallest `k` at which
/// they stay apart.
fn column_labels(
    names: &[String],
    x: usize,
    cell: usize,
    width: usize,
) -> (Vec<(usize, String)>, bool) {
    let text = |i: usize| truncate(&names[i], NAME_CELLS);
    // Once labels are thinned, a tick says which column each belongs to.
    let mut tick = 0;
    let mut every = 1;
    loop {
        let mut end = 0;
        let mut clear = true;
        for i in (0..names.len()).step_by(every) {
            let at = x + i * cell;
            if at < end {
                clear = false;
                break;
            }
            end = at + tick + str_width(&text(i)) + 1;
        }
        if clear || every >= names.len() {
            break;
        }
        every += 1;
        tick = usize::from(cell >= 3);
    }
    let mut labels = Vec::new();
    for i in (0..names.len()).step_by(every) {
        let at = x + i * cell;
        if at + tick + str_width(&text(i)) <= width {
            labels.push((at, text(i)));
        } else if i == 0 {
            labels.push((at, truncate(&names[0], width - at - tick)));
        }
    }
    (labels, tick == 1)
}

pub fn render(table: &Table, spec: &HeatSpec, opts: &Options) -> Result<(Frame, HeatMeta)> {
    let inner = opts.content();
    let (mut frame, mut meta) = draw(table, spec, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(table, spec, &inner.without_summary())?;
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    meta.y += by;
    meta.key_x += by;
    meta.key_row += by;
    Ok((frame, meta))
}

fn draw(table: &Table, spec: &HeatSpec, opts: &Options) -> Result<(Frame, HeatMeta)> {
    let width = opts.width;
    let z = &table.columns[spec.z];
    let present = |column: usize, row: usize| table.columns[column].values[row] != Value::Null;
    let rows: Vec<usize> = (0..table.row_count)
        .filter(|&r| present(spec.x, r) && present(spec.y, r))
        .collect();
    let unplaced = table.row_count - rows.len();
    // Hours at either end of the day in which there is no row are left out. A
    // cell that counts rows holds none where it is 0.
    let counts = opts.folded.as_ref().is_some_and(|f| f.each.is_none());
    let mut rows = rows;
    let mut closed = None;
    for axis in [spec.x, spec.y] {
        let column = &table.columns[axis];
        let held = |r: usize| match z.values[r] {
            Value::Num(v) => !counts || v != 0.0,
            Value::Null => false,
            _ => true,
        };
        if let Some((kept, note)) = open_hours(column, &rows, &held) {
            (rows, closed) = (kept, Some(note));
        }
    }
    // A grid folded from times comes in its own order.
    let calendar = !opts.as_is && opts.folded.is_none();
    let (x_names, x_of) = categories(table, spec.x, &rows, calendar);
    let (mut y_names, mut y_of) = categories(table, spec.y, &rows, calendar);
    // The figures beside a fold stand in the order of its own rows.
    if opts.folded.is_none() && !opts.order.is_empty() {
        let mut places: Vec<usize> = (0..y_names.len()).collect();
        super::order::places_listed(&mut places, &opts.order, &y_names);
        let mut now = vec![0; places.len()];
        for (at, &i) in places.iter().enumerate() {
            now[i] = at;
        }
        y_names = places.iter().map(|&i| y_names[i].clone()).collect();
        y_of = y_of.iter().map(|&i| now[i]).collect();
    }

    let mut sums: HashMap<(usize, usize), (f64, usize)> = HashMap::new();
    // The rows of the file behind each cell: a grid folded from times has rows
    // of its own.
    let mut behind: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let (mut missing, mut too_large) = (0usize, 0usize);
    for (i, &row) in rows.iter().enumerate() {
        match z.values[row] {
            Value::Num(v) if v.abs() <= HUGE => {
                let cell = sums.entry((y_of[i], x_of[i])).or_insert((0.0, 0));
                cell.0 += v;
                cell.1 += 1;
                let held = behind.entry((y_of[i], x_of[i])).or_default();
                match opts.folded.as_ref().map(|f| &f.rows).or(opts.counted.as_ref()) {
                    Some(rows) => held.extend(rows.get(row).into_iter().flatten()),
                    None => held.push(row),
                }
            }
            Value::Num(_) => too_large += 1,
            _ => missing += 1,
        }
    }
    // Several rows in a cell are added, or averaged: asked, or a column that
    // never adds up.
    let shared = sums.values().filter(|s| s.1 > 1).count();
    let mean = shared > 0 && opts.folded.is_none() && averaged(z, opts);
    if mean {
        for held in sums.values_mut().filter(|s| s.1 > 1) {
            *held = (derived(held.0 / held.1 as f64), held.1);
        }
    }
    if sums.is_empty() {
        return Err(
            Error::new(format!("column '{}' has no values to plot", z.name))
                .hint("check that -x, -y and -z name the right columns"),
        );
    }

    // The gutter gives way before columns are left out.
    let mut name_cells = y_names
        .iter()
        .map(|n| str_width(n))
        .max()
        .unwrap_or(0)
        .min(NAME_CELLS);
    let squeezed = width.saturating_sub(x_names.len() + 1).max(4);
    name_cells = name_cells.min(squeezed);
    let x = name_cells + 1;
    let available = width - x;
    let columns = x_names.len().min(available);
    // Names are written over cells as wide as the longest, where there is room.
    let named = table.columns[spec.x].kind == Kind::Text && x_names.len() <= NAMED_COLUMNS;
    let longest = x_names.iter().map(|n| str_width(n)).max().unwrap_or(0).min(NAME_CELLS);
    let widest_cell = if named { MAX_CELL.max(longest + 1) } else { MAX_CELL };
    let mut cell_width = (available / columns).clamp(1, widest_cell);
    // The figure of each row stands right of the grid, where the cells stay
    // wide enough for what they held without it.
    let side = opts.folded.as_ref().map(|f| {
        let held: Vec<f64> = f.side.1.iter().flatten().copied().collect();
        let mut texts = cell_labels(&held).into_iter();
        let texts: Vec<String> = f.side.1.iter().map(|v| v.map_or(String::new(), |_| texts.next().unwrap_or_default())).collect();
        (f.side.0, texts)
    });
    let side = side.filter(|(head, texts)| {
        let need = 1 + texts.iter().map(|t| str_width(t)).chain([str_width(head)]).max().unwrap_or(0);
        let narrower = (available.saturating_sub(need) / columns).min(widest_cell);
        let held: Vec<f64> = sums.values().map(|s| s.0).collect();
        let widest = cell_labels(&held).iter().map(|l| str_width(l)).max().unwrap_or(0);
        let kept = columns == x_names.len()
            && (narrower >= 2 || (cell_width == 1 && narrower == 1))
            && (cell_width <= widest || narrower > widest);
        if kept {
            cell_width = narrower;
        }
        kept
    });

    let unit = opts
        .unit
        .clone()
        .or_else(|| z.unit.map(|u| u.symbol()))
        .filter(|u| !u.is_empty());
    // Counted rows are named by a `--unit` word: calls, not rows.
    let counted_as = opts
        .unit
        .as_deref()
        .filter(|u| opts.folded.as_ref().is_some_and(|f| f.each.is_none()) && u.starts_with(char::is_alphabetic));
    let title = opts.title.clone().unwrap_or_else(|| {
        let z = match (counted_as, z.name.as_str()) {
            (Some(word), "rows") => word,
            _ => z.name.as_str(),
        };
        format!(
            "{} by {} and {}",
            z, table.columns[spec.y].name, table.columns[spec.x].name
        )
    });
    // A unit word alone under the title reads as something else ("min"): it
    // goes with the numbers. A symbol stays where it was.
    let unit = unit.unwrap_or_default();
    let word = unit.starts_with(char::is_alphabetic);
    let about = match &opts.folded {
        Some(folded) => Some(match counted_as {
            Some(word) => folded.about.replacen("rows", word, 1),
            None => folded.about.clone(),
        }),
        None if shared > 0 => {
            let how = if mean { "average" } else { "total" };
            Some(format!("{how} {} of the rows in each cell", z.name.replace(char::is_control, " ")))
        }
        None => None,
    };
    let mut parts: Vec<String> = about.into_iter().collect();
    if !word && !unit.is_empty() {
        parts.push(unit.clone());
    }
    let subtitle = opts.live_subtitle(&parts.join(" · "));
    let subtitle = match subtitle.is_empty() {
        true => Vec::new(),
        false => wrap_notes(std::slice::from_ref(&subtitle), width),
    };
    // The sentence speaks of every cell of the data, shown or not.
    let summary = opts.summary_lines(|| {
        if too_large > 0 {
            return String::new();
        }
        let mut at: Vec<(usize, usize)> = sums.keys().copied().collect();
        at.sort_unstable();
        // An hour beside a value is written as one: `at Tue, 14:00`.
        let clocks = |names: &[String], column: usize| -> Vec<String> {
            let hours = opts.folded.is_none() && table.columns[column].is_hours();
            names.iter().map(|n| match n.parse::<u8>() {
                Ok(h) if hours => format!("{h:02}:00"),
                _ => n.clone(),
            }).collect()
        };
        let (y_said, x_said) = (clocks(&y_names, spec.y), clocks(&x_names, spec.x));
        let cells: Vec<(&str, &str, f64)> = at
            .iter()
            .map(|&(r, c)| (y_said[r].as_str(), x_said[c].as_str(), sums[&(r, c)].0))
            .collect();
        // On the scale of the values printed in the cells.
        let value = |v: f64| {
            let mut all: Vec<f64> = at
                .iter()
                .filter(|&&(r, c)| r < opts.top.unwrap_or(DEFAULT_ROWS) && c < columns)
                .map(|k| sums[k].0)
                .collect();
            all.push(v);
            let number = cell_labels(&all).pop().unwrap_or_default();
            if word {
                format!("{number} {unit}")
            } else {
                number
            }
        };
        let x = |x: f64| x.to_string();
        let fmt = Fmt {
            value: &value,
            x: &x,
            year: false,
        };
        let counted = [
            "rows", "count", "counts", "commits", "requests", "errors", "hits", "visits", "orders",
        ];
        if let Some(each) = opts.folded.as_ref().and_then(|f| f.each) {
            extremes(&cells, each, &value)
        } else if z.unit.is_none() && counted.contains(&z.name.to_lowercase().as_str()) {
            let hours = table.columns[spec.x].name.eq_ignore_ascii_case("hour");
            // It writes the hour itself.
            let cells: Vec<(&str, &str, f64)> = at
                .iter()
                .map(|&(r, c)| (y_names[r].as_str(), x_names[c].as_str(), sums[&(r, c)].0))
                .collect();
            busiest(&cells, hours, &value).unwrap_or_else(|| summary::heat(&cells, &fmt))
        } else {
            summary::heat(&cells, &fmt)
        }
    });
    let top = 1 + subtitle.len() + summary.len() + 1;

    // Below the grid: x labels, blank, key, its zero and two note rows.
    let fits = opts.height.map(|h| h.saturating_sub(top + 6).max(1));
    let most_rows = opts
        .top
        .unwrap_or(DEFAULT_ROWS)
        .min(fits.unwrap_or(usize::MAX))
        .max(1);
    let shown_rows = y_names.len().min(most_rows);

    let grid: Vec<Vec<Option<f64>>> = (0..shown_rows)
        .map(|r| {
            (0..columns)
                .map(|c| sums.get(&(r, c)).map(|s| s.0))
                .collect()
        })
        .collect();
    let values: Vec<f64> = grid.iter().flatten().flatten().copied().collect();
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (min, max) = if values.is_empty() {
        (0.0, 0.0)
    } else {
        (min, max)
    };
    let diverging = min < 0.0 && max > 0.0;
    let labels = cell_labels(&values);
    let widest = labels.iter().map(|l| str_width(l)).max().unwrap_or(0);
    let few = x_names.len() <= NUMBER_COLUMNS;
    let numbers = few && cell_width > widest;
    // Else whole numbers, where they fit and still tell the cells apart.
    let rounded: Vec<String> = values.iter().map(|&v| whole_label(v)).collect();
    let widest = rounded.iter().map(|l| str_width(l)).max().unwrap_or(0);
    let whole = !numbers && few && cell_width > widest && max - min >= WHOLE_RANGE;
    let labels = if whole { rounded } else { labels };

    // A few cells far above the rest would leave the rest one colour: the top
    // colour then starts at the 95th percentile.
    let cap = if min >= 0.0 { capped(&values) } else { None };
    let over: Vec<bool> = values.iter().map(|&v| cap.is_some_and(|c| v > c)).collect();
    // The cells above it carry their number, where no other cell has one.
    let marked = !numbers && !whole && over.contains(&true) && {
        let wide = values.iter().zip(&over).filter(|(_, &o)| o).map(|(&v, _)| str_width(&whole_label(v)));
        wide.max().unwrap_or(0) < cell_width
    };

    let mut notes = Vec::new();
    if let Some(cap) = cap {
        let from = cell_labels(&[cap]).pop().unwrap_or_default();
        let carried = if marked { "; the cells above it show their number" } else { "" };
        notes.push(format!("the top colour is {from} and over{carried}"));
    }
    notes.extend(closed);
    if whole {
        let what = if word { &unit } else { "numbers" };
        notes.push(format!("each cell's number is rounded to whole {what}"));
    }
    if shared > 0 {
        let cells = if shared == 1 { "cell" } else { "cells" };
        let how = if mean { "averaged" } else { "summed" };
        notes.push(format!("{shared} {cells} had several rows: {how}"));
    }
    let skipped = unplaced + missing;
    if skipped > 0 {
        let what = if skipped == 1 { "row" } else { "rows" };
        notes.push(format!("{skipped} {what} with a missing value skipped"));
    }
    if diverging && !numbers && !whole && opts.surface == Surface::Plain {
        notes.push("without colour the shade shows size, not sign".to_string());
    }
    if too_large > 0 {
        notes.push(format!("{too_large} values beyond 1e300 not shown"));
    }
    if columns < x_names.len() {
        notes.push(format!("showing {columns} of {} columns", x_names.len()));
    }
    if shown_rows < y_names.len() {
        notes.push(format!("showing {shown_rows} of {} rows", y_names.len()));
    }
    notes.extend(table.notes.iter().cloned());
    let mut note_lines = wrap_notes(&notes, width);
    // The three fullest cells with their values, where one line holds them.
    if opts.folded.is_some() {
        if let Some(line) = fullest(&sums, &y_names, &x_names).filter(|l| str_width(l) <= width) {
            note_lines.insert(0, line);
        }
    }

    // The key: the steps in use, the lowest value before them and the highest
    // after.
    let from_nothing = !values.is_empty() && min == 0.0;
    // A cell that prints a whole number is coloured by that number, so that
    // cells that read alike look alike.
    let shown = |v: f64| if whole { v.round() } else { v };
    let has_zero = values.iter().any(|&v| shown(v) == 0.0);
    let scale = Scale {
        min,
        max,
        diverging: diverging || from_nothing || (whole && has_zero),
        cap,
    };
    let ends = cell_labels(&values.iter().copied().chain([min, max]).collect::<Vec<_>>());
    let low = ends.get(values.len()).cloned().unwrap_or_default();
    let mut high = ends.get(values.len() + 1).cloned().unwrap_or_default();
    if diverging {
        high.insert(0, '+');
    }
    let steps = scale.key(shown(min), shown(max));
    // Zero takes one cell between the two signs.
    let zeros = usize::from(diverging);
    let sided = steps.len() - zeros;
    let narrowest = sided + zeros;
    // Numbers too long to stand beside every step go on the row below it.
    let carried = if word { str_width(&unit) + 1 } else { 0 };
    let stacked = str_width(&low) + str_width(&high) + carried + 2 + narrowest > width;
    if word {
        // Only a unit as long as the line itself is cut.
        let beside = if stacked { str_width(&low) + 1 } else { 0 };
        let room = width.saturating_sub(beside + str_width(&high) + 1);
        if room > 0 {
            high = format!("{high} {}", truncate(&unit, room));
        }
    }
    let around = if stacked {
        0
    } else {
        str_width(&low) + str_width(&high) + 2
    };
    let needed = if stacked {
        (str_width(&low) + str_width(&high) + 1).max(narrowest)
    } else {
        around + narrowest.max(12)
    };
    let key_x = if x + needed <= width { x } else { 0 };
    let room = width
        .saturating_sub(key_x + around)
        .clamp(1, KEY_CELLS.max(narrowest));
    let step_cells = (room.saturating_sub(zeros) / sided.max(1)).clamp(1, KEY_STEP);
    // Each cell of the strip and its step.
    let mut strip_steps: Vec<i32> = steps
        .iter()
        .flat_map(|&k| {
            let cells = if diverging && k == 0 { 1 } else { step_cells };
            std::iter::repeat_n(k, cells)
        })
        .collect();
    if strip_steps.len() > room {
        // Too narrow for every step: evenly spaced ones, both ends kept.
        let last = strip_steps.len() - 1;
        strip_steps = (0..room)
            .map(|i| strip_steps[i * last / (room - 1).max(1)])
            .collect();
    }
    let key_cells = strip_steps.len();
    let zero_at = strip_steps.iter().position(|&k| diverging && k == 0);

    let axis_row = top + shown_rows;
    let key_row = axis_row + 2;
    let after_key = key_row + 1 + usize::from(diverging || stacked);
    let height = if note_lines.is_empty() {
        after_key
    } else {
        after_key + 1 + note_lines.len()
    };
    let mut canvas = Canvas::new(width, height);
    canvas.text(0, 0, &truncate(&title, width), Role::Title, None);
    for (i, line) in subtitle.iter().enumerate() {
        canvas.text(0, 1 + i, line, Role::Subtitle, None);
    }
    draw_summary(&mut canvas, &summary, 1 + subtitle.len());
    // The series of a heat cell says which ramp its level is on.
    let ramp = Some(usize::from(scale.diverging));
    let paint = |canvas: &mut Canvas, at: usize, row: usize, v: f64, cells: usize, text: &str| {
        let level = scale.level(scale.step(v));
        let strong = match scale.cap {
            Some(cap) if v >= cap => 255,
            // The full glyph is the top colour's alone.
            Some(cap) => strength(v, min, cap, false) * 4 / 5,
            None => strength(v, min, max, diverging),
        };
        let shade = SHADES[strong * SHADES.len() / 256];
        let fill = if text.is_empty() { shade } else { ' ' };
        for k in 0..cells {
            canvas.put(at + k, row, fill, Role::HeatCell(level), ramp);
        }
        let start = at + (cells - str_width(text).min(cells)) / 2;
        canvas.text(start, row, text, Role::HeatCell(level), ramp);
    };

    let mut label = labels.iter();
    let mut above = over.iter();
    for (r, cells) in grid.iter().enumerate() {
        let name = truncate(&y_names[r], name_cells);
        let at = name_cells.saturating_sub(str_width(&name));
        canvas.text(at, top + r, &name, Role::TickLabel, None);
        for (c, value) in cells.iter().enumerate() {
            let Some(v) = *value else {
                continue;
            };
            let text = label.next().map_or("", String::as_str);
            let rounded = whole_label(v);
            let text = match above.next() {
                _ if numbers || whole => text,
                Some(true) if marked => rounded.as_str(),
                _ => "",
            };
            let at = x + c * cell_width;
            paint(&mut canvas, at, top + r, shown(v), cell_width, text);
        }
    }
    // What each tile is, for a hand on it: the figure it was painted by, and
    // apart from that how many rows went into it.
    let mut hits = Hits::new(columns * cell_width, shown_rows).tiled();
    let hour = |names: &[String], column: usize, i: usize| match names[i].parse::<u8>() {
        Ok(h) if h < 24 && (opts.folded.is_some() || table.columns[column].is_hours()) => format!("{h:02}:00"),
        _ => clean(&names[i]),
    };
    let z_name = clean(&z.name);
    let counts = counts || opts.counted.is_some();
    for (r, cells) in grid.iter().enumerate() {
        for (c, value) in cells.iter().enumerate() {
            let place = format!("{}, {}", hour(&y_names, spec.y, r), hour(&x_names, spec.x, c));
            let rows = behind.get(&(r, c)).cloned().unwrap_or_default();
            let how = match &opts.folded {
                Some(folded) => folded.side.0,
                None if mean => "mean",
                None => "total",
            };
            let said = match value {
                None if opts.folded.is_some() => format!("{place}: no rows"),
                None => format!("{place}: no value"),
                Some(_) if counts && rows.is_empty() => format!("{place}: 0 rows"),
                Some(_) if counts => place,
                Some(v) if rows.len() == 1 => format!("{place}: {z_name} {}", short(*v)),
                Some(v) => format!("{place}: {how} {z_name} {}", short(*v)),
            };
            let hit = hits.add(said, rows);
            for k in 0..cell_width {
                hits.put(c * cell_width + k, r, hit);
            }
        }
    }
    let value = match &opts.folded {
        Some(folded) => folded.value,
        None => opts.counted.is_none().then_some(spec.z),
    };
    canvas.lies_under((x, top, columns * cell_width, shown_rows), hits.summed_by(value.into_iter().collect()).done());
    if let Some((head, texts)) = &side {
        let from = x + columns * cell_width + 1;
        let wide = texts.iter().map(|t| str_width(t)).chain([str_width(head)]).max().unwrap_or(0);
        canvas.text(from + wide - str_width(head), top - 1, head, Role::Subtitle, None);
        for (r, text) in texts.iter().take(shown_rows).enumerate() {
            canvas.text(from + wide - str_width(text), top + r, text, Role::Subtitle, None);
        }
    }
    let mut labelled = column_labels(&x_names[..columns], x, cell_width, width);
    if named && labelled.0.len() < columns {
        if let Some(all) = every_label(&x_names[..columns], x, cell_width) {
            labelled = (all, false);
        }
    }
    let (names, ticked) = labelled;
    for (at, name) in names {
        if ticked {
            canvas.put(at, axis_row, '▏', Role::XTick, None);
        }
        canvas.text(at + usize::from(ticked), axis_row, &name, Role::XTick, None);
    }

    let strip = if stacked {
        key_x
    } else {
        canvas.text(key_x, key_row, &low, Role::TickLabel, None);
        key_x + str_width(&low) + 1
    };
    for (i, &k) in strip_steps.iter().enumerate() {
        if diverging && k == 0 && !has_zero {
            // No cell is zero: a mark between the signs, not a colour.
            canvas.put(strip + i, key_row, '│', Role::TickLabel, None);
        } else {
            paint(&mut canvas, strip + i, key_row, scale.within(k), 1, "");
        }
    }
    let under = key_row + 1;
    if stacked {
        // The lowest under the left end, the highest under the right one.
        let end = (strip + key_cells).max(strip + str_width(&low) + 1 + str_width(&high));
        let right = end.min(width).saturating_sub(str_width(&high));
        canvas.text(strip, under, &low, Role::TickLabel, None);
        canvas.text(right, under, &high, Role::TickLabel, None);
    } else {
        canvas.text(strip + key_cells + 1, key_row, &high, Role::TickLabel, None);
    }
    // Under the numbers, zero gives way to them.
    let clear = |at: usize| !stacked || canvas.get(at, under).ch == ' ';
    if let Some(at) = zero_at.map(|k| strip + k).filter(|&at| clear(at)) {
        canvas.text(at, under, "0", Role::TickLabel, None);
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, after_key + 1 + i, line, Role::Note, None);
    }

    let stats = if opts.stats {
        // Over every cell of the data, the ones not shown included.
        // A cell of several rows is their sum, without the dust of adding.
        let mut cells: Vec<((usize, usize), f64)> = sums
            .iter()
            .map(|(&k, s)| (k, if s.1 > 1 && !mean { tidy(s.0) } else { s.0 }))
            .collect();
        cells.sort_by_key(|c| c.0);
        let name = |(r, c): (usize, usize)| format!("{} {}", y_names[r], x_names[c]);
        let mean: f64 = cells.iter().map(|c| c.1 / cells.len() as f64).sum();
        // Stable sorts: equal values stay in reading order.
        cells.sort_by(|a, b| b.1.total_cmp(&a.1));
        let low = cells.iter().fold(cells[0], |m, &c| {
            if c.1 < m.1 || (c.1 == m.1 && c.0 < m.0) {
                c
            } else {
                m
            }
        });
        let mut lines = vec![format!(
            "{}: n={} min={} ({}) max={} ({}) mean={}",
            z.name.replace(char::is_control, " "),
            cells.len(),
            full_grouped(low.1),
            name(low.0),
            full_grouped(cells[0].1),
            name(cells[0].0),
            full_grouped(derived(mean))
        )];
        lines.extend(
            cells
                .iter()
                .take(TOP_CELLS)
                .map(|&(at, v)| format!("top {}: {}", name(at), full_grouped(v))),
        );
        lines
    } else {
        Vec::new()
    };
    let meta = HeatMeta {
        x_names: x_names[..columns].to_vec(),
        y_names: y_names[..shown_rows].to_vec(),
        x,
        y: top,
        cell_width,
        grid,
        min,
        max,
        numbers,
        whole,
        diverging,
        key_row,
        key_x: strip,
        key_cells,
    };
    let frame = Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta: Meta {
            plots: Vec::new(),
            notes,
            stats,
            merged_cells: 0,
            marks: Vec::new(),
        },
    };
    Ok((frame, meta))
}
