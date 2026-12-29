//! Percentiles for every name on one axis: how the slow end of a latency
//! compares, or how far groups of values spread and overlap.
//!
//! From rows of values it works the percentiles out: the median, p95 and p99
//! for times, which have a tail on one side, else p5, p25, median, p75 and
//! p95. From columns of percentiles it draws what is there.

use crate::width::str_width;
use std::collections::HashMap;

use super::bar::{name_of, plain_notes, stat, value_labels};
use super::board::{Column, Key, Plan, Reach, Span};
use super::hist::percentile;
use super::{fold, order, rows, share, words, End, Options};
use crate::summary::{holders, sharers};
use crate::canvas::Role;
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, full_grouped, Unit};
use crate::theme::Tone;

/// Where the percentiles come from.
#[derive(Debug, Clone)]
pub enum Source {
    /// One column each, in rising order.
    Columns(Vec<usize>),
    /// Worked out of the rows of this column.
    Values(usize),
}

#[derive(Debug, Clone)]
pub struct RangeSpec {
    /// `None` puts all rows under one name.
    pub name: Option<usize>,
    pub source: Source,
    /// Keep the file's order.
    pub given: bool,
}

#[derive(Debug, Clone)]
pub struct RangeRow {
    pub name: String,
    /// One per head; `None` where a column has no value.
    pub values: Vec<Option<f64>>,
    pub row: usize,
}

#[derive(Debug, Clone)]
pub struct RangeMeta {
    pub heads: Vec<String>,
    pub rows: Vec<RangeRow>,
    /// The panel's first column, and how values map into it.
    pub x: usize,
    pub reach: Reach,
}

const DEFAULT_TOP: usize = 40;
const HUGE: f64 = 1e300;
/// The largest value over the smallest from which a linear axis would press
/// the small ones onto its edge.
const LOG_FROM: f64 = 50.0;
/// Fewer values than this have no p99 of their own: it is their maximum.
const ENOUGH: usize = 100;

/// Where in a distribution a column of this name lies, 0 to 100.
pub fn place_of(name: &str) -> Option<f64> {
    let name = name.trim().to_lowercase();
    let mut words = name.split(|c: char| !(c.is_alphanumeric() || c == '.'));
    words.find_map(|w| match w {
        "min" | "minimum" => Some(0.0),
        "median" => Some(50.0),
        // Beside the median, a little after it: a tail pulls it up.
        "mean" | "avg" | "average" => Some(50.5),
        "max" | "maximum" => Some(100.0),
        _ => {
            let digits = w.strip_prefix('p').or_else(|| w.strip_prefix('q'))?;
            let v: f64 = digits.parse().ok()?;
            match digits.len() {
                // p999 is 99.9.
                3 if v > 100.0 => Some(v / 10.0),
                4 if v > 100.0 && !digits.contains('.') => Some(v / 100.0),
                _ => (v <= 100.0).then_some(v),
            }
        }
    })
}

/// Whether values of this column and unit are waits, whose slow end matters.
fn is_wait(column: &str, unit: Option<&str>) -> bool {
    const UNITS: [&str; 12] = [
        "ms", "s", "us", "µs", "μs", "ns", "sec", "secs", "seconds", "min", "minutes", "millis",
    ];
    const WORDS: [&str; 14] = [
        "latency", "duration", "elapsed", "response", "wait", "ms", "millis", "seconds", "secs",
        "time", "took", "us", "ns", "rtt",
    ];
    unit.is_some_and(|u| UNITS.contains(&u.to_lowercase().as_str()))
        || column
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| WORDS.contains(&w))
}

#[derive(Clone)]
struct Data {
    /// The most decimals a figure worked out from the values is written with.
    fine: Option<usize>,
    heads: Vec<String>,
    places: Vec<f64>,
    /// Name, percentiles, and how many values they come from.
    rows: Vec<(String, Vec<Option<f64>>, usize)>,
    notes: Vec<String>,
    unit: Option<Unit>,
    word: Option<String>,
    title: String,
    /// Worked out of rows.
    raw: bool,
    /// The typical value and the spread are drawn, not percentiles of a tail.
    typical: bool,
    /// Of each name worked out of rows: min, lower quartile, median, upper
    /// quartile, max and mean.
    spread: HashMap<String, [f64; 6]>,
    /// The names with a group of values far from their others.
    apart: HashMap<String, Apart>,
}

/// The fewest values that say how one option usually does.
/// The cells the panel of typical values keeps, and the group size under
/// which its sentence says so.
const PANEL: usize = 30;
const SCANT: usize = 5;
/// Middle halves beyond its end from which a value lies far from the rest.
const FAR: f64 = 1.5;

/// The values of a name that lie far from its others, more than one in ten of
/// them: how many, on which side, and a round number that parts them.
#[derive(Debug, Clone)]
struct Apart {
    count: usize,
    below: bool,
    at: f64,
}

