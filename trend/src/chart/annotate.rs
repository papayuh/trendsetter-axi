//! `--mark`: named places on a line chart, each a label above the plot with a
//! leader down the column of its x.

use std::collections::{HashMap, HashSet};

use crate::canvas::{Canvas, Role};
use crate::error::{Error, Result};
use crate::frame::Surface;
use crate::data::{Kind, Table, Value};
use crate::num::{full_grouped, parse_number, tidy};
use crate::scale::XScale;
use crate::stats::{difference, swing, Level, SWING_POINTS};
use crate::summary::{in_points, level_means, level_percent, on_day, times, times_at, Told};
use crate::theme::Tone;
use crate::time::{parse_time, slash_fields, DateTime, Zone};
use crate::width::str_width;

use super::trace::{LEVELS, ROW};

/// The most `--mark`s one chart takes.
pub const MOST: usize = 6;
/// Rows of labels above the plot.
pub(super) const LABEL_ROWS: usize = 3;
/// The rows of labels where notes of the file are among them.
pub(super) const NOTE_ROWS: usize = 2;
/// The columns that labels on one row keep between them.
const APART: usize = 3;

/// What the marks are placed on: the first series and the x axis.
pub struct Axis<'a> {
    /// The first series in x order; `None` is a missing value.
    pub points: &'a [(f64, Option<f64>)],
    /// Set for a time axis.
    pub zone: Option<&'a Zone>,
    /// Set for a text axis.
    pub names: Option<&'a [String]>,
    /// The x range drawn, and how it is written.
    pub range: (f64, f64),
    pub range_text: String,
    pub value: &'a dyn Fn(f64) -> String,
    pub x: &'a dyn Fn(f64) -> String,
}

/// One `--mark`, found on the data.
#[derive(Debug, Clone)]
pub struct Mark {
    pub x: f64,
    pub label: String,
    /// What the label becomes where the whole one has no room: an asked `max`
    /// or `min` without when.
    pub short: Option<String>,
    /// The label when it was given as `X=LABEL`.
    pub named: bool,
    /// The highest point of the plot, or a lone low: the leader ends on the
    /// series.
    pub top: bool,
    /// The value the mark names, where it names one point: its leader does not
    /// go past it. With it, whether that is a low.
    pub point: Option<(f64, bool)>,
    /// A step: the leader ends at its upper end, never beside the upright run.
    pub step: bool,
    /// The note of a change of level: the means before `x` and from it on,
    /// which [`draw_levels`] rules across the plot.
    pub levels: Option<[f64; 2]>,
    /// An end of a climb too near a side of the plot for a leader: no mark is
    /// drawn and the sentence names the value instead.
    pub edge: bool,
}

/// An x written as a time: any form the loader reads, a year, or epoch
/// seconds or milliseconds. A time with no zone is read in the axis's.
/// The x range as an error writes it: times in ISO form, whatever the file's.
fn iso_range(axis: &Axis) -> String {
    let Some(zone) = axis.zone else {
        return axis.range_text.clone();
    };
    let end = |x: f64| DateTime::from_ms(zone.wall_ms(x as i64));
    let (a, b) = (end(axis.range.0), end(axis.range.1));
    let midnight = [&a, &b].iter().all(|d| d.hour == 0 && d.minute == 0);
    let write = |d: DateTime| {
        let day = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
        match midnight {
            true => day,
            false => format!("{day} {:02}:{:02}", d.hour, d.minute),
        }
    };
    format!("{} to {}", write(a), write(b))
}

fn time_x(s: &str, zone: &Zone) -> Option<f64> {
    if let Some(t) = parse_time(s, false).or_else(|| parse_time(s, true)) {
        let ms = if t.naive {
            zone.utc_of_wall(t.ms).unwrap_or_else(|ms| ms)
        } else {
            t.ms
        };
        return Some(ms as f64);
    }
    let (v, _) = parse_number(s)?;
    if v.fract() != 0.0 {
        None
    } else if (1000.0..=2999.0).contains(&v) {
        Some(DateTime::date(v as i64, 1, 1).to_ms() as f64)
    } else if (1e9..=2e10).contains(&v) {
        Some(v * 1000.0)
    } else {
        (1e12..=2e13).contains(&v).then_some(v)
    }
}

/// Refuse `01/02/2026`: it is January 2 to one writer and February 1 to
/// another.
fn unambiguous(s: &str) -> Result<()> {
    let date = s.split([' ', 'T']).next().unwrap_or(s);
    match slash_fields(date) {
        Some((a, b)) if a != b && a <= 12 && b <= 12 => Err(Error::new(format!(
            "--mark {s} could be month/day or day/month"
        ))
        .hint("write the date as 2026-01-02")),
        _ => Ok(()),
    }
}

/// The first point no other beats.
fn first_best(points: &[(f64, f64)], better: fn(f64, f64) -> bool) -> Option<(f64, f64)> {
    let start = *points.first()?;
    Some(
        points
            .iter()
            .fold(start, |best, &p| if better(p.1, best.1) { p } else { best }),
    )
}

/// The later point and the signed difference of the largest change between
/// neighbours, the first of equal ones.
fn jump(points: &[(f64, Option<f64>)]) -> Option<(f64, f64)> {
    let mut most: Option<(f64, f64)> = None;
    for pair in points.windows(2) {
        let (Some(a), Some(b)) = (pair[0].1, pair[1].1) else {
            continue;
        };
        if most.is_none_or(|m| (b - a).abs() > m.1.abs()) {
            most = Some((pair[1].0, b - a));
        }
    }
    most
}

fn find(spec: &str, axis: &Axis) -> Result<Mark> {
    let (head, name) = match spec.split_once('=') {
        Some((head, name)) => (head.trim(), Some(name)),
        None => (spec.trim(), None),
    };
    let drawn: Vec<(f64, f64)> = axis
        .points
        .iter()
        .filter_map(|&(x, y)| Some((x, y?)))
        .collect();
    let none = || Error::new(format!("--mark {head} has no point to mark"))
        .hint("drop --mark, or need two points for jump");
    let of = |what: &str, p: Option<(f64, f64)>| {
        let (x, v) = p.ok_or_else(none)?;
        Ok((x, format!("{what} {}", (axis.value)(v))))
    };
    let (x, label) = match head {
        "max" => of("max", first_best(&drawn, |a, b| a > b))?,
        "min" => of("min", first_best(&drawn, |a, b| a < b))?,
        "last" => of("last", drawn.last().copied())?,
        "jump" => {
            let (x, d) = jump(axis.points).ok_or_else(none)?;
            let sign = if d >= 0.0 { "+" } else { "" };
            (x, format!("largest change {sign}{}", (axis.value)(d)))
        }
        _ => {
            if axis.zone.is_some() {
                unambiguous(head)?;
            }
            let x = match (axis.names, axis.zone) {
                (Some(names), _) => names.iter().position(|n| n == head).map(|i| i as f64),
                (None, Some(zone)) => time_x(head, zone),
                (None, None) => parse_number(head).map(|n| n.0),
            };
            let x = x.ok_or_else(|| {
                Error::new(format!("--mark {head} is not an x value"))
                    .hint(format!("x runs over {}", iso_range(axis)))
                    .hint("or use max, min, last or jump")
            })?;
            (x, (axis.x)(x))
        }
    };
    if !(x >= axis.range.0 && x <= axis.range.1) {
        return Err(Error::new(format!(
            "--mark {head} is outside the x range: {}",
            iso_range(axis)
        ))
        .hint("pick an x within the shown range, or drop --mark"));
    }
    Ok(Mark {
        x,
        label: name
            .unwrap_or(&label)
            .replace(char::is_control, " "),
        short: None,
        named: name.is_some(),
        top: false,
        point: None,
        step: false,
        levels: None,
        edge: false,
    })
}

/// One of the series a mark may be about.
pub struct Named<'a> {
    pub name: &'a str,
    /// In x order; `None` is a missing value.
    pub points: &'a [(f64, Option<f64>)],
}

/// The most lasting steps that are a chart's marks and its sentence: more would
/// litter it.
const MOST_TOLD: usize = 3;
/// A day of x in time, in milliseconds.
const DAY: f64 = 86_400_000.0;
/// A longer value is a text, not the name of a row.
const LONGEST_ID: usize = 24;

