//! Passed and failed, run after run: a row per test or job and a block per
//! run. What is broken now, since when, and what only fails on and off.

use std::collections::{HashMap, HashSet};

use super::bar::{name_of, stat};
use super::board::{Column, Key, Plan, Span};
use super::{fold, rows, runs, time_range, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::scale::{month_day, ticks_fit, Grain, XScale, XTick};
use crate::theme::Tone;
use crate::time::DateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    /// Skipped, cancelled, still running.
    Other,
}

#[derive(Debug, Clone)]
pub struct CheckSpec {
    /// `None`: every row is a run of the same thing.
    pub name: Option<usize>,
    pub run: usize,
    pub outcome: usize,
    pub given: bool,
}

#[derive(Debug, Clone)]
pub struct CheckRow {
    pub name: String,
    /// One per run drawn.
    pub outcomes: Vec<Option<Outcome>>,
    pub row: usize,
}

#[derive(Debug, Clone)]
pub struct CheckMeta {
    pub rows: Vec<CheckRow>,
    pub x: usize,
    /// Cells per run.
    pub step: usize,
}

const DEFAULT_TOP: usize = 40;
/// With more rows than this, those that never failed are left out.
const MANY: usize = 12;
/// Turns between passed and failed from which a test counts as unsteady.
const UNSTEADY: usize = 4;
const RUNS: [&str; 13] = [
    "build", "run", "commit", "sha", "date", "day", "time", "version", "pr", "number", "started",
    "startedat", "createdat",
];
/// Headers of a column that is true for a pass, and of one true for a failure.
const PASSING: [&str; 6] = ["passed", "pass", "ok", "success", "succeeded", "green"];
const FAILING: [&str; 6] = ["failed", "fail", "failure", "failures", "errors", "broken"];

fn outcome(value: &Value, header: &str) -> Option<Outcome> {
    let is = |yes: bool| if yes { Outcome::Passed } else { Outcome::Failed };
    let headed = |any: &[&str]| runs::words(header).iter().any(|w| any.contains(&w.as_str()));
    Some(match value {
        Value::Null => return None,
        Value::Num(v) if headed(&PASSING) => is(*v != 0.0),
        // An exit code or a count of failures.
        Value::Num(v) => is(*v == 0.0),
        Value::Text(text) => match text.trim().to_lowercase().as_str() {
            "true" | "yes" => is(!headed(&FAILING)),
            "false" | "no" => is(headed(&FAILING)),
            "passed" | "pass" | "ok" | "success" | "successful" | "succeeded" | "green" | "✓" => Outcome::Passed,
            _ if runs::is_failure(value) => Outcome::Failed,
            "red" | "✗" => Outcome::Failed,
            _ => Outcome::Other,
        },
        Value::Time { .. } => return None,
    })
}

/// The columns of names, runs and outcomes: those given, else by their names
/// and values.
pub fn columns(table: &Table, x: Option<usize>, given: &[usize]) -> Option<(Option<usize>, usize, usize)> {
    let all = || 0..table.columns.len();
    let kind = |c: usize| table.columns[c].kind;
    let headed = |c: usize, any: &[&str]| runs::is_named(table, c, any);
    let verdict = |c: usize| {
        runs::is_status(table, c)
            || (kind(c) != Kind::Time && (headed(c, &PASSING) || headed(c, &FAILING)))
    };
    let result = given
        .get(1)
        .copied()
        .or_else(|| all().find(|c| Some(*c) != x && !given.contains(c) && verdict(*c)))?;
    let run = given.first().copied().or_else(|| {
        let free = |c: &usize| Some(*c) != x && *c != result;
        all()
            .find(|c| free(c) && headed(*c, &RUNS))
            .or_else(|| all().find(|c| free(c) && kind(*c) == Kind::Time))
            .or_else(|| all().find(|c| free(c) && kind(*c) == Kind::Number))
    })?;
    let name = x.or_else(|| {
        all().find(|&c| c != run && c != result && kind(c) == Kind::Text && !headed(c, &RUNS) && !verdict(c))
    });
    (run != result).then_some((name, run, result))
}