/// `values` in rising order, their quartiles in `low` and `high`.
fn apart(values: &[f64], low: f64, high: f64) -> Option<Apart> {
    let width = high - low;
    let (under, over) = (low - FAR * width, high + FAR * width);
    let first = values.partition_point(|&v| v < under);
    let last = values.len() - values.partition_point(|&v| v <= over);
    let below = first >= last;
    let count = first.max(last);
    if width <= 0.0 || count * 10 <= values.len() {
        return None;
    }
    // The gap between the far values and the others, and where in it.
    let (from, to, fence) = match below {
        true => (values[first - 1], *values.get(first)?, under),
        false => {
            let near = values.len() - count;
            (*values.get(near.checked_sub(1)?)?, values[near], over)
        }
    };
    // The roundest number in the gap, the one nearest the fence.
    let at = (-6..=12).rev().find_map(|power| {
        let step = 10f64.powi(power);
        let nearest = (fence / step).round();
        [nearest, nearest - 1.0, nearest + 1.0]
            .into_iter()
            .map(|k| derived(k * step))
            .find(|&at| at > from && at < to)
    })?;
    Some(Apart { count, below, at })
}

/// A value as written rounds half up: the nearest binary number to 435.55 is
/// under it.
fn up(v: f64) -> f64 {
    v + v.abs() * 1e-12
}

fn read(table: &Table, spec: &RangeSpec, opts: &Options) -> Result<Data> {
    let title_of = |value: &str| match spec.name {
        Some(c) => format!("{value} by {}", table.columns[c].name),
        None => value.to_string(),
    };
    let name = |row| spec.name.map_or("all".to_string(), |c| name_of(&table.columns[c], row));
    let own = |columns: &[usize]| {
        let first = table.columns[columns[0]].unit;
        first.filter(|_| columns.iter().all(|&c| table.columns[c].unit == first))
    };
    let units = |own: Option<Unit>| match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            let word = symbol.is_none().then(|| u.clone());
            (symbol, word.filter(|u| !u.is_empty()))
        }
        None => (own, None),
    };
    let (mut missing, mut too_large) = (0, 0);
    let mut number = |v: &Value| match *v {
        Value::Num(v) if v.abs() <= HUGE => Some(v),
        Value::Num(_) => {
            too_large += 1;
            None
        }
        _ => {
            missing += 1;
            None
        }
    };
    let mut data = match &spec.source {
        Source::Columns(columns) => {
            let rows: Vec<_> = (0..table.row_count)
                .map(|row| {
                    let values = columns
                        .iter()
                        .map(|&c| number(&table.columns[c].values[row]))
                        .collect();
                    (name(row), values, 1)
                })
                .collect();
            let (unit, word) = units(own(columns));
            let heads: Vec<String> = columns
                .iter()
                .map(|&c| table.columns[c].name.replace(char::is_control, " "))
                .collect();
            Data {
                places: heads.iter().map(|h| place_of(h).unwrap_or(50.0)).collect(),
                title: title_of(&heads.join(", ")),
                heads,
                rows,
                notes: Vec::new(),
                unit,
                word,
                raw: false,
                typical: false,
                spread: HashMap::new(),
                fine: None,
                apart: HashMap::new(),
            }
        }
        Source::Values(column) => {
            let mut groups: Vec<(String, Vec<f64>)> = Vec::new();
            let mut index: HashMap<String, usize> = HashMap::new();
            for (row, value) in table.columns[*column].values.iter().enumerate() {
                let Some(v) = number(value) else { continue };
                let name = name(row);
                let i = *index.entry(name.clone()).or_insert_with(|| {
                    groups.push((name, Vec::new()));
                    groups.len() - 1
                });
                groups[i].1.push(v);
            }
            let (unit, word) = units(own(&[*column]));
            // One decimal more than the values were written with.
            let written = |v: &f64| v.to_string().split_once('.').map_or(0, |(_, d)| d.len());
            let fine = groups.iter().flat_map(|g| g.1.iter().map(written)).max().unwrap_or(0).min(8) + 1;
            let header = &table.columns[*column].name;
            let wait = groups.iter().all(|g| g.1.iter().all(|v| *v >= 0.0))
                && is_wait(header, opts.unit.as_deref());
            // Which is best from a few measurements each is a question of
            // what is typical and how far it spreads: p99 of 4 values is
            // none.
            let typical = opts.asked() || groups.iter().any(|g| g.1.len() < ENOUGH);
            let spread = groups
                .iter()
                .map(|(name, v)| {
                    let mut v = v.clone();
                    v.sort_by(f64::total_cmp);
                    let at = |p: f64| percentile(&v, p);
                    let mean = derived(v.iter().sum::<f64>() / v.len() as f64);
                    (name.clone(), [at(0.0), at(0.25), at(0.5), at(0.75), at(1.0), mean])
                })
                .collect();
            let apart = groups
                .iter()
                .filter_map(|(name, v)| {
                    let mut v = v.clone();
                    v.sort_by(f64::total_cmp);
                    let found = apart(&v, percentile(&v, 0.25), percentile(&v, 0.75))?;
                    Some((name.clone(), found))
                })
                .collect();
            let places: &[f64] = if typical {
                &[0.0, 25.0, 50.0, 75.0, 100.0]
            } else if wait {
                &[50.0, 95.0, 99.0]
            } else {
                &[5.0, 25.0, 50.0, 75.0, 95.0]
            };
            Data {
                heads: places
                    .iter()
                    .map(|&p| match p {
                        0.0 => "lowest".to_string(),
                        25.0 if typical => "lower quartile".to_string(),
                        50.0 if typical => "typical".to_string(),
                        75.0 if typical => "upper quartile".to_string(),
                        100.0 => "highest".to_string(),
                        50.0 if !wait => "median".to_string(),
                        p => format!("p{p}"),
                    })
                    .collect(),
                places: places.to_vec(),
                rows: groups
                    .into_iter()
                    .map(|(name, mut v)| {
                        v.sort_by(f64::total_cmp);
                        let of = places.iter().map(|p| Some(percentile(&v, p / 100.0))).collect();
                        (name, of, v.len())
                    })
                    .collect(),
                notes: Vec::new(),
                unit,
                word,
                title: title_of(header),
                raw: true,
                typical,
                spread,
                apart,
                fine: Some(fine),
            }
        }
    };
    data.rows.retain(|r| r.1.iter().any(Option::is_some));
    if data.rows.is_empty() {
        return Err(Error::new("no values to plot").hint("pick other columns with -y"));
    }
    if missing > 0 {
        let s = if missing == 1 { "" } else { "s" };
        data.notes.push(format!("{missing} missing value{s} skipped"));
    }
    if too_large > 0 {
        data.notes.push(format!("{too_large} beyond 1e300 not shown"));
    }
    if data.raw && !data.typical && data.heads.last().is_some_and(|h| h == "p99") {
        let few = data.rows.iter().filter(|r| r.2 < ENOUGH).count();
        if few > 0 {
            data.notes.push(format!(
                "{few} with under {ENOUGH} values: p99 is close to their maximum"
            ));
        }
    }
    data.notes.extend(plain_notes(table));
    Ok(data)
}