/// The names of the rows: the one text column, other than x and the column the
/// rows are split by, whose values are all there, all different and short.
pub(super) struct Ids {
    pub column: String,
    /// By the bits of x, where one row alone stands there.
    at: HashMap<u64, String>,
}

impl Ids {
    pub(super) fn find(
        table: &Table,
        x: usize,
        by: Option<usize>,
        xs: &[Option<f64>],
    ) -> Option<Ids> {
        let mut found = table.columns.iter().enumerate().filter(|&(i, c)| {
            let mut seen = HashSet::new();
            i != x
                && Some(i) != by
                && c.kind == Kind::Text
                && c.values.len() > 1
                && c.values.iter().all(|v| {
                    matches!(v, Value::Text(s) if s.chars().count() <= LONGEST_ID && seen.insert(s))
                })
        });
        let (_, column) = found.next()?;
        if found.next().is_some() {
            return None;
        }
        let mut at: HashMap<u64, Option<String>> = HashMap::new();
        for (row, x) in xs.iter().enumerate() {
            let Some(x) = x else { continue };
            let name = column.label(row).map(|s| s.replace(char::is_control, " "));
            at.entry(x.to_bits()).and_modify(|n| *n = None).or_insert(name);
        }
        Some(Ids {
            column: column.name.replace(char::is_control, " "),
            at: at.into_iter().filter_map(|(x, n)| Some((x, n?))).collect(),
        })
    }

    pub(super) fn of(&self, x: f64) -> Option<&str> {
        self.at.get(&x.to_bits()).map(String::as_str)
    }
}

/// The lasting steps a lone series is told by: one to [`MOST_TOLD`] of them, in
/// a series that is not noisy.
fn lasting(points: &[(f64, f64)], log: bool) -> Option<Vec<Step>> {
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    if crate::stats::noisy_on(&values, values.iter().copied(), log) {
        return None;
    }
    let found = steps(points, MOST_TOLD + 1);
    let undone = !log && undone(points, &found);
    ((1..=MOST_TOLD).contains(&found.len()) && !undone).then_some(found)
}

/// Whether one of `found` is an edge of a stretch at another level
/// ([`crate::stats::stretch`]): a change that came back is not lasting.
fn undone(points: &[(f64, f64)], found: &[Step]) -> bool {
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let Some((a, b)) = crate::stats::stretch(&values) else {
        return false;
    };
    // Back means back: before and after differ by a fifth at most of what the
    // stretch differs from them. Else these are levels of their own.
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
    let (before, inside, after) = (mean(&values[..a]), mean(&values[a..b]), mean(&values[b..]));
    if (after - before).abs() > (inside - (before + after) / 2.0).abs() / 5.0 {
        return false;
    }
    found.iter().any(|step| {
        let at = points.partition_point(|p| p.0 < step.x);
        at.abs_diff(a) <= 2 || at.abs_diff(b) <= 2
    })
}

/// The [`lasting`] steps of the one series of a scene, in words: the x of each,
/// and what is said of it. A step is dated by its day, unless two share one.
pub(super) fn told(scene: &Scene) -> Option<Vec<(f64, Told)>> {
    let [one] = scene.series else {
        return None;
    };
    let points = scene.drawn(0);
    let found = lasting(&points, scene.log)?;
    let days: HashSet<String> = found.iter().map(|s| (scene.day)(s.x)).collect();
    // Rows closer than a day are told by their time of day. A number x, and
    // days or longer, are written the same either way.
    let mut apart: Vec<f64> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let middle = apart.len() / 2;
    let close = *apart.select_nth_unstable_by(middle, f64::total_cmp).1 < DAY;
    let when = if days.len() == found.len() && !close { scene.day } else { scene.x };
    let in_points = in_points(one.name, points.iter().map(|p| p.1), scene.percent);
    Some(
        found
            .iter()
            .map(|step| {
                let (from, to) = (step.from, step.to);
                let change = difference(from, to);
                let size = if in_points {
                    let size = full_grouped(tidy(change.abs()));
                    format!("{size} point{}", if change.abs() == 1.0 { "" } else { "s" })
                } else {
                    scene.text(change.abs())
                };
                let said = Told {
                    up: to > from,
                    size,
                    from: (scene.value)(from),
                    to: (scene.value)(to),
                    when: when(step.x),
                };
                (step.x, said)
            })
            .collect(),
    )
}

/// Everything marks are placed on when there may be several series.
pub struct Scene<'a> {
    /// The x are years.
    pub year: bool,
    pub series: &'a [Named<'a>],
    /// A unit that is a word, such as `ms`; symbols are written by `value`.
    pub word: Option<&'a str>,
    pub value: &'a dyn Fn(f64) -> String,
    pub x: &'a dyn Fn(f64) -> String,
    /// An x without its time of day, where x is a time over several days.
    pub day: &'a dyn Fn(f64) -> String,
    /// The name of the row at an x, where the rows have names ([`Ids`]).
    pub id: &'a dyn Fn(f64) -> Option<String>,
    /// The scale of the chart is a log scale.
    pub log: bool,
    /// Values are percents.
    pub percent: bool,
}

impl Scene<'_> {
    fn text(&self, v: f64) -> String {
        let text = (self.value)(v);
        match self.word {
            Some(word) => format!("{text} {word}"),
            None => text,
        }
    }

    /// `p99_ms max`, or `max` when there is one series.
    fn lead(&self, i: usize, what: &str) -> String {
        if self.series.len() > 1 {
            format!("{} {what}", self.series[i].name)
        } else {
            what.to_string()
        }
    }

    fn drawn(&self, i: usize) -> Vec<(f64, f64)> {
        self.series[i]
            .points
            .iter()
            .filter_map(|&(x, y)| Some((x, y?)))
            .collect()
    }

    /// The best of every series' candidate: `(series, x, value)`.
    fn best(
        &self,
        of: impl Fn(usize) -> Option<(f64, f64)>,
        better: impl Fn((f64, f64), (f64, f64)) -> bool,
    ) -> Option<(usize, f64, f64)> {
        let mut most: Option<(usize, f64, f64)> = None;
        for i in 0..self.series.len() {
            let Some(p) = of(i) else { continue };
            if most.is_none_or(|m| better(p, (m.1, m.2))) {
                most = Some((i, p.0, p.1));
            }
        }
        most
    }

    /// `max`, `min`, `last` and `jump` over all series; `None` for any other
    /// word. The label, in words and value, names the series that holds it;
    /// with them, how many of its points hold a highest or lowest value.
    #[allow(clippy::type_complexity)]
    fn word_mark(&self, word: &str) -> Option<Result<(f64, (String, String), usize)>> {
        let found = match word {
            "max" => self.best(|i| first_best(&self.drawn(i), |a, b| a > b), |p, m| p.1 > m.1),
            "min" => self.best(|i| first_best(&self.drawn(i), |a, b| a < b), |p, m| p.1 < m.1),
            // The latest point; of several there, the highest.
            "last" => self.best(|i| self.drawn(i).last().copied(), |p, m| {
                p.0 > m.0 || (p.0 == m.0 && p.1 > m.1)
            }),
            "jump" => self.best(|i| jump(self.series[i].points), |p, m| p.1.abs() > m.1.abs()),
            _ => return None,
        };
        let none = || Error::new(format!("--mark {word} has no point to mark"))
            .hint("drop --mark, or need two points for jump");
        Some(found.ok_or_else(none).map(|(i, x, v)| {
            let text = self.text(v);
            let label = match word {
                "jump" => {
                    let sign = if v >= 0.0 { "+" } else { "" };
                    (self.lead(i, "largest change"), format!("{sign}{text}"))
                }
                _ => (self.lead(i, word), text),
            };
            let held = match word {
                "max" | "min" => times_at(&self.drawn(i), v),
                _ => 1,
            };
            (x, label, held)
        }))
    }
}

/// The label of a value `v` of `points` named `what`, at `x`, and what it
/// becomes where that has no room. Where several points hold the value it says
/// how many, and `x` is to be the first of them.
fn dated(what: &str, v: &str, held: usize, x: &str, year: bool) -> (String, String) {
    match held {
        1 => (format!("{what} {v}, {x}"), format!("{what} {v}")),
        k => {
            let short = format!("{what} {}", times(v, k));
            let before = if year { "in" } else { on_day(x) };
            (format!("{short}, first {before} {x}"), short)
        }
    }
}

