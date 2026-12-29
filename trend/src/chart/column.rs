//! Upright columns for a short series: twelve months around a zero line, a
//! dozen sizes and what each gives.
//!
//! Every column carries its value, so there is no y axis. A chart that has no
//! room for all the values is not drawn here; rows take it (see
//! [`super::bar`]).
//!
//! Columns rise from zero in eighths of a row. They hang from it in halves:
//! `▀` is the only partial block that starts at the top of a cell. On the card
//! they hang in whole rows, on a scale chosen to round them least.

use crate::time::Written;
use std::collections::HashMap;

use super::bar::called;
use super::bar::{
    averaged, bar_labels, combined_note, end_name, is_ratio, note_counted, open_row, period_labels,
    plain_notes, pooled_ratio, reasons, repeats, Ratio, stat, totals, counted_bars, IN_PERCENT, WHOLE,
};
use super::{Combine, order, rows, short, words, End, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{Kind, Table, Value};
use crate::frame::{Frame, Surface};
use crate::num::{derived, full_grouped, tidy, Unit};
use crate::scale::{full_date, Grain};
use crate::summary;
use crate::theme::Tone;
use crate::under::{Span, Spot, Under};
use crate::time::{DateTime, Zone};
use crate::width::str_width;

/// Which columns of the table to draw.
#[derive(Debug, Clone, Copy)]
pub struct ColumnSpec {
    pub name: usize,
    /// `None` counts the rows of each name.
    pub value: Option<usize>,
}

/// One drawn column.
#[derive(Debug, Clone)]
pub struct Drawn {
    /// The first cell and how many the column is wide.
    pub x: usize,
    pub w: usize,
    /// `None` for a step with no value.
    pub value: Option<f64>,
    /// The value as printed.
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct ColumnMeta {
    pub columns: Vec<Drawn>,
    /// Columns above zero end in the row over this one; those below start in it.
    pub zero_row: usize,
    /// Rows above and below zero that columns can reach into.
    pub above: usize,
    pub below: usize,
    pub rows_per_unit: f64,
    /// What a printed label is multiplied by: 1000 under "thousand $".
    pub times: f64,
}

/// Fewer than this say more as rows, or as a sentence.
const FEWEST: usize = 4;
const MOST: usize = 40;
/// The most cells from one column to the next.
const WIDEST: usize = 8;
/// Larger magnitudes would overflow the sums.
const HUGE: f64 = 1e300;
const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One step along x.
#[derive(Debug, Clone)]
struct Slot {
    /// Its place among the steps of a time axis, else 0.
    key: i64,
    /// Under the column.
    short: String,
    /// The month or year that `short` leaves out.
    group: Option<String>,
    /// As the sentence and the stats write it.
    full: String,
    value: Option<f64>,
}

/// The steps of x in order, and what is worth a note.
struct Steps {
    /// How a time is put to its step.
    clock: Option<(Grain, Zone)>,
    slots: Vec<Slot>,
    notes: Vec<String>,
    /// x is a number: a dose, a size, a count.
    numeric: bool,
    /// What every name leaves unsaid: the year or the day they share.
    shared: Option<String>,
}

/// The steps under the columns, `pitch` cells to each.
#[derive(Debug)]
struct Places {
    pitch: usize,
    spans: Vec<Span>,
    /// The value printed on each column.
    said: Vec<String>,
}

impl Under for Places {
    fn at(&self, x: usize, _: usize) -> Option<Spot> {
        let i = x / self.pitch.max(1);
        Some(Spot { spans: vec![self.spans.get(i)?.clone()], said: self.said.get(i)?.clone() })
    }
}

/// Whole steps between sorted places: the smallest, when all the others are
/// multiples of it and at most a third of the places would be empty.
fn even(places: &[i64]) -> Option<i64> {
    let step = places.windows(2).map(|w| w[1] - w[0]).min().filter(|&s| s > 0)?;
    let span = places.last()? - places.first()?;
    let slots = span / step + 1;
    let all = places.iter().all(|p| (p - places[0]) % step == 0);
    let empty = slots - places.len() as i64;
    (all && slots <= MOST as i64 && empty * 3 <= slots).then_some(step)
}

/// What several rows at one x come to.
#[derive(Clone, Copy)]
struct How {
    /// The mean, not the total.
    mean: bool,
    /// The ratio of two sums.
    ratio: Option<Ratio>,
    /// The total was asked for.
    asked: bool,
}

impl How {
    fn note(&self, table: &Table, held: impl IntoIterator<Item = usize>) -> String {
        match self.ratio {
            Some(ratio) => ratio.note(table, held),
            None => combined_note(self.mean, self.asked, held),
        }
    }
}

/// The values summed per distinct x, in x order: `(x, sum)`.
fn sums(
    table: &Table,
    spec: &ColumnSpec,
    how: How,
    x_of: impl Fn(&Value) -> Option<f64>,
) -> Option<Sums> {
    let mut at: HashMap<u64, usize> = HashMap::new();
    let How { mean, ratio, .. } = how;
    let mut parts: HashMap<usize, (f64, f64)> = HashMap::new();
    let mut out = Sums {
        mean: mean || ratio.is_some(),
        ..Sums::default()
    };
    for row in 0..table.row_count {
        let value = match spec.value.map(|c| &table.columns[c].values[row]) {
            None => Some(1.0),
            Some(Value::Num(v)) if v.abs() <= HUGE => Some(*v),
            // Rows can say that a value was left out for its size.
            Some(Value::Num(_)) => return None,
            Some(_) => None,
        };
        // So can they for a row with no name.
        let x = x_of(&table.columns[spec.name].values[row])? + 0.0;
        let i = *at.entry(x.to_bits()).or_insert_with(|| {
            out.list.push((x, None));
            out.of.push(0);
            out.list.len() - 1
        });
        if let Some((over, under)) = ratio.and_then(|r| r.parts(table, row)) {
            let held = parts.entry(i).or_default();
            held.0 += over;
            held.1 += under;
        }
        if let Some(v) = value {
            out.of[i] += 1;
            let sum = &mut out.list[i].1;
            out.shared += usize::from(sum.is_some());
            // A sum is kept without the dust of adding.
            *sum = Some(sum.map_or(v, |s| tidy(s + v)));
        }
    }
    // Ratios do not add up: the rows of bars refuse them.
    if out.shared > 0 && !out.mean && spec.value.is_some_and(|c| is_ratio(&table.columns[c].name)) {
        return None;
    }
    if out.mean {
        for (slot, &n) in out.list.iter_mut().zip(&out.of).filter(|(_, &n)| n > 1) {
            slot.1 = slot.1.map(|sum| derived(sum / n as f64));
        }
    }
    for (i, held) in parts {
        if let Some(v) = ratio.filter(|_| out.of[i] > 1).and_then(|r| r.of(held)) {
            out.list[i].1 = Some(v);
        }
    }
    out.list.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(out)
}

/// The rows behind each x, where some x has several.
type Sharing = Vec<usize>;

#[derive(Default)]
struct Sums {
    list: Vec<(f64, Option<f64>)>,
    /// The values added into each sum, in the order the x came.
    of: Vec<usize>,
    /// Whether a shared x shows the mean of its values, not their sum.
    mean: bool,
    /// Values added to one already there.
    shared: usize,
}

impl Sums {
    fn sharing(&self) -> Sharing {
        match self.of.iter().any(|&n| n > 1) {
            true => self.of.clone(),
            false => Vec::new(),
        }
    }
}

/// The place of a date in the units of its grain.
fn place(d: &DateTime, grain: Grain) -> i64 {
    match grain {
        Grain::Year => d.year,
        Grain::Month => d.year * 12 + i64::from(d.month) - 1,
        Grain::Day => d.to_ms() / 86_400_000,
        Grain::Hour => d.to_ms() / 3_600_000,
        Grain::Minute => d.to_ms() / 60_000,
        Grain::Fine => d.to_ms(),
    }
}

fn date_at(place: i64, grain: Grain) -> DateTime {
    match grain {
        Grain::Year => DateTime::date(place, 1, 1),
        Grain::Month => DateTime::date(place.div_euclid(12), place.rem_euclid(12) as u32 + 1, 1),
        Grain::Day => DateTime::from_ms(place * 86_400_000),
        Grain::Hour => DateTime::from_ms(place * 3_600_000),
        Grain::Minute => DateTime::from_ms(place * 60_000),
        Grain::Fine => DateTime::from_ms(place),
    }
}

/// The columns of a time axis, the rows behind them, what their names leave
/// unsaid and how a time is put to its column.
type TimeSteps = (Vec<Slot>, Sharing, Option<String>, (Grain, Zone));

fn time_steps(
    table: &Table,
    spec: &ColumnSpec,
    zone: &Zone,
    how: How,
) -> Option<TimeSteps> {
    let column = &table.columns[spec.name];
    let naive = column
        .values
        .iter()
        .all(|v| !matches!(v, Value::Time { naive: false, .. }));
    let zone = if naive { &Zone::Utc } else { zone };
    let times: Vec<i64> = column.values.iter().filter_map(|v| match v {
        Value::Time { ms, .. } => Some(*ms),
        _ => None,
    }).collect();
    // Quarters and weeks are stepped as such, however sparse the file is.
    let written = column.written();
    let (grain, period) = match written {
        Written::Quarter => (Grain::Month, Some(3)),
        Written::Week => (Grain::Day, Some(7)),
        Written::Date => (Grain::of(times.iter().copied(), zone), None),
    };
    if grain == Grain::Fine {
        return None;
    }
    // A DST fold puts two distinct instants at one wall-clock place; summing
    // them would make a false spike, so the line draws them instead.
    if matches!(grain, Grain::Hour | Grain::Minute) {
        let mut seen: HashMap<i64, i64> = HashMap::new();
        for &ms in &times {
            let p = place(&DateTime::from_ms(zone.wall_ms(ms)), grain);
            if seen.insert(p, ms).is_some_and(|first| first != ms) {
                return None;
            }
        }
    }
    let sums = sums(table, spec, how, |v| match v {
        Value::Time { ms, .. } => {
            Some(place(&DateTime::from_ms(zone.wall_ms(*ms)), grain) as f64)
        }
        _ => None,
    })?;
    let places: Vec<i64> = sums.list.iter().map(|p| p.0 as i64).collect();
    let step = match period {
        // The same quarter of every year is a yearly series.
        Some(3) if places.windows(2).all(|w| (w[1] - w[0]) % 12 == 0) => 12,
        Some(step) => step,
        None => even(&places)?,
    };
    let (first, last) = (date_at(places[0], grain), date_at(*places.last()?, grain));
    let one_year = first.year == last.year;
    let one_day = one_year && (first.month, first.day) == (last.month, last.day);
    let mut slots = Vec::new();
    let mut have = sums.list.iter().peekable();
    let mut p = places[0];
    while p <= *places.last()? {
        let value = have.next_if(|h| h.0 as i64 == p).and_then(|h| h.1);
        let d = date_at(p, grain);
        let month = MONTHS[d.month as usize - 1];
        let clock = format!("{:02}:{:02}", d.hour, d.minute);
        let (short, group, full) = match grain {
            _ if period.is_some() => {
                let (name, year) = written.period(d.to_ms())?;
                let full = format!("{name} {year}");
                (name, Some(year.to_string()), full)
            }
            Grain::Year => (d.year.to_string(), None, d.year.to_string()),
            Grain::Month if one_year => (month.to_string(), None, month.to_string()),
            Grain::Month => (
                month.to_string(),
                Some(d.year.to_string()),
                format!("{month} {}", d.year),
            ),
            Grain::Day => {
                let day = format!("{month} {}", d.day);
                let full = if one_year { day } else { format!("{day}, {}", d.year) };
                (d.day.to_string(), Some(month.to_string()), full)
            }
            _ if one_day => (clock.clone(), None, clock),
            _ => {
                let day = format!("{month} {}", d.day);
                (clock.clone(), Some(day.clone()), format!("{day}, {clock}"))
            }
        };
        slots.push(Slot { short, group, full, value, key: p });
        p += step;
    }
    let shared = match grain {
        _ if period.is_some() => None,
        Grain::Year => None,
        _ if one_day && !matches!(grain, Grain::Month | Grain::Day) => Some(full_date(&first)),
        _ => one_year.then(|| first.year.to_string()),
    };
    Some((slots, sums.sharing(), shared, (grain, zone.clone())))
}

/// What to say of steps that are not equal, though their columns are drawn at
/// equal distances.
fn uneven(xs: &[f64], name: &str) -> Option<String> {
    if xs.len() < 2 {
        return None;
    }
    let same = |v: Vec<f64>| {
        let first = *v.first()?;
        v.iter().all(|x| (x - first).abs() <= first.abs() * 1e-6).then_some(first)
    };
    if same(xs.windows(2).map(|w| w[1] - w[0]).collect()).is_some() {
        return None;
    }
    let ratio = same(xs.windows(2).map(|w| w[1] / w[0]).collect()).filter(|_| xs[0] > 0.0);
    Some(match ratio.map(|r| (r, words::times(r))) {
        Some((2.0, _)) => format!("{name} doubles from column to column"),
        // Only a ratio that its text gives in full.
        Some((r, text)) if text.trim_end_matches('×').parse() == Ok(r) => {
            format!("{name} grows {text} from column to column")
        }
        _ => format!("columns are evenly spaced, the steps of {name} are not"),
    })
}

/// Numbers that rise through the file. Even steps show a missing one as an
/// empty place; uneven steps are told in a note.
fn number_steps(table: &Table, spec: &ColumnSpec, how: How) -> Option<Steps> {
    let column = &table.columns[spec.name];
    let xs: Vec<f64> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Num(x) => Some(*x),
            _ => None,
        })
        .collect();
    // Ids and codes come in any order; steps are given in theirs.
    if !xs.windows(2).all(|w| w[0] < w[1]) {
        return None;
    }
    let sums = sums(table, spec, how, |v| match v {
        Value::Num(x) => Some(*x),
        _ => None,
    })?;
    let slot = |x: f64, value: Option<f64>| Slot {
        key: 0,
        short: x.to_string(),
        group: None,
        full: x.to_string(),
        value,
    };
    let whole = xs.iter().all(|x| x.fract() == 0.0 && x.abs() < 1e15);
    let places: Vec<i64> = xs.iter().map(|&x| x as i64).collect();
    let mut notes = Vec::new();
    let slots = match even(&places).filter(|_| whole) {
        Some(step) => {
            let mut have = sums.list.iter().peekable();
            (0..=(places.last()? - places[0]) / step)
                .map(|k| {
                    let x = (places[0] + k * step) as f64;
                    slot(x, have.next_if(|h| h.0 == x).and_then(|h| h.1))
                })
                .collect()
        }
        None => {
            // The gaps between columns are equal, those between the x are not.
            notes.extend(uneven(&xs, &clean(&column.name)));
            sums.list.iter().map(|&(x, v)| slot(x, v)).collect()
        }
    };
    Some(Steps {
        clock: None,
        slots,
        notes,
        numeric: true,
        shared: None,
    })
}