#[derive(Clone)]
struct Data {
    /// What the runs are called, oldest first.
    runs: Vec<String>,
    /// The same for a sentence: `build 412`.
    last: String,
    /// `in build 412`, `on Dec 9`.
    during: String,
    range: String,
    rows: Vec<(String, Vec<Option<Outcome>>)>,
    /// The rows have names of their own.
    named: bool,
    notes: Vec<String>,
    title: String,
}

/// Orders runs: by time or number, else as they come.
fn place(value: &Value) -> Option<f64> {
    match *value {
        Value::Num(v) => Some(v),
        Value::Time { ms, .. } => Some(ms as f64),
        _ => None,
    }
}

/// One row of the table.
struct Found {
    name: String,
    run: String,
    at: Option<f64>,
    outcome: Outcome,
}

fn read(table: &Table, spec: &CheckSpec, opts: &Options) -> Result<Data> {
    let run = &table.columns[spec.run];
    let result = &table.columns[spec.outcome];
    // Names of runs with no order in them take that of a time column.
    let clock = match run.kind {
        Kind::Text => table.columns.iter().find(|c| c.kind == Kind::Time),
        _ => Some(run),
    };
    let mut notes = Vec::new();
    let mut found: Vec<Found> = Vec::new();
    let mut lost = 0;
    for row in 0..table.row_count {
        let name = spec
            .name
            .map_or_else(|| result.name.clone(), |c| name_of(&table.columns[c], row));
        match (run.label(row), outcome(&result.values[row], &result.name)) {
            (Some(label), Some(outcome)) => {
                let at = clock.and_then(|c| place(&c.values[row]));
                let run = match run.values[row] {
                    Value::Time { ms, .. } => ms.to_string(),
                    _ => label,
                };
                found.push(Found { name, run, at, outcome });
            }
            _ => lost += 1,
        }
    }
    if found.is_empty() {
        return Err(Error::new(format!("column '{}' has no results to plot", result.name))
            .hint("pass the columns with -y RUN,STATUS"));
    }
    if lost > 0 {
        notes.push(format!("{lost} without a run or a result left out"));
    }

    // Results with a time each, not one per run, are put together by day.
    let count = |of: &dyn Fn(&Found) -> String| found.iter().map(of).collect::<HashSet<_>>().len();
    let is_time = run.kind == Kind::Time;
    let filled = found.len() as f64 / (count(&|f| f.name.clone()) * count(&|f| f.run.clone())) as f64;
    let day = |ms: f64| (opts.zone.wall_ms(ms as i64)).div_euclid(86_400_000);
    let days = count(&|f| f.at.map_or(0, day).to_string());
    let daily = is_time && filled < 0.34 && days >= 3;
    if daily {
        for f in &mut found {
            f.run = f.at.map_or(0, day).to_string();
        }
        notes.push("by day: one failure makes it a failed day".to_string());
    }

    let mut order: Vec<(String, Option<f64>)> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for Found { run: label, at, .. } in &found {
        let i = *seen.entry(label.clone()).or_insert_with(|| {
            order.push((label.clone(), *at));
            order.len() - 1
        });
        if at.is_some_and(|a| order[i].1.is_none_or(|b| a < b)) {
            order[i].1 = *at;
        }
    }
    if order.iter().all(|o| o.1.is_some()) {
        order.sort_by(|a, b| a.1.unwrap_or(0.0).total_cmp(&b.1.unwrap_or(0.0)));
    }
    let index: HashMap<&str, usize> = order.iter().enumerate().map(|(i, o)| (o.0.as_str(), i)).collect();
    let mut rows: Vec<(String, Vec<Option<Outcome>>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut again = 0;
    if clock.is_some() {
        found.sort_by(|a, b| a.at.unwrap_or(0.0).total_cmp(&b.at.unwrap_or(0.0)));
    }
    for Found { name, run: label, outcome: o, .. } in &found {
        let i = *at.entry(name.clone()).or_insert_with(|| {
            rows.push((name.clone(), vec![None; order.len()]));
            rows.len() - 1
        });
        let cell = &mut rows[i].1[index[label.as_str()]];
        if cell.is_some() && !daily {
            again += 1;
        }
        let keep = daily && *cell == Some(Outcome::Failed);
        if !keep {
            *cell = Some(*o);
        }
    }
    if again > 0 {
        let s = if again == 1 { "" } else { "s" };
        notes.push(format!("{again} repeat{s} within a run: the last result counts"));
    }
    notes.extend(table.notes.iter().cloned());

    let grain = Grain::of(order.iter().filter_map(|o| Some(o.1? as i64)), &opts.zone);
    let short = |ms: f64| {
        let d = DateTime::from_ms(opts.zone.wall_ms(ms as i64));
        match (daily, grain) {
            (false, Grain::Fine | Grain::Minute | Grain::Hour) => {
                format!("{} {:02}:{:02}", month_day(&d), d.hour, d.minute)
            }
            _ => month_day(&d),
        }
    };
    let names: Vec<String> = order
        .iter()
        .map(|(label, at)| match at {
            Some(ms) if is_time => short(*ms),
            _ => label.replace(char::is_control, " "),
        })
        .collect();
    let (first, last) = (order[0].1, order[order.len() - 1].1);
    let range = match (first, last) {
        (Some(a), Some(b)) if is_time => {
            let grain = if daily { Grain::Day } else { grain };
            time_range(a as i64, b as i64, grain, &opts.zone)
        }
        _ if names.len() == 1 => format!("{} {}", run.name, names[0]),
        _ => format!("{} {} – {}", run.name, names[0], names[names.len() - 1]),
    };
    let end = &names[names.len() - 1];
    Ok(Data {
        during: if is_time { format!("on {end}") } else { format!("in {} {end}", run.name) },
        last: if is_time { end.clone() } else { format!("{} {end}", run.name) },
        runs: names,
        range,
        title: match spec.name {
            Some(c) => format!("{} by {}", result.name, table.columns[c].name),
            None => format!("{} by {}", result.name, run.name),
        },
        rows,
        named: spec.name.is_some(),
        notes,
    })
}

/// What a row's results come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tally {
    runs: usize,
    failed: usize,
    /// Failures in a row up to the last run.
    streak: usize,
    turns: usize,
}