/// Whether a label says that its point is the highest (`Some(true)`) or the
/// lowest (`Some(false)`): `peak`, `the low`, `all-time high`. A `first peak` or
/// a `pre-war high` may be one of several and is left to who gave it.
pub(super) fn claims_extreme(label: &str) -> Option<bool> {
    let label = label.to_lowercase();
    let words = label.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let mut high = None;
    for word in words {
        match word {
            "peak" | "high" | "highest" | "max" | "maximum" | "top" | "record" | "best" if high != Some(false) => {
                high = Some(true);
            }
            "low" | "lowest" | "min" | "minimum" | "trough" | "bottom" if high != Some(true) => high = Some(false),
            "the" | "all" | "time" | "point" | "value" | "year" | "month" | "week" | "day" => {}
            _ => return None,
        }
    }
    high
}

/// `X=peak` where another value is higher would say what the chart beside it
/// denies. A point that was the highest until a later one passed it is called
/// that, `highest until 2023`; any other is called by its x. So with a low.
fn truly_named(mut mark: Mark, scene: &Scene) -> Mark {
    let said = mark.label.to_lowercase();
    // `peak 128` and `peak: 128` claim it too.
    let words = said.split(|c: char| c.is_ascii_digit() || "$€£¥:,(".contains(c)).next().unwrap_or("").trim();
    let (true, Some(high)) = (mark.named, claims_extreme(words)) else {
        return mark;
    };
    let low = !high;
    let beats = |a: f64, b: f64| if low { a < b } else { a > b };
    let at = |points: &[(f64, f64)]| points.iter().find(|p| p.0 == mark.x).map(|p| p.1);
    let series: Vec<Vec<(f64, f64)>> = (0..scene.series.len()).map(|i| scene.drawn(i)).collect();
    // No value stands at that x, or it is the best of a series.
    let held = |points: &Vec<(f64, f64)>| at(points).is_some_and(|v| !points.iter().any(|p| beats(p.1, v)));
    if series.iter().all(|points| at(points).is_none()) || series.iter().any(held) {
        return mark;
    }
    let passed = match &series[..] {
        [one] => at(one).and_then(|v| {
            let first = one.iter().find(|p| beats(p.1, v))?;
            let later = first.0 > mark.x && one[0].0 < mark.x;
            later.then(|| format!("{} until {}", if low { "lowest" } else { "highest" }, (scene.x)(first.0)))
        }),
        _ => None,
    };
    mark.label = passed.unwrap_or_else(|| (scene.x)(mark.x));
    mark
}

/// The marks asked for, on a chart that may have several series.
pub fn resolve_scene(specs: &[String], axis: &Axis, scene: &Scene) -> Result<Vec<Mark>> {
    specs
        .iter()
        .map(|spec| {
            let (head, name) = match spec.split_once('=') {
                Some((head, name)) => (head.trim(), Some(name)),
                None => (spec.trim(), None),
            };
            let Some(found) = scene.word_mark(head) else {
                return find(spec, axis).map(|mark| truly_named(mark, scene));
            };
            let (x, label, held) = found?;
            let clean = |text: &str| text.replace(char::is_control, " ");
            // A peak or a low says when, as the automatic note does.
            let (label, short) = if name.is_none() && matches!(head, "max" | "min") {
                let (long, short) = dated(&label.0, &label.1, held, &(scene.x)(x), scene.year);
                (long, Some(clean(&short)))
            } else {
                (format!("{} {}", label.0, label.1), None)
            };
            Ok(Mark {
                x,
                label: clean(name.unwrap_or(&label)),
                short,
                named: name.is_some(),
                top: head == "max",
                point: matches!(head, "max" | "min").then(|| {
                    let at_x = (0..scene.series.len()).flat_map(|i| scene.drawn(i));
                    let values = at_x.filter(|p| p.0 == x).map(|p| p.1);
                    let low = head == "min";
                    let value = match low {
                        true => values.fold(f64::INFINITY, f64::min),
                        false => values.fold(f64::NEG_INFINITY, f64::max),
                    };
                    (value, low)
                }),
                step: false,
                levels: None,
                edge: false,
            })
        })
        .collect()
}

/// The middle of sorted values (the upper one of an even count).
fn median(sorted: &[f64]) -> f64 {
    sorted[sorted.len() / 2]
}

fn sorted(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut v: Vec<f64> = values.collect();
    v.sort_by(f64::total_cmp);
    v
}

/// Where two series change places for good: the x from which the one that was
/// below is above, when that happens once.
fn crossing(a: &[(f64, f64)], b: &[(f64, f64)]) -> Option<(f64, bool)> {
    let sides = sides(a, b);
    let mut turns = sides.windows(2).filter(|w| (w[0].1 > 0.0) != (w[1].1 > 0.0));
    match (turns.next(), turns.next()) {
        (Some(w), None) => {
            let at = sides.iter().position(|p| p.0 == w[1].0)?;
            // One stray point at an end is no change of places.
            let enough = (sides.len() / 10).max(2);
            (at >= enough && sides.len() - at >= enough).then_some((w[1].0, w[1].1 > 0.0))
        }
        _ => None,
    }
}

/// Longer series are not searched for steps.
const STEP_POINTS: usize = 20_000;

/// Sums of the y values before each point.
fn sums(points: &[(f64, f64)]) -> Vec<f64> {
    std::iter::once(0.0)
        .chain(points.iter().scan(0.0, |s, p| {
            *s += p.1;
            Some(*s)
        }))
        .collect()
}

/// How much two levels, split at `k`, explain of `[from, to)`.
fn gain(sums: &[f64], from: usize, k: usize, to: usize) -> f64 {
    let (na, nb) = ((k - from) as f64, (to - k) as f64);
    let (a, b) = ((sums[k] - sums[from]) / na, (sums[to] - sums[k]) / nb);
    (a - b).powi(2) * na * nb / (na + nb)
}

/// The split of `[from, to)` with `least` points on each side that two levels
/// explain best.
fn split(sums: &[f64], from: usize, to: usize, least: usize) -> Option<usize> {
    (to - from >= 2 * least).then(|| {
        (from + least..=to - least)
            .max_by(|&i, &j| gain(sums, from, i, to).total_cmp(&gain(sums, from, j, to)))
    })?
}

/// The level of some points and how far nearly all of them lie from it.
fn level(points: &[(f64, f64)]) -> (f64, f64) {
    let v = sorted(points.iter().map(|p| p.1));
    let mid = median(&v);
    let off = sorted(v.iter().map(|x| (x - mid).abs()));
    // Nearly all of the values, not half of them: a slope is no level.
    (mid, off[(off.len() - 1) * 9 / 10])
}

/// A change of level.
struct Jump {
    before: f64,
    after: f64,
    /// How far from each level its own values lie.
    wide: f64,
    narrow: f64,
}

/// The levels on both sides of `at`, when the step between them is several
/// times the scatter around either.
fn jump_at(points: &[(f64, f64)], at: usize) -> Option<Jump> {
    let ((before, wide), (after, narrow)) = (level(&points[..at]), level(&points[at..]));
    let far = (after - before).abs();
    (far > 0.0 && far > 2.5 * wide.max(narrow)).then_some(Jump {
        before,
        after,
        wide,
        narrow,
    })
}

/// One lasting change of level made from one point to the next. A change over
/// several points is none: no day is the one it happened on.
pub(super) struct Step {
    /// The first x at the new level.
    pub x: f64,
    /// The last value before and the first after.
    pub from: f64,
    pub to: f64,
    /// The medians of the stretches on each side.
    pub before: f64,
    pub after: f64,
    /// Where the stretch before begins and the one after ends, when that is not
    /// at an end of the series or at the next step listed.
    pub since: Option<f64>,
    pub until: Option<f64>,
    /// Both stretches are [`flat`], so each may be called about its median.
    pub level: bool,
}

/// The most a value of a stretch may lie from its median for the stretch to be
/// called about it, as a part of the step beside it.
const FLAT: f64 = 0.1;

/// Whether every value of a stretch lies within [`FLAT`] of `step` of `level`.
fn flat(stretch: &[(f64, f64)], level: f64, step: f64) -> bool {
    !stretch.is_empty() && stretch.iter().all(|p| (p.1 - level).abs() <= FLAT * step.abs())
}

/// A step that is sharp.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sharp {
    /// The index of the last point at the old level.
    last: usize,
    /// The index of the first point at the new level.
    first: usize,
    before: f64,
    after: f64,
}