/// What stands under each of a run of seasons (`2011/12`) or quarters (`Q1
/// 2025`) that rise through the file: the name, and the year of a quarter.
fn periods_in_order(names: &[String]) -> Option<Vec<(String, Option<String>)>> {
    let year = |s: &str| (s.len() == 4).then(|| s.parse::<i64>().ok()).flatten();
    let season = |name: &str| {
        let (from, to) = name.trim().split_once(['/', '-', '–'])?;
        let from = year(from)?;
        let next = (to.len() == 2 && to.parse() == Ok((from + 1) % 100))
            || year(to) == Some(from + 1);
        let short = format!("{:02}/{:02}", from % 100, (from + 1) % 100);
        next.then_some((from * 4, (short, None)))
    };
    let quarter = |name: &str| {
        let words: Vec<&str> = name.split([' ', '-']).filter(|w| !w.is_empty()).collect();
        let [a, b] = words[..] else { return None };
        let (q, y) = if a.starts_with(['Q', 'q']) { (a, b) } else { (b, a) };
        let q: i64 = q.strip_prefix(['Q', 'q'])?.parse().ok().filter(|q| (1..=4).contains(q))?;
        let y = year(y)?;
        Some((y * 4 + q, (format!("Q{q}"), Some(y.to_string()))))
    };
    let held: Option<Vec<_>> = names
        .iter()
        .map(|n| season(n))
        .collect::<Option<_>>()
        .or_else(|| names.iter().map(|n| quarter(n)).collect());
    let held = held?;
    let rising = held.windows(2).all(|w| w[0].0 < w[1].0);
    rising.then(|| held.into_iter().map(|h| h.1).collect())
}

