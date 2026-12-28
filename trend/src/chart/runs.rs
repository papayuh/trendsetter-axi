//! What ran when: a row per name and a bar from each start to its end. CI
//! jobs, cron runs, deploys, the spans of a trace.

use std::collections::HashMap;

use super::bar::{name_of, stat};
use super::board::{Column, Key, Plan, Reach, Span, Ticks};
use super::{fold, rows, time_range, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::group_thousands;
use crate::scale::{ticks_fit, time_ticks, Grain, XScale, XTick};
use crate::theme::Tone;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    /// A column of ends, like the starts.
    End(usize),
    /// A column of lengths.
    Length(usize),
}

#[derive(Debug, Clone)]
pub struct RunSpec {
    pub name: usize,
    pub start: usize,
    pub until: Until,
    /// `passed`, `failed`: failures stand out.
    pub status: Option<usize>,
    /// Keep the file's order; else by first start.
    pub given: bool,
}

/// One run: from `start` to `end`, in milliseconds on a clock or in the unit
/// of the start column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub start: f64,
    /// `None` while it is still running.
    pub end: Option<f64>,
    /// The exact length when it came from a length column: `end - start`
    /// can lose it to the clock's own precision.
    pub len: Option<f64>,
    pub failed: bool,
}

impl Run {
    /// How long the run went, when it is known.
    pub fn span(&self) -> Option<f64> {
        self.len.or_else(|| self.end.map(|e| e - self.start))
    }
}

#[derive(Debug, Clone)]
pub struct Lane {
    pub name: String,
    pub runs: Vec<Run>,
    pub row: usize,
}

#[derive(Debug, Clone)]
pub struct RunMeta {
    pub lanes: Vec<Lane>,
    pub x: usize,
    pub reach: Reach,
}

const DEFAULT_TOP: usize = 40;

/// Milliseconds in the unit a word names.
fn unit_ms(word: &str) -> Option<f64> {
    Some(match word.trim().to_lowercase().as_str() {
        "ns" | "nanos" | "nanoseconds" => 1e-6,
        "us" | "µs" | "μs" | "micros" => 0.001,
        "ms" | "millis" | "msec" | "milliseconds" => 1.0,
        "s" | "sec" | "secs" | "second" | "seconds" => 1e3,
        "m" | "min" | "mins" | "minute" | "minutes" => 60e3,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600e3,
        "d" | "day" | "days" => 86_400e3,
        _ => return None,
    })
}

pub(super) fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_string)
        .collect()
}

const STARTS: [&str; 8] = [
    "start", "started", "begin", "began", "from", "startedat", "starttime", "createdat",
];
const ENDS: [&str; 14] = [
    "end", "ended", "finish", "finished", "stop", "stopped", "completed", "to", "until",
    "completedat", "finishedat", "updatedat", "endedat", "endtime",
];
const LENGTHS: [&str; 14] = [
    "duration", "took", "elapsed", "length", "runtime", "time", "seconds", "secs", "ms", "s", "min",
    "minutes", "us", "ns",
];
const STATUSES: [&str; 7] = ["status", "conclusion", "result", "outcome", "state", "exit", "exitcode"];

pub(super) fn is_named(table: &Table, column: usize, any: &[&str]) -> bool {
    words(&table.columns[column].name).iter().any(|w| any.contains(&w.as_str()))
}

/// Whether the column says how a run went.
pub fn is_status(table: &Table, column: usize) -> bool {
    is_named(table, column, &STATUSES) && table.columns[column].kind != Kind::Time
}