/// The one test of a step, for the note and for `--stats`: the change `jump`
/// proposed at `cut`, between the neighbours `from` and `to`, is short, and the
/// series is at the old level just before it and at the new one just after.
/// A step that fails as proposed may pass at a tighter boundary inside it.
fn sharp_step(
    points: &[(f64, f64)],
    from: usize,
    cut: usize,
    to: usize,
    jump: &Jump,
) -> Option<Sharp> {
    let n = points.len();
    let (before, after) = (jump.before, jump.after);
    let far = (after - before).abs();
    // Where the proposal has the series leave the old level and reach the new:
    // past its scatter, and a tenth to a quarter of the step at least and most.
    let near = |spread: f64| (1.5 * spread).clamp(0.1 * far, 0.25 * far);
    // Towards the new level: scatter the other way is no beginning.
    let left = |k: usize| (points[k].1 - before) * (after - before).signum() > near(jump.wide);
    let (mut a, mut b) = (cut, cut);
    while a > from + 1 && left(a - 1) {
        a -= 1;
    }
    while b + 1 < to && (points[b].1 - after).abs() > near(jump.narrow) {
        b += 1;
    }
    while a < b && !left(a) {
        a += 1;
    }

    let longest = (n / 50).max(2);
    let k = (n / 40).clamp(3, 8);
    let holds = |run: &[(f64, f64)], level: f64| {
        run.iter().all(|p| (p.1 - level).abs() <= 0.3 * far)
    };
    // Fewer than `k` only where the series itself ends.
    let old = |last: usize| {
        let k = k.min(last + 1);
        k >= 2 && last + 1 >= from + k && holds(&points[last + 1 - k..=last], before)
    };
    let new = |first: usize| {
        let k = k.min(n - first);
        k >= 2 && first + k <= to && holds(&points[first..first + k], after)
    };
    let found = |last, first| Sharp {
        last,
        first,
        before,
        after,
    };
    let (last, first) = (a - 1, b);
    if first - last <= longest && old(last) && new(first) {
        return Some(found(last, first));
    }
    // The shortest boundary that passes, then the one two levels fit best.
    let sums = sums(points);
    (last..first)
        .filter(|&i| old(i))
        .filter_map(|i| {
            let end = first.min(i + longest);
            (i + 1..=end).find(|&j| new(j)).map(|j| (i, j))
        })
        .min_by(|x, y| {
            (x.1 - x.0)
                .cmp(&(y.1 - y.0))
                .then_with(|| gain(&sums, from, y.1, to).total_cmp(&gain(&sums, from, x.1, to)))
        })
        .map(|(i, j)| found(i, j))
}

/// The squared distance of the y values from `at(i)`.
fn misfit(points: &[(f64, f64)], at: impl Fn(usize) -> f64) -> f64 {
    points
        .iter()
        .enumerate()
        .map(|(i, p)| (p.1 - at(i)).powi(2))
        .sum()
}

/// Whether two levels, split at `k`, fit the points better than one straight
/// line does: a steady climb is no step.
fn sharper_than_a_slope(points: &[(f64, f64)], k: usize) -> bool {
    let mean = |s: &[(f64, f64)]| s.iter().map(|p| p.1).sum::<f64>() / s.len() as f64;
    let (a, b, all) = (mean(&points[..k]), mean(&points[k..]), mean(points));
    let middle = (points.len() - 1) as f64 / 2.0;
    let (mut xy, mut xx) = (0.0, 0.0);
    for (i, p) in points.iter().enumerate() {
        let x = i as f64 - middle;
        xy += x * (p.1 - all);
        xx += x * x;
    }
    let slope = xy / xx;
    misfit(points, |i| if i < k { a } else { b })
        < misfit(points, |i| all + slope * (i as f64 - middle))
}