/// What stands under each of a run of hours (`09:00`) or months (`2024-07`) that
/// follow one another without a hole: the name, and the year of a month. A
/// name may go on in brackets: `2024-07 (to 20th)`.
fn clock_in_order(names: &[String]) -> Option<Vec<(String, Option<String>)>> {
    let bare = |name: &str| name.split(" (").next().unwrap_or(name).trim().to_string();
    let two = |s: &str| (s.len() == 2).then(|| s.parse::<i64>().ok()).flatten();
    let hour = |name: &str| {
        let (h, m) = name.split_once(':')?;
        let at = two(h).filter(|h| (0..24).contains(h) && m == "00")?;
        Some((at, (format!("{at:02}"), None)))
    };
    let month = |name: &str| {
        let (y, m) = name.split_once('-')?;
        let year = (y.len() == 4).then(|| y.parse::<i64>().ok()).flatten()?;
        let at = two(m).filter(|m| (1..=12).contains(m))? - 1;
        Some((year * 12 + at, (MONTHS[at as usize].to_string(), Some(y.to_string()))))
    };
    let held: Option<Vec<_>> = names.iter().map(|n| hour(&bare(n))).collect();
    let held = held.or_else(|| names.iter().map(|n| month(&bare(n))).collect())?;
    let next = held.windows(2).all(|w| w[1].0 == w[0].0 + 1);
    next.then(|| held.into_iter().map(|h| h.1).collect())
}

/// Hours of the day, months and weekdays by name.
fn named_steps(
    table: &Table,
    spec: &ColumnSpec,
    how: How,
) -> Option<(Vec<Slot>, Sharing)> {
    let column = &table.columns[spec.name];
    let mut names: Vec<String> = Vec::new();
    for v in &column.values {
        let Value::Text(s) = v else {
            return None;
        };
        if !names.contains(s) {
            if names.len() == MOST {
                return None;
            }
            names.push(s.clone());
        }
    }
    let dated = periods_in_order(&names).or_else(|| clock_in_order(&names));
    if dated.is_none() && !order::is_calendar(&names) {
        return None;
    }
    // Seasons and quarters stand in the order of the file.
    let places = match &dated {
        Some(_) => (0..names.len()).collect(),
        None => order::natural(&names)?,
    };
    let at = |s: &str| {
        let i = names.iter().position(|n| n == s)?;
        places.iter().position(|&p| p == i).map(|p| p as f64)
    };
    let sums = sums(table, spec, how, |v| match v {
        Value::Text(s) => at(s),
        _ => None,
    })?;
    let slots = sums
        .list
        .iter()
        .map(|&(p, value)| {
            let name = names[places[p as usize]].trim().to_string();
            let (short, group) = match dated.as_ref() {
                Some(dated) => dated[places[p as usize]].clone(),
                None => (name.chars().take(3).collect(), None),
            };
            Slot {
                key: 0,
                short,
                group,
                full: name,
                value,
            }
        })
        .collect();
    Some((slots, sums.sharing()))
}

fn steps(table: &Table, spec: &ColumnSpec, opts: &Options) -> Option<Steps> {
    let zone = &opts.zone;
    let how = How {
        mean: spec.value.is_some_and(|c| averaged(&table.columns[c], opts)),
        ratio: pooled_ratio(table, spec.value, opts),
        asked: opts.combine == Combine::Sum,
    };
    let mut steps = match table.columns[spec.name].kind {
        Kind::Number => number_steps(table, spec, how)?,
        kind => {
            let (slots, summed, shared, clock) = match kind {
                Kind::Time => {
                    let (a, b, c, clock) = time_steps(table, spec, zone, how)?;
                    (a, b, c, Some(clock))
                }
                _ => {
                    let (slots, summed) = named_steps(table, spec, how)?;
                    (slots, summed, None, None)
                }
            };
            let mut notes = Vec::new();
            if spec.value.is_some() && !summed.is_empty() {
                notes.push(how.note(table, summed));
            }
            // What a name says in brackets has no room under its column.
            let cut = |s: &&Slot| kind != Kind::Time && s.full.contains(" (") && s.full.ends_with(')');
            notes.extend(slots.iter().filter(cut).map(|s| clean(&s.full)));
            Steps {
                clock,
                slots,
                notes,
                numeric: false,
                shared,
            }
        }
    };
    let values = steps.slots.iter().filter(|s| s.value.is_some()).count();
    if values < FEWEST || steps.slots.len() > MOST {
        return None;
    }
    // A rate is written with one decimal from 10 up, as its rows write it.
    if spec.value.is_some_and(|c| called(table, &table.columns[c]).is_some())
        && steps.slots.iter().any(|s| s.value.is_some_and(|v| v >= 10.0))
    {
        for slot in &mut steps.slots {
            slot.value = slot.value.map(|v| (v * 10.0 + 1e-7).round() / 10.0);
        }
    }
    let value = spec.value.map(|c| &table.columns[c]);
    for note in &mut steps.notes {
        *note = super::bar::with_sum(std::mem::take(note), value, opts);
    }
    let missing = steps.slots.len() - values;
    if missing > 0 {
        steps.notes.push(format!("–: no value ({missing})"));
    }
    Some(steps)
}