fn tally(outcomes: &[Option<Outcome>]) -> Tally {
    let known: Vec<Outcome> = outcomes
        .iter()
        .flatten()
        .copied()
        .filter(|o| *o != Outcome::Other)
        .collect();
    let ends_failed = outcomes.last() == Some(&Some(Outcome::Failed));
    let streak = known.iter().rev().take_while(|o| **o == Outcome::Failed).count();
    Tally {
        runs: known.len(),
        failed: known.iter().filter(|o| **o == Outcome::Failed).count(),
        streak: if ends_failed { streak } else { 0 },
        turns: known.windows(2).filter(|w| w[0] != w[1]).count(),
    }
}

fn runs_of(n: usize) -> String {
    if n == 1 { "1 run".to_string() } else { format!("{n} runs") }
}

impl Data {
    fn sentence(&self) -> String {
        let clean = |s: &str| s.replace(char::is_control, " ");
        let all: Vec<(&str, Tally)> = self.rows.iter().map(|r| (r.0.as_str(), tally(&r.1))).collect();
        if !self.named {
            let t = all[0].1;
            let now = match (self.rows[0].1.last(), t.streak) {
                (_, 1) => format!("{} failed", self.last),
                (_, n) if n > 1 => format!("the last {n} failed"),
                (Some(Some(Outcome::Passed)), _) => format!("{} passed", self.last),
                _ => format!("{} has no result", self.last),
            };
            return format!("{now}; {} of {} failed", t.failed, runs_of(t.runs));
        }
        let ran = self
            .rows
            .iter()
            .filter(|r| matches!(r.1.last(), Some(Some(Outcome::Passed | Outcome::Failed))))
            .count();
        let mut broken: Vec<&(&str, Tally)> = all.iter().filter(|r| r.1.streak > 0).collect();
        broken.sort_by_key(|r| std::cmp::Reverse(r.1.streak));
        let mut parts = Vec::new();
        parts.push(match (&broken[..], ran) {
            (_, 0) => format!("no result {}", self.during),
            ([], 1) => format!("{} passed", self.last),
            ([], n) => format!("all {n} passed {}", self.during),
            ([one], n) => {
                let since = match one.1.streak {
                    1 => String::new(),
                    k => format!(", {k} runs in a row"),
                };
                format!("1 of {n} failed {}: {}{since}", self.during, clean(one.0))
            }
            ([one, ..], n) => {
                let lead = match one.1.streak {
                    1 => String::new(),
                    k => format!(", {} for {k} runs", clean(one.0)),
                };
                format!("{} of {n} failed {}{lead}", broken.len(), self.during)
            }
        });
        // One that comes and goes is another kind of trouble than a broken one.
        let unsteady = all
            .iter()
            .filter(|r| r.1.turns >= UNSTEADY)
            .max_by_key(|r| (r.1.turns, r.1.failed));
        if let Some((name, t)) = unsteady {
            parts.push(format!(
                "{} fails on and off, {} of {}",
                clean(name),
                t.failed,
                runs_of(t.runs)
            ));
        } else if broken.is_empty() {
            // Of equally often failed ones the first.
            let most = all.iter().rev().max_by_key(|r| r.1.failed).filter(|r| r.1.failed > 0);
            if let Some((name, t)) = most {
                parts.push(format!("{} failed most, {} of {}", clean(name), t.failed, runs_of(t.runs)));
            }
        }
        parts.join("; ")
    }
}