/// The decimals a label is written with.
fn places(label: &str) -> usize {
    label
        .split_once('.')
        .map_or(0, |(_, d)| d.chars().take_while(char::is_ascii_digit).count())
}

impl Data {
    /// The head nearest a place, the later of equally near ones.
    fn at(&self, place: f64) -> usize {
        (0..self.places.len())
            .rev()
            .min_by(|&a, &b| {
                let off = |i: usize| (self.places[i] - place).abs();
                off(a).total_cmp(&off(b))
            })
            .unwrap_or(0)
    }

    /// Whether these are a middle and the slow end, not both sides.
    fn tail(&self) -> bool {
        self.places.iter().all(|&p| p >= 50.0)
    }

    /// One value by itself: no digit before the point is rounded away.
    fn exact(&self, v: f64) -> String {
        let text = stat(v).replace('-', "−");
        self.unit.map_or(text.clone(), |u| u.apply(&text))
    }

    /// The row with the largest `of`.
    fn most(&self, of: impl Fn(&[Option<f64>]) -> Option<f64>) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for (i, row) in self.rows.iter().enumerate() {
            let Some(v) = of(&row.1) else { continue };
            if best.is_none_or(|b| v > b.1) {
                best = Some((i, v));
            }
        }
        best
    }

    /// A value of the typical form, to four digits, without the unit.
    fn short(&self, v: f64) -> String {
        self.figures(&[v], None).swap_remove(0)
    }

    /// Labels no finer than the values, and no `.0` on any but money.
    fn figures(&self, values: &[f64], unit: Option<Unit>) -> Vec<String> {
        let values: Vec<f64> = values
            .iter()
            .map(|&v| match self.fine {
                Some(d) => {
                    let power = 10f64.powi(d as i32);
                    (up(v) * power).round() / power
                }
                None => up(v),
            })
            .collect();
        let labels = value_labels(&values, unit);
        if self.fine.is_none() || matches!(unit, Some(Unit::Prefix(_))) {
            return labels;
        }
        labels
            .into_iter()
            .map(|label| match label.split_once('.') {
                Some((whole, rest)) => {
                    let after = rest.trim_start_matches('0');
                    match after.starts_with(|c: char| c.is_ascii_digit()) {
                        true => label,
                        false => format!("{whole}{after}"),
                    }
                }
                None => label,
            })
            .collect()
    }

    /// What a name's typical value does not tell of it: values far from its
    /// others, or a mean outside its middle half. `alone` where the name was
    /// not just spoken of.
    fn belied(&self, name: &str, alone: bool) -> Option<String> {
        let row = self.rows.iter().find(|r| r.0 == name)?;
        let name = name.replace(char::is_control, " ");
        let n = stat(row.2 as f64);
        if let Some(a) = self.apart.get(&row.0) {
            let (side, far) = if a.below { ("under", "below") } else { ("over", "above") };
            let at = self.exact(a.at);
            let count = stat(a.count as f64);
            return Some(match alone {
                true => format!("; {count} of {name}'s {n} values lie {side} {at}, far {far} the rest"),
                false => format!(", but {count} of its {n} values lie {side} {at}, far {far} the rest"),
            });
        }
        let s = self.spread.get(&row.0)?;
        let mean = s[5];
        let side = match () {
            () if mean < s[1] => "below",
            () if mean > s[3] => "above",
            () => return None,
        };
        let mean = self.short(mean);
        Some(match alone {
            true => format!("; {name}'s mean, {mean}, is {side} its middle half"),
            false => format!(", but its mean, {mean}, is {side} its middle half"),
        })
    }

    /// The sentence where an end was asked about: who is there, and next.
    fn asked(&self, key: usize, opts: &Options, show: &dyn Fn(f64) -> String) -> String {
        let end = opts.leading();
        let highest = end == End::Highest;
        let rows: Vec<(&str, f64)> = self
            .rows
            .iter()
            .filter_map(|r| Some((r.0.as_str(), r.1[key]?)))
            .collect();
        let (top, v) = holders(&rows, highest);
        let head = words::spaced(&self.heads[key], None);
        let has = if top.len() > 1 { "have" } else { "has" };
        let mut said = format!(
            "{} {has} the {} {head}, {}",
            sharers(&top, rows.len()),
            words::end_word(end, opts.better),
            show(v)
        );
        let rest: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1 != v).collect();
        let (next, w) = holders(&rest, highest);
        if !next.is_empty() {
            let is = if next.len() > 1 { "are" } else { "is" };
            said.push_str(&format!("; {} {is} next at {}", sharers(&next, rows.len()), show(w)));
        }
        said
    }

    /// The highest-ranked names none of which is clearly apart from another:
    /// each one's median lies inside the other's middle half.
    fn not_apart<'a>(&'a self, rows: &[(&'a str, f64)], end: End) -> Option<Vec<&'a str>> {
        let mut ranked: Vec<(&'a str, f64)> = rows.to_vec();
        ranked.sort_by(|a, b| match end {
            End::Highest => b.1.total_cmp(&a.1),
            End::Lowest => a.1.total_cmp(&b.1),
        });
        let mut quart: HashMap<&str, (f64, f64, f64)> = HashMap::new();
        for r in &self.rows {
            if let (Some(median), Some(lo), Some(hi)) = (r.1[2], r.1[1], r.1[3]) {
                quart.entry(r.0.as_str()).or_insert((median, lo, hi));
            }
        }
        let inside = |a: &str, b: &str| {
            let held = |m: &str, h: &str| {
                let Some(((v, _, _), (_, lo, hi))) = quart.get(m).copied().zip(quart.get(h).copied()) else {
                    return false;
                };
                lo <= v && v <= hi
            };
            held(a, b) && held(b, a)
        };
        for i in 0..ranked.len() {
            let Some(j) = (i + 1..ranked.len()).find(|&j| inside(ranked[i].0, ranked[j].0)) else {
                continue;
            };
            let mut names = vec![ranked[i].0, ranked[j].0];
            for &(next, _) in &ranked[j + 1..] {
                if !names.iter().all(|n| inside(n, next)) {
                    break;
                }
                names.push(next);
            }
            return Some(names);
        }
        None
    }

    /// Who is typically best, with its spread, and who comes next.
    fn typically(&self, opts: &Options) -> String {
        let end = opts.leading();
        let rows: Vec<(&str, f64)> = self
            .rows
            .iter()
            .filter_map(|r| Some((r.0.as_str(), r.1[2]?)))
            .collect();
        if rows.is_empty() {
            return String::new();
        }
        let show = |v: f64| {
            let text = self.figures(&[v], self.unit).swap_remove(0);
            match &self.word {
                Some(word) => format!("{text} {word}"),
                None => text,
            }
        };
        let (top, v) = holders(&rows, end == End::Highest);
        let of = |name: &str| self.rows.iter().find(|r| r.0 == name);
        let half = |name: &str| of(name).and_then(|r| Some((r.1[1]?, r.1[3]?)));
        let word = words::end_word(end, opts.better);
        // Where its spread is told: after who is next, so that the sentence
        // has no brackets. The numbers share their decimals.
        let mut spread = None;
        let mut decimals = 0;
        let mut said = match (top.as_slice(), of(top[0])) {
            ([name], Some(row)) if rows.len() > 1 => {
                let (low, high) = half(name).unwrap_or((v, v));
                let shared = self.figures(&[v, low, high], self.unit);
                decimals = shared.iter().map(|l| places(l)).max().unwrap_or(0);
                spread = Some(format!(
                    "; half of its {} values lie between {} and {}",
                    stat(row.2 as f64),
                    self.figures(&[v, low, high], None)[1],
                    self.figures(&[v, low, high], None)[2]
                ));
                let typical = match &self.word {
                    Some(word) => format!("{} {word}", shared[0]),
                    None => shared[0].clone(),
                };
                format!(
                    "{} is {word}: typically {typical}",
                    name.replace(char::is_control, " ")
                )
            }
            ([name], _) => format!("{}: typically {}", name.replace(char::is_control, " "), show(v)),
            _ => format!("{} are {word}: typically {}", sharers(&top, rows.len()), show(v)),
        };
        // The best one's own figure may hide a part of it: said before who is next.
        if let (true, Some(hidden)) = (top.len() == 1 && rows.len() > 1, self.belied(top[0], false)) {
            let hidden = hidden.split(", far ").next().unwrap_or_default();
            return format!("{said}{hidden}");
        }
        let rest: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1 != v).collect();
        let (next, w) = holders(&rest, end == End::Highest);
        // Names whose medians each lie in the other's middle half.
        let near = self.not_apart(&rows, end);
        if !next.is_empty() {
            let names = sharers(&next, rows.len());
            if top.len() == 1 {
                // To three digits.
                let by = (v - w).abs();
                let unit = 10f64.powi(by.log10().floor() as i32 - 2);
                let by = derived((by / unit + 1e-9).round() * unit);
                let by = match self.unit {
                    Some(Unit::Percent) => format!("{} points", value_labels(&[by], None).swap_remove(0)),
                    unit => value_labels(&[by], unit).swap_remove(0),
                };
                // As many decimals as the value it is taken from.
                let by = match (places(&by), by.bytes().last()) {
                    (k, Some(b'0'..=b'9')) if k < decimals => {
                        let point = if k == 0 { "." } else { "" };
                        format!("{by}{point}{}", "0".repeat(decimals - k))
                    }
                    _ => by,
                };
                let than = if v > w { "more" } else { "less" };
                said.push_str(&format!(", {by} {than} than {names}, the next"));
            } else {
                let is = if next.len() > 1 { "are" } else { "is" };
                said.push_str(&format!("; {names} {is} next at {}", show(w)));
            }
            said.extend(spread.take());
            // Said of the one called best, and of the one it is set against.
            said.extend(self.belied(top[0], top.len() > 1));
            said.extend(self.belied(next[0], true));
            let meet = half(top[0]).zip(half(next[0]));
            let told = near.as_ref().is_some_and(|names| names.contains(&top[0]));
            if !told && meet.is_some_and(|(a, b)| a.0 <= b.1 && b.0 <= a.1) {
                said.push_str("; their middle halves overlap");
            }
        }
        said.extend(spread);
        if next.is_empty() {
            said.extend(self.belied(top[0], top.len() > 1 || rows.len() > 1));
        }
        let few: Vec<&(String, Vec<Option<f64>>, usize)> =
            self.rows.iter().filter(|r| r.2 < SCANT).collect();
        let values = |n: usize| if n == 1 { "value" } else { "values" };
        match few.len() {
            0 => {}
            1..=3 => {
                let each: Vec<String> = few
                    .iter()
                    .enumerate()
                    .map(|(i, r)| match i {
                        0 => format!("{} has only {} {}", r.0, r.2, values(r.2)),
                        _ => format!("{} {}", r.0, r.2),
                    })
                    .collect();
                said.push_str(&format!("; {}", each.join(", ")));
            }
            n => said.push_str(&format!("; {n} names have under {SCANT} values")),
        }
        if let Some(names) = near {
            let listed = match names.len() {
                2..=4 => {
                    let (last, others) = names.split_last().unwrap_or((&"", &[]));
                    format!("{} and {last}", others.join(", "))
                }
                n => format!("{} and {} more", names[..3].join(", "), n - 3),
            };
            // Who is ahead by next to nothing is no news: that they are level is.
            if names.contains(&top[0]) {
                let held: Vec<f64> = rows.iter().filter(|r| names.contains(&r.0)).map(|r| r.1).collect();
                let (low, high) = crate::stats::range(held.iter().copied());
                let texts = self.figures(&[low, high], None);
                let word = self.word.as_ref().map_or(String::new(), |w| format!(" {w}"));
                let last = self.figures(&[low, high], self.unit).swap_remove(1);
                return format!("{listed} are not clearly apart: typically {} to {last}{word}", texts[0]);
            }
            said.push_str(&format!("; {listed} are not clearly apart"));
        }
        said
    }

    fn sentence(&self, key: usize, opts: &Options) -> String {
        if self.typical {
            return self.typically(opts);
        }
        let name = |i: usize| self.rows[i].0.replace(char::is_control, " ");
        let show = |v: f64| match &self.word {
            Some(word) => format!("{} {word}", self.exact(v)),
            None => self.exact(v),
        };
        let Some((top, high)) = self.most(|v| v[key]) else {
            return String::new();
        };
        if opts.asked() && self.rows.len() > 1 {
            return self.asked(key, opts, &show);
        }
        let head = &words::spaced(&self.heads[key], None);
        let lead = if self.rows.len() == 1 {
            format!("{}: {head} {}", name(top), show(high))
        } else {
            format!("{} has the highest {head}, {}", name(top), show(high))
        };
        let middle = self.at(50.0);
        if self.tail() {
            return match self.rows[top].1[middle] {
                Some(mid) if middle != key && mid > 0.0 && high >= mid => format!(
                    "{lead}; {} its {} of {}",
                    words::times(high / mid),
                    words::spaced(&self.heads[middle], None),
                    show(mid)
                ),
                _ => lead,
            };
        }
        let (low, up) = (self.at(25.0), self.at(75.0));
        let spread = self.most(|v| Some(v[up]? - v[low]?));
        match spread {
            Some((i, d)) if low != up && self.rows.len() > 1 && d > 0.0 && i == top => format!(
                "{lead}, and spreads most: {} from {} to {}",
                show(d),
                words::spaced(&self.heads[low], None),
                words::spaced(&self.heads[up], None)
            ),
            Some((i, d)) if low != up && self.rows.len() > 1 && d > 0.0 => format!(
                "{lead}; {} spreads most, {} from {} to {}",
                name(i),
                show(d),
                words::spaced(&self.heads[low], None),
                words::spaced(&self.heads[up], None)
            ),
            _ => lead,
        }
    }
}

pub fn render(table: &Table, spec: &RangeSpec, opts: &Options) -> Result<(Frame, RangeMeta)> {
    let inner = opts.content();
    let data = read(table, spec, &inner)?;
    let (mut frame, mut meta) = draw(data.clone(), spec.given, &inner);
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(data, spec.given, &inner.without_summary());
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    for row in &mut meta.rows {
        row.row += by;
    }
    Ok((frame, meta))
}

/// The marks, first to last: the middle is a full dot and the far end of a
/// tail a ring.
fn glyph(data: &Data, i: usize) -> Option<char> {
    if !data.tail() {
        return (i == data.at(50.0)).then_some('●');
    }
    Some(match (i, data.heads.len() - 1 - i) {
        (0, _) => '●',
        (_, 0) => '○',
        (1, _) => '◆',
        _ => '◇',
    })
}

fn draw(mut data: Data, given: bool, opts: &Options) -> (Frame, RangeMeta) {
    // Times by their slow end, other values by their middle.
    let key = data.at(if data.tail() && !data.typical { 95.0 } else { 50.0 });
    let names: Vec<String> = data.rows.iter().map(|r| r.0.clone()).collect();
    let natural = order::natural(&names).filter(|_| !given);
    let mut sorted = false;
    if let Some(places) = natural {
        data.rows = places.iter().map(|&i| data.rows[i].clone()).collect();
    } else if !given && data.rows.len() > 1 {
        let of = |r: &(String, Vec<Option<f64>>, usize)| r.1[key].unwrap_or(f64::NEG_INFINITY);
        data.rows.sort_by(|a, b| match opts.leading() {
            End::Highest => of(b).total_cmp(&of(a)),
            // A row with no value goes last either way.
            End::Lowest => {
                a.1[key].unwrap_or(f64::INFINITY).total_cmp(&b.1[key].unwrap_or(f64::INFINITY))
            }
        });
        sorted = true;
    }
    let summary = match data.typical {
        true => opts.summary_within(4, || data.sentence(key, opts)),
        false => opts.summary_lines(|| data.sentence(key, opts)),
    };
    let total = data.rows.len();
    let fits = opts.height.map_or(usize::MAX, |h| h.saturating_sub(7 + summary.len()));
    let shown = opts.top.unwrap_or(DEFAULT_TOP).min(fits).max(1).min(total);
    let mut notes = data.notes.clone();
    let names: Vec<&str> = data.rows.iter().map(|r| r.0.as_str()).collect();
    notes.extend(fold::rows(&names, shown, "rows", &notes, opts));
    let rows_shown = &data.rows[..shown];

    let values = || rows_shown.iter().flat_map(|r| r.1.iter().flatten().copied());
    let (low, high) = values().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    let log = low > 0.0 && !opts.linear && (opts.log || (high / low >= LOG_FROM && !share::is(low, high)));
    if opts.log && !log {
        notes.push("not on a log scale: some values are zero or below".to_string());
    }
    let mut subtitle: Vec<String> = data.word.clone().into_iter().collect();
    if sorted {
        let end = match opts.leading() {
            End::Highest => "highest",
            End::Lowest => "lowest",
        };
        let head = words::spaced(&data.heads[key], None);
        subtitle.push(match data.typical {
            true => format!("{end} typical value first"),
            false => format!("{end} {head} first"),
        });
    }
    if log {
        subtitle.push("log scale".to_string());
    }

    // One scale for all the numbers, unless that would round small ones away.
    let flat: Vec<f64> = rows_shown
        .iter()
        .flat_map(|r| r.1.iter().map(|v| v.unwrap_or(0.0)))
        .collect();
    let labels: Vec<String> = if log {
        flat.iter().map(|&v| data.exact(v)).collect()
    } else {
        let flat: Vec<f64> = match data.raw {
            true => flat.iter().map(|&v| up(v)).collect(),
            false => flat,
        };
        data.figures(&flat, data.unit)
    };
    let k = data.heads.len();
    let tail = data.tail();
    // Of a spread the ends are drawn, not printed: the panel needs the room.
    let mut columns: Vec<Column> = (0..k)
        .filter(|&c| tail || !data.raw || (25.0..=75.0).contains(&data.places[c]))
        .map(|c| Column {
            head: data.heads[c].clone(),
            cells: rows_shown
                .iter()
                .enumerate()
                .map(|(i, r)| match r.1[c] {
                    Some(_) => labels[i * k + c].clone(),
                    None => "–".to_string(),
                })
                .collect(),
            role: if c == key { Role::Empty } else { Role::Subtitle },
            // The key goes last, then the middle and its sides.
            rank: match () {
                () if c == key => 9,
                () if c == data.at(50.0) => 8,
                () if c + 1 == k => 5,
                () => 4 - (c as u8).min(3),
            },
            series: Vec::new(),
        })
        .collect();
    if data.typical {
        let typical = columns.iter().position(|c| c.head == "typical").map(|i| columns.remove(i));
        let cell = |i: usize, c: usize| {
            rows_shown[i].1[c].map_or("–".to_string(), |v| data.short(v))
        };
        columns = typical.into_iter().collect();
        for column in &mut columns {
            column.cells = (0..rows_shown.len()).map(|i| cell(i, 2)).collect();
        }
        // Beside the median, the mean: the two can rank names apart.
        columns.push(Column {
            head: "mean".to_string(),
            cells: rows_shown
                .iter()
                .map(|r| data.spread.get(&r.0).map_or("–".to_string(), |s| data.short(s[5])))
                .collect(),
            role: Role::Subtitle,
            rank: 6,
            series: Vec::new(),
        });
        columns.push(Column {
            head: "middle half".to_string(),
            cells: (0..rows_shown.len()).map(|i| format!("{}–{}", cell(i, 1), cell(i, 3))).collect(),
            role: Role::Subtitle,
            rank: 5,
            series: Vec::new(),
        });
    }
    if data.raw {
        columns.push(Column {
            head: "values".to_string(),
            cells: rows_shown.iter().map(|r| stat(r.2 as f64)).collect(),
            role: Role::Subtitle,
            rank: 0,
            series: Vec::new(),
        });
    }

    // The panel keeps its room: the numbers are written shorter first, then
    // the mean goes. Every column that stays keeps its head.
    if data.typical {
        let names = rows_shown.iter().map(|r| str_width(&r.0)).max().unwrap_or(0).min(opts.width / 3);
        let panel = |columns: &[Column]| {
            let taken: usize = columns.iter().map(|c| c.width() + 2).sum();
            opts.width.saturating_sub(names + 2 + taken)
        };
        if panel(&columns) < PANEL && data.fine.is_some_and(|d| d > 1) {
            data.fine = Some(1);
            let cell = |i: usize, c: usize| {
                rows_shown[i].1[c].map_or("–".to_string(), |v| data.short(v))
            };
            for column in &mut columns {
                for (i, text) in column.cells.iter_mut().enumerate() {
                    *text = match column.head.as_str() {
                        "typical" => cell(i, 2),
                        "middle half" => format!("{}–{}", cell(i, 1), cell(i, 3)),
                        "mean" => data
                            .spread
                            .get(&rows_shown[i].0)
                            .map_or("–".to_string(), |s| data.short(s[5])),
                        _ => continue,
                    };
                }
            }
        }
        if panel(&columns) < PANEL {
            columns.retain(|c| c.head != "mean");
        }
    }
    let plain = opts.surface == Surface::Plain;
    let (heavy, light) = if plain { ('═', '─') } else { ('━', '─') };
    let mut keys: Vec<Key> = Vec::new();
    let key_of = |glyph, tone, text: String| Key { glyph, tone, text };
    if data.typical {
        keys.push(key_of('●', Tone::Series(0), "typical (median)".to_string()));
        keys.push(key_of(heavy, Tone::Area, "middle half".to_string()));
        keys.push(key_of(light, Tone::Text, "lowest to highest".to_string()));
    } else if tail {
        for (i, head) in data.heads.iter().enumerate() {
            keys.extend(glyph(&data, i).map(|g| key_of(g, Tone::Series(0), head.clone())));
        }
    } else {
        let span = |a: f64, b: f64| format!("{}–{}", data.heads[data.at(a)], data.heads[data.at(b)]);
        keys.push(key_of('●', Tone::Series(0), data.heads[data.at(50.0)].clone()));
        keys.push(key_of(heavy, Tone::Area, span(25.0, 75.0)));
        if k > 3 {
            keys.push(key_of(light, Tone::Text, span(0.0, 100.0)));
        }
    }
    let plan = Plan {
        title: opts.title.clone().unwrap_or(data.title.clone()),
        subtitle,
        summary,
        notes,
        names: rows_shown.iter().map(|r| r.0.clone()).collect(),
        columns,
        key: keys,
        span: if (tail && !data.typical) || log {
            Span::of(values(), log)
        } else {
            Span::tight(values())
        },
        unit: data.unit,
        ticks: None,
        fit: None,
        width: opts.width,
        wrap: opts.height.is_none(),
    };
    let mut board = plan.lay_out(opts);
    let inner = (data.at(25.0), data.at(75.0));
    // Where an end was asked about, the rows at it stand out.
    let keys = data.rows.iter().filter_map(|r| r.1[key]);
    let end = match opts.leading() {
        End::Highest => keys.fold(f64::NEG_INFINITY, f64::max),
        End::Lowest => keys.fold(f64::INFINITY, f64::min),
    };
    for (i, r) in rows_shown.iter().enumerate() {
        let row = board.rows[i];
        let cells: Vec<Option<usize>> =
            r.1.iter().map(|v| v.map(|v| board.reach.cell(v))).collect();
        let known: Vec<usize> = (0..k).filter(|&c| cells[c].is_some()).collect();
        // Light over the whole reach, heavy where most of the values are.
        for pair in known.windows(2) {
            let (Some(a), Some(b)) = (cells[pair[0]], cells[pair[1]]) else {
                continue;
            };
            let thick = if tail {
                pair[0] == 0
            } else {
                pair[0] >= inner.0 && pair[1] <= inner.1
            };
            let (a, b) = (a.min(b), a.max(b));
            // A heavy stroke keeps the cells it shares with a light one.
            for cell in a..=b {
                let shared = !thick && board.holds(cell, row, heavy);
                if !shared {
                    let (ch, tone) = if thick {
                        (heavy, Tone::Area)
                    } else {
                        (light, Tone::Text)
                    };
                    board.put(cell, row, ch, tone);
                }
            }
        }
        // From the far end back, so that the middle is never covered.
        for c in known.into_iter().rev() {
            if let (Some(g), Some(cell)) = (glyph(&data, c), cells[c]) {
                let calm = (opts.asked() || data.typical) && r.1[key] != Some(end);
                board.put(cell, row, g, if calm { Tone::Text } else { Tone::Series(0) });
            }
        }
    }
    let stats = if opts.stats {
        data.rows
            .iter()
            .map(|(name, values, n)| {
                let mut line = format!("{name}:");
                if data.raw {
                    line.push_str(&format!(" n={n}"));
                }
                if let Some(s) = data.spread.get(name) {
                    let heads = ["min", "q1", "median", "q3", "max", "mean"];
                    for (head, &v) in heads.iter().zip(s) {
                        line.push_str(&format!(" {head}={}", full_grouped(derived(v))));
                    }
                }
                for ((head, v), p) in data.heads.iter().zip(values).zip(&data.places) {
                    // Worked out from values, unless it falls on one of them.
                    let at = n.saturating_sub(1) as f64 * p / 100.0;
                    let own = !data.raw || (at - at.round()).abs() < 1e-9;
                    let said = v.map(|v| full_grouped(if own { v } else { derived(v) }));
                    line.push_str(&format!(" {head}={}", said.unwrap_or("none".to_string())));
                }
                line
            })
            .collect()
    } else {
        Vec::new()
    };
    let meta = RangeMeta {
        heads: data.heads.clone(),
        rows: rows_shown
            .iter()
            .enumerate()
            .map(|(i, r)| RangeRow {
                name: board.names.shown(i),
                values: r.1.clone(),
                row: board.rows[i],
            })
            .collect(),
        x: board.x,
        reach: board.reach,
    };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_percentiles() {
        for (name, want) in [
            ("p50", Some(50.0)),
            ("p95_ms", Some(95.0)),
            ("latency p99", Some(99.0)),
            ("p99.9", Some(99.9)),
            ("p999", Some(99.9)),
            ("Median", Some(50.0)),
            ("max", Some(100.0)),
            ("price", None),
            ("p", None),
            ("actual", None),
        ] {
            assert_eq!(place_of(name), want, "{name}");
        }
        assert!(is_wait("response_ms", None) && is_wait("v", Some("s")));
        assert!(!is_wait("yield_kg", Some("kg")) && !is_wait("items", None));
    }
}