fn clean(name: &str) -> String {
    name.replace(char::is_control, " ")
}

/// The values as printed on the columns, in at most `cells` each.
struct Labels {
    text: Vec<String>,
    /// What the subtitle has to say about them: `thousand $`.
    word: Option<String>,
    times: f64,
}

/// A value as the sentence gives it: `−$21,400`.
pub(super) fn exact(v: f64, unit: Option<Unit>, word: Option<&str>) -> String {
    let text = stat(v.abs());
    let sign = if v < 0.0 { "−" } else { "" };
    let text = format!("{sign}{}", unit.map_or(text.clone(), |u| u.apply(&text)));
    word.map_or(text.clone(), |w| format!("{text} {w}"))
}

/// The largest part of the largest value that a label may be off by.
const OFF: f64 = 0.006;

/// Labels that fit: in full, else with the unit and the thousands in the
/// subtitle, else with fewer decimals. `None` when they would say too little.
/// With `thousands`, four figures with no room for their comma are read as
/// thousands.
fn labels(values: &[f64], unit: Option<Unit>, cells: usize, under: f64, thousands: bool) -> Option<Labels> {
    let fits = |text: &[String]| text.iter().all(|t| str_width(t) <= cells);
    let whole = bar_labels(values, unit, &[], under);
    let full = if fits(&whole) { whole } else { bar_labels(values, unit, &[], 0.0) };
    if fits(&full) {
        return Some(Labels {
            text: full,
            word: None,
            times: 1.0,
        });
    }
    let bare = bar_labels(values, None, &[], 0.0);
    let suffix = bare.iter().find_map(|t| t.chars().last().filter(|c| "kMBT".contains(*c)));
    let (times, scale) = match suffix {
        None => (1.0, ""),
        Some('k') => (1e3, "thousand"),
        Some('M') => (1e6, "million"),
        Some('B') => (1e9, "billion"),
        Some(_) => (1e12, "trillion"),
    };
    let symbol = unit.map_or(String::new(), Unit::symbol);
    let word = format!("{scale} {symbol}").trim().to_string();
    let word = (!word.is_empty()).then_some(word);
    let cut: Vec<String> = bare
        .iter()
        .map(|t| t.trim_end_matches(['k', 'M', 'B', 'T']).to_string())
        .collect();
    if fits(&cut) {
        return Some(Labels {
            text: cut,
            word,
            times,
        });
    }
    let most = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    // Four figures with no room for their comma are read as thousands.
    let (times, word, finest) = match suffix {
        None if thousands && (1e3..1e4).contains(&most) => {
            let word = format!("thousand {symbol}").trim().to_string();
            (1e3, Some(word), 3)
        }
        _ => (times, word, 2),
    };
    let most = most / times;
    for decimals in (0..finest).rev() {
        let near = |v: f64| {
            let text = format!("{:.decimals$}", v.abs() / times);
            let off = (text.parse::<f64>().unwrap_or(f64::INFINITY) - v.abs() / times).abs();
            // A value that is not zero may not read as zero.
            let seen = v == 0.0 || text.bytes().any(|b| (b'1'..=b'9').contains(&b));
            let sign = if v < 0.0 { "−" } else { "" };
            (seen && off <= most * OFF).then(|| format!("{sign}{}", crate::num::group_thousands(&text)))
        };
        let text: Option<Vec<String>> = values.iter().map(|&v| near(v)).collect();
        if let Some(text) = text.filter(|t| fits(t)) {
            return Some(Labels { text, word, times });
        }
    }
    None
}

/// Cells per column, and the values as printed in them.
struct Plan {
    steps: Steps,
    pitch: usize,
    labels: Labels,
}

fn unit_of(table: &Table, spec: &ColumnSpec, opts: &Options) -> (Option<Unit>, Option<String>) {
    match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, symbol.is_none().then(|| u.clone()).filter(|u| !u.is_empty()))
        }
        None => (spec.value.and_then(|c| table.columns[c].unit), None),
    }
}

fn plan(table: &Table, spec: &ColumnSpec, opts: &Options) -> Option<Plan> {
    fitted(steps(table, spec, opts)?, table, spec, opts, false)
}

/// A period's name under its column, what that leaves out, the name in full
/// and its value.
pub(super) type CountedSlot = (String, Option<String>, String, Option<f64>);

/// Rows already counted per period, to be drawn as columns.
pub(super) struct Counted<'a> {
    pub slots: &'a [CountedSlot],
    /// The first parts of the subtitle: what a column is.
    pub head: Vec<String>,
    pub shared: Option<String>,
    pub summary: &'a str,
    /// The periods that are never the lowest.
    pub unranked: &'a [String],
    pub stats: Vec<String>,
    /// The columns that are lit in place of the leading one.
    pub lit: Option<&'a [String]>,
    /// The values drawn are sizes of amounts below zero: each keeps its sign.
    pub signed: bool,
    /// A rule at this column, whether it falls inside it, and its label.
    pub rule: Option<(usize, bool, String)>,
}

/// Where a mark stands.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum At {
    Number(f64),
    Time(i64),
    Name(String),
}

/// A series told and marked by another chart, drawn as columns.
pub(super) struct Marked {
    pub summary: String,
    /// Labels over their columns, or under the plot with no room there.
    pub marks: Vec<(At, String)>,
    /// What the marks come from.
    pub note: Option<String>,
}

/// How many columns a series takes, or `None` when it is not one of steps.
pub(super) fn slots(table: &Table, spec: &ColumnSpec, opts: &Options) -> Option<usize> {
    steps(table, spec, opts).map(|s| s.slots.len())
}

/// Columns with the sentence and marks of `marked`, or `None` when they do not
/// fit.
pub(super) fn render_marked(
    table: &Table,
    spec: &ColumnSpec,
    marked: &Marked,
    opts: &Options,
) -> Option<Frame> {
    let inner = opts.content();
    let mut frame = draw(table, spec, None, Some(marked), &inner)?.0;
    if inner.over_budget(frame.canvas.height) {
        frame = draw(table, spec, None, Some(marked), &inner.without_summary())?.0;
    }
    opts.card(&mut frame);
    Some(frame)
}