/// Which columns hold the start, the end or length, and the status: the ones
/// given, else by their names. The name column is never one of them.
pub fn columns(table: &Table, name: usize, given: &[usize]) -> Option<(usize, Until, Option<usize>)> {
    let kind = |c: usize| table.columns[c].kind;
    let find = |skip: &[usize], ok: &dyn Fn(usize) -> bool| {
        (0..table.columns.len()).find(|c| *c != name && !skip.contains(c) && ok(*c))
    };
    let numeric = |c: usize| matches!(kind(c), Kind::Time | Kind::Number);
    let start = given
        .first()
        .copied()
        .or_else(|| find(&[], &|c| numeric(c) && is_named(table, c, &STARTS)))
        .or_else(|| find(&[], &|c| kind(c) == Kind::Time))?;
    if !numeric(start) {
        return None;
    }
    let until = match given.get(1) {
        Some(&c) if !numeric(c) => return None,
        Some(&c) if kind(c) != kind(start) => (kind(c) == Kind::Number).then_some(Until::Length(c)),
        Some(&c) if kind(c) == Kind::Number && !is_named(table, c, &ENDS) && is_named(table, c, &LENGTHS) => {
            Some(Until::Length(c))
        }
        Some(&c) => Some(Until::End(c)),
        None => find(&[start], &|c| kind(c) == kind(start) && is_named(table, c, &ENDS))
            .map(Until::End)
            .or_else(|| {
                find(&[start], &|c| kind(c) == Kind::Number && is_named(table, c, &LENGTHS))
                    .map(Until::Length)
            }),
    }?;
    let (Until::End(end) | Until::Length(end)) = until;
    let status = find(&[start, end], &|c| is_status(table, c));
    Some((start, until, status))
}

/// A word for a failure, or an exit code other than 0.
pub(super) fn is_failure(status: &Value) -> bool {
    match status {
        Value::Num(code) => *code != 0.0,
        Value::Text(word) => matches!(
            word.trim().to_lowercase().as_str(),
            "failed" | "fail" | "failure" | "error" | "errored" | "timeout" | "timed_out" | "timed out"
                | "crashed" | "broken" | "startup_failure"
        ),
        _ => false,
    }
}

/// `40µs`, `850ms`, `12.4s`, `4m 12s`, `2h 05m`, `3d 4h`.
pub fn duration(ms: f64) -> String {
    let whole = |v: f64| group_thousands(&format!("{v:.0}"));
    if ms > 0.0 && ms < 0.9995 {
        if ms < 0.0009995 {
            return format!("{}ns", stat(ms * 1e6));
        }
        let us = ms * 1000.0;
        return if us < 9.95 {
            format!("{}µs", stat(us))
        } else {
            format!("{us:.0}µs")
        };
    }
    if ms < 999.5 {
        return if ms < 10.0 && ms.fract() != 0.0 {
            format!("{ms:.1}ms")
        } else {
            format!("{}ms", whole(ms))
        };
    }
    let seconds = ms / 1000.0;
    if seconds < 59.95 {
        let one = format!("{seconds:.1}");
        return format!("{}s", one.strip_suffix(".0").unwrap_or(&one));
    }
    let s = seconds.round() as u64;
    if s < 3600 {
        return format!("{}m {:02}s", s / 60, s % 60);
    }
    let m = (seconds / 60.0).round() as u64;
    if m < 48 * 60 {
        return format!("{}h {:02}m", m / 60, m % 60);
    }
    let days = seconds / 86_400.0;
    if days >= 1000.0 {
        return format!("{}d", stat(days));
    }
    let h = (seconds / 3600.0).round() as u64;
    format!("{}d {}h", h / 24, h % 24)
}