pub fn render(table: &Table, spec: &CheckSpec, opts: &Options) -> Result<(Frame, CheckMeta)> {
    let inner = opts.content();
    let data = read(table, spec, &inner)?;
    let (mut frame, mut meta) = draw(data.clone(), spec, &inner, None);
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(data, spec, &inner.without_summary(), None);
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    for row in &mut meta.rows {
        row.row += by;
    }
    Ok((frame, meta))
}

/// `drawn`: how many runs have room, once that is known to be not all.
fn draw(mut data: Data, spec: &CheckSpec, opts: &Options, drawn: Option<usize>) -> (Frame, CheckMeta) {
    let whole = data.clone();
    let summary = opts.summary_lines(|| data.sentence());
    if !spec.given {
        data.rows.sort_by_key(|r| {
            let t = tally(&r.1);
            std::cmp::Reverse((t.failed, t.streak))
        });
    }
    let total = data.rows.len();
    let failing = data.rows.iter().filter(|r| tally(&r.1).failed > 0).count();
    if total > MANY && failing > 0 && failing < total && opts.top.is_none() {
        data.rows.retain(|r| tally(&r.1).failed > 0);
        data.notes.push(format!("{} that never failed not shown", total - failing));
    }
    let left = data.rows.len();
    let fits = opts.height.map_or(usize::MAX, |h| h.saturating_sub(8 + summary.len()));
    let shown = opts.top.unwrap_or(DEFAULT_TOP).min(fits).max(1).min(left);
    let names: Vec<&str> = data.rows.iter().map(|r| r.0.as_str()).collect();
    let cut = fold::rows(&names, shown, "rows", &data.notes, opts);
    data.notes.extend(cut);
    let n = data.runs.len();
    if let Some(drawn) = drawn {
        data.notes.push(format!("the last {drawn} of {n} runs drawn, all of them counted"));
    }
    let rows_shown = &data.rows[..shown];
    let tallies: Vec<Tally> = rows_shown.iter().map(|r| tally(&r.1)).collect();

    let column = |head: &str, cells: Vec<String>, role, rank| Column {
        head: head.to_string(),
        cells,
        role,
        rank,
        series: Vec::new(),
    };
    let mut columns = vec![column(
        "failed",
        tallies.iter().map(|t| format!("{} of {}", t.failed, t.runs)).collect(),
        Role::Empty,
        9,
    )];
    if tallies.iter().any(|t| t.streak > 0) {
        let cell = |t: &Tally| if t.streak == 0 { String::new() } else { runs_of(t.streak) };
        columns.push(column("failing", tallies.iter().map(cell).collect(), Role::Empty, 5));
    }

    let colour = opts.surface == Surface::Colour;
    let (good, bad) = if opts.theme.light() {
        (Tone::Series(2), Tone::Series(1))
    } else {
        (Tone::Series(1), Tone::Series(0))
    };
    let key = |glyph, tone, text: &str| Key { glyph, tone, text: text.to_string() };
    let (yes, no) = if colour { ('■', '■') } else { ('█', '×') };
    let mut keys = vec![key(yes, good, "passed"), key(no, bad, "failed")];
    if rows_shown.iter().any(|r| r.1.contains(&Some(Outcome::Other))) {
        keys.push(key('─', Tone::Text, "other"));
    }
    // As wide as there is room for, up to a few cells: a block, not a bar. Few
    // runs take at least the width of the key.
    let least = keys.iter().map(|k| 4 + k.text.len()).sum::<usize>();
    let step = |cells: usize| (cells / n).clamp(1, least.div_ceil(n).max(3));
    let fit = |cells: usize| (n * step(cells)).min(cells);
    let labels = data.runs.clone();
    let ticks = |scale: &XScale, limit: usize| -> Vec<XTick> {
        let wide = (scale.cells / n).max(1);
        let first = n - (scale.cells / wide).min(n);
        let tick = |i: usize| {
            let cell = (i - first) * wide;
            let dot = (2 * cell) as f64 + 0.5;
            let room = limit.saturating_sub(cell + 1);
            let text = if room >= 2 {
                crate::width::truncate(&labels[i], room)
            } else {
                labels[i].clone()
            };
            XTick::plain(dot / (2 * scale.cells - 1) as f64, text)
        };
        [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000]
            .into_iter()
            .map(|every| (first..n).step_by(every).map(tick).collect::<Vec<_>>())
            .find(|t| ticks_fit(t, scale, limit))
            .unwrap_or_else(|| vec![tick(first)])
    };
    let plan = Plan {
        title: opts.title.clone().unwrap_or(data.title.clone()),
        subtitle: vec![data.range.clone(), runs_of(n)],
        summary,
        notes: data.notes.clone(),
        names: rows_shown.iter().map(|r| r.0.clone()).collect(),
        columns,
        key: keys,
        span: Span { lo: 0.0, hi: 1.0, log: false },
        unit: None,
        ticks: Some(&ticks),
        fit: Some(&fit),
        width: opts.width,
        wrap: false,
    };
    let mut board = plan.lay_out(opts);
    let cells = board.reach.scale.cells;
    let wide = (cells / n).max(1);
    let visible = (cells / wide).min(n);
    if visible < n && drawn.is_none() {
        return draw(whole, spec, opts, Some(visible));
    }
    for (i, (_, outcomes)) in rows_shown.iter().enumerate() {
        for (at, o) in outcomes[n - visible..].iter().enumerate() {
            let Some(o) = o else { continue };
            let (tone, ch) = match o {
                Outcome::Passed => (good, '█'),
                Outcome::Failed if colour => (bad, '█'),
                Outcome::Failed => (bad, '×'),
                Outcome::Other => (Tone::Text, '─'),
            };
            // A sliver of panel between runs keeps them countable.
            let body = if wide > 1 { wide - 1 } else { 1 };
            for cell in 0..body {
                let ch = if wide == 1 && colour && ch == '█' { '▊' } else { ch };
                board.put(at * wide + cell, board.rows[i], ch, tone);
            }
            if wide > 1 && colour && *o != Outcome::Other {
                board.put(at * wide + body, board.rows[i], '▌', tone);
            }
        }
    }
    let stats = if opts.stats {
        data.rows
            .iter()
            .map(|(name, outcomes)| {
                let t = tally(outcomes);
                format!(
                    "{name}: runs={} failed={} changes={} failing_for={}",
                    stat(t.runs as f64),
                    stat(t.failed as f64),
                    t.turns,
                    t.streak
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let meta = CheckMeta {
        rows: rows_shown
            .iter()
            .enumerate()
            .map(|(i, r)| CheckRow {
                name: board.names.shown(i),
                outcomes: r.1[n - visible..].to_vec(),
                row: board.rows[i],
            })
            .collect(),
        x: board.x,
        step: wide,
    };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}