/// The column of `at`, among columns in `steps`.
fn slot_of(steps: &Steps, at: &At) -> Option<usize> {
    steps.slots.iter().position(|s| match at {
        At::Name(name) => s.full == *name,
        At::Number(x) => s.full == x.to_string(),
        At::Time(ms) => steps.clock.as_ref().is_some_and(|(grain, zone)| {
            s.key == place(&DateTime::from_ms(zone.wall_ms(*ms)), *grain)
        }),
    })
}

fn counted_plan(table: &Table, spec: &ColumnSpec, counted: &Counted, opts: &Options) -> Option<Plan> {
    if !(FEWEST..=MOST).contains(&counted.slots.len()) {
        return None;
    }
    let slots = counted
        .slots
        .iter()
        .map(|(short, group, full, value)| Slot {
            key: 0,
            short: short.clone(),
            group: group.clone(),
            full: full.clone(),
            value: *value,
        })
        .collect();
    let steps = Steps {
        clock: None,
        slots,
        notes: Vec::new(),
        numeric: false,
        shared: counted.shared.clone(),
    };
    fitted(steps, table, spec, opts, !counted.head.is_empty())
}

/// The cells and labels of `steps`, if every name and value fits.
fn fitted(
    steps: Steps,
    table: &Table,
    spec: &ColumnSpec,
    opts: &Options,
    per_period: bool,
) -> Option<Plan> {
    let pitch = (opts.width / steps.slots.len()).min(WIDEST);
    if pitch < 3 {
        return None;
    }
    // Seasons with no room side by side stand as `11/` over `12`.
    let mut steps = steps;
    let season = |s: &str| s.len() == 5 && s.as_bytes()[2] == b'/';
    let seasons = steps.slots.iter().all(|s| season(&s.short));
    if seasons && pitch < 6 {
        for slot in &mut steps.slots {
            let (from, to) = (slot.short[..3].to_string(), slot.short[3..].to_string());
            (slot.short, slot.group) = (from, Some(to));
        }
    }
    let values: Vec<f64> = steps.slots.iter().filter_map(|s| s.value).collect();
    let unit = unit_of(table, spec, opts).0;
    // A value per period is written as the sentence writes it, or in a row.
    let labels = match per_period {
        true => {
            let text = period_labels(&values, unit);
            let fit = text.iter().all(|t| str_width(t) < pitch);
            fit.then_some(Labels { text, word: None, times: 1.0 })?
        }
        false => labels(&values, unit, pitch - 1, WHOLE, seasons)?,
    };
    steps
        .slots
        .iter()
        .all(|s| str_width(&s.short) < pitch)
        .then_some(Plan {
            steps,
            pitch,
            labels,
        })
}

/// Whether the names are steps in order, so that the sentence may speak of a
/// rise. The second is whether they are amounts.
pub(super) fn is_steps(table: &Table, spec: &ColumnSpec, opts: &Options) -> Option<bool> {
    steps(table, spec, opts).map(|s| s.numeric)
}

/// The most steps drawn as rows when there is no room for columns.
const MOST_ROWS: usize = 16;

/// Whether a table is a short series: one that fits as upright columns with a
/// value on each, or is no longer than a list of rows may be.
pub fn suits(table: &Table, spec: &ColumnSpec, opts: &Options) -> bool {
    steps(table, spec, opts).is_some_and(|s| s.slots.len() <= MOST_ROWS)
        || plan(table, spec, &opts.content()).is_some()
}

/// The chart, or `None` when rows or a line should draw this data.
pub fn render(table: &Table, spec: &ColumnSpec, opts: &Options) -> Option<(Frame, ColumnMeta)> {
    render_with(table, spec, None, opts)
}

/// Columns of counted rows, or `None` when they do not fit.
pub(super) fn render_counted(
    table: &Table,
    spec: &ColumnSpec,
    counted: &Counted,
    opts: &Options,
) -> Option<Frame> {
    render_with(table, spec, Some(counted), opts).map(|r| r.0)
}

fn render_with(
    table: &Table,
    spec: &ColumnSpec,
    counted: Option<&Counted>,
    opts: &Options,
) -> Option<(Frame, ColumnMeta)> {
    let inner = opts.content();
    let (mut frame, mut meta) = draw(table, spec, counted, None, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(table, spec, counted, None, &inner.without_summary())?;
    }
    let by = opts.card(&mut frame);
    for column in &mut meta.columns {
        column.x += by;
    }
    meta.zero_row += by;
    Some((frame, meta))
}

/// On the card a half block hangs loose from the paint above it, so one is only
/// drawn alone, for a value of fewer rows than this.
const LOOSE: f64 = 0.75;

/// Rows above and below zero, and rows per unit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Split {
    above: usize,
    below: usize,
    per: f64,
}

/// The split of `rows` that shows the values best: large, and with `whole`
/// also so that those below zero round least to whole rows.
fn split(values: &[f64], rows: std::ops::RangeInclusive<usize>, whole: bool) -> Split {
    let low = values.iter().fold(0.0f64, |m, v| m.max(-v));
    let high = values.iter().fold(0.0f64, |m, v| m.max(*v));
    let most = *rows.end();
    if low == 0.0 {
        let per = if high > 0.0 { most as f64 / high } else { 0.0 };
        return Split { above: most, below: 0, per };
    }
    // Rows a side reaches: what its largest value takes in eighths.
    let reach = |v: f64, per: f64| (v * per * 8.0).round().max(1.0) / 8.0;
    let mut best: Option<(f64, Split)> = None;
    for rows in rows {
        let sides: Vec<usize> = if high > 0.0 { (1..rows).collect() } else { vec![0] };
        for above in sides {
            let below = rows - above;
            let room = below as f64 / low;
            let full = if high > 0.0 { room.min(above as f64 / high) } else { room };
            for less in 0..if whole { 12 } else { 1 } {
                let per = full * (1.0 - less as f64 / 60.0);
                let off = |v: &f64| {
                    let at = v.abs() * per;
                    if at < LOOSE { (at - 0.5).abs() } else { (at - at.round()).abs() }
                };
                let worst = values.iter().filter(|v| **v < 0.0).map(off).fold(0.0, f64::max);
                let size = per * (low + high) / most as f64;
                let score = size - if whole { worst } else { 0.0 };
                if best.is_none_or(|b| score > b.0 + 1e-9) {
                    let above = if high > 0.0 { reach(high, per).ceil() as usize } else { 0 };
                    let below = (low * per).round().max(1.0).max(reach(low, per).floor()) as usize;
                    let below = if whole { below } else { reach(low, per).ceil() as usize };
                    best = Some((score, Split { above, below, per }));
                }
            }
        }
    }
    best.map_or(Split { above: 1, below: 1, per: 0.0 }, |b| b.1)
}

/// The rows columns take when no `--height` says otherwise.
const ROWS: usize = 8;
const ROWS_BOTH: std::ops::RangeInclusive<usize> = 10..=12;