/// A round duration, exactly: `1m 30s`, `20.35s`.
fn tick_label(ms: f64) -> String {
    let trimmed = |v: f64| {
        let text = format!("{v:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let size = ms.abs();
    let sign = if ms < 0.0 { "−" } else { "" };
    if size < 1e-9 {
        return "0".to_string();
    }
    if size >= 1000.0 * 86_400e3 {
        return format!("{sign}{}", duration(size));
    }
    if size < 0.9995 {
        return format!("{sign}{}µs", trimmed(size * 1000.0));
    }
    if size < 999.9995 {
        return format!("{sign}{}ms", trimmed(size));
    }
    // To the microsecond: the steps are not finer.
    let us = (size * 1000.0).round() as u64;
    let minutes = us / 60_000_000;
    let parts = [
        (minutes / 1440, "d"),
        (minutes / 60 % 24, "h"),
        (minutes % 60, "m"),
    ];
    let mut out: Vec<String> = parts
        .iter()
        .filter(|p| p.0 > 0)
        .map(|(n, unit)| format!("{n}{unit}"))
        .collect();
    let seconds = us % 60_000_000;
    if seconds > 0 {
        out.push(format!("{}s", trimmed(seconds as f64 / 1e6)));
    }
    format!("{sign}{}", out.join(" "))
}

/// Ticks at round durations, the most whose labels fit. `ms` is what one unit
/// of the axis is.
fn elapsed_ticks(scale: &XScale, ms: f64, limit: usize) -> Vec<XTick> {
    const LADDER: [f64; 17] = [
        1e3, 2e3, 5e3, 10e3, 15e3, 30e3, 60e3, 120e3, 300e3, 600e3, 900e3, 1800e3, 3600e3, 7200e3,
        21_600e3, 43_200e3, 86_400e3,
    ];
    let small = (-3..3).flat_map(|e| [1.0, 2.0, 5.0].map(|m| m * 10f64.powi(e)));
    let large = (0..9).flat_map(|e| [2.0, 5.0, 10.0].map(|m| m * 10f64.powi(e) * 86_400e3));
    let (lo, hi) = (scale.min * ms, scale.max * ms);
    let mut last = Vec::new();
    for step in small.chain(LADDER).chain(large) {
        if (hi - lo) / step > scale.cells as f64 {
            continue;
        }
        let ticks: Vec<XTick> = ((lo / step - 1e-9).ceil() as i64..=(hi / step + 1e-9).floor() as i64)
            .map(|i| {
                XTick::plain(i as f64 * step / ms, tick_label(i as f64 * step))
            })
            .collect();
        if ticks.is_empty() {
            break;
        }
        if ticks_fit(&ticks, scale, limit) {
            return ticks;
        }
        last = ticks;
    }
    last.truncate(1);
    last
}

#[derive(Clone)]
struct Data {
    lanes: Vec<(String, Vec<Run>)>,
    /// Starts are times.
    clock: bool,
    /// What one unit of the axis is in milliseconds, when that is known.
    ms: Option<f64>,
    word: Option<String>,
    notes: Vec<String>,
    title: String,
}

fn number(v: &Value) -> Option<f64> {
    match *v {
        Value::Num(v) if v.abs() <= 1e300 => Some(v),
        Value::Time { ms, .. } => Some(ms as f64),
        _ => None,
    }
}

fn read(table: &Table, spec: &RunSpec, opts: &Options) -> Result<Data> {
    let start = &table.columns[spec.start];
    let clock = start.kind == Kind::Time;
    let of_name = |c: usize| words(&table.columns[c].name).iter().rev().find_map(|w| unit_ms(w));
    let asked = opts.unit.as_deref().and_then(unit_ms);
    // The unit of the axis: milliseconds on a clock, else that of the starts.
    let ms = if clock {
        Some(1.0)
    } else {
        asked.or_else(|| of_name(spec.start)).or(match spec.until {
            Until::Length(c) | Until::End(c) => of_name(c),
        })
    };
    // What a length has to be multiplied with to be on the axis. Beside a
    // clock a bare number is seconds.
    let scale = match (spec.until, clock) {
        (Until::End(_), _) => 1.0,
        (Until::Length(c), true) => of_name(c).or(asked).unwrap_or(1000.0),
        (Until::Length(c), false) => match (of_name(c), ms) {
            (Some(a), Some(b)) => a / b,
            _ => 1.0,
        },
    };
    let mut lanes: Vec<(String, Vec<Run>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let (mut lost, mut backward) = (0, 0);
    for row in 0..table.row_count {
        let Some(from) = number(&start.values[row]) else {
            lost += 1;
            continue;
        };
        let end = match spec.until {
            Until::End(c) => number(&table.columns[c].values[row]),
            Until::Length(c) => number(&table.columns[c].values[row]).map(|d| from + d * scale),
        };
        let len = match spec.until {
            Until::Length(c) => number(&table.columns[c].values[row]).map(|d| d * scale),
            Until::End(_) => None,
        };
        if end.is_some_and(|e| e < from) {
            backward += 1;
            continue;
        }
        let failed = spec
            .status
            .is_some_and(|c| is_failure(&table.columns[c].values[row]));
        let name = name_of(&table.columns[spec.name], row);
        let i = *index.entry(name.clone()).or_insert_with(|| {
            lanes.push((name, Vec::new()));
            lanes.len() - 1
        });
        lanes[i].1.push(Run { start: from, end, len, failed });
    }
    if lanes.is_empty() {
        if backward > 0 {
            let verb = if backward == 1 { "ends before it starts" } else { "end before they start" };
            return Err(Error::new(format!(
                "every row's end is before its start: {backward} rows {verb}"
            ))
            .hint("check the -y START,END order"));
        }
        return Err(Error::new(format!("column '{}' has no starts to plot", start.name))
            .hint("pass the columns with -y START,END"));
    }
    let mut notes = Vec::new();
    if lost > 0 {
        notes.push(format!("{lost} without a start left out"));
    }
    if backward > 0 {
        let verb = if backward == 1 { "ends before it starts" } else { "end before they start" };
        notes.push(format!("{backward} {verb}: left out"));
    }
    notes.extend(table.notes.iter().cloned());
    Ok(Data {
        lanes,
        clock,
        ms,
        word: opts.unit.clone().filter(|u| !u.is_empty() && ms.is_none()),
        notes,
        title: format!("Timeline by {}", table.columns[spec.name].name),
    })
}

impl Data {
    fn runs(&self) -> impl Iterator<Item = &Run> {
        self.lanes.iter().flat_map(|l| &l.1)
    }

    /// A length on the axis, written as people say it.
    fn length(&self, v: f64) -> String {
        match (self.ms, &self.word) {
            (Some(ms), _) => duration(v * ms),
            (None, Some(word)) => format!("{} {word}", stat(v)),
            (None, None) => stat(v),
        }
    }

    /// The most runs under way at one moment.
    fn at_once(&self, until: f64) -> usize {
        let mut turns: Vec<(f64, i32)> = Vec::new();
        for run in self.runs() {
            let end = run.end.unwrap_or(until);
            if end > run.start {
                turns.extend([(run.start, 1), (end, -1)]);
            }
        }
        // One that ends where another starts does not overlap it.
        turns.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (mut now, mut most) = (0, 0);
        for (_, d) in turns {
            now += d;
            most = most.max(now);
        }
        most as usize
    }

    fn sentence(&self, reach: (f64, f64)) -> String {
        let clean = |s: &str| s.replace(char::is_control, " ");
        let total = self.runs().count();
        let mut lengths: Vec<(&str, f64)> = self
            .lanes
            .iter()
            .flat_map(|(name, runs)| runs.iter().map(move |r| (name, r)))
            .filter_map(|(name, r)| Some((name.as_str(), r.span()?)))
            .filter(|l| l.1 > 0.0)
            .collect();
        // Stable: of equal ones the first keeps its place.
        lengths.sort_by(|a, b| b.1.total_cmp(&a.1));
        let whole = reach.1 - reach.0;
        // A span over all the others is the whole, not the longest part.
        let root = lengths.first().is_some_and(|l| l.1 >= whole && total > 1);
        let longest = lengths.get(usize::from(root)).copied();

        let mut parts = Vec::new();
        let failed: Vec<&str> = self
            .lanes
            .iter()
            .filter(|l| l.1.iter().any(|r| r.failed))
            .map(|l| l.0.as_str())
            .collect();
        let count = self.runs().filter(|r| r.failed).count();
        let mut said = false;
        match (&failed[..], longest) {
            ([], _) => {}
            ([one], Some((name, d))) if *one == name && total > 1 => {
                let d = self.length(d);
                parts.push(format!("{count} of {total} failed: {}, also the longest at {d}", clean(one)));
                said = true;
            }
            ([one], _) => parts.push(format!("{count} of {total} failed: {}", clean(one))),
            _ => parts.push(format!("{count} of {total} failed")),
        }
        if let Some((name, d)) = longest.filter(|_| !said) {
            let longest = if total > 1 { " longest," } else { "" };
            parts.push(format!("{} took{longest} {}", clean(name), self.length(d)));
        }
        if total > 1 {
            let how = match self.at_once(reach.1) {
                0 | 1 => "one at a time".to_string(),
                n => format!("up to {n} at once"),
            };
            let whole = self.length(whole);
            parts.push(match lengths.first().filter(|_| root) {
                Some((name, _)) => format!("{} took {whole}, {how}", clean(name)),
                None => format!("{whole} from first to last, {how}"),
            });
        }
        parts.join("; ")
    }
}

pub fn render(table: &Table, spec: &RunSpec, opts: &Options) -> Result<(Frame, RunMeta)> {
    let inner = opts.content();
    let data = read(table, spec, &inner)?;
    let (mut frame, mut meta) = draw(data.clone(), spec, &inner);
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(data, spec, &inner.without_summary());
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    for lane in &mut meta.lanes {
        lane.row += by;
    }
    Ok((frame, meta))
}

/// The cells and glyphs of a bar from `a` to `b`, in cells from the panel's
/// edge: a half cell at the start, eighths at the end, never nothing.
pub fn bar_cells(a: f64, b: f64, cells: usize) -> Vec<(usize, char)> {
    let last = cells.saturating_sub(1);
    // To the nearest half and eighth.
    let from = (a * 2.0).round() / 2.0;
    let to = ((b * 8.0).round() / 8.0).max(from);
    let first = (from as usize).min(last);
    let half = from.fract() >= 0.5;
    let end = to.min(cells as f64);
    if end <= (first + 1) as f64 {
        let ch = if half {
            '▐'
        } else {
            super::across((((end - first as f64) * 8.0).round() as usize).max(1))
        };
        return vec![(first, ch)];
    }
    let mut out = vec![(first, if half { '▐' } else { '█' })];
    for cell in first + 1..(end.ceil() as usize).min(cells) {
        out.push((cell, super::across(((end - cell as f64) * 8.0).round() as usize)));
    }
    out
}

fn draw(data: Data, spec: &RunSpec, opts: &Options) -> (Frame, RunMeta) {
    draw_with(data, spec, opts, false)
}

/// `told`: the notes already say that gaps are lost.
fn draw_with(mut data: Data, spec: &RunSpec, opts: &Options, told: bool) -> (Frame, RunMeta) {
    for lane in &mut data.lanes {
        lane.1.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    if !spec.given {
        data.lanes.sort_by(|a, b| a.1[0].start.total_cmp(&b.1[0].start));
    }
    let reach = data.runs().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| {
        (a.min(r.start), b.max(r.end.unwrap_or(r.start)))
    });
    let summary = opts.summary_lines(|| data.sentence(reach));
    let total = data.lanes.len();
    let fits = opts.height.map_or(usize::MAX, |h| h.saturating_sub(8 + summary.len()));
    let shown = opts.top.unwrap_or(DEFAULT_TOP).min(fits).max(1).min(total);
    let mut notes = data.notes.clone();
    let names: Vec<&str> = data.lanes.iter().map(|r| r.0.as_str()).collect();
    notes.extend(fold::rows(&names, shown, "rows", &notes, opts));
    let open = data.runs().filter(|r| r.end.is_none()).count();
    if open > 0 {
        notes.push(format!("{open} without an end: drawn as a line to the right edge"));
    }
    let lanes = &data.lanes[..shown];

    let grain = {
        let times = data.runs().flat_map(|r| [Some(r.start), r.end]).flatten();
        Grain::of(times.map(|t| t as i64), &opts.zone)
    };
    let mut subtitle = Vec::new();
    if data.clock {
        subtitle.push(time_range(reach.0 as i64, reach.1 as i64, grain, &opts.zone));
    }
    subtitle.extend(data.word.clone());

    let took = |runs: &[Run]| -> String {
        let known: Vec<f64> = runs.iter().filter_map(|r| r.span()).collect();
        if known.is_empty() {
            "–".to_string()
        } else {
            data.length(known.iter().sum())
        }
    };
    let column = |head: &str, cells, role, rank| Column {
        head: head.to_string(),
        cells,
        role,
        rank,
        series: Vec::new(),
    };
    let many = lanes.iter().any(|l| l.1.len() > 1);
    let failures = data.runs().any(|r| r.failed);
    let mut columns = Vec::new();
    if many {
        let counts = lanes.iter().map(|l| l.1.len().to_string()).collect();
        columns.push(column("runs", counts, Role::Subtitle, 1));
    }
    if many && failures {
        let counts = |l: &(String, Vec<Run>)| match l.1.iter().filter(|r| r.failed).count() {
            0 => String::new(),
            n => n.to_string(),
        };
        columns.push(column("failed", lanes.iter().map(counts).collect(), Role::Empty, 2));
    }
    let head = if many { "in all" } else { "took" };
    columns.push(column(head, lanes.iter().map(|l| took(&l.1)).collect(), Role::Empty, 9));

    let key = |tone, text: &str| Key {
        glyph: '■',
        tone,
        text: text.to_string(),
    };
    let colour = opts.surface == Surface::Colour;
    // Beside failures the others step back into another hue.
    let (ran, broke) = match (failures, opts.theme.light()) {
        (false, _) => (Tone::Area, Tone::Area),
        (true, false) => (Tone::Series(1), Tone::Series(0)),
        (true, true) => (Tone::Series(2), Tone::Series(1)),
    };
    let keys = match (failures, colour) {
        (true, true) => vec![key(ran, "ran"), key(broke, "failed")],
        // Without colour a failure is another glyph.
        (true, false) => vec![
            Key { glyph: '█', tone: Tone::Area, text: "ran".into() },
            Key { glyph: '░', tone: Tone::Area, text: "failed".into() },
        ],
        _ => Vec::new(),
    };
    let zone = opts.zone.clone();
    let clock = |scale: &XScale, limit: usize| -> Vec<XTick> { time_ticks(scale, grain, &zone, limit) };
    let since = |scale: &XScale, limit: usize| elapsed_ticks(scale, data.ms.unwrap_or(1.0), limit);
    let ticks: Option<Ticks> = match (data.clock, data.ms) {
        (true, _) => Some(&clock),
        (false, Some(_)) => Some(&since),
        _ => None,
    };
    let plan = Plan {
        title: opts.title.clone().unwrap_or(data.title.clone()),
        subtitle,
        summary,
        notes,
        names: lanes.iter().map(|l| l.0.clone()).collect(),
        columns,
        key: keys,
        span: Span {
            lo: reach.0,
            hi: if reach.1 > reach.0 { reach.1 } else { reach.0 + 1.0 },
            log: false,
        },
        unit: None,
        ticks,
        fit: None,
        width: opts.width,
        wrap: false,
    };
    let mut board = plan.lay_out(opts);
    let cells = board.reach.scale.cells;
    let at = |v: f64| (v - reach.0) / (reach.1 - reach.0).max(f64::MIN_POSITIVE) * cells as f64;
    let mut merged = false;
    for (i, lane) in lanes.iter().enumerate() {
        let row = board.rows[i];
        let mut end = f64::NEG_INFINITY;
        for run in &lane.1 {
            merged |= run.start > end && end.is_finite() && at(run.start) as usize == at(end) as usize;
            end = end.max(run.end.unwrap_or(reach.1));
        }
        // Failures last: they stay visible among runs in the same cell.
        let (good, bad): (Vec<&Run>, Vec<&Run>) = lane.1.iter().partition(|r| !r.failed);
        let mut taken = vec![false; cells];
        for run in good.into_iter().chain(bad) {
            let tone = if run.failed { broke } else { ran };
            let marks = match run.end {
                Some(end) => bar_cells(at(run.start), at(end), cells),
                None => {
                    let first = (at(run.start) as usize).min(cells - 1);
                    (first..cells).map(|c| (c, if c == first { '▌' } else { '─' })).collect()
                }
            };
            for (cell, ch) in marks {
                // Two runs in one cell fill it: the gap is finer than a cell.
                let ch = if taken[cell] { '█' } else { ch };
                taken[cell] = true;
                let ch = if run.failed && !colour { '░' } else { ch };
                board.put(cell, row, ch, tone);
            }
        }
    }
    if merged && !told {
        // Notes have their rows from the start, so draw it again with this one.
        let cell = data.length((reach.1 - reach.0) / cells as f64);
        data.notes.insert(0, format!("one column is {cell}: shorter gaps do not show"));
        return draw_with(data, spec, opts, true);
    }
    let stats = if opts.stats {
        let show = |v: f64| {
            if data.clock {
                time_range(v as i64, v as i64, Grain::Fine, &opts.zone)
            } else {
                crate::num::full_grouped(v)
            }
        };
        data.lanes
            .iter()
            .flat_map(|(name, runs)| {
                runs.iter().map(move |r| (name, r))
            })
            .take(200)
            .map(|(name, r)| {
                let took = r.span().map_or("running".to_string(), |d| data.length(d));
                let failed = if r.failed { " failed" } else { "" };
                format!("{name}: start={} took={took}{failed}", show(r.start))
            })
            .collect()
    } else {
        Vec::new()
    };
    let meta = RunMeta {
        lanes: lanes
            .iter()
            .enumerate()
            .map(|(i, l)| Lane {
                name: board.names.shown(i),
                runs: l.1.clone(),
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
    fn durations() {
        for (ms, want) in [
            (0.0, "0ms"),
            (0.04, "40µs"),
            (0.0025, "2.5µs"),
            (2.5, "2.5ms"),
            (850.0, "850ms"),
            (999.7, "1s"),
            (12_400.0, "12.4s"),
            (59_970.0, "1m 00s"),
            (252_000.0, "4m 12s"),
            (3_599_800.0, "1h 00m"),
            (7_500_000.0, "2h 05m"),
            (273_600_000.0, "3d 4h"),
        ] {
            assert_eq!(duration(ms), want);
        }
    }

    #[test]
    fn ticks_say_exactly_where_they_are() {
        for (ms, want) in [
            (0.0, "0"),
            (0.05, "50µs"),
            (2.5, "2.5ms"),
            (20_350.0, "20.35s"),
            (90_000.0, "1m 30s"),
            (65_200.0, "1m 5.2s"),
            (7_200_000.0, "2h"),
            (129_600_000.0, "1d 12h"),
        ] {
            assert_eq!(tick_label(ms), want);
        }
    }

    #[test]
    fn a_bar_is_never_nothing_and_never_past_the_edge() {
        for a in 0..80 {
            for b in a..=80 {
                let (a, b) = (f64::from(a) / 8.0, f64::from(b) / 8.0);
                let got = bar_cells(a, b, 10);
                assert!(!got.is_empty() && got.iter().all(|c| c.0 < 10), "{a} {b} {got:?}");
                assert!(got.windows(2).all(|w| w[1].0 == w[0].0 + 1), "{a} {b} {got:?}");
                assert!((got[0].0 as f64 - a).abs() <= 1.0, "{a} {b} {got:?}");
                let end = got.last().unwrap().0 as f64 + 1.0;
                assert!(end + 1e-9 >= b.min(10.0) - 0.07 && end - b <= 1.3, "{a} {b} {got:?}");
            }
        }
    }
}