/// Every lasting step of a series, the `most` largest of them, in x order.
/// The series is cut where two levels explain it best, again and again; then
/// cuts that are no step between their neighbours are taken out, the least
/// telling first.
pub(super) fn steps(points: &[(f64, f64)], most: usize) -> Vec<Step> {
    let n = points.len();
    // Short enough for an outage of a hundredth of the time.
    let least = (n / 100).max(5);
    if n < 2 * least || n > STEP_POINTS {
        return Vec::new();
    }
    let sums = sums(points);
    let mut cuts = vec![0, n];
    let mut open = vec![(0, n)];
    while let Some((from, to)) = open.pop() {
        if let Some(k) = split(&sums, from, to, least) {
            if gain(&sums, from, k, to) > 0.0 {
                cuts.push(k);
                open.push((from, k));
                open.push((k, to));
            }
        }
    }
    cuts.sort_unstable();
    let between = |c: &[usize], i: usize| {
        let (part, k) = (&points[c[i - 1]..c[i + 1]], c[i] - c[i - 1]);
        jump_at(part, k).filter(|_| sharper_than_a_slope(part, k))
    };
    // What a cut that is no step explains; only its neighbours change when one
    // is taken out.
    let telling = |c: &[usize], i: usize| {
        between(c, i).is_none().then(|| gain(&sums, c[i - 1], c[i], c[i + 1]))
    };
    let ends = |i: usize| i == 0 || i + 1 == cuts.len();
    let mut weak: Vec<Option<f64>> = (0..cuts.len())
        .map(|i| if ends(i) { None } else { telling(&cuts, i) })
        .collect();
    loop {
        let weakest = (1..cuts.len() - 1)
            .filter_map(|i| Some((i, weak[i]?)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = weakest else {
            break;
        };
        cuts.remove(i);
        weak.remove(i);
        for k in [i - 1, i] {
            if k > 0 && k + 1 < cuts.len() {
                weak[k] = telling(&cuts, k);
            }
        }
    }
    let mut found: Vec<Step> = (1..cuts.len() - 1)
        .filter_map(|i| {
            let j = between(&cuts, i)?;
            let s = sharp_step(points, cuts[i - 1], cuts[i], cuts[i + 1], &j)
                .filter(|s| s.first - s.last == 1)?;
            Some(Step {
                x: points[s.first].0,
                from: points[s.last].1,
                to: points[s.first].1,
                before: s.before,
                after: s.after,
                since: (cuts[i - 1] > 0).then(|| points[cuts[i - 1]].0),
                until: (cuts[i + 1] < n).then(|| points[cuts[i + 1] - 1].0),
                level: false,
            })
        })
        .collect();
    found.sort_by(|a, b| (b.after - b.before).abs().total_cmp(&(a.after - a.before).abs()));
    found.truncate(most);
    found.sort_by(|a, b| a.x.total_cmp(&b.x));
    // A stretch that runs from or to the next step listed needs no end said.
    // What is called a level is tried over the very stretch that is named.
    let place = |x: f64| points.partition_point(|p| p.0 < x);
    for i in 0..found.len() {
        let previous = i.checked_sub(1).map(|k| found[k].x);
        let next = found.get(i + 1).map(|s| s.x);
        let step = &mut found[i];
        if step.since == previous {
            step.since = None;
        }
        if step.until.is_some_and(|u| next.is_some_and(|x| place(u) + 1 == place(x))) {
            step.until = None;
        }
        let from = step.since.or(previous).map_or(0, place);
        let to = step.until.map(|u| place(u) + 1).or_else(|| next.map(place)).unwrap_or(n);
        let (at, size) = (place(step.x), step.to - step.from);
        step.level = from < at
            && at < to
            && flat(&points[from..at], step.before, size)
            && flat(&points[at..to], step.after, size);
    }
    found
}

/// Each time two series change places and stay so: the x from which they are
/// the other way round, how many points that lasted, and whether `a` is the
/// one now above. A side must hold a twentieth of the points to count, except
/// the side the series end on: however short, it is listed, so that the last
/// line for a pair never contradicts how the two end.
pub(super) fn crossings(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, usize, bool)> {
    let sides = sides(a, b);
    let enough = (sides.len() / 20).max(2);
    // Runs of one side, long enough to stay: `(first x, points, a above)`.
    let mut runs: Vec<(f64, usize, bool)> = Vec::new();
    let mut at = 0;
    while at < sides.len() {
        let above = sides[at].1 > 0.0;
        let len = sides[at..].iter().take_while(|p| (p.1 > 0.0) == above).count();
        let ends = at + len == sides.len();
        if len >= enough || (ends && runs.last().is_some_and(|run| run.2 != above)) {
            match runs.last_mut() {
                Some(run) if run.2 == above => run.1 += len,
                _ => runs.push((sides[at].0, len, above)),
            }
        }
        at += len;
    }
    runs.into_iter().skip(1).collect()
}

/// How long the order two series take at `from` holds: the last x it is seen
/// at before the other is above, or `None` where it stands to the end. Level
/// values are no change.
pub(super) fn held_until(a: &[(f64, f64)], b: &[(f64, f64)], from: f64) -> Option<f64> {
    let sides = sides(a, b);
    let start = sides.iter().position(|s| s.0 == from)?;
    let above = sides[start].1 > 0.0;
    let turn = sides[start..].iter().position(|s| (s.1 > 0.0) != above)?;
    Some(sides[start + turn - 1].0)
}

/// How often two series change places at all, however briefly.
pub(super) fn changes(a: &[(f64, f64)], b: &[(f64, f64)]) -> usize {
    let sides = sides(a, b);
    sides.windows(2).filter(|w| (w[0].1 > 0.0) != (w[1].1 > 0.0)).count()
}

/// `a - b` at each x both have, where they differ.
fn sides(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let other: std::collections::HashMap<u64, f64> =
        b.iter().map(|p| (p.0.to_bits(), p.1)).collect();
    a.iter()
        .filter_map(|p| Some((p.0, p.1 - other.get(&p.0.to_bits())?)))
        .filter(|p| p.1 != 0.0)
        .collect()
}

/// Whether one value or short run stands far from all the others, a peak or a
/// low that is the one thing that happened.
pub(super) fn has_event(points: &[(f64, f64)]) -> bool {
    spike(points).is_some() || dip(points).is_some()
}

/// A peak that stands far above everything around it.
fn spike(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    if points.len() < 12 {
        return None;
    }
    let (x, top) = first_best(points, |a, b| a > b)?;
    let v = sorted(points.iter().map(|p| p.1));
    let mid = median(&v);
    // What the highest nineteen of twenty reach, and what is left above it.
    let usual = v[(v.len() - 1) * 19 / 20] - mid;
    let inside = points.first()?.0 < x && x < points.last()?.0;
    (inside && top - mid > 2.5 * usual.max(0.0) && top > mid).then_some((x, top))
}

/// A low that stands far below everything around it: the test of [`spike`]
/// turned over, or else nothing between it and the lowest twentieth of the
/// values for longer than those lie below the middle one, so that a fall to
/// near nothing counts where the usual values swing widely.
/// Or else it lies in a [`hole`].
fn dip(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    if points.len() < 12 {
        return None;
    }
    let (x, low) = first_best(points, |a, b| a < b)?;
    let v = sorted(points.iter().map(|p| p.1));
    let mid = median(&v);
    let twentieth = v.len() - 1 - (v.len() - 1) * 19 / 20;
    let usual = (mid - v[twentieth]).max(0.0);
    let alone = v[..=twentieth].windows(2).any(|w| w[1] - w[0] > usual && usual > 0.0);
    let inside = points.first()?.0 < x && x < points.last()?.0;
    (inside && low < mid && (mid - low > 2.5 * usual || alone || hole(points, low)))
        .then_some((x, low))
}

/// Whether the lowest value lies in a hole with a cliff on both sides, as an
/// outage does: a short run of values near the low (within a quarter of the
/// whole range, three values or a fiftieth of all), entered and left in one
/// step each from half the range above it or more.
fn hole(points: &[(f64, f64)], low: f64) -> bool {
    let n = points.len();
    let high = points.iter().fold(f64::NEG_INFINITY, |m, p| m.max(p.1));
    let range = high - low;
    let Some(at) = points.iter().position(|p| p.1 == low) else {
        return false;
    };
    let near = |i: usize| points[i].1 - low <= range / 4.0;
    let (mut a, mut b) = (at, at);
    while a > 0 && near(a - 1) {
        a -= 1;
    }
    while b + 1 < n && near(b + 1) {
        b += 1;
    }
    let far = |i: usize| points[i].1 - low >= range / 2.0;
    range > 0.0 && a > 0 && b + 1 < n && b - a < (n / 50).max(3) && far(a - 1) && far(b + 1)
}

/// A climb or a drop that keeps this much of the range, after its worst
/// setback, is worth marking.
const CLIMB_SHARE: f64 = 0.6;

/// The sides of the plot, as a part of its x range, where an end of a climb
/// gets no mark.
const EDGE: f64 = 20.0;

/// The ends of the largest rise or fall (the one `--stats` times), which are
/// the lowest and the highest value, when it is a slow climb or drop: it takes
/// a tenth of the points or more, keeps most of the range after its worst
/// setback (noise does not) and is not just the first value to the last.
fn climb(points: &[(f64, f64)]) -> Option<[(f64, f64); 2]> {
    let n = points.len();
    if n < SWING_POINTS {
        return None;
    }
    let size = |part: &[(f64, f64)], (i, j): (usize, usize)| (part[j].1 - part[i].1).abs();
    let found = [1.0, -1.0].map(|sign| swing(points, sign).map(|s| (sign, s)));
    let most = found
        .iter()
        .flatten()
        .fold(0.0f64, |most, &(_, s)| most.max(size(points, s)));
    // A rise and a fall as large as each other are both the largest.
    found.into_iter().flatten().find_map(|(sign, (i, j))| {
        let whole = i == 0 && j == n - 1;
        if size(points, (i, j)) < most || whole || (j - i + 1) * 10 < n {
            return None;
        }
        let part = &points[i..=j];
        let setback = swing(part, -sign).map_or(0.0, |s| size(part, s));
        (most - setback >= CLIMB_SHARE * most).then(|| [points[i], points[j]])
    })
}

/// What is worth a note that nobody asked for, if anything: two series that
/// change places once, the [`lasting`] steps of one series, a lone peak (and of one series a lone
/// low), or both ends of a slow climb or drop. The labels are true of the
/// values given. A noisy series has a step where the sentence finds one
/// ([`crate::stats::step`]).
pub fn telling(scene: &Scene) -> Vec<Mark> {
    let mark = |x, label: String| Mark {
        x,
        label: label.replace(char::is_control, " "),
        short: None,
        named: false,
        top: false,
        point: None,
        step: false,
        levels: None,
        edge: false,
    };
    if let [a, b] = scene.series {
        if let Some((x, up)) = crossing(&scene.drawn(0), &scene.drawn(1)) {
            let (over, under) = if up { (a, b) } else { (b, a) };
            let label = format!("{} passes {}, {}", over.name, under.name, (scene.x)(x));
            return vec![mark(x, label)];
        }
    }
    let lone = scene.series.len() == 1;
    if lone {
        let points = scene.drawn(0);
        let values: Vec<f64> = points.iter().map(|p| p.1).collect();
        if let Some(steps) = told(scene) {
            return steps
                .into_iter()
                .map(|(x, step)| {
                    let mark = |x, label| Mark { step: true, ..mark(x, label) };
                    let sign = if step.up { "+" } else { "−" };
                    let label = format!("{sign}{}, {}", step.size, step.when);
                    match (scene.id)(x) {
                        Some(id) => Mark {
                            short: Some(label.replace(char::is_control, " ")),
                            ..mark(x, format!("{label} · {id}"))
                        },
                        None => mark(x, label),
                    }
                })
                .collect();
        }
        let noisy = crate::stats::noisy_on(&values, values.iter().copied(), scene.log);
        let level = noisy.then(|| crate::stats::level(&values, scene.log)).flatten();
        if let Some(Level::Step(k)) = level {
            let (before, after) = level_means(&values, k);
            let x = points[k].0;
            let way = if after > before { "rises" } else { "drops" };
            let label = match level_percent(before, after) {
                Some(by) => format!("level {way} {by}, {}", (scene.x)(x)),
                None => format!(
                    "level {way} from about {} to {}, {}",
                    (scene.value)(before),
                    scene.text(after),
                    (scene.x)(x)
                ),
            };
            return vec![Mark {
                levels: Some([before, after]),
                ..mark(x, label)
            }];
        }
    }
    let peak = || {
        let peaks = |i: usize| spike(&scene.drawn(i));
        let (i, x, top) = scene.best(peaks, |p, m| p.1 > m.1)?;
        // Only the highest point of the whole chart is called its peak.
        let highest =
            scene.best(|i| first_best(&scene.drawn(i), |a, b| a > b), |p, m| p.1 > m.1)?;
        (highest.0 == i).then(|| {
            let held = times_at(&scene.drawn(i), top);
            let (label, short) = dated(&scene.lead(i, "peak"), &scene.text(top), held, &(scene.x)(x), scene.year);
            Mark {
                top: true,
                point: Some((top, false)),
                short: (held > 1).then_some(short),
                ..mark(x, label)
            }
        })
    };
    let low = lone.then(|| dip(&scene.drawn(0))).flatten().map(|(x, v)| {
        let held = times_at(&scene.drawn(0), v);
        let (label, short) = dated("low", &scene.text(v), held, &(scene.x)(x), scene.year);
        Mark {
            top: true,
            point: Some((v, true)),
            short: (held > 1).then_some(short),
            ..mark(x, label)
        }
    });
    // Where a change came back the plot marks the high, not the change.
    let points = if lone { scene.drawn(0) } else { Vec::new() };
    let came_back = lone && !scene.log && undone(&points, &steps(&points, MOST_TOLD + 1));
    let high = || {
        let (x, v) = first_best(&points, |a, b| a > b)?;
        let held = times_at(&points, v);
        let (label, short) = dated("high", &scene.text(v), held, &(scene.x)(x), scene.year);
        Some(Mark {
            top: true,
            point: Some((v, false)),
            short: (held > 1).then_some(short),
            ..mark(x, label)
        })
    };
    if came_back {
        return peak().or_else(high).into_iter().collect();
    }
    let far: Vec<Mark> = peak().into_iter().chain(low).collect();
    if !far.is_empty() {
        return far;
    }
    let Some([a, b]) = climb(&points) else {
        return Vec::new();
    };
    // A full-height leader at the side of the plot is only in the way. And
    // where one end is at a side, the other marked alone near a side is a loud
    // rule for half of a fact (a series that climbs from its start to its end):
    // it is left to the sentence too, unless it stands well inside the plot.
    let (first, last) = (points[0].0, points[points.len() - 1].0);
    let side = (last - first) / EDGE;
    let within = |x: f64, part: f64| x - first < part || last - x < part;
    // Of a value several points hold, the first is the one named. Whether it is
    // marked is as of the point the climb was found at: a tie takes no mark.
    let found = [a, b];
    let [a, b] = [a, b].map(|end| *points.iter().find(|p| p.1 == end.1).unwrap_or(&end));
    let at_side = |v: f64, x_other: f64| {
        let x = found.iter().find(|p| p.1 == v).map_or(first, |p| p.0);
        within(x, side) || (within(x_other, side) && within(x, 2.0 * side))
    };
    let mut ends = [(a, b), (b, a)];
    ends.sort_by(|a, b| a.0 .0.total_cmp(&b.0 .0));
    ends.into_iter()
        .map(|((x, v), (other_x, other))| {
            let high = v > other;
            let word = if high { "high" } else { "low" };
            let held = times_at(&points, v);
            let (label, short) = dated(word, &scene.text(v), held, &(scene.x)(x), scene.year);
            Mark {
                short: (held > 1).then_some(short),
                top: high,
                point: Some((v, !high)),
                edge: at_side(v, other_x),
                ..mark(x, label)
            }
        })
        .collect()
}

/// The plot that levels are ruled across.
pub(super) struct Plot<'a> {
    pub x: &'a XScale,
    /// The first and last x of the series.
    pub ends: (f64, f64),
    pub left: usize,
    /// The canvas row of the top rule.
    pub top: usize,
    pub rows: usize,
    /// Where the plot's marks put a value, in rows from `top`.
    pub height: &'a dyn Fn(f64) -> f64,
}

/// The canvas column, counted from the plot's left, of an x.
fn cell_of(x: &XScale, at: f64) -> usize {
    ((x.pos(at) / 2.0).max(0.0) as usize).min(x.cells - 1)
}

/// The row below the top rule and the level glyph nearest to `height` rows.
fn level_at(height: f64, rows: usize) -> (usize, char) {
    let mut best = (f64::INFINITY, 0, '─');
    for row in 0..rows {
        for (at, glyph) in LEVELS {
            let off = (row as f64 + at / ROW - height).abs();
            if off < best.0 {
                best = (off, row, glyph);
            }
        }
    }
    (best.1, best.2)
}

/// The two means of a change of level, each a rule across the columns of its
/// part; the column of the first later value is the later part's. A rule takes
/// cells that show nothing of the series: bare panel, and in colour a cell
/// filled whole by an area, which keeps its fill. A cell that holds the
/// partly filled top of an area is left as it is: the rule is broken there,
/// and no drawn value is lifted to make it whole. Call before [`draw`].
pub(super) fn draw_levels(canvas: &mut Canvas, marks: &[Mark], plot: &Plot, surface: Surface) {
    for mark in marks {
        let Some(levels) = mark.levels else {
            continue;
        };
        let split = cell_of(plot.x, mark.x);
        let parts = [
            (cell_of(plot.x, plot.ends.0), split),
            (split, cell_of(plot.x, plot.ends.1) + 1),
        ];
        for (level, (from, to)) in levels.into_iter().zip(parts) {
            let height = (plot.height)(level);
            let (row, glyph) = level_at(height, plot.rows);
            let y = plot.top + row;
            for at in plot.left + from..plot.left + to {
                if at >= canvas.width || y >= canvas.height {
                    continue;
                }
                let cell = canvas.get(at, y);
                let filled = cell.ch == '█'
                    && matches!(cell.role, Role::Paint { fg: Tone::Area, .. });
                // A cell that holds the area's partly filled top keeps it: a
                // rule drawn there would paint the cell whole and lift the value
                // it shows. The rule is broken there, never the data.
                let under = match surface {
                    Surface::Colour if filled => Tone::Area,
                    _ if free(canvas, at, y) => Tone::Panel,
                    _ => continue,
                };
                match surface {
                    // A full rule would read as a level run of the series.
                    Surface::Plain => {
                        let glyph = if glyph == '─' { '╌' } else { glyph };
                        canvas.put(at, y, glyph, Role::MarkLine, None);
                    }
                    Surface::Colour => {
                        let role = Role::Paint { fg: Tone::Mark, bg: under };
                        canvas.put(at, y, glyph, role, None);
                    }
                }
            }
        }
    }
}

/// Where one mark goes.
pub(super) struct Placed {
    /// The canvas column of its x.
    pub column: usize,
    /// The label's row among the label rows and its first column; `None` when
    /// there was no room for it.
    pub label: Option<(usize, usize)>,
}

/// Give each label a row and a column, keeping a blank between labels. The
/// plot starts at canvas column `left`.
pub(super) fn place(marks: &[Mark], x: &XScale, left: usize, width: usize) -> Vec<Placed> {
    let mut taken: [Vec<(usize, usize)>; LABEL_ROWS] = Default::default();
    marks
        .iter()
        .map(|mark| {
            // The ribbon's mapping of x to a cell.
            let cell = ((x.pos(mark.x) / 2.0).max(0.0) as usize).min(x.cells - 1);
            let column = left + cell;
            let w = str_width(&mark.label);
            let label = (w > 0 && w <= width)
                .then(|| {
                    let at = column.min(width - w);
                    let row = taken
                        .iter()
                        .position(|row| row.iter().all(|&(a, b)| at >= b + APART || at + w + APART <= a))?;
                    taken[row].push((at, at + w));
                    Some((row, at))
                })
                .flatten();
            Placed { column, label }
        })
        .collect()
}

/// [`place`], giving up the long form of as few labels as it takes to give the
/// most marks room: of the first mark left without one, else of the last that
/// still has its long form. Returns the marks as labelled.
pub(super) fn fit(marks: &[Mark], x: &XScale, left: usize, width: usize) -> (Vec<Mark>, Vec<Placed>) {
    let room = |placed: &[Placed]| placed.iter().filter(|p| p.label.is_some()).count();
    let mut tried = marks.to_vec();
    let mut best = (tried.clone(), place(&tried, x, left, width));
    loop {
        let placed = place(&tried, x, left, width);
        if room(&placed) > room(&best.1) {
            best = (tried.clone(), place(&tried, x, left, width));
        }
        let Some(out) = placed.iter().position(|p| p.label.is_none()) else {
            return best;
        };
        let long = std::iter::once(out)
            .chain((0..tried.len()).rev())
            .find(|&i| tried[i].short.is_some());
        let Some(i) = long else {
            return best;
        };
        if let Some(short) = tried[i].short.take() {
            tried[i].label = short;
        }
    }
}

/// The label rows the marks need.
pub(super) fn rows(placed: &[Placed]) -> usize {
    placed
        .iter()
        .filter_map(|p| Some(p.label?.0 + 1))
        .max()
        .unwrap_or(0)
}

/// Whether a leader may take the cell: blank, or paint with no series in it
/// (bare panel, a rule).
fn free(canvas: &Canvas, x: usize, y: usize) -> bool {
    let cell = canvas.get(x, y);
    match cell.role {
        Role::Empty => cell.ch == ' ' && !cell.continuation,
        Role::Rule | Role::ZeroRule => true,
        Role::Paint { fg, bg } => [fg, bg].iter().all(|t| {
            matches!(t, Tone::Panel | Tone::Rule | Tone::ZeroRule)
        }),
        _ => false,
    }
}

/// Whether the cell is part of a series' paint or ink.
fn of_series(canvas: &Canvas, x: usize, y: usize) -> bool {
    match canvas.get(x, y).role {
        Role::Mark => true,
        Role::Paint { fg, bg } => [fg, bg]
            .iter()
            .any(|t| matches!(t, Tone::Series(_) | Tone::Quiet | Tone::Faint(_) | Tone::Dim(_) | Tone::Area)),
        _ => false,
    }
}

/// Labels from canvas row `top` down, and a leader from under each to the row
/// before `bottom`, or to the point it names. Call after the plot is drawn: a
/// leader takes only cells that hold nothing. Over an `area` it stops above the
/// top edge: going on under it would leave a notch. That of the highest point
/// stops there too. One that crosses more than a third of the plot's rows is as
/// faint as the grid. A low whose label fits under its point is told there.
pub(super) fn draw(
    canvas: &mut Canvas,
    marks: &[Mark],
    placed: &[Placed],
    plot: &Plot,
    (top, bottom): (usize, usize),
    surface: Surface,
    area: bool,
) {
    // The row of a point: its ink in the mark's column, at or beside the row
    // of its value.
    let ink = |canvas: &Canvas, mark: &Mark, column: usize| {
        let (value, low) = mark.point?;
        let row = plot.top + level_at((plot.height)(value), plot.rows).0;
        let mut near = (row.saturating_sub(1)..=row + 1)
            .filter(|&y| y < canvas.height && of_series(canvas, column, y));
        let found = if low { near.next_back() } else { near.next() };
        Some(found.unwrap_or(row))
    };
    // The cells that the lows told before this one have taken.
    let mut taken: HashSet<(usize, usize)> = HashSet::new();
    let under: Vec<Option<(usize, usize)>> = marks
        .iter()
        .zip(placed)
        .map(|(mark, place)| {
            place.label?;
            let low = mark.point.is_some_and(|p| p.1) && !area;
            let row = ink(canvas, mark, place.column).filter(|_| low)?;
            let (left, right) = (plot.left, plot.left + plot.x.cells);
            let width = str_width(&mark.label);
            let at = place.column.min(right.checked_sub(width)?).max(left);
            // A blank on each side keeps it apart.
            let span = at.saturating_sub(1).max(left)..(at + width + 1).min(right);
            let fits = row + 2 < plot.top + plot.rows
                && at + width <= right
                && free(canvas, place.column, row + 1)
                && !taken.contains(&(place.column, row + 1))
                && span.clone().all(|x| free(canvas, x, row + 2) && !taken.contains(&(x, row + 2)));
            if fits {
                taken.insert((place.column, row + 1));
                taken.extend((at..at + width).map(|x| (x, row + 2)));
            }
            fits.then_some((row, at))
        })
        .collect();
    for ((mark, place), under) in marks.iter().zip(placed).zip(&under) {
        match (under, place.label) {
            (Some((row, at)), _) => {
                leader(canvas, place.column, row + 1, surface, false);
                canvas.text(*at, row + 2, &mark.label, Role::MarkLabel, None);
            }
            (None, Some((row, at))) => canvas.text(at, top + row, &mark.label, Role::MarkLabel, None),
            (None, None) => {}
        }
    }
    for ((mark, place), under) in marks.iter().zip(placed).zip(&under) {
        let Some((row, _)) = place.label.filter(|_| under.is_none()) else {
            continue;
        };
        let end = ink(canvas, mark, place.column).map_or(bottom, |point| point.min(bottom));
        let mut cells = Vec::new();
        for y in top + row + 1..end {
            if (area || mark.top) && of_series(canvas, place.column, y) {
                break;
            }
            // The run of a step may stand a column to either side of its x.
            let beside = |x: usize| x < canvas.width && of_series(canvas, x, y);
            if mark.step && (place.column.saturating_sub(1)..=place.column + 1).any(beside) {
                break;
            }
            if free(canvas, place.column, y) {
                cells.push(y);
            }
        }
        let crossed = cells.iter().filter(|&&y| y >= plot.top).count();
        let long = crossed * 3 > plot.rows;
        for y in cells {
            leader(canvas, place.column, y, surface, long);
        }
    }
}

/// One cell of a leader; `faint` for a long one.
fn leader(canvas: &mut Canvas, x: usize, y: usize, surface: Surface, faint: bool) {
    // On paint the leader keeps the cell's background. On the panel it is as
    // quiet as the axis, so that it does not read as data; on a fill it has to
    // stand out.
    let (glyph, role) = match (surface, canvas.get(x, y).role) {
        (Surface::Plain, _) => ('┊', Role::MarkLine),
        (Surface::Colour, Role::Paint { bg, .. }) => {
            let quiet = if faint { Tone::Rule } else { Tone::Text };
            let fg = if bg == Tone::Panel { quiet } else { Tone::Mark };
            ('│', Role::Paint { fg, bg })
        }
        (Surface::Colour, _) if faint => ('│', Role::Paint { fg: Tone::Rule, bg: Tone::Ground }),
        (Surface::Colour, _) => ('│', Role::MarkLine),
    };
    canvas.put(x, y, glyph, role, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    type Points = Vec<(f64, Option<f64>)>;

    fn points(values: &[f64]) -> Points {
        values.iter().enumerate().map(|(i, &v)| (i as f64, Some(v))).collect()
    }

    fn with<T>(series: &[(&str, Points)], word: Option<&str>, run: impl Fn(&Scene) -> T) -> T {
        let named: Vec<Named> = series
            .iter()
            .map(|(name, points)| Named { name, points })
            .collect();
        run(&Scene {
            year: false,
            series: &named,
            word,
            value: &|v| format!("{v}"),
            x: &|x| format!("day {x}"),
            day: &|x| format!("day {x}"),
            id: &|_| None,
            log: false,
            percent: false,
        })
    }

    fn note(series: &[(&str, Points)]) -> Option<(f64, String)> {
        with(series, Some("ms"), |s| telling(s).into_iter().map(|m| (m.x, m.label)).next())
    }

    #[test]
    fn words_name_the_series_that_holds_them() {
        let two = [("p50", points(&[1.0, 5.0, 2.0])), ("p99", points(&[10.0, 90.0, 20.0]))];
        let label = |series: &[(&str, Points)], word: &str| {
            with(series, Some("ms"), |s| {
                let (_, (what, value), _) = s.word_mark(word).unwrap().unwrap();
                format!("{what} {value}")
            })
        };
        assert_eq!(label(&two, "max"), "p99 max 90 ms");
        assert_eq!(label(&two, "min"), "p50 min 1 ms");
        assert_eq!(label(&two, "last"), "p99 last 20 ms");
        assert_eq!(label(&two, "jump"), "p99 largest change +80 ms");
        assert_eq!(label(&two[..1], "max"), "max 5 ms");
        assert!(with(&two, None, |s| s.word_mark("3").is_none()));
    }

    #[test]
    fn a_note_only_where_something_happens() {
        let wave = |i: usize| (i as f64 * 0.7).sin();
        let calm: Vec<f64> = (0..60).map(|i| 20.0 + wave(i)).collect();
        assert_eq!(note(&[("a", points(&calm))]), None);
        let slope: Vec<f64> = (0..60).map(|i| i as f64 + wave(i)).collect();
        assert_eq!(note(&[("a", points(&slope))]), None);
        let mut peak = calm.clone();
        peak[31] = 90.0;
        assert_eq!(note(&[("a", points(&peak))]), Some((31.0, "peak 90 ms, day 31".into())));
        let two = [("a", points(&peak)), ("b", points(&vec![200.0; 60]))];
        assert_eq!(note(&two), None, "the peak is not the highest point");
        let level: Vec<f64> = (0..60).map(|i| if i < 25 { 10.0 } else { 30.0 }).collect();
        assert_eq!(
            note(&[("a", points(&level))]),
            Some((25.0, "+20 ms, day 25".into()))
        );
        let down: Vec<f64> = (0..60).map(|i| 60.0 - i as f64).collect();
        let up: Vec<f64> = (0..60).map(|i| i as f64 + 0.5).collect();
        assert_eq!(
            note(&[("old", points(&down)), ("new", points(&up))]),
            Some((30.0, "new passes old, day 30".into()))
        );
        let braid: Vec<f64> = (0..60).map(|i| 20.0 - wave(i)).collect();
        assert_eq!(note(&[("a", points(&calm)), ("b", points(&braid))]), None);
    }

    #[test]
    fn a_slow_climb_is_marked_at_both_ends() {
        let notes = |values: &[f64]| {
            let one = [("a", points(values))];
            with(&one, Some("ms"), |s| telling(s).into_iter().map(|m| m.label).collect::<Vec<_>>())
        };
        // Up from 10 on day 10 to 50 on day 50, then part of the way down.
        let hill: Vec<f64> = (0..70)
            .map(|i| match i {
                0..=9 => 20.0 - i as f64,
                10..=50 => i as f64,
                _ => 50.0 - (i - 50) as f64,
            })
            .collect();
        assert_eq!(notes(&hill), ["low 10 ms, day 10", "high 50 ms, day 50"]);
        let fallen: Vec<f64> = hill.iter().map(|v| 60.0 - v).collect();
        assert_eq!(notes(&fallen), ["high 50 ms, day 10", "low 10 ms, day 50"]);
        // First to last is said by the sentence; a short series has no facts.
        let slope: Vec<f64> = (0..60).map(f64::from).collect();
        assert!(notes(&slope).is_empty());
        assert!(notes(&hill[..19]).is_empty());
        // A climb that gives back half of itself on the way is noise.
        let mut back = hill.clone();
        back[30] = 10.0;
        assert!(notes(&back).is_empty());
    }

    #[test]
    fn a_label_gives_up_its_date_only_where_that_makes_room() {
        let mark = |x: f64, label: &str, short: Option<&str>| Mark {
            x,
            label: label.into(),
            short: short.map(String::from),
            named: short.is_none(),
            top: false,
            point: None,
            step: false,
            levels: None,
            edge: false,
        };
        let scale = XScale { min: 0.0, max: 19.0, cells: 20 };
        let labels = |marks: &[Mark], width: usize| {
            let (fitted, placed) = fit(marks, &scale, 0, width);
            let placed = placed.iter().map(|p| p.label.is_some());
            fitted.into_iter().map(|m| m.label).zip(placed).collect::<Vec<_>>()
        };
        let dated = mark(12.0, "max 90, Nov 17", Some("max 90"));
        let of = |label: &str, placed: bool| (label.to_string(), placed);
        assert_eq!(labels(std::slice::from_ref(&dated), 20), [of("max 90, Nov 17", true)]);
        // Wider than the chart.
        assert_eq!(labels(std::slice::from_ref(&dated), 10), [of("max 90", true)]);
        // Three rows taken on the left: only the short form fits beside them.
        let named = mark(0.0, "abcdef", None);
        let full = [named.clone(), named.clone(), named.clone(), dated];
        assert_eq!(labels(&full, 20)[3], of("max 90", true));
        // Where no form fits, the date is kept on the marks that have room.
        let low = |x| mark(x, "min 1, Nov 17", Some("min 1"));
        let stacked = [low(0.0), low(0.0), low(0.0), low(0.0)];
        let got = labels(&stacked, 20);
        assert_eq!(got[..3], vec![of("min 1, Nov 17", true); 3]);
        assert!(!got[3].1);
    }

    #[test]
    fn two_lows_side_by_side_do_not_share_cells() {
        let low = |x: f64, label: &str| Mark {
            x,
            label: label.into(),
            short: None,
            named: false,
            top: false,
            point: Some((3.0, true)),
            step: false,
            levels: None,
            edge: false,
        };
        let marks = [low(10.0, "6.4"), low(13.0, "6.49")];
        let scale = XScale { min: 0.0, max: 39.0, cells: 40 };
        let plot = Plot { x: &scale, ends: (0.0, 39.0), left: 0, top: 2, rows: 8, height: &|v| v };
        let placed = place(&marks, &scale, 0, 40);
        let mut canvas = Canvas::new(40, 12);
        draw(&mut canvas, &marks, &placed, &plot, (0, 10), Surface::Plain, false);
        let text = |y: usize| canvas.row(y).iter().map(|c| c.ch).collect::<String>();
        // The first under its point, the second above the plot.
        let under: Vec<String> = (plot.top..12).map(text).filter(|line| line.contains('6')).collect();
        assert!(under.len() == 1 && under[0].contains("6.4 "), "{under:?}");
        assert!(text(placed[1].label.unwrap().0).contains("6.49"));
    }

    fn series(n: usize, y: impl Fn(usize) -> f64) -> Vec<(f64, f64)> {
        (0..n).map(|i| (i as f64, y(i))).collect()
    }

    /// The one test on a proposal of levels `a` and `b` at `cut`.
    fn tried(points: &[(f64, f64)], cut: usize, a: f64, b: f64) -> Option<(f64, f64)> {
        let jump = Jump {
            before: a,
            after: b,
            wide: 0.0,
            narrow: 0.0,
        };
        sharp_step(points, 0, cut, points.len(), &jump)
            .map(|s| (points[s.last].0, points[s.first].0))
    }

    /// The series split once where two levels explain it best, when that split
    /// passes the test of a step: the first x at the new level and the levels.
    fn step(points: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
        let n = points.len();
        let at = split(&sums(points), 0, n, (n / 10).max(5))?;
        let found = sharp_step(points, 0, at, n, &jump_at(points, at)?)?;
        Some((points[found.first].0, found.before, found.after))
    }

    fn no_step(points: &[(f64, f64)]) {
        assert_eq!(step(points), None);
        assert!(steps(points, 4).is_empty());
    }

    #[test]
    fn a_true_step_passes_with_both_its_ends() {
        let p = series(200, |i| if i < 80 { 10.0 } else { 30.0 });
        assert_eq!(tried(&p, 80, 10.0, 30.0), Some((79.0, 80.0)));
        // A proposal that is off finds the boundary inside itself.
        assert_eq!(tried(&p, 100, 10.0, 30.0), Some((79.0, 80.0)));
        assert_eq!(step(&p), Some((80.0, 10.0, 30.0)));
    }

    #[test]
    fn a_ramp_is_no_step() {
        for (from, long) in [(50, 100), (90, 20)] {
            let p = series(200, |i| {
                10.0 + 20.0 * ((i as f64 - from as f64) / long as f64).clamp(0.0, 1.0)
            });
            assert_eq!(tried(&p, 100, 10.0, 30.0), None, "ramp of {long}");
            no_step(&p);
        }
    }

    #[test]
    fn a_step_with_a_little_noise_passes() {
        let p = series(200, |i| {
            let level = if i < 80 { 10.0 } else { 30.0 };
            level + (i * 7 % 5) as f64 - 2.0
        });
        assert_eq!(tried(&p, 80, 10.0, 30.0), Some((79.0, 80.0)));
        assert_eq!(step(&p).map(|s| s.0), Some(80.0));
    }

    #[test]
    fn a_spike_that_returns_is_no_step() {
        let p = series(200, |i| if (100..103).contains(&i) { 30.0 } else { 10.0 });
        assert_eq!(tried(&p, 100, 10.0, 30.0), None);
        no_step(&p);
    }

    #[test]
    fn a_staircase_gives_each_step_and_the_largest_first() {
        let p = series(400, |i| match i {
            0..=99 => 10.0,
            100..=199 => 50.0,
            200..=299 => 70.0,
            _ => 130.0,
        });
        let at = |most| steps(&p, most).iter().map(|s| s.x).collect::<Vec<_>>();
        assert_eq!(at(4), [100.0, 200.0, 300.0]);
        assert_eq!(at(2), [100.0, 300.0]);
    }
}