fn draw(
    table: &Table,
    spec: &ColumnSpec,
    counted: Option<&Counted>,
    marked: Option<&Marked>,
    opts: &Options,
) -> Option<(Frame, ColumnMeta)> {
    let Plan {
        steps,
        pitch,
        labels,
    } = match counted {
        Some(counted) => counted_plan(table, spec, counted, opts)?,
        None => plan(table, spec, opts)?,
    };
    let slots = &steps.slots;
    let values: Vec<f64> = slots.iter().filter_map(|s| s.value).collect();
    let (unit, unit_word) = unit_of(table, spec, opts);
    let width = opts.width;

    let name = clean(&table.columns[spec.name].name);
    let value_name = spec.value.map_or("count".to_string(), |c| clean(&table.columns[c].name));
    let shown_name = words::spaced(&value_name, None);
    // Columns of counted rows bring their own head and title.
    let rate = spec
        .value
        .filter(|_| counted.is_none())
        .and_then(|c| called(table, &table.columns[c]).map(|told| (told, &table.columns[c].name)));
    let told = rate.as_ref().map_or(&value_name, |r| &r.0);
    let title = opts.title.clone().unwrap_or_else(|| format!("{told} by {name}"));
    let mut parts: Vec<String> = steps.shared.clone().into_iter().collect();
    let head = counted.map_or(&[][..], |c| &c.head[..]);
    parts.extend(head.iter().cloned());
    let value = spec.value.filter(|_| counted.is_none()).map(|c| &table.columns[c]);
    let pooled = pooled_ratio(table, spec.value.filter(|_| counted.is_none()), opts).is_some()
        && repeats(table, spec.name);
    let mean = value.is_some_and(|c| averaged(c, opts)) && repeats(table, spec.name);
    let measured = (counted.is_none() && opts.unit.is_none() && spec.value.is_some())
        .then(|| shown_name.clone());
    if let Some((_, column)) = &rate {
        if let Some((of, value)) = column.split_once('=') {
            parts.push(format!("percent of rows where {} is {value}", words::spaced(of, None)));
        }
    } else if pooled {
        parts.push(shown_name.clone());
    } else if mean {
        parts.push(format!("mean {shown_name}"));
    } else {
        let added = value.is_some() && repeats(table, spec.name);
        match added {
            true => parts.push(format!("total {shown_name}")),
            false => parts.extend(measured.clone()),
        }
        // A ratio turned into percent says so under a title that does not.
        let turned = opts.title.is_some() && value_name.ends_with(IN_PERCENT);
        parts.extend((turned && measured.is_none()).then(|| value_name.clone()));
    }
    match (&labels.word, &unit_word) {
        (Some(a), Some(b)) => parts.push(format!("{a} {b}")),
        (Some(a), None) => parts.push(a.clone()),
        (None, Some(b)) => parts.push(b.clone()),
        (None, None) => {}
    }
    if steps.numeric && opts.title.is_some() {
        parts.push(format!("by {name}"));
    }
    if opts.live {
        parts.push("live".to_string());
    }
    let mut notes = Vec::new();
    if spec.value.is_none() {
        let rows = crate::num::group_thousands(&table.row_count.to_string());
        note_counted(&mut notes, table, &rows);
    }
    notes.extend(steps.notes.iter().map(|n| match rate {
        Some(_) => n.replace("is the mean of", "covers"),
        None => n.clone(),
    }));
    if let Some(value) = spec.value.filter(|_| counted.is_none() && marked.is_none()) {
        // The one column at the leading end, where there is one.
        let ends = slots.iter().filter_map(|s| s.value);
        let best = match opts.leading() {
            End::Highest => ends.fold(f64::NEG_INFINITY, f64::max),
            End::Lowest => ends.fold(f64::INFINITY, f64::min),
        };
        let mut at = slots.iter().filter(|s| s.value == Some(best));
        let lit = at.next().filter(|_| at.next().is_none()).map(|s| s.full.as_str());
        notes.extend(reasons(table, spec.name, &table.columns[value], lit));
    }
    notes.extend(plain_notes(table));

    let given: Vec<(&str, f64)> = slots
        .iter()
        .filter_map(|s| Some((s.full.as_str(), s.value?)))
        .collect();
    // Steps of time are in order: the latest period is the last step.
    let column = &table.columns[spec.name];
    let open = (column.kind == Kind::Time && open_row(column, &opts.zone).is_some())
        .then(|| slots.last().filter(|s| s.value.is_some()))
        .flatten()
        .map(|s| s.full.as_str());
    let most = if head.is_empty() && counted.is_none() { 2 } else { 3 };
    let summary = opts.summary_within(most, || {
        if let Some(counted) = counted {
            return counted.summary.to_string();
        }
        if let Some(marked) = marked {
            return marked.summary.clone();
        }
        // A value as its label has it, where that is whole: never two numbers
        // for one bar.
        let label = |v: f64| {
            let i = values.iter().position(|&held| held == v)?;
            let text = labels.text.get(i).filter(|_| labels.times == 1.0 && labels.word.is_none())?;
            Some(unit_word.as_deref().map_or(text.clone(), |w| format!("{text} {w}")))
        };
        let show = |v: f64| label(v).unwrap_or_else(|| exact(v, unit, unit_word.as_deref()));
        let said = match opts.asked() {
            // The end asked about, then the other one.
            true => {
                let rank = words::Rank {
                    ordered: true,
                    open,
                    ..words::Rank::of(opts.leading(), opts.better)
                };
                let bare = |v: f64| exact(v, unit, None);
                words::ranking(&given, &rank, &show, &bare)
            }
            false => summary::column_ends(&given, open, &show)
                .unwrap_or_else(|| words::columns(&given, steps.numeric, &show)),
        };
        summary::not_over(said, open)
    });

    let low = values.iter().fold(0.0f64, |m, v| m.max(-v));
    let high = values.iter().fold(0.0f64, |m, v| m.max(*v));
    let grouped = slots.iter().any(|s| s.group.is_some());
    let w = (pitch - 1 - usize::from(pitch > 4)).min(5);
    // Labels over the columns, on at most two rows; the rest under the plot.
    // Each with the cell its line stands in and whether that is a rule between
    // two columns.
    let middle_of = |i: usize| i * pitch + (pitch - 1 - w) / 2 + w / 2;
    let mut labelled: Vec<(usize, String, String, bool)> = marked.map_or_else(Vec::new, |m| {
        m.marks
            .iter()
            .filter_map(|(at, text)| {
                let i = slot_of(&steps, at)?;
                Some((middle_of(i), text.clone(), slots[i].full.clone(), false))
            })
            .collect()
    });
    if let Some((i, split, text)) = counted.and_then(|c| c.rule.as_ref()) {
        let at = if *split { middle_of(*i) } else { (i * pitch).saturating_sub(1) };
        labelled.push((at, text.clone(), slots[*i].full.clone(), !split));
    }
    let middles: Vec<(usize, usize)> =
        labelled.iter().map(|l| (l.0, str_width(&l.1))).collect();
    let placed = short::place(&middles, width);
    for (label, at) in labelled.iter().zip(&placed) {
        if at.is_none() {
            notes.push(format!("{}: {}", label.2, label.1));
        }
    }
    notes.extend(marked.and_then(|m| m.note.clone()));
    let mark_rows = placed.iter().flatten().map(|p| p.0 + 1).max().unwrap_or(0);
    // The value over the highest column, the one under the lowest, the names.
    let fixed = usize::from(high > 0.0 || low == 0.0)
        + usize::from(low > 0.0)
        + usize::from(high == 0.0 && low > 0.0)
        + 1
        + usize::from(grouped)
        + mark_rows;
    let usual = if low > 0.0 && high > 0.0 { ROWS_BOTH } else { ROWS..=ROWS };
    let rows = match opts.height {
        Some(h) => {
            let after = rows::lines(&notes, width);
            let after = after + usize::from(after > 0);
            // The column's name is no reason to break --height: where it would,
            // the title has to say what the values are.
            let taken = |parts: &[String]| 2 + rows::lines(parts, width) + summary.len() + after + fixed;
            if taken(&parts) + 3 > h {
                parts.retain(|p| Some(p) != measured.as_ref());
            }
            let header = 2 + rows::lines(&parts, width) + summary.len();
            let rows = h.saturating_sub(header + after + fixed).clamp(3, 60);
            rows..=rows
        }
        None => usual,
    };
    let whole = opts.surface == Surface::Colour;
    let Split { above, below, per } = split(&values, rows, whole);

    let page = rows::page(&title, &parts, &summary, above + below + fixed, &notes, width);
    let (mut canvas, top) = (page.canvas, page.top);
    // With nothing above zero the line has a row of its own.
    let over = if high > 0.0 || low == 0.0 { 1 + above } else { 1 };
    let zero_row = top + mark_rows + over;
    // Columns are an odd number of cells apart from their gap, so that a value
    // sits over the middle of its column.
    let start = 0;

    // Every column at the leading end is lit, unless all are alike.
    let lead = opts.leading();
    let unranked = |s: &Slot| {
        lead == End::Lowest
            && (Some(s.full.as_str()) == open
                || counted.is_some_and(|c| c.unranked.contains(&s.full)))
    };
    let ranked = slots.iter().filter(|s| !unranked(s)).filter_map(|s| s.value);
    let best = match lead {
        End::Highest => ranked.fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))),
        End::Lowest => ranked.fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v)))),
    };
    let best = best.filter(|_| values.windows(2).any(|w| w[0] != w[1]));
    let mut text = labels.text.iter();
    let mut drawn = Vec::with_capacity(slots.len());
    let mut group: Option<&String> = None;
    let names_row = zero_row + below + usize::from(low > 0.0);
    for (i, slot) in slots.iter().enumerate() {
        let left = start + i * pitch;
        let x = left + (pitch - 1 - w) / 2;
        // Centred over the column, and never into the next place.
        let centred = |t: &str| {
            let free = (pitch - 1).saturating_sub(str_width(t));
            left + free / 2
        };
        for cell in left..left + pitch {
            let last = i + 1 == slots.len() && cell >= x + w;
            if !last {
                canvas.rule(cell, zero_row - 1, 0, Role::ZeroRule);
            }
        }
        let label = slot.value.map_or("–".to_string(), |v| {
            let label = text.next().cloned().unwrap_or_default();
            match counted.is_some_and(|c| c.signed) && v != 0.0 {
                true => format!("−{label}"),
                false => label,
            }
        });
        match slot.value {
            Some(v) if v < 0.0 => {
                let halves = match -v * per {
                    rows if whole && rows >= LOOSE => rows.round() as usize * 2,
                    rows => (rows * 2.0).round() as usize,
                };
                let halves = halves.clamp(1, below * 2);
                for row in 0..halves.div_ceil(2) {
                    let ch = if row * 2 + 1 == halves { '▀' } else { '█' };
                    for cell in x..x + w {
                        canvas.put(cell, zero_row + row, ch, Role::Mark, Some(1));
                    }
                }
                let at = zero_row + halves.div_ceil(2);
                canvas.text(centred(&label), at, &label, Role::Empty, None);
            }
            Some(v) => {
                let least = usize::from(v > 0.0);
                let eighths = ((v * per * 8.0).round() as usize).clamp(least, above * 8);
                for row in 0..eighths.div_ceil(8) {
                    let fill = (eighths - row * 8).min(8);
                    for cell in x..x + w {
                        canvas.put(cell, zero_row - 1 - row, LEVELS[fill - 1], Role::Mark, Some(0));
                    }
                }
                let at = zero_row - 1 - eighths.div_ceil(8).max(1);
                canvas.text(centred(&label), at, &label, Role::Empty, None);
            }
            None => {
                canvas.text(centred("–"), zero_row - 2, "–", Role::Subtitle, None);
            }
        }
        canvas.text(centred(&slot.short), names_row, &slot.short, Role::XTick, None);
        if slot.group.is_some() && slot.group.as_ref() != group {
            group = slot.group.as_ref();
            let text = group.map_or("", String::as_str);
            canvas.text(centred(&slot.short), names_row + 1, text, Role::XTick, None);
        }
        if opts.surface == Surface::Colour {
            let calm = match counted.and_then(|c| c.lit) {
                Some(lit) => !lit.contains(&slot.full),
                None => best != slot.value || unranked(slot),
            };
            let any_lit = match counted.and_then(|c| c.lit) {
                Some(lit) => slots.iter().any(|s| lit.contains(&s.full)),
                None => best.is_some(),
            };
            let tone = match (calm, any_lit) {
                (false, _) => None,
                (true, true) => Some(Tone::Rest),
                (true, false) => Some(Tone::Area),
            };
            paint(&mut canvas, x..x + w, top..names_row, tone);
        }
        drawn.push(Drawn {
            x,
            w,
            value: slot.value,
            label,
        });
    }

    for ((middle, text, _, rule), at) in labelled.iter().zip(&placed) {
        let Some((row, x)) = *at else { continue };
        canvas.text(x, top + row, text, Role::MarkLabel, None);
        // Down to the value on the column; a rule between two, to the zero line.
        let end = if *rule { zero_row } else { zero_row - 1 };
        for y in top + row + 1..end {
            let cell = canvas.get(*middle, y);
            let blank = cell.ch == ' ' || (*rule && cell.role == Role::ZeroRule);
            if !blank || cell.role == Role::Mark || matches!(cell.role, Role::Paint { .. }) {
                if *rule { continue } else { break }
            }
            let glyph = if opts.surface == Surface::Colour { '│' } else { '┊' };
            canvas.put(*middle, y, glyph, Role::MarkLine, None);
        }
    }

    let stats = match counted {
        Some(counted) => counted.stats.clone(),
        None if opts.stats => {
            let adds = value.is_none_or(|c| totals(c, unit, mean));
            let rows = match value {
                Some(c) => c.values.iter().filter(|v| matches!(v, Value::Num(_))).count(),
                None => table.row_count,
            };
            stats(&value_name, slots, unit == Some(Unit::Percent), open, (rows, adds))
        }
        None => Vec::new(),
    };
    if counted.is_none() {
        let column = &table.columns[spec.name];
        let steps = Places {
            pitch,
            said: drawn.iter().map(|d| d.label.clone()).collect(),
            spans: slots
                .iter()
                .enumerate()
                .map(|(i, slot)| match &steps.clock {
                    Some((grain, zone)) => {
                        let naive = |v: &Value| !matches!(v, Value::Time { naive: false, .. });
                        let zone = if column.values.iter().all(naive) { &Zone::Utc } else { zone };
                        let utc = |place: i64| {
                            let wall = date_at(place, *grain).to_ms();
                            (wall - (zone.wall_ms(wall) - wall)) as f64
                        };
                        let step = slots.get(1).map_or(1, |s| s.key - slots[0].key);
                        let to = slots.get(i + 1).map_or(slot.key + step, |s| s.key);
                        let (from, to) = (utc(slot.key), utc(to));
                        Span::Between { column: spec.name, from, to, closed: false }
                    }
                    None => Span::Names { column: spec.name, names: vec![slot.full.clone()] },
                })
                .collect(),
        };
        let rows = (names_row + 1).saturating_sub(top);
        canvas.lies_under((start, top, slots.len() * pitch, rows), steps);
    }
    let meta = ColumnMeta {
        columns: drawn,
        zero_row,
        above,
        below,
        rows_per_unit: per,
        times: labels.times,
    };
    Some((rows::frame(canvas, notes, stats, opts), meta))
}

/// On the card a whole cell is painted, so that a column has no seams. The
/// leading one keeps the first hue, the others take `calm`.
fn paint(
    canvas: &mut Canvas,
    cells: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
    calm: Option<Tone>,
) {
    let end = rows.end;
    for row in rows {
        for x in cells.clone() {
            let cell = canvas.get(x, row);
            if cell.role != Role::Mark {
                continue;
            }
            let (ch, series) = (cell.ch, cell.series);
            let fg = match series {
                Some(0) => calm.unwrap_or(Tone::Series(0)),
                _ => Tone::Series(series.unwrap_or(0)),
            };
            let bg = if ch == '█' { fg } else { Tone::Ground };
            canvas.put(x, row, ch, Role::Paint { fg, bg }, series);
            // The top of a column, closed onto the painted cell below it.
            if bg == Tone::Ground && row + 1 < end && canvas.get(x, row + 1).role == Role::Mark {
                canvas.underline(x, row);
            }
        }
    }
}

/// The extremes and the sum, then every value with its change from the one
/// before and, around zero, the running total. `open` is the name of the period
/// that is not over.
fn stats(
    value: &str,
    slots: &[Slot],
    percent: bool,
    open: Option<&str>,
    (rows, adds): (usize, bool),
) -> Vec<String> {
    let have: Vec<(&str, f64)> = slots
        .iter()
        .filter_map(|s| Some((s.full.as_str(), s.value?)))
        .collect();
    let Some(&first) = have.first() else {
        return Vec::new();
    };
    let pick = |better: fn(f64, f64) -> bool| {
        have.iter().fold(first, |m, &p| if better(p.1, m.1) { p } else { m })
    };
    let (low, high) = (pick(|a, b| a < b), pick(|a, b| a > b));
    let n = have.len() as f64;
    let sum: f64 = have.iter().map(|p| p.1).sum();
    let mean: f64 = have.iter().map(|p| p.1 / n).sum();
    let (count, of) = counted_bars(have.len(), rows, adds);
    let mut lines = vec![format!(
        "{value}: {count} min={} {} max={} {} {of}={}{}",
        full_grouped(low.1),
        end_name(&have, low.1, open),
        full_grouped(high.1),
        end_name(&have, high.1, None),
        full_grouped(derived(mean)),
        if adds { format!(" sum={}", full_grouped(tidy(sum))) } else { String::new() }
    )];
    let both = low.1 < 0.0 && high.1 > 0.0;
    let points = crate::summary::in_points(value, have.iter().map(|p| p.1), percent);
    let mut total = 0.0;
    let mut before: Option<f64> = None;
    for &(name, v) in &have {
        let mut extra = Vec::new();
        if let Some(b) = before {
            let change = crate::stats::change(b, v, points);
            // A percent over a base below zero, or across it, misleads.
            let whole = points || (low.1 >= 0.0 && b > 0.0);
            let change = if whole { &change } else { change.split(" (").next().unwrap_or(&change) };
            extra.push(format!("change {change}"));
        }
        total += v;
        if both && adds {
            extra.push(format!("running total {}", full_grouped(tidy(total))));
        }
        let extra = if extra.is_empty() {
            String::new()
        } else {
            format!(" ({})", extra.join(", "))
        };
        lines.push(format!("{name}: {}{extra}", full_grouped(v)));
        before = Some(v);
    }
    let missing: Vec<&str> = slots
        .iter()
        .filter(|s| s.value.is_none())
        .map(|s| s.full.as_str())
        .collect();
    if !missing.is_empty() {
        lines.push(format!("no value: {}", missing.join(", ")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_steps() {
        assert_eq!(even(&[1, 2, 3, 5]), Some(1));
        assert_eq!(even(&[7, 14, 28, 35]), Some(7));
        assert_eq!(even(&[16, 32, 64, 128]), None);
        assert_eq!(even(&[1, 2, 40]), None);
        assert_eq!(even(&[1, 1, 2]), None);
    }

    #[test]
    fn labels_that_fit() {
        let money = [-18200.0, -14900.0, 1900.0, 12600.0];
        let got = labels(&money, Some(Unit::Prefix('$')), 7, WHOLE, false).unwrap();
        assert_eq!(got.text, ["−$18.2k", "−$14.9k", "$1.9k", "$12.6k"]);
        assert_eq!(got.word, None);
        let got = labels(&money, Some(Unit::Prefix('$')), 5, WHOLE, false).unwrap();
        assert_eq!(got.text, ["−18.2", "−14.9", "1.9", "12.6"]);
        assert_eq!((got.word.as_deref(), got.times), (Some("thousand $"), 1e3));
        // Whole thousands would be off by too much.
        assert!(labels(&money, None, 3, WHOLE, false).is_none());
        // A value may not read as zero.
        assert!(labels(&[100.25, 0.04], None, 3, WHOLE, false).is_none());
        assert_eq!(labels(&[812.4, 95.1], None, 3, WHOLE, false).unwrap().text, ["812", "95"]);
    }

    #[test]
    fn zero_takes_the_split_that_shows_most() {
        let got = split(&[1.0, 4.0], 8..=8, false);
        assert_eq!((got.above, got.below, got.per), (8, 0, 2.0));
        let got = split(&[-5.0, -1.0], 10..=10, false);
        assert_eq!((got.above, got.below, got.per), (0, 10, 2.0));
        for whole in [false, true] {
            let got = split(&[-18.2, 12.6, 3.0], 9..=12, whole);
            assert!(12.6 * got.per <= got.above as f64 + 0.07, "{got:?}");
            assert!(18.2 * got.per <= got.below as f64 + 0.5, "{got:?}");
            assert!((5..=12).contains(&(got.above + got.below)), "{got:?}");
        }
    }
}
