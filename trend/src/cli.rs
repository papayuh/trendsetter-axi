//! Argument parsing, kind selection, column resolution and errors.

use std::io::{Read, Write};

use crate::chart::{Combine, Style};
use crate::canvas::Resolution;
use crate::chart::heat::HeatSpec;
use crate::chart::bar::{Cycle, VersusSide};
use crate::chart::{self, annotate, Better, End, more, spark::SparkSpec, facet::FacetSpec, bar::BarSpec, line::LineSpec, scatter::ScatterSpec, Options};
use crate::data::{between, derive, dirty, id_name, last, load, numbering, pick, without_ids};
use crate::data::{Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::follow;
use crate::frame::{Frame, Surface};
use crate::num::parse_number;
use crate::theme::Theme;
use crate::time::{Per, Zone};
use crate::versus;

#[path = "explore/mod.rs"]
mod explore;
mod forms;
mod models;
mod order;

pub struct Input<'a> {
    pub reader: &'a mut (dyn Read + Send),
    pub is_terminal: bool,
}

pub struct Output<'a> {
    pub writer: &'a mut dyn Write,
    pub is_terminal: bool,
}

const KINDS: [&str; 6] = ["line", "bar", "hist", "scatter", "heat", "spark"];

const FLAGS: [&str; 70] = [
    "--due", "--lead", "--better", "--cumulative",
    "--from", "--to", "--sum", "--mean", "--target", "--share", "--as-is", "--bars", "--levels", "--where", "--per",
    "-x", "-y", "-z", "--by", "--facet", "--free", "-w", "--width", "--height", "--title", "--unit", "--log",
    "--linear", "--gap", "--no-gap", "--tz", "--theme", "--color", "--format", "--ascii", "--stats", "--stats-only", "--bins", "--sort", "--top", "-h",
    "--help", "--version", "--fine", "--", "--last", "--follow", "--every", "--no-summary", "--mark", "--vs", "--overlay", "--style", "--raw", "--auto", "--time",
    "--score", "--pred", "--positive",
    "--even", "--logx", "--logy", "--label", "--index", "--since", "--turn", "--na", "--order", "--ci", "--out",
];

const HELP: &str = "\
trend: draw a chart from a data file as terminal text

usage: trend [explore] [KIND] [FILE] [options]     explore: full screen, by keys
  KIND   line, bar, hist, scatter, heat, spark, change (before, after), range,
         timeline, checks; violin, ridge, box, swarm, ecdf, calendar, corr,
         density, candle, waterfall, bump, flow, treemap, contour, cluster,
         network, map, surface, fit, qq, overview, pairs, survival (-y 0 or 1),
         roc, pr, calibration, confusion, residuals, loss
  FILE   CSV, TSV, Parquet, JSON, JSON lines or log; '-' or nothing reads stdin

  --out PATH        also save this chart to a new .svg or .png file
  -x COL            x column
  -y COL[,COL...]   y columns; A/B (or * + -); bar: COL=VALUE, percent of rows
  -z COL            heat: value (none: rows); surface: height, --turn DEGREES
  --by COL          a series per value (--per: counts); bar with -x: per pair
  --facet COL       line: a panel per value of COL (with --by: 4 at most)
  --free            with --facet: each panel on its own scale
  --auto, --raw     line: trend picks: means of periods where rows jump, marks,
                    panels past 4 series; or every row, also a million of them
  --top N           lines (8), hists (8), panels/sparks (12), bars (40)
  --sort, --as-is, --order A,B   groups by size; as in the file; A, B first
  --share, --sum, --mean  bar: % of total; bar, heat: total, mean (default)
  --ci              bar --mean, line: the 95% interval of each mean
  --lead highest|lowest, --better higher|lower   the end asked, the way good
  --bars, --levels  bar: from zero, not dots on a close axis; change: two levels
  --target COL|N|x  bar: a tick; hist: a limit; line, scatter: a level, or y = x
  --due DATE        line, with --target: the date to reach it by
  --bins N, --per P hist: N bins (--even); bar: day|week|month|quarter|year|
                    decade|weekday|hour: rows, or -y's mean or --sum of each
  -w, --width N     40 to 200 columns (default: terminal, else 80); --height N
  --title T         --unit U          -h, --help   --version
  --log, --linear   log scale, or never; --logx, --logy, --label: scatter
  --score COL --label COL  roc, pr, calibration; --positive VAL (default 1)
  --pred COL --label COL   confusion, residuals; loss: -x STEP -y TRAIN,VALID
  --gap, --no-gap   line: a close race as distances behind the leader, or not
  --index, --since X, --cumulative   line: % change since start or X; a total
  --style S         line: area, stroke, block (default: a joined line)
  --fine   braille dots: twice the vertical detail, fainter in some fonts
  --time COL        numbers or text of COL are times
  --tz Z            utc, local, +HH:MM, Area/City (default: a file's one offset)
  --theme T         ember (dark), ink (quiet dark) or paper (light)
  --color WHEN      auto, always or never; --format text, ansi, runs, live
  --stats           exact numbers under the chart: change, extremes, totals...
  --stats-only      for analysis: those, no chart. To show one, use neither
  --last N, --from X, --to X  the last rows, x in a range; --na -999: missing
  --where COL=VAL   rows where COL is VAL (twice: either); also != >= <= > <
  --follow          redraw as the input grows (terminal); --every SECS (2)
  --mark SPEC       line: X, X=LABEL, max, min, last, jump, auto; bar DATE=LABEL
  --vs FILE2        line, bar: FILE as now against FILE2 as before
  --no-summary      no sentence under the subtitle; --ascii: plain characters
spark with one series and no more points than cells prints a single row

examples:
  trend sales.csv -x date -y revenue,cost --title 'Money in and out'
  trend requests.jsonl --by service -y latency_ms --log
  cat temps.tsv | trend --tz America/Chicago --height 24
  trend line builds.json -y duration_s --where status=passed --stats
  trend bar sales.csv -x region -y revenue --sort
  trend hist requests.jsonl -y latency_ms --unit ms --by cache
  trend scatter cars.csv -x weight_kg -y mpg --by origin
  trend heat commits.csv -x hour -y weekday -z commits
  trend heat log.csv -x time    # one time column: rows counted by hour
  trend spark metrics.csv
  trend range requests.jsonl -x endpoint -y latency_ms --unit ms
  trend train.log --follow
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Ansi,
    Runs,
    /// What lies under the cells of the chart as `Runs`, for a chat to read out.
    Live,
}

#[derive(Debug, Clone, Default)]
struct Args {
    exploring: bool,
    cumulative: bool,
    kind: Option<String>,
    file: Option<String>,
    out: Option<String>,
    x: Option<String>,
    y: Vec<String>,
    z: Option<String>,
    by: Option<String>,
    facet: Option<String>,
    free: bool,
    width: Option<usize>,
    height: Option<usize>,
    turn: Option<f64>,
    title: Option<String>,
    unit: Option<String>,
    /// What a `--unit` that begins with `%` says after the sign.
    unit_tail: Option<String>,
    log: bool,
    logx: bool,
    logy: bool,
    even: bool,
    bars: bool,
    levels: bool,
    label: Option<String>,
    positive_label: Option<String>,
    linear: bool,
    gap: bool,
    no_gap: bool,
    fine: bool,
    style: Option<Style>,
    tz: Option<String>,
    theme: Option<Theme>,
    color: Option<bool>,
    format: Option<Format>,
    stats: bool,
    stats_only: bool,
    top: Option<usize>,
    bins: Option<usize>,
    per: Option<Per>,
    cycle: Option<Cycle>,
    sum: bool,
    mean: bool,
    from: Option<String>,
    to: Option<String>,
    sort: bool,
    as_is: bool,
    /// `--order A,B`: groups that go first.
    order: Option<String>,
    share: bool,
    target: Option<String>,
    due: Option<String>,
    lead: Option<End>,
    better: Option<Better>,
    index: bool,
    since: Option<String>,
    help: bool,
    version: bool,
    last: Option<usize>,
    wheres: Vec<String>,
    /// The codes for a missing value (`--na`).
    na: Vec<String>,
    follow: bool,
    no_summary: bool,
    mark: Vec<String>,
    vs: Option<String>,
    overlay: bool,
    raw: bool,
    /// `--auto`: trend picks how a line is drawn: the means of periods where
    /// its rows jump, marks, columns for a few points, panels past four series.
    auto: bool,
    /// `--mark auto`: marks the chart picks.
    own_marks: bool,
    /// `--time COL`: a column read as times.
    time: Option<String>,
    /// `--ci`: the 95% interval of each mean.
    ci: bool,
    ascii: bool,
    every: Option<std::time::Duration>,
    /// Hidden, for tests: stop following after this many rounds.
    frames: Option<usize>,
}

/// Levenshtein distance.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != cb))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

fn nearest<'a>(word: &str, options: impl Iterator<Item = &'a str>) -> Option<(&'a str, usize)> {
    let word = word.to_lowercase();
    options
        .map(|o| (o, distance(&word, &o.to_lowercase())))
        .min_by_key(|&(_, d)| d)
}

fn number(flag: &str, value: &str) -> Result<usize> {
    let n: i64 = value.trim().parse().map_err(|_| {
        Error::new(format!("{flag} needs a whole number, got '{value}'"))
            .hint(format!("for example: {flag} 100"))
    })?;
    Ok(n.max(0) as usize)
}

fn positive(flag: &str, value: &str) -> Result<usize> {
    let n: i64 = value.trim().parse().map_err(|_| {
        Error::new(format!("{flag} needs a whole number, got '{value}'"))
            .hint(format!("for example: {flag} 10"))
    })?;
    if n < 1 {
        return Err(Error::new(format!("{flag} needs at least 1, got '{value}'"))
            .hint(format!("for example: {flag} 10")));
    }
    Ok(n as usize)
}

/// `--every`: seconds, decimals allowed.
fn seconds(value: &str) -> Result<std::time::Duration> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|s| (0.2..=1e6).contains(s))
        .map(std::time::Duration::from_secs_f64)
        .ok_or_else(|| {
            Error::new(format!("--every needs seconds from 0.2 up, got '{value}'"))
                .hint("for example: --every 0.5")
        })
}

fn parse_args(args: &[String]) -> Result<Args> {
    let mut out = Args::default();
    let mut positionals: Vec<&str> = Vec::new();
    let mut rest = args.iter();
    let mut flags_done = false;
    while let Some(arg) = rest.next() {
        if flags_done || arg == "-" || !arg.starts_with('-') {
            positionals.push(arg);
            continue;
        }
        if arg == "--" {
            flags_done = true;
            continue;
        }
        let (flag, mut inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") || matches!(f, "-x" | "-y" | "-z" | "-w") => {
                (f, Some(v.to_string()))
            }
            _ => (arg.as_str(), None),
        };
        let switch = match flag {
            "--log" => Some(&mut out.log),
            "--logx" => Some(&mut out.logx),
            "--logy" => Some(&mut out.logy),
            "--even" => Some(&mut out.even),
            "--bars" => Some(&mut out.bars),
            "--levels" => Some(&mut out.levels),
            "--linear" => Some(&mut out.linear),
            "--gap" => Some(&mut out.gap),
            "--index" => Some(&mut out.index),
            "--no-gap" => Some(&mut out.no_gap),
            "--fine" => Some(&mut out.fine),
            "--free" => Some(&mut out.free),
            "--stats" => Some(&mut out.stats),
            "--stats-only" => Some(&mut out.stats_only),
            "-h" | "--help" => Some(&mut out.help),
            "--version" => Some(&mut out.version),
            "--sort" => Some(&mut out.sort),
            "--as-is" => Some(&mut out.as_is),
            "--share" => Some(&mut out.share),
            "--sum" => Some(&mut out.sum),
            "--mean" => Some(&mut out.mean),
            "--follow" => Some(&mut out.follow),
            "--no-summary" => Some(&mut out.no_summary),
            "--overlay" => Some(&mut out.overlay),
            "--raw" => Some(&mut out.raw),
            "--auto" => Some(&mut out.auto),
            "--ci" => Some(&mut out.ci),
            "--ascii" => Some(&mut out.ascii),
            "--cumulative" => Some(&mut out.cumulative),
            _ => {
                if !FLAGS.contains(&flag) && flag != "--frames" {
                    let mut e = Error::new(format!("unknown flag '{flag}'"));
                    if let Some((f, d)) = nearest(flag, FLAGS.iter().copied()) {
                        if d <= 3 {
                            e = e.hint(format!("did you mean {f}?"));
                        }
                    }
                    return Err(e.hint("see trend --help"));
                }
                let value = inline
                    .take()
                    .or_else(|| rest.next().cloned())
                    .ok_or_else(|| {
                        Error::new(format!("{flag} needs a value")).hint("see trend --help")
                    })?;
                let choice = |choices: &str| {
                    Error::new(format!("unknown value '{value}' for {flag}"))
                        .hint(format!("use {flag} {choices}"))
                };
                match flag {
                    "--out" => out.out = Some(value),
                    "-x" | "--score" | "--pred" => out.x = Some(value),
                    "--positive" => out.positive_label = Some(value),
                    "-y" => out.y.push(value),
                    "-z" => out.z = Some(value),
                    "--by" => out.by = Some(value),
                    "--facet" => out.facet = Some(value),
                    "--time" => out.time = Some(value),
                    "--mark" if value == "auto" => out.own_marks = true,
                    "-w" | "--width" => out.width = Some(number(flag, &value)?),
                    "--height" => out.height = Some(positive(flag, &value)?),
                    "--title" => out.title = Some(value),
                    "--unit" => match value.trim().strip_prefix('%') {
                        // `%of rows` is the sign, and words for the subtitle.
                        Some(tail) if !tail.trim().is_empty() => {
                            out.unit = Some("%".to_string());
                            out.unit_tail = Some(tail.trim().to_string());
                        }
                        _ => out.unit = Some(value),
                    },
                    "--tz" => out.tz = Some(value),
                    "--turn" => out.turn = Some(value.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| {
                        Error::new(format!("--turn {value}: not a number of degrees")).hint("--turn 120 shows a surface from another side")
                    })?),
                    "--top" => out.top = Some(positive(flag, &value)?),
                    "--bins" => out.bins = Some(positive(flag, &value)?),
                    "--per" if value == "weekday" => out.cycle = Some(Cycle::Weekday),
                    "--per" if value == "hour" => out.cycle = Some(Cycle::Hour),
                    "--per" => {
                        let all = Per::ALL.into_iter().chain([Per::Decade]);
                        out.per = all.into_iter().find(|p| p.name() == value);
                        if out.per.is_none() {
                            return Err(choice("day, week, month, quarter, year, decade, weekday or hour"));
                        }
                    }
                    "--mark" => {
                        // `max,min,last` is three marks. An x value keeps its
                        // commas: only a list of the words is split.
                        let words = ["max", "min", "last", "jump"];
                        let pieces: Vec<&str> = value.split(',').map(str::trim).collect();
                        let each: Vec<String> = if pieces.len() > 1 && pieces.iter().all(|p| words.contains(p)) {
                            pieces.iter().map(|p| p.to_string()).collect()
                        } else {
                            vec![value]
                        };
                        for one in each {
                            if out.mark.len() == annotate::MOST {
                                return Err(Error::new(format!(
                                    "--mark may be given at most {} times",
                                    annotate::MOST
                                ))
                                .hint(format!("keep at most {} --mark flags", annotate::MOST)));
                            }
                            out.mark.push(one);
                        }
                    }
                    "--na" => out.na.push(value),
                    "--vs" => out.vs = Some(value),
                    "--from" => out.from = Some(value),
                    "--to" => out.to = Some(value),
                    "--where" => {
                        let bound = pick::split_bound(&value).is_some_and(|b| !b.0.is_empty());
                        if !bound && pick::split(&value).is_none_or(|w| w.0.is_empty()) {
                            return Err(Error::new(format!("--where {value}: no column and value"))
                                .hint("for example: --where status=passed, or --where status!=failed"));
                        }
                        out.wheres.push(value);
                    }
                    "--target" => out.target = Some(value),
                    "--due" => out.due = Some(value),
                    "--order" => out.order = Some(value),
                    "--label" => out.label = Some(value),
                    "--since" => out.since = Some(value),
                    "--lead" => {
                        out.lead = Some(match value.as_str() {
                            "highest" => End::Highest,
                            "lowest" => End::Lowest,
                            _ => return Err(choice("highest or lowest")),
                        });
                    }
                    "--better" => {
                        out.better = Some(match value.as_str() {
                            "higher" => Better::Higher,
                            "lower" => Better::Lower,
                            _ => return Err(choice("higher or lower")),
                        });
                    }
                    "--every" => out.every = Some(seconds(&value)?),
                    "--frames" => out.frames = Some(number(flag, &value)?),
                    "--last" => {
                        let n = number(flag, &value)?;
                        if n == 0 {
                            return Err(Error::new("--last needs at least 1 row")
                                .hint("for example: --last 100"));
                        }
                        out.last = Some(n);
                    }
                    "--style" => {
                        out.style = Some(match value.as_str() {
                            "area" => Style::Area,
                            "stroke" => Style::Stroke,
                            "block" => Style::Block,
                            _ => return Err(choice("area, stroke or block")),
                        });
                    }
                    "--theme" => {
                        out.theme = Some(match value.as_str() {
                            "ember" | "dark" => Theme::Ember,
                            "ink" => Theme::Ink,
                            "paper" | "light" => Theme::Paper,
                            _ => return Err(choice("ember|ink|paper")),
                        });
                    }
                    "--color" => {
                        out.color = match value.as_str() {
                            "auto" => None,
                            "always" => Some(true),
                            "never" => Some(false),
                            _ => return Err(choice("auto|always|never")),
                        };
                    }
                    "--format" => {
                        out.format = Some(match value.as_str() {
                            "text" => Format::Text,
                            "ansi" => Format::Ansi,
                            "runs" => Format::Runs,
                            "live" => Format::Live,
                            _ => return Err(choice("text|ansi|runs")),
                        });
                    }
                    _ => return Err(choice("see trend --help")),
                }
                continue;
            }
        };
        if let Some(target) = switch {
            *target = true;
        }
        if inline.is_some() {
            return Err(Error::new(format!("{flag} takes no value")).hint("see trend --help"));
        }
    }
    if out.every.is_some() && !out.follow {
        return Err(Error::new("--every works with --follow only")
            .hint("add --follow, or drop --every"));
    }
    if out.out.is_some() && (out.follow || out.ascii || out.format == Some(Format::Live)) {
        return Err(Error::new("--out saves one chart; drop --follow, --ascii or --format live"));
    }
    if out.follow && matches!(out.format, Some(Format::Runs | Format::Live)) {
        return Err(Error::new("--follow draws text, not runs")
            .hint("drop --format runs, or drop --follow"));
    }
    if out.stats_only {
        if out.follow {
            return Err(Error::new("--stats-only prints once, so it cannot --follow")
                .hint("drop --follow, or drop --stats-only"));
        }
        if matches!(out.format, Some(Format::Runs | Format::Live)) {
            return Err(Error::new("--stats-only prints text, not runs or live")
                .hint("drop --format; --format runs --stats carries the numbers beside the chart"));
        }
        out.stats = true;
    }
    if out.ascii && matches!(out.format, Some(Format::Ansi | Format::Runs | Format::Live)) {
        return Err(Error::new("--ascii works with text output only")
            .hint("drop --format"));
    }
    if out.ascii && out.color == Some(true) {
        return Err(Error::new("--ascii has no colour").hint("drop --color always, or drop --ascii"));
    }
    let mut positionals = positionals.into_iter();
    let mut first = positionals.next();
    if let Some(word) = first {
        let word = match word {
            "column" | "columns" | "bars" => "bar",
            "histogram" | "distribution" => "hist",
            _ => word,
        };
        if KINDS.contains(&word) || more::KINDS.contains(&word) || chart::forms::KINDS.contains(&word)
            || chart::models::KINDS.contains(&word) {
            out.kind = Some(word.to_string());
            first = positionals.next();
        }
    }
    out.file = first.map(str::to_string);
    let extra = positionals.next();
    let kinds = || KINDS.into_iter().chain(more::KINDS).chain(chart::forms::KINDS).chain(chart::models::KINDS);
    let kinds_hint = || format!("kinds: {}", kinds().collect::<Vec<_>>().join(", "));
    if let Some(word) = out.file.as_deref().filter(|_| out.kind.is_none()) {
        let bare = !word.contains('.') && !word.contains('/') && word != "-";
        let near = nearest(word, kinds()).filter(|(_, d)| *d <= if word.len() < 5 { 1 } else { 2 });
        // Chart names that have no kind of their own are always reported as such.
        let shares = matches!(word, "pie" | "donut" | "doughnut");
        // With another positional that looks like a kind typo plus a file, keep the
        // older "unknown chart kind" message, which names both arguments.
        if bare && !std::path::Path::new(word).exists() && (shares || !(extra.is_some() && near.is_some())) {
            let mut e = Error::new(format!("no chart kind or file called '{word}'"));
            e = e.hint(kinds_hint());
            if shares {
                e = e.hint("for shares of a whole: trend bar --share");
            }
            if let Some((k, _)) = near {
                e = e.hint(format!("did you mean trend {k}?"));
            }
            return Err(e);
        }
    }
    if let Some(extra) = extra {
        let word = out.file.as_deref().unwrap_or_default();
        if out.kind.is_none() && !std::path::Path::new(word).exists() {
            let mut e = Error::new(format!("unknown chart kind '{word}'"));
            if let Some((k, d)) = nearest(word, kinds()) {
                if d <= 2 {
                    e = e.hint(format!("did you mean trend {k} {extra}?"));
                }
            }
            return Err(e.hint(kinds_hint()));
        }
        return Err(Error::new(format!("unexpected argument '{extra}'"))
            .hint("usage: trend [KIND] [FILE] [options]"));
    }
    Ok(out)
}

pub(crate) fn quote_arg(s: &str) -> String {
    let needs = s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '$' | ';' | '|' | '&' | '<' | '>' | '(' | ')'));
    if needs {
        format!("'{}'", s.replace('\'', "'\\''"))
    } else {
        s.to_string()
    }
}

fn column_list(table: &Table) -> String {
    const CAP: usize = 20;
    let mut all: Vec<String> = table
        .columns
        .iter()
        .take(CAP)
        .map(|c| format!("{} ({})", c.name, c.kind.name()))
        .collect();
    if table.columns.len() > CAP {
        all.push(format!("and {} more", table.columns.len() - CAP));
    }
    format!("columns: {}", all.join(", "))
}

/// The ends of names that say what a column is measured in.
const UNITS: [&str; 24] = [
    "ms", "us", "ns", "s", "sec", "secs", "seconds", "min", "minutes", "h", "hours", "days",
    "usd", "eur", "pct", "percent", "c", "f", "w", "kg", "b", "kb", "mb", "gb",
];

/// Exact name, or the same ignoring case and surrounding spaces, or the same
/// but for its unit. Anything else is an error: a near miss must not draw another column.
/// Apply every `--where` to a table, in the order given.
fn keep_wheres(table: &mut Table, args: &Args) -> Result<()> {
    let wheres = &args.wheres;
    let total = table.row_count;
    // What is left by each column: a second condition on one speaks for both.
    let mut left: Vec<(usize, String)> = Vec::new();
    // Two values asked of one column are either of them: no row has both.
    let mut met: Vec<usize> = Vec::new();
    for spec in wheres {
        let bound = pick::split_bound(spec).filter(|_| {
            pick::split(spec).is_none_or(|s| column_index(table, s.0).is_none())
        });
        if let Some((name, sign, value)) = bound {
            let column = resolve(table, "--where", name)?;
            let zone = match &args.tz {
                Some(name) => Zone::load(name)?,
                None => file_zone(table, args).1,
            };
            let keep = between::bound(table, column, sign, value, &zone)?;
            let kept: Vec<usize> = (0..table.row_count).filter(|&row| keep[row]).collect();
            if kept.is_empty() {
                let name = &table.columns[column].name;
                let mut e = Error::new(format!("no row where {name} {sign} {value}"));
                if let Some((a, b)) = between::ends(table, column) {
                    e = e.hint(format!("{name} runs from {a} to {b}"));
                }
                return Err(e);
            }
            if kept.len() < table.row_count {
                let name = table.columns[column].name.replace('_', " ");
                pick::keep_rows(table, &kept);
                let word = match sign {
                    ">=" => "from",
                    "<=" => "to",
                    ">" => "over",
                    _ => "under",
                };
                match left.iter_mut().find(|l| l.0 == column) {
                    Some(held) => held.1 = format!("{} {word} {value}", held.1),
                    None => left.push((column, format!("{name} {word} {value}"))),
                }
            }
            continue;
        }
        if let Some((name, value, equal)) = pick::split(spec) {
            let column = resolve(table, "--where", name)?;
            if equal && met.contains(&column) {
                continue;
            }
            let mut wanted = vec![value];
            if equal {
                met.push(column);
                wanted = wheres
                    .iter()
                    .filter_map(|s| pick::split(s))
                    .filter(|w| w.2 && resolve(table, "--where", w.0) == Ok(column))
                    .map(|w| w.1)
                    .collect();
            }
            // Where rows were left out before, what is left says why.
            let found = pick::keep_any(table, column, &wanted, equal).map_err(|e| match left.is_empty() {
                true => e,
                false => {
                    let before: Vec<&str> = left.iter().map(|l| l.1.as_str()).collect();
                    e.hint(format!("looked for among the {} rows of {}", table.row_count, before.join(", ")))
                }
            })?;
            if let Some(said) = found {
                match left.iter_mut().find(|l| l.0 == column) {
                    Some(held) if said.starts_with("all but ") && held.1.starts_with("all but ") => {
                        held.1 = format!("{} or {}", held.1, &said["all but ".len()..]);
                    }
                    Some(held) => held.1 = said,
                    None => left.push((column, said)),
                }
            }
        }
    }
    if !left.is_empty() {
        let said: Vec<String> = left.into_iter().map(|l| l.1).collect();
        let count = |n: usize| crate::num::group_thousands(&n.to_string());
        let rows = format!("{} of {} rows", count(table.row_count), count(total));
        table.notes.push(match said.iter().all(|s| s.starts_with("all but ")) {
            true => format!("{}: {rows}", said.join(", ")),
            false => format!("{} only: {rows}", said.join(", ")),
        });
    }
    Ok(())
}

/// Whether the numbers of a column never fall, or never rise, down the rows.
fn in_order(column: &Column) -> bool {
    let of = |v: &Value| match v {
        Value::Num(n) => Some(*n),
        _ => None,
    };
    let held: Vec<f64> = column.values.iter().filter_map(of).collect();
    held.windows(2).all(|w| w[0] <= w[1]) || held.windows(2).all(|w| w[0] >= w[1])
}

/// The column `--from` and `--to` range over: `-x`, else the first column of
/// times, else a first column of numbers that other numbers are drawn over.
fn range_column(table: &Table, args: &Args) -> Result<usize> {
    let time = table.columns.iter().position(|c| c.kind == Kind::Time);
    if let Some(name) = &args.x {
        let x = resolve(table, "-x", name)?;
        // An axis of numbers that rows run along, such as a step, has a from
        // and a to. A measure has not: which column was meant is not guessed.
        let along = args.kind.as_deref() == Some("line") || (args.kind.is_none() || time.is_none()) && in_order(&table.columns[x]);
        if table.columns[x].kind != Kind::Number || along {
            return Ok(x);
        }
        let (flag, text, sign) = match (&args.from, &args.to) {
            (Some(v), _) => ("--from", v.as_str(), ">="),
            (_, Some(v)) => ("--to", v.as_str(), "<="),
            _ => ("--since", "V", ">="),
        };
        let mut e = Error::new(format!("{flag} is for an x of times, and {name} is not one"));
        if let Some(t) = time {
            let t = &table.columns[t].name;
            e = e.hint(format!("for {t}: --where {}", quote_arg(&format!("{t}{sign}{text}"))));
        }
        return Err(e.hint(format!("for {name}: --where {}", quote_arg(&format!("{name}{sign}{text}")))));
    }
    let first = || {
        let column = table.columns.first()?;
        let drawn = args.y.contains(&column.name);
        let over = column.kind == Kind::Number
            && matches!(args.kind.as_deref(), None | Some("line"))
            && in_order(column)
            && !drawn
            && (!args.y.is_empty() || numbers(table, &[0]).len() + 1 > 1);
        over.then_some(0)
    };
    time.or_else(first).ok_or_else(|| {
        let flag = if args.from.is_some() { "--from" } else { "--to" };
        Error::new(format!("{flag} needs a time or number x"))
            .hint(column_list(table))
            .hint("pass it with -x COL")
    })
}

/// The zone the file's own times name, for a chart with no --tz: the time
/// column it speaks of, the zone, and its name for the subtitle. One offset
/// that every time of the column carries is the zone of the chart; times
/// that carry different ones, or only some one, are shown in UTC, and said
/// to be.
fn file_zone(table: &Table, args: &Args) -> (Option<usize>, Zone, Option<String>) {
    let time = |i: &usize| table.columns[*i].kind == Kind::Time;
    let column = match &args.x {
        Some(name) => resolve(table, "-x", name).ok().filter(time),
        None => (0..table.columns.len()).find(time),
    };
    let Some(column) = column else {
        return (None, Zone::Utc, None);
    };
    let mut offsets = table.columns[column].values.iter().filter_map(|v| match v {
        Value::Time { offset, .. } => Some(*offset),
        _ => None,
    });
    let first = offsets.next().flatten();
    let (mut same, mut shifted) = (true, first.is_some_and(|o| o != 0));
    for offset in offsets {
        same &= offset == first;
        shifted |= offset.is_some_and(|o| o != 0);
    }
    match first {
        _ if !shifted => (None, Zone::Utc, None),
        Some(secs) if same => {
            let sign = if secs < 0 { '−' } else { '+' };
            let a = secs.unsigned_abs();
            let name = format!("UTC{sign}{:02}:{:02}", a / 3600, a / 60 % 60);
            (Some(column), Zone::Fixed(secs), Some(name))
        }
        _ => (Some(column), Zone::Utc, Some("UTC".to_string())),
    }
}

const ONE_MOMENT: &str = "read as one moment";

/// Dates and the clock beside them are one moment wherever the hour matters:
/// a heat map, `--per hour`, a line over under three days.
fn one_moment(table: &mut Table, args: &Args) -> Result<()> {
    let date = match &args.x {
        Some(name) => resolve(table, "-x", name).ok(),
        None => table.columns.iter().position(|c| c.kind == Kind::Time),
    };
    let Some(date) = date.filter(|&d| table.columns[d].kind == Kind::Time) else {
        return Ok(());
    };
    let kind = args.kind.as_deref();
    let days: Vec<i64> = table.columns[date]
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Time { ms, .. } => Some(ms.div_euclid(86_400_000)),
            _ => None,
        })
        .collect();
    let short = days.iter().max().zip(days.iter().min()).is_some_and(|(a, b)| a - b < 3);
    let hourly = args.cycle == Some(Cycle::Hour);
    if !(kind == Some("heat") || hourly || matches!(kind, None | Some("line")) && short) {
        return Ok(());
    }
    if let Some(clock) = crate::data::join_clock(table, date) {
        let name = &table.columns[date].name;
        table.notes.push(format!("{name} and {clock} {ONE_MOMENT}"));
    }
    Ok(())
}

/// A flag that needs times, over a column of dates that could not be read:
/// say so, with two of them.
fn refuse_unread_dates(table: &Table, args: &Args) -> Result<()> {
    let timed = args.from.is_some()
        || args.to.is_some()
        || args.since.is_some()
        || args.per.is_some()
        || args.kind.as_deref() == Some("heat") && args.y.is_empty()
        || args.mark.iter().any(|m| crate::time::parse_time(m, false).is_some());
    if !timed {
        return Ok(());
    }
    let x = match &args.x {
        Some(name) => resolve(table, "-x", name).ok(),
        None if table.columns.iter().any(|c| c.kind == Kind::Time) => None,
        None => table.columns.iter().position(|c| crate::data::unread_dates(c).is_some()),
    };
    let Some(column) = x.map(|i| &table.columns[i]) else {
        return Ok(());
    };
    match crate::data::unread_dates(column) {
        Some((a, b)) => Err(Error::new(format!("cannot read {} as dates: {a}, {b}", column.name))
            .hint("one order must hold for the whole column; 2026-02-13 is always read")),
        None => Ok(()),
    }
}

/// `--from` and `--to`, before anything is computed.
fn keep_range(table: &mut Table, args: &Args, zone: &Zone) -> Result<()> {
    if args.from.is_none() && args.to.is_none() {
        return Ok(());
    }
    let x = range_column(table, args)?;
    between::keep_between(table, x, args.from.as_deref(), args.to.as_deref(), zone)
}

fn column_index(table: &Table, name: &str) -> Option<usize> {
    if let Some(i) = table.columns.iter().position(|c| c.name == name) {
        return Some(i);
    }
    let mut matches = table
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.name.trim().eq_ignore_ascii_case(name.trim()))
        .map(|(i, _)| i);
    let found = matches.next()?;
    matches.next().is_none().then_some(found)
}

fn resolve(table: &Table, flag: &str, name: &str) -> Result<usize> {
    let names = || table.columns.iter().map(|c| c.name.as_str());
    if let Some(i) = names().position(|n| n == name) {
        return Ok(i);
    }
    let fold = |s: &str| s.trim().to_lowercase();
    let wanted = fold(name);
    let same: Vec<usize> = names()
        .enumerate()
        .filter(|(_, n)| fold(n) == wanted)
        .map(|(i, _)| i)
        .collect();
    match same[..] {
        [i] => Ok(i),
        [] => {
            // `p50` for `p50_ms`: the name but for its unit, when only one is.
            let unit = |n: &str| {
                let rest = fold(n).strip_prefix(&wanted).map(str::to_string);
                rest.is_some_and(|r| UNITS.contains(&r.trim_matches(['_', ' ', '-', '(', ')'])) && r.len() > 1)
            };
            let begun: Vec<usize> = names()
                .enumerate()
                .filter(|(_, n)| !wanted.is_empty() && fold(n).starts_with(&wanted))
                .map(|(i, _)| i)
                .collect();
            if let [i] = begun[..] {
                if unit(&table.columns[i].name) {
                    return Ok(i);
                }
            }
            let mut e = Error::new(format!("no column '{name}'")).hint(column_list(table));
            // A name this one begins is the likeliest meant.
            let begun = names().find(|n| !wanted.is_empty() && fold(n).starts_with(&wanted));
            if let Some(n) = begun.or_else(|| nearest(name, names()).map(|(n, _)| n)) {
                e = e.hint(format!("did you mean {flag} {}?", quote_arg(n)));
            }
            Err(e)
        }
        _ => {
            let matches: Vec<&str> = same
                .iter()
                .map(|&i| table.columns[i].name.as_str())
                .collect();
            Err(Error::new(format!("'{name}' matches several columns"))
                .hint(format!("they are: {}", matches.join(", ")))
                .hint(format!(
                    "give the exact name, such as {flag} {}",
                    quote_arg(matches[0])
                )))
        }
    }
}

/// `name` read as one operator between two sides, each an exact column name or
/// a number and one of them a column. `None` unless exactly one operator in it
/// reads so.
fn computation(table: &Table, name: &str) -> Option<derive::Computation> {
    let term = |side: &str| {
        let side = side.trim();
        let column = column_index(table, side);
        column.map(derive::Term::Column).or_else(|| {
            let number = side.parse::<f64>().ok().filter(|v| v.is_finite());
            number.map(derive::Term::Number)
        })
    };
    let mut found = name.match_indices(['/', '*', '+', '-']).filter_map(|(at, op)| {
        let (left, right) = (term(&name[..at])?, term(&name[at + 1..])?);
        let numbers = matches!((left, right), (derive::Term::Number(_), derive::Term::Number(_)));
        let op = op.chars().next()?;
        (!numbers).then_some(derive::Computation { left, op, right, times: 1.0 })
    });
    found.next().filter(|_| found.next().is_none())
}

/// A ratio of two columns times a plain number, written `100*a/b`, `a/b*100`
/// or `a*100/b`, with the name it is shown under.
fn scaled_ratio(table: &Table, name: &str) -> Option<(derive::Computation, String)> {
    use derive::Term::{Column, Number};
    let term = |side: &str| {
        let side = side.trim();
        let column = column_index(table, side);
        column.map(Column).or_else(|| {
            side.parse::<f64>().ok().filter(|v| v.is_finite()).map(Number)
        })
    };
    let ops: Vec<(usize, &str)> = name.match_indices(['/', '*']).collect();
    let mut found = Vec::new();
    for (i, &(at, first)) in ops.iter().enumerate() {
        for &(next, second) in &ops[i + 1..] {
            let sides = [&name[..at], &name[at + 1..next], &name[next + 1..]];
            let [Some(a), Some(b), Some(c)] = sides.map(term) else {
                continue;
            };
            let (left, right, times) = match (a, first, b, second, c) {
                (Number(n), "*", Column(x), "/", Column(y))
                | (Column(x), "/", Column(y), "*", Number(n))
                | (Column(x), "*", Number(n), "/", Column(y)) => (Column(x), Column(y), n),
                _ => continue,
            };
            let written = format!(
                "{} {first} {} {second} {}",
                sides[0].trim(),
                sides[1].trim(),
                sides[2].trim()
            );
            found.push((derive::Computation { left, op: '/', right, times }, written));
        }
    }
    let one = found.len() == 1;
    found.pop().filter(|_| one)
}

/// What one name given to `-y` stands for.
enum Y {
    Column(usize),
    /// And the name it is shown under, where it is not `a op b`.
    Computed(derive::Computation, Option<String>),
    /// The rows of one value: `-y COL=VALUE`.
    Rows(Column),
}

/// The two columns of times of a computation between them.
fn times_of(table: &Table, c: &derive::Computation) -> Option<(usize, usize)> {
    let time = |t: derive::Term| match t {
        derive::Term::Column(i) => (table.columns[i].kind == Kind::Time).then_some(i),
        derive::Term::Number(_) => None,
    };
    time(c.left).zip(time(c.right))
}

/// A column of that name, else a computation from two columns.
fn resolve_y(table: &Table, name: &str) -> Result<Y> {
    let error = match resolve(table, "-y", name) {
        Ok(i) => return Ok(Y::Column(i)),
        Err(e) => e,
    };
    let found = computation(table, name)
        .map(|c| (c, None))
        .or_else(|| scaled_ratio(table, name).map(|(c, written)| (c, Some(written))));
    let Some((c, written)) = found else {
        return Err(if name.contains(['/', '*', '+', '-']) {
            error.hint("for a ratio pass two existing columns: -y 'A/B'")
        } else {
            error
        });
    };
    // A side that holds no number at all is named, not left as rows of gaps.
    for side in [c.left, c.right] {
        if let derive::Term::Column(i) = side {
            let numberless = table.columns[i].values.iter().all(|v| match v {
                Value::Text(s) => parse_number(s).is_none(),
                _ => true,
            });
            let column = &table.columns[i];
            let between = c.op == '-' && times_of(table, &c).is_some();
            if !between && (column.kind == Kind::Time || (column.kind == Kind::Text && numberless)) {
                check_numeric(table, i, "-y")?;
            }
        }
    }
    Ok(Y::Computed(c, written))
}

/// The `-y` values: each is a column name, a computation such as `a/b`, or a
/// comma list of these. A computed one is appended to the table as a column.
/// With `percent`, a column over a column is times 100 and says so; the second
/// list names those, as they were asked for.
fn resolve_ys(
    table: &mut Table,
    values: &[String],
    percent: bool,
    unit: Option<&str>,
) -> Result<(Vec<usize>, Vec<String>, Option<derive::Elapsed>)> {
    let mut asked = Vec::new();
    for value in values {
        if let Some(i) = table.columns.iter().position(|c| c.name == *value) {
            asked.push(Y::Column(i));
            continue;
        }
        for name in value.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            asked.push(match yes_no(table, name)? {
                Some(column) => Y::Rows(column),
                None => resolve_y(table, name)?,
            });
        }
    }
    // Appended only now, so that no error lists a computed column as the file's.
    let several = asked.len() > 1;
    let mut ys = Vec::new();
    let mut scaled = Vec::new();
    let mut elapsed = None;
    for y in asked {
        ys.push(match y {
            Y::Column(i) => i,
            Y::Computed(c, _) if c.op == '-' && times_of(table, &c).is_some() => {
                let (later, earlier) = times_of(table, &c).unwrap_or_default();
                let between = derive::elapsed(table, later, earlier, unit).ok_or_else(|| {
                    Error::new(format!(
                        "--unit {}: the time between two columns is in s, min, h or days",
                        unit.unwrap_or_default()
                    ))
                    .hint("for example: --unit min, or leave --unit out")
                })?;
                let column = between.column;
                elapsed = Some(between);
                column
            }
            Y::Rows(column) => {
                table.columns.push(column);
                table.columns.len() - 1
            }
            Y::Computed(mut c, mut written) => {
                let columns = matches!(
                    (c.left, c.right),
                    (derive::Term::Column(_), derive::Term::Column(_))
                );
                if let (true, '/', true, None, derive::Term::Column(a), derive::Term::Column(b)) =
                    (percent, c.op, columns, &written, c.left, c.right)
                {
                    let (a, b) = (&table.columns[a].name, &table.columns[b].name);
                    c.times = 100.0;
                    scaled.push(format!("{a}/{b}"));
                    written = Some(format!("{a} / {b}, in percent"));
                }
                let notes = table.notes.len();
                let i = derive::append(table, c, written);
                // Beside other series the rows are left out of this one only.
                if several && table.notes.len() > notes {
                    let of = format!("left out of {}:", table.columns[i].name);
                    table.notes[notes] = table.notes[notes].replacen("left out:", &of, 1);
                }
                i
            }
        });
    }
    let mut seen = std::collections::HashSet::new();
    ys.retain(|&y| seen.insert(y));
    Ok((ys, scaled, elapsed))
}

/// `-y COL=VALUE`: a column that is 100 on the rows where COL is VALUE and 0 on
/// the others, so that its mean is the percent of rows. `None` where the text
/// is no such thing.
fn yes_no(table: &Table, text: &str) -> Result<Option<Column>> {
    if column_index(table, text).is_some() {
        return Ok(None);
    }
    let found = text.match_indices('=').find_map(|(at, _)| {
        let column = column_index(table, text[..at].trim())?;
        Some((&table.columns[column], text[at + 1..].trim()))
    });
    let Some((column, wanted)) = found else {
        return Ok(None);
    };
    let cells: Vec<Option<String>> = (0..table.row_count)
        .map(|row| {
            (column.values[row] != Value::Null).then(|| chart::bar::name_of(column, row))
        })
        .collect();
    let number = parse_number(wanted).map(|n| n.0);
    let is = |row: usize, cell: &str| match (&column.values[row], number) {
        (Value::Num(v), Some(n)) => *v == n,
        _ => cell.trim().eq_ignore_ascii_case(wanted),
    };
    let missing = wanted.is_empty();
    let values: Vec<Value> = cells
        .iter()
        .enumerate()
        .map(|(row, cell)| match cell {
            Some(cell) => Value::Num(if is(row, cell) { 100.0 } else { 0.0 }),
            None if missing => Value::Num(100.0),
            None => Value::Null,
        })
        .collect();
    if !values.contains(&Value::Num(100.0)) {
        let mut seen: Vec<&str> = Vec::new();
        let mut fresh = std::collections::HashSet::new();
        for cell in cells.iter().flatten() {
            if fresh.insert(cell.as_str()) {
                seen.push(cell);
            }
        }
        let mut held: Vec<String> =
            seen.iter().take(8).map(|v| crate::width::truncate(v, 30)).collect();
        if seen.len() > held.len() {
            held.push(format!("and {} more", seen.len() - held.len()));
        }
        return Err(Error::new(format!("-y {text}: '{}' is never '{wanted}'", column.name))
            .hint(format!("its values: {}", held.join(", "))));
    }
    Ok(Some(Column {
        name: if missing {
            format!("{}=missing", column.name)
        } else {
            format!("{}={wanted}", column.name)
        },
        kind: Kind::Number,
        values,
        unit: Some(crate::num::Unit::Percent),
    }))
}

/// The first cells of a text column that are not numbers.
fn bad_cells(table: &Table, column: usize, most: usize) -> Vec<String> {
    table.columns[column]
        .values
        .iter()
        .enumerate()
        .filter_map(|(row, v)| match v {
            Value::Text(s) if parse_number(s).is_none() => {
                let line = table
                    .lines
                    .get(row)
                    .map_or(String::new(), |l| format!(" (line {l})"));
                let text = crate::width::truncate(s, 30);
                Some(format!("row {}{line}: '{text}'", row + 1))
            }
            _ => None,
        })
        .take(most)
        .collect()
}

fn check_numeric(table: &Table, y: usize, flag: &str) -> Result<()> {
    let column = &table.columns[y];
    match column.kind {
        Kind::Number => Ok(()),
        Kind::Time => Err(Error::new(format!(
            "column '{}' holds times, not numbers",
            column.name
        ))
        .hint(column_list(table))
        .hint(format!("pass a number column to {flag}"))),
        Kind::Text => {
            let mut e = Error::new(format!("column '{}' is not numeric", column.name));
            for cell in bad_cells(table, y, 3) {
                e = e.hint(cell);
            }
            // Two answers, as yes and no: the share of rows with one is a number.
            let mut answers: Vec<&str> = column
                .values
                .iter()
                .filter_map(|v| match v {
                    Value::Text(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            answers.sort_unstable();
            answers.dedup();
            if let [a, b] = answers[..] {
                let pair = [a.to_lowercase(), b.to_lowercase()];
                let asked = [("no", "yes"), ("false", "true"), ("n", "y")].iter().find_map(|&(no, yes)| {
                    let of = |word: &str| pair.iter().position(|p| p == word);
                    of(no).and(of(yes)).map(|i| [a, b][i])
                });
                if let Some(asked) = asked {
                    return Err(e.hint(format!(
                        "for the share of rows that are '{asked}': -y {}={asked}",
                        column.name
                    )));
                }
            }
            let mixed = column.values.iter().any(|v| matches!(v, Value::Text(s) if parse_number(s).is_some()));
            let e = e.hint("leave the cell empty for a gap");
            Err(if mixed { e.hint("or name what stands for missing: --na VALUE") } else { e })
        }
    }
}

/// Explain a text column that is nearly all numbers.
fn near_number_hint(table: &Table) -> Option<String> {
    table
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == Kind::Text)
        .find_map(|(i, c)| {
            let present = c.values.iter().filter(|v| **v != Value::Null).count();
            let bad = bad_cells(table, i, usize::MAX);
            (bad.len() * 2 < present).then(|| format!("'{}' is text because of {}", c.name, bad[0]))
        })
}

fn numbers(table: &Table, skip: &[usize]) -> Vec<usize> {
    table
        .columns
        .iter()
        .enumerate()
        .filter(|(i, c)| c.kind == Kind::Number && !c.is_empty() && !skip.contains(i))
        .map(|(i, _)| i)
        .collect()
}

#[derive(PartialEq, Eq, Hash)]
enum XKey<'a> {
    Time(i64),
    Num(u64),
    Text(&'a str),
}

/// A row's x, as told from any other: a label may round two times to one.
fn x_key(column: &Column, row: usize) -> Option<XKey<'_>> {
    match column.values.get(row)? {
        Value::Null => None,
        Value::Time { ms, .. } => Some(XKey::Time(*ms)),
        Value::Num(n) => Some(XKey::Num(if *n == 0.0 {
            0.0f64.to_bits()
        } else {
            n.to_bits()
        })),
        Value::Text(text) => Some(XKey::Text(text.as_str())),
    }
}

/// How the rows of a line chart share their x values: those with a value and
/// the x values they stand on, where at least half of these carry two rows or
/// more of one of `ys`. A few rows at one time are still one series.
fn shared_x(table: &Table, x: usize, ys: &[usize]) -> Option<(usize, usize)> {
    let column = &table.columns[x];
    // Fast path: strictly monotonic numeric/time x has no duplicate x values.
    let strictly_ordered = match column.kind {
        Kind::Time => {
            let mut prev: Option<i64> = None;
            let (mut inc, mut dec) = (true, true);
            for v in &column.values {
                if let Value::Time { ms, .. } = *v {
                    if let Some(p) = prev {
                        inc &= p < ms;
                        dec &= p > ms;
                        if !inc && !dec {
                            break;
                        }
                    }
                    prev = Some(ms);
                }
            }
            inc || dec
        }
        Kind::Number => {
            let mut prev: Option<f64> = None;
            let (mut inc, mut dec) = (true, true);
            for v in &column.values {
                if let Value::Num(n) = *v {
                    if let Some(p) = prev {
                        inc &= p < n;
                        dec &= p > n;
                        if !inc && !dec {
                            break;
                        }
                    }
                    prev = Some(n);
                }
            }
            inc || dec
        }
        Kind::Text => false,
    };
    if strictly_ordered {
        return None;
    }
    let pooled = ys.iter().any(|&y| {
        let mut held = std::collections::HashMap::with_capacity(table.row_count);
        (0..table.row_count)
            .filter(|&row| table.columns[y].values[row] != Value::Null)
            .filter_map(|row| x_key(column, row))
            .for_each(|at| *held.entry(at).or_insert(0usize) += 1);
        !held.is_empty() && held.values().filter(|&&n| n > 1).count() * 2 >= held.len()
    });
    if !pooled {
        return None;
    }
    let mut all = std::collections::HashSet::with_capacity(table.row_count);
    let mut rows = 0;
    for row in 0..table.row_count {
        if let Some(at) = x_key(column, row) {
            all.insert(at);
            rows += 1;
        }
    }
    Some((rows, all.len()))
}

/// The column whose values tell apart the rows that share an x: the only text
/// column that with x names every row once. With it, how many rows share each
/// x, or 0 where they differ.
fn told_apart(table: &Table, x: usize) -> Option<(usize, usize)> {
    let mut shared = std::collections::HashMap::new();
    for row in 0..table.row_count {
        if let Some(at) = x_key(&table.columns[x], row) {
            *shared.entry(at).or_insert(0usize) += 1;
        }
    }
    let most = shared.values().copied().max().filter(|&n| n > 1)?;
    let mut found = (0..table.columns.len()).filter(|&i| {
        let column = &table.columns[i];
        let mut seen = std::collections::HashSet::new();
        i != x
            && column.kind == Kind::Text
            && (0..table.row_count).all(|row| {
                seen.insert((x_key(&table.columns[x], row), column.label(row)))
            })
    });
    let by = found.next().filter(|_| found.next().is_none())?;
    let mut held = std::collections::HashMap::new();
    for row in 0..table.row_count {
        if let Some(at) = x_key(&table.columns[x], row) {
            held.entry(at).or_insert_with(std::collections::HashSet::new).insert(table.columns[by].label(row));
        }
    }
    if held.values().filter(|values| values.len() > 1).count() * 2 < held.len() {
        return None;
    }
    let even = shared.values().all(|&n| n == most);
    Some((by, if even { most } else { 0 }))
}

/// The most points a line of means has before a longer period is taken.
const MOST_MEANS: usize = 100;

/// Make one row of the rows of each time, or of each longer period where there
/// are too many times, every `ys` its mean there: what the line of a file with
/// several rows at a time is drawn from. Returns the rows as they were, of the
/// first of `ys`. None where x is no time: the rows are left as they are.
fn averaged(table: &mut Table, x: usize, ys: &[usize], zone: &Zone) -> Option<chart::Rows> {
    let time = |v: &Value| match *v {
        Value::Time { ms, .. } => Some(ms),
        _ => None,
    };
    let column = &table.columns[x];
    let mut order: Vec<(i64, usize)> =
        (0..table.row_count).filter_map(|row| Some((time(&column.values[row])?, row))).collect();
    order.sort_unstable();
    let dates = order.iter().all(|o| zone.wall_ms(o.0).rem_euclid(86_400_000) == 0);
    let periods: &[&'static str] = match dates {
        true => &["day", "week", "month", "quarter", "year"],
        false => &["time", "hour", "day", "week", "month", "quarter", "year"],
    };
    let key = |period: &str, ms: i64| match period {
        "time" => ms,
        _ => chart::period_key(period, zone, ms as f64),
    };
    let count = |period: &str| 1 + order.windows(2).filter(|w| key(period, w[0].0) != key(period, w[1].0)).count();
    let by = periods.iter().copied().find(|p| count(p) <= MOST_MEANS).unwrap_or("year");
    let held: Vec<(f64, f64)> = order
        .iter()
        .filter_map(|&(ms, row)| match table.columns[*ys.first()?].values[row] {
            Value::Num(v) => Some((ms as f64, v)),
            _ => None,
        })
        .collect();
    if held.is_empty() {
        return None;
    }
    let runs: Vec<&[(i64, usize)]> = order.chunk_by(|a, b| key(by, a.0) == key(by, b.0)).collect();
    let first: Vec<usize> = runs.iter().map(|run| run[0].1).collect();
    let means: Vec<Vec<Value>> = ys
        .iter()
        .map(|&y| {
            let mean = |run: &&[(i64, usize)]| {
                let values: Vec<f64> = run
                    .iter()
                    .filter_map(|o| match table.columns[y].values[o.1] {
                        Value::Num(v) => Some(v),
                        _ => None,
                    })
                    .collect();
                let sum: f64 = values.iter().map(|v| v / values.len() as f64).sum();
                match values.is_empty() {
                    true => Value::Null,
                    false => Value::Num(crate::num::tidy(sum)),
                }
            };
            runs.iter().map(mean).collect()
        })
        .collect();
    let rows = table.row_count;
    for column in &mut table.columns {
        column.values = first.iter().map(|&row| column.values[row].clone()).collect();
    }
    for (&y, means) in ys.iter().zip(means) {
        table.columns[y].values = means;
    }
    if table.lines.len() == rows {
        table.lines = first.iter().map(|&row| table.lines[row]).collect();
    }
    table.row_count = first.len();
    Some(chart::Rows { by, held })
}

/// What is said of rows that share an x with nothing to tell them apart.
fn pooled_note(table: &Table, x: usize, (rows, at): (usize, usize), by: Option<&str>) -> String {
    let column = &table.columns[x];
    let dates = column.kind == Kind::Time
        && column.values.iter().all(|v| match *v {
            Value::Time { ms, .. } => ms.rem_euclid(86_400_000) == 0,
            _ => true,
        });
    let (one, several) = match column.kind {
        Kind::Time if dates => ("date".to_string(), "dates".to_string()),
        Kind::Time => ("time".to_string(), "times".to_string()),
        _ => (format!("value of {}", column.name), format!("values of {}", column.name)),
    };
    let s = if at == 1 { one.clone() } else { several };
    let count = |n: usize| crate::num::group_thousands(&n.to_string());
    let how = match by {
        Some(by) => format!("the line is the mean of each {by}"),
        None => format!("several rows share a {one} and the line pools them"),
    };
    format!("{} rows on {} {s}: {how}", count(rows), count(at))
}

/// What the stats of pooled lines may give: counts, ends of the values, means
/// of all the rows or of a period of them, and how the columns are drawn. The
/// first, the last, the changes and the levels up to a date are those of
/// whichever rows the file has there.
fn unpooled(lines: &mut Vec<String>) {
    let kept = [": n=", " noisy: ", " mean by ", " gaps: ", "columns: ", "hint: "];
    lines.retain(|l| kept.iter().any(|w| l.contains(w)));
    for line in lines.iter_mut() {
        if line.contains(" noisy: ") {
            if let Some(at) = line.find("; mean ") {
                line.truncate(at);
            }
        }
        if let (Some(a), Some(b)) = (line.find(" first="), line.find(" min=")) {
            if a < b {
                line.replace_range(a..b, "");
            }
        }
        if let Some(at) = line.find(" last=") {
            line.truncate(at);
        }
    }
}

/// Whether there are number columns beside `skip` and every one is an id by
/// its name.
fn only_ids(table: &Table, skip: &[usize]) -> bool {
    let found = numbers(table, skip);
    !found.is_empty() && found.iter().all(|&i| id_name(&table.columns[i].name).is_some())
}

/// Whether the table is readings over a count: eight rows or more of three or
/// more number columns, the first of them (a round, a step, a year) rising at
/// every row.
fn counted(table: &Table) -> bool {
    let columns = &table.columns;
    if table.row_count < 8 || columns.len() < 3 || columns.iter().any(|c| c.kind != Kind::Number) {
        return false;
    }
    let count: Vec<f64> = columns[0]
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Num(n) => Some(*n),
            _ => None,
        })
        .collect();
    count.len() == table.row_count && count.windows(2).all(|w| w[0] < w[1])
}

/// How a number column runs down the rows: nothing unless it rises at every
/// row, then whether it rises by the same step each time (a minute, a round).
fn rising(table: &Table, i: usize) -> Option<bool> {
    let column = &table.columns[i];
    if column.kind != Kind::Number {
        return None;
    }
    let v: Vec<f64> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Num(n) => Some(*n),
            _ => None,
        })
        .collect();
    if v.len() != table.row_count || v.len() < 3 || !v.windows(2).all(|w| w[0] < w[1]) {
        return None;
    }
    let step = v[1] - v[0];
    Some(v.windows(2).all(|w| (w[1] - w[0] - step).abs() <= step * 1e-9))
}

/// Whether the numbers of `x` go to and fro down the rows of the groups of
/// `by`, and few rows share one: a measure, not a step that lines run along.
fn scattered(table: &Table, x: usize, by: usize) -> bool {
    let column = &table.columns[x];
    if column.kind != Kind::Number || crate::data::is_period(column) {
        return false;
    }
    let mut last: std::collections::HashMap<Option<String>, f64> = std::collections::HashMap::new();
    let mut values = std::collections::HashSet::new();
    let (mut rows, mut back) = (0, 0);
    for (row, v) in column.values.iter().enumerate() {
        if let Value::Num(v) = *v {
            rows += 1;
            values.insert(v.to_bits());
            let before = last.insert(table.columns[by].label(row), v);
            back += usize::from(before.is_some_and(|b| b > v));
        }
    }
    back * 5 >= rows && values.len() * 8 >= rows
}

fn auto_kind(table: &Table, x: Option<usize>, ys: &[usize], by: Option<usize>) -> Result<&'static str> {
    if let Some(by) = by {
        // A measure on the x axis is no way that lines run along: its rows are
        // points, in a colour for each group.
        let measured = x.filter(|_| ys.len() == 1).is_some_and(|x| scattered(table, x, by));
        return Ok(if measured { "scatter" } else { "line" });
    }
    // A log is a run: its numbers over its step, its time or its line number.
    if let (Some(log_x), None) = (table.log_x, x) {
        if !(ys.is_empty() && numbers(table, &[log_x]).is_empty()) {
            return Ok("line");
        }
    }
    let skip: Vec<usize> = x.into_iter().collect();
    // Ids alone are nothing to draw: the rows are counted, by time or name.
    let named_kind = |c: &crate::data::Column| c.kind != Kind::Number;
    if ys.is_empty() && only_ids(table, &skip) && table.columns.iter().any(named_kind) {
        return Ok("bar");
    }
    let found = if ys.is_empty() {
        // Beside a column of names a running number is no value; without one
        // it may be the x, so only its name can rule a column out.
        let all = numbers(table, &skip);
        let named = table.columns.iter().any(|c| c.kind == Kind::Text);
        let values: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&i| {
                let column = &table.columns[i];
                if named { numbering(column) } else { id_name(&column.name) }.is_none()
            })
            .collect();
        if values.is_empty() { all } else { values }
    } else {
        ys.to_vec()
    };
    let time = match x {
        Some(i) => table.columns[i].kind == Kind::Time,
        None => table.columns.iter().any(|c| c.kind == Kind::Time),
    };
    let period = match x {
        Some(i) => crate::data::is_period(&table.columns[i]),
        None => table.columns.iter().any(crate::data::is_period),
    };
    if (time || period) && !found.is_empty() {
        return Ok("line");
    }
    if ys.is_empty() && x.is_none_or(|x| x == 0) && counted(table) {
        return Ok("line");
    }
    // The x was named and rises down the rows: several numbers over it are
    // lines, and so is one number over an even step. One number over uneven
    // values stays a scatter.
    if let Some(even) = x.and_then(|i| rising(table, i)) {
        if found.len() >= 2 || (found.len() == 1 && even) {
            return Ok("line");
        }
    }
    // Times and no numbers at all: the rows are what there is to count.
    if time && ys.is_empty() && found.is_empty() && near_number_hint(table).is_none() {
        return Ok("bar");
    }
    let texts = match x {
        Some(i) => usize::from(table.columns[i].kind == Kind::Text),
        None => table.columns.iter().filter(|c| c.kind == Kind::Text).count(),
    };
    match (texts, found.len()) {
        (1, 1) => Ok("bar"),
        (0, 1) if x.is_some() => Ok("scatter"),
        (0, 1) if !time => Ok("hist"),
        (0, 2) if x.is_none() && !time => Ok("scatter"),
        _ => {
            let mut e =
                Error::new("cannot tell which chart to draw").hint(column_list(table));
            if let Some(h) = near_number_hint(table) {
                e = e.hint(h);
            }
            let src = if table.source_name == "stdin" {
                String::new()
            } else {
                format!(" {}", quote_arg(&table.source_name))
            };
            let first_text = table.columns.iter().find(|c| c.kind == Kind::Text);
            let first_num = table
                .columns
                .iter()
                .find(|c| c.kind == Kind::Number && !c.is_empty());
            let mut nums = table
                .columns
                .iter()
                .filter(|c| c.kind == Kind::Number && !c.is_empty());
            let suggestion = match (first_text, first_num) {
                (Some(t), Some(n)) => format!(
                    "trend bar{src} -x {} -y {}",
                    quote_arg(&t.name),
                    quote_arg(&n.name)
                ),
                (Some(t), None) => format!("trend bar{src} -x {}", quote_arg(&t.name)),
                (None, Some(_)) => match (nums.next(), nums.next()) {
                    (Some(a), Some(b)) => format!(
                        "trend scatter{src} -x {} -y {}",
                        quote_arg(&a.name),
                        quote_arg(&b.name)
                    ),
                    (Some(a), None) => format!("trend hist{src} -y {}", quote_arg(&a.name)),
                    _ => format!("trend bar{src} -x COL"),
                },
                (None, None) => match table.columns.first() {
                    Some(c) => format!("trend bar{src} -x {}", quote_arg(&c.name)),
                    None => format!("trend line{src} -x COL -y COL"),
                },
            };
            Err(e.hint(format!("pass the kind and columns, such as: {suggestion}")))
        }
    }
}

fn line_spec(
    table: &Table,
    x: Option<usize>,
    ys: Vec<usize>,
    by: Option<usize>,
) -> Result<LineSpec> {
    Ok(line_columns(table, x, ys, by)?.0)
}

/// Words of a column's name that say it is a line to compare others with.
const REFERENCES: [&str; 14] = [
    "slo", "sla", "limit", "target", "budget", "threshold", "goal", "quota", "cap", "capacity",
    "max", "min", "baseline", "expected",
];

/// The number columns a line chart takes unasked, and what it says of those it
/// leaves: ids, running numbers, and beside others a value that never changes.
fn line_values(table: &Table, all: Vec<usize>) -> (Vec<usize>, Option<String>) {
    let always = |i: usize| {
        // A limit or a goal is there to be compared with, though it is flat.
        let name = table.columns[i].name.to_lowercase();
        if name.split(|c: char| !c.is_alphanumeric()).any(|w| REFERENCES.contains(&w)) {
            return None;
        }
        let values = &table.columns[i].values;
        let mut present = values.iter().filter_map(|v| match v {
            Value::Num(n) => Some(*n),
            _ => None,
        });
        let first = present.next()?;
        let mut more = present.peekable();
        (more.peek().is_some() && more.all(|v| v == first)).then_some(first)
    };
    let why = |i: usize| {
        numbering(&table.columns[i])
            .map(str::to_string)
            .or_else(|| always(i).map(|v| format!("always {}", crate::num::full_grouped(v))))
    };
    let kept: Vec<usize> = all.iter().copied().filter(|&i| why(i).is_none()).collect();
    if kept.is_empty() {
        return (without_ids(table, all), None);
    }
    let left: Vec<String> = all
        .iter()
        .filter_map(|&i| Some(format!("{} ({})", table.columns[i].name, why(i)?)))
        .collect();
    let note = (!left.is_empty()).then(|| {
        if left.len() > 8 {
            format!("left out: {}, and {} more", left[..8].join(", "), left.len() - 8)
        } else {
            format!("left out: {}", left.join(", "))
        }
    });
    (kept, note)
}

/// A table that is one column of numbers has nothing to draw them against:
/// give it the rows, counted from 1.
fn number_rows(table: &mut Table) {
    if table.columns.len() != 1 || table.columns[0].kind != Kind::Number || table.columns[0].name == chart::line::ROW_X {
        return;
    }
    push_rows(table);
}

/// Give the table a column of its rows, counted from 1, as the x.
fn push_rows(table: &mut Table) {
    table.log_x = Some(table.columns.len());
    table.columns.push(crate::data::Column {
        name: chart::line::ROW_X.to_string(),
        kind: Kind::Number,
        values: (1..=table.row_count).map(|n| Value::Num(n as f64)).collect(),
        unit: None,
    });
}

/// The rows as x: for `-x row` where no column is called that, and for a line
/// chart of number columns none of which can be the x.
fn row_as_x(args: &Args, table: &mut Table) {
    let line = args.kind.as_deref() == Some("line");
    if args.vs.is_some() || args.per.is_some() || table.columns.iter().any(|c| c.name.trim().eq_ignore_ascii_case(chart::line::ROW_X)) {
        return;
    }
    let asked = args.x.as_deref().is_some_and(|x| x.trim().eq_ignore_ascii_case(chart::line::ROW_X));
    let without = || {
        let split = args.by.as_deref().or(args.facet.as_deref()).and_then(|n| resolve(table, "--by", n).ok());
        let ys = number_columns(args, table);
        let one = if split.is_some() { ys.into_iter().take(1).collect() } else { ys };
        let skip: Vec<usize> = split.into_iter().collect();
        !numbers(table, &skip).is_empty()
            && line_columns(table, None, one, split).is_err_and(|e| e.message == NO_X)
    };
    if asked && (line || args.kind.is_none()) || line && args.x.is_none() && without() {
        push_rows(table);
    }
}

/// What a line chart says of a table with no column to draw along.
const NO_X: &str = "cannot tell which column is x";

fn line_columns(
    table: &Table,
    x: Option<usize>,
    ys: Vec<usize>,
    by: Option<usize>,
) -> Result<(LineSpec, Option<String>)> {
    let one_y = |ys: &[usize]| {
        if by.is_none() || ys.len() <= 1 {
            return Ok(());
        }
        let names: Vec<&str> = ys.iter().map(|&y| table.columns[y].name.as_str()).collect();
        Err(Error::new(format!(
            "--by needs exactly one y column, got {}: {}",
            names.len(),
            names.join(", ")
        ))
        .hint(format!("pass one: -y {}", quote_arg(names[0]))))
    };
    one_y(&ys)?;
    let x = x
        .or_else(|| table.log_x.filter(|x| !ys.contains(x) && Some(*x) != by))
        .or_else(|| {
            table
                .columns
                .iter()
                .enumerate()
                .position(|(i, c)| c.kind == Kind::Time && Some(i) != by)
        })
        .or_else(|| {
            let first = (0..table.columns.len()).find(|&i| Some(i) != by)?;
            let column = &table.columns[first];
            let values: Vec<f64> = column
                .values
                .iter()
                .filter_map(|v| match v {
                    Value::Num(n) => Some(*n),
                    _ => None,
                })
                .collect();
            let monotonic = values.windows(2).all(|w| w[0] <= w[1])
                || values.windows(2).all(|w| w[0] >= w[1]);
            let ordinal = column.kind == Kind::Text;
            // A lone number column is the data, not its x axis.
            let spare = !ys.is_empty() || !numbers(table, &[first]).is_empty();
            (ordinal || (column.kind == Kind::Number && monotonic && spare)).then_some(first)
        })
        .ok_or_else(|| {
            Error::new(NO_X)
                .hint(column_list(table))
                .hint("pass it with -x COL")
        })?;
    let auto_ys = ys.is_empty();
    let (ys, note) = if auto_ys {
        let skip: Vec<usize> = std::iter::once(x).chain(by).chain(table.log_line).collect();
        line_values(table, numbers(table, &skip))
    } else {
        (ys, None)
    };
    if ys.is_empty() {
        let mut e = Error::new("no number column to plot").hint(column_list(table));
        if let Some(h) = near_number_hint(table) {
            e = e.hint(h);
        }
        return Err(e.hint("pass one with -y COL"));
    }
    one_y(&ys)?;
    let spec = LineSpec {
        x,
        ys,
        by,
        auto_ys,
    };
    Ok((spec, note))
}

/// Columns are chosen as for `--by`, with the facet column in its place.
fn facet_spec(
    table: &Table,
    x: Option<usize>,
    ys: Vec<usize>,
    facet: usize,
    free: bool,
) -> Result<FacetSpec> {
    let spec = line_spec(table, x, ys, Some(facet)).map_err(|mut e| {
        e.message = e.message.replace("--by ", "--facet ");
        e
    })?;
    Ok(FacetSpec {
        x: spec.x,
        y: spec.ys[0],
        facet,
        free,
    })
}

/// Every number column, ordered by the time column when there is one.
fn spark_spec(
    table: &Table,
    x: Option<usize>,
    ys: Vec<usize>,
    by: Option<usize>,
) -> Result<SparkSpec> {
    let x = x.or_else(|| {
        (0..table.columns.len()).find(|&i| table.columns[i].kind == Kind::Time && Some(i) != by)
    });
    let auto_ys = ys.is_empty();
    let ys = if auto_ys {
        let skip: Vec<usize> = x.into_iter().chain(by).collect();
        without_ids(table, numbers(table, &skip))
    } else {
        ys
    };
    if ys.is_empty() {
        let mut e = Error::new("no number column to plot").hint(column_list(table));
        if let Some(h) = near_number_hint(table) {
            e = e.hint(h);
        }
        return Err(e.hint("pass one with -y COL"));
    }
    if by.is_some() && ys.len() > 1 {
        let names: Vec<&str> = ys.iter().map(|&y| table.columns[y].name.as_str()).collect();
        return Err(Error::new(format!(
            "--by needs exactly one y column, got {}: {}",
            names.len(),
            names.join(", ")
        ))
        .hint(format!("pass one: -y {}", names[0])));
    }
    Ok(SparkSpec {
        ys,
        by,
        x,
        auto_ys,
    })
}

/// The column that names the bars: `-x`, else a text column, else times.
fn bar_name(table: &Table, x: Option<usize>, ys: &[usize]) -> Option<usize> {
    let first = |kind: Kind| {
        (0..table.columns.len()).find(|&i| table.columns[i].kind == kind && !ys.contains(&i))
    };
    x.or_else(|| first(Kind::Text))
        .or_else(|| first(Kind::Time))
        // The one column left beside the values.
        .or_else(|| {
            let mut rest = (0..table.columns.len()).filter(|i| !ys.contains(i));
            rest.next().filter(|_| !ys.is_empty() && rest.next().is_none())
        })
        // Two columns of numbers: the second over the first.
        .or_else(|| (ys.is_empty() && table.columns.len() == 2).then_some(0))
}

/// The name column (a text column if `-x` is not given) and the value column
/// (`None` counts rows).
fn bar_spec(table: &Table, x: Option<usize>, ys: &[usize], sort: bool) -> Result<BarSpec> {
    if ys.len() > 1 {
        let names: Vec<&str> = ys.iter().map(|&y| table.columns[y].name.as_str()).collect();
        return Err(Error::new(format!(
            "bar draws one y column, got {}: {}",
            ys.len(),
            names.join(", ")
        ))
        .hint(format!("pass one: -y {}", quote_arg(names[0]))));
    }
    let name = bar_name(table, x, ys).ok_or_else(|| {
        Error::new("cannot tell which column names the bars")
            .hint(column_list(table))
            .hint("pass it with -x COL")
    })?;
    let value = match ys.first() {
        Some(&y) => Some(y),
        None => chart::bar::unasked_value(table, name, None)?,
    };
    Ok(BarSpec { name, value, sort })
}

/// Two number columns: those named, else the first two there are.
fn scatter_spec(
    table: &Table,
    x: Option<usize>,
    ys: &[usize],
    by: Option<usize>,
) -> Result<ScatterSpec> {
    if ys.len() > 1 {
        return Err(Error::new(format!("scatter draws one y column, got {}", ys.len()))
            .hint(format!("pass one: -y {}", quote_arg(&table.columns[ys[0]].name))));
    }
    let taken: Vec<usize> = x.into_iter().chain(by).chain(ys.first().copied()).collect();
    // Ids and running numbers are passed over while enough is left without.
    let all = numbers(table, &taken);
    let needed = usize::from(x.is_none()) + usize::from(ys.is_empty());
    let values = without_ids(table, all.clone());
    let mut spare = if values.len() >= needed { values } else { all }.into_iter();
    let x = x.or_else(|| spare.next());
    let y = ys.first().copied().or_else(|| spare.next());
    let (Some(x), Some(y)) = (x, y) else {
        return Err(Error::new("scatter needs two number columns")
            .hint(column_list(table))
            .hint("pass them with -x COL -y COL"));
    };
    check_numeric(table, x, "-x")?;
    Ok(ScatterSpec { x, y, by })
}

/// The columns not named by a flag are taken in file order; `-z` must be a
/// number column.
fn heat_spec(table: &Table, x: Option<usize>, ys: &[usize], z: Option<usize>) -> Result<HeatSpec> {
    let usage = || {
        Error::new("heat needs an x, a y and a value column")
            .hint(column_list(table))
            .hint("pass them with -x COL -y COL -z COL")
    };
    if ys.len() > 1 {
        return Err(usage());
    }
    let y = ys.first().copied();
    let named: Vec<usize> = x.into_iter().chain(y).collect();
    let z = z
        .or_else(|| {
            let mut all = numbers(table, &named);
            let id = |&i: &usize| id_name(&table.columns[i].name).is_some();
            if !all.iter().all(id) {
                all.retain(|i| !id(i));
            }
            all.last().copied()
        })
        .ok_or_else(usage)?;
    check_numeric(table, z, "-z")?;
    // An id column is no axis unless named.
    let mut spare = (0..table.columns.len())
        .filter(|&i| !named.contains(&i) && i != z && id_name(&table.columns[i].name).is_none());
    let x = x.or_else(|| spare.next()).ok_or_else(usage)?;
    let y = y.or_else(|| spare.next()).ok_or_else(usage)?;
    Ok(HeatSpec { x, y, z })
}

/// Whether a column of times has more than one hour of the day in it: dates
/// alone have none to fold onto.
fn clocked(table: &Table, i: usize) -> bool {
    let mut hours = table.columns[i].values.iter().filter_map(|v| match v {
        Value::Time { ms, .. } => Some(ms.div_euclid(3_600_000).rem_euclid(24)),
        _ => None,
    });
    let first = hours.next();
    table.columns[i].kind == Kind::Time && hours.any(|h| Some(h) != first)
}

/// The time and value columns of a heat map that folds the time onto weekday
/// and hour: `-x TIME` with a value in `-z` or `-y`, or no column named and a
/// file without two columns of names to cross.
fn folded(
    table: &Table,
    x: Option<usize>,
    ys: &[usize],
    z: Option<usize>,
    // `--sum` or `--mean` asks for a value.
    asked: bool,
) -> Option<(usize, usize)> {
    let kind = |i: usize| table.columns[i].kind;
    let measured = |i: usize| kind(i) == Kind::Number && id_name(&table.columns[i].name).is_none();
    match (x, ys, z) {
        // A time with no y is always folded: nothing else is a second axis.
        (Some(x), [], Some(z)) => (kind(x) == Kind::Time && z != x).then_some((x, z)),
        (Some(x), [y], None) => (clocked(table, x) && measured(*y)).then_some((x, *y)),
        (None, [], z) => {
            let names = (0..table.columns.len())
                .filter(|&i| kind(i) == Kind::Text && (2..=50).contains(&series_of(table, i)))
                .count();
            let time = (0..table.columns.len()).find(|&i| clocked(table, i))?;
            let value = z.or_else(|| {
                let mut all = (0..table.columns.len()).filter(|&i| measured(i));
                let only = all.next().filter(|_| asked);
                only.filter(|_| all.next().is_none())
            })?;
            (names < 2 && measured(value)).then_some((time, value))
        }
        _ => None,
    }
}

/// The columns whose largest value is under a thousandth of the largest of all.
fn far_smaller(table: &Table, ys: &[usize]) -> Vec<usize> {
    let most = |y: usize| {
        table.columns[y].values.iter().fold(0.0f64, |most, v| match v {
            Value::Num(v) if v.is_finite() => most.max(v.abs()),
            _ => most,
        })
    };
    let largest = ys.iter().map(|&y| most(y)).fold(0.0, f64::max);
    ys.iter().copied().filter(|&y| most(y) > 0.0 && most(y) * 1000.0 <= largest).collect()
}

/// Whether no flag says how the rows of a line are put together.
fn draws_rows(args: &Args) -> bool {
    !(args.raw || args.auto || args.per.is_some() || args.sum || args.cumulative || args.cycle.is_some()
        || args.vs.is_some() || args.since.is_some() || args.index || args.ci || args.z.is_some())
}

/// Rows of one series for each column of the plot, from which they are a smear.
const SMEAR: usize = 50;

/// The finest period whose means fit the plot, where a series has far more
/// rows than it has columns.
fn crowded_period(table: &Table, time: usize, by: Option<usize>, width: usize) -> Option<crate::time::Per> {
    let series = by.map_or(1, |by| series_of(table, by)).max(1);
    if table.row_count / series < SMEAR * width {
        return None;
    }
    let times = table.columns[time].values.iter().filter_map(|v| match v {
        Value::Time { ms, .. } => Some(*ms),
        _ => None,
    });
    let (min, max) = times.fold((i64::MAX, i64::MIN), |(a, b), t| (a.min(t), b.max(t)));
    let periods = |per: &crate::time::Per| per.index(max) - per.index(min) + 1;
    crate::time::Per::ALL.into_iter().find(|p| periods(p) <= 4 * width as i64).filter(|p| periods(p) >= 12)
}

/// Whether the median of one group is ten times another's, of a table of
/// period, group and value.
fn tenfold(table: &Table) -> bool {
    let [_, group, value] = &table.columns[..] else { return false };
    let mut held: std::collections::HashMap<String, Vec<f64>> = std::collections::HashMap::new();
    for (row, v) in value.values.iter().enumerate() {
        if let (Some(name), Value::Num(v)) = (group.label(row), v) {
            held.entry(name).or_default().push(*v);
        }
    }
    let middle = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[0] > 0.0).then(|| chart::hist::percentile(&v, 0.5))
    };
    let Some(medians) = held.into_values().map(middle).collect::<Option<Vec<f64>>>() else { return false };
    let (low, high) = crate::stats::range(medians.iter().copied());
    medians.len() > 1 && high >= 10.0 * low
}

/// The most `--by` series that `--auto` draws on one plot.
const ONE_PLOT: usize = 4;

/// How many series `--by` this column makes.
fn series_of(table: &Table, by: usize) -> usize {
    let column = &table.columns[by];
    (0..table.row_count)
        .map(|row| chart::group::GroupLabel::of(column, row))
        .collect::<std::collections::HashSet<_>>()
        .len()
}

fn env_number(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|&n| n > 0)
}

fn width(args: &Args, stdout_is_terminal: bool) -> usize {
    args.width
        .or_else(|| env_number("TREND_WIDTH"))
        .or_else(|| stdout_is_terminal.then(|| env_number("COLUMNS")).flatten())
        .unwrap_or(80)
        .clamp(40, 200)
}

/// `now` against the `--vs` file, as lines or bars.
fn versus_frame(
    args: &Args,
    now: &Table,
    kind: &str,
    x: Option<usize>,
    ys: &[usize],
    options: &Options,
    percent: bool,
) -> Result<Frame> {
    let file = args.vs.as_deref().unwrap_or_default();
    if file == "-" {
        return Err(Error::new("--vs needs a file: stdin is the chart's own input")
            .hint("trend line now.csv --vs before.csv"));
    }
    let mut before = load::read(Some(file), &mut std::io::empty())?;
    clean(args, &mut before);
    keep_wheres(&mut before, args).map_err(|e| e.hint(format!("in {file}")))?;
    keep_range(&mut before, args, &options.zone).map_err(|e| e.hint(format!("in {file}")))?;
    if let Some(n) = args.last {
        let x = args.x.as_deref().and_then(|n| resolve(&before, "-x", n).ok());
        last::keep_last(&mut before, n, x);
    }
    let in_before = |e: Error| e.hint(format!("in {file}"));
    // A computed column is computed in the old file too.
    let read = before.notes.len();
    resolve_ys(&mut before, &args.y, percent, args.unit.as_deref()).map_err(in_before)?;
    let same = |flag: &str, column: usize| {
        resolve(&before, flag, &now.columns[column].name).map_err(in_before)
    };

    if kind == "bar" {
        let mut spec = bar_spec(now, x, ys, args.sort)?;
        let mut other = BarSpec {
            name: same("-x", spec.name)?,
            value: spec.value.map(|c| same("-y", c)).transpose()?,
            sort: false,
        };
        // Names that repeat in the old file only: its rows are not added up
        // where those of one file alone would not be.
        let mut counting = None;
        if let Some(y) = spec.value.filter(|_| chart::bar::repeats(&before, other.name)) {
            let column = &now.columns[y];
            let unasked = args.y.is_empty() && !chart::bar::holds_counts(&column.name);
            if unasked || id_name(&column.name).is_some() {
                counting = id_name(&column.name)
                    .filter(|_| !args.y.is_empty())
                    .map(|_| {
                        let rows = [now.row_count, before.row_count]
                            .map(|n| crate::num::group_thousands(&n.to_string()));
                        chart::bar::id_note(&rows.join(" and "), &column.name)
                    });
                (spec.value, other.value) = (None, None);
            }
        }
        if let Some(y) = other.value {
            check_numeric(&before, y, "-y").map_err(in_before)?;
        }
        // Two lines carry the old file's notes; bars take those of the rows
        // left out of its computed column here.
        let mut noted = now.clone();
        noted.notes.extend(counting);
        noted.notes.extend(before.notes[read..].iter().map(|n| format!("{file}: {n}")));
        let now = VersusSide {
            table: &noted,
            spec: &spec,
            file: args.file.as_deref().unwrap_or("stdin"),
        };
        let before = VersusSide {
            table: &before,
            spec: &other,
            file,
        };
        return Ok(chart::bar::render_versus(now, before, options)?.0);
    }

    if ys.len() > 1 {
        return Err(Error::new(format!("--vs draws one y column, got {}", ys.len()))
            .hint(format!("pass one: -y {}", quote_arg(&now.columns[ys[0]].name))));
    }
    // The x and y a plain line chart would take; without an x, the first
    // number column.
    let (x, y) = match line_spec(now, x, ys.to_vec(), None) {
        Ok(spec) if x.is_some() || spec.x != spec.ys[0] => (Some(spec.x), spec.ys[0]),
        other => match ys.first().copied().or_else(|| {
            without_ids(now, numbers(now, &[])).first().copied()
        }) {
            Some(y) if x.is_none() => (None, y),
            _ => return Err(other.err().unwrap_or_else(|| Error::new("pass a column with -y"))),
        },
    };
    let their_y = same("-y", y)?;
    check_numeric(&before, their_y, "-y").map_err(in_before)?;
    let their_x = x.and_then(|x| same("-x", x).ok());
    let table = versus::table(
        versus::Side { table: now, x, y },
        versus::Side {
            table: &before,
            x: their_x,
            y: their_y,
        },
        file,
    )?;
    let spec = LineSpec {
        x: 0,
        ys: vec![1],
        by: Some(2),
        auto_ys: false,
    };
    let options = Options {
        title: options.title.clone().or_else(|| Some(now.columns[y].name.clone())),
        top: None,
        versus: true,
        ..options.clone()
    };
    chart::line::render(&table, &spec, &options)
}

/// Whether a flag was given that only a line chart takes.
/// A line of a few points is upright columns ([`chart::short`]), unless a flag
/// asks for what only a line draws.
fn short_series(
    args: &Args,
    table: &Table,
    spec: &chart::line::LineSpec,
    options: &Options,
) -> Result<Frame> {
    // A line that was named is a line, however few its points.
    let named = args.kind.as_deref() == Some("line") && !args.auto;
    let plain = !(named || args.style.is_some() || args.index || args.since.is_some() || args.no_gap)
        && !(args.log || args.fine || args.follow || args.overlay || args.raw || args.cumulative)
        && args.target.is_none()
        && !options.pooled
        && options.bands.is_empty()
        && options.rows.is_none()
        && !options.versus
        && !options.live;
    let columns = match plain {
        true => chart::short::render(table, spec, options)?,
        false => None,
    };
    match columns {
        Some(frame) => Ok(frame),
        None => chart::line::render(table, spec, options),
    }
}

fn line_only(args: &Args) -> bool {
    args.gap
        || args.index
        || args.since.is_some()
        || args.no_gap
        || args.log
        || args.overlay
        || args.raw
        || args.auto
        || args.own_marks
        || !args.mark.is_empty()
        || args.style == Some(Style::Stroke)
}

/// Whether no flag was given that asks for a line.
fn is_plain(args: &Args) -> bool {
    !(args.index || args.since.is_some())
        && !(args.log || args.logx || args.logy || args.linear || args.fine || args.follow || args.overlay || args.raw || args.auto || args.own_marks || args.style.is_some())
        && args.mark.is_empty()
        && args.vs.is_none()
}

fn draw(args: &Args, input: Input<'_>, stdout_is_terminal: bool) -> Result<String> {
    if args.sort && args.as_is {
        return Err(Error::new("--sort and --as-is cannot be used together").hint("drop one"));
    }
    if let Some(name) = &args.tz {
        Zone::load(name)?;
    }
    if args.file.is_none() && input.is_terminal {
        return Err(Error::new("no input file")
            .hint("trend data.csv")
            .hint("cat data.csv | trend"));
    }
    let image = args.out.as_deref().map(|name| {
        let path = std::path::Path::new(name);
        crate::export::Image::for_path(path).map(|image| (image, path))
    }).transpose()?;
    let mut table = load::read(args.file.as_deref(), input.reader)?;
    if args.format == Some(Format::Live) {
        return explore::live(args, &table);
    }
    if let Some(name) = &args.time {
        let column = resolve(&table, "--time", name)?;
        crate::data::moments::read_as_time(&mut table, column)?;
    }
    clean(args, &mut table);
    let zones = narrow(args, &mut table)?;
    let drawn = draw_table(args, table, zones, stdout_is_terminal)?;
    if let Some((image, path)) = image {
        image.save(&drawn.frame, path)?;
    }
    Ok(print(args, &drawn))
}

/// The columns the flags name for numbers: `-y` and `-z`, and `-x` where the
/// kind measures along it. Names of a kind's rows or groups are none.
fn number_columns(args: &Args, table: &Table) -> Vec<usize> {
    let kind = args.kind.as_deref();
    let along = matches!(kind, None | Some("line" | "scatter" | "density" | "contour" | "fit" | "map" | "surface"));
    let names = matches!(kind, Some("heat" | "timeline" | "checks" | "flow" | "network"));
    let mut found: Vec<usize> = Vec::new();
    found.extend(args.x.iter().filter(|_| along).filter_map(|n| resolve(table, "-x", n).ok()));
    for text in args.y.iter().filter(|_| !names) {
        if let Some(whole) = column_index(table, text) {
            found.push(whole);
            continue;
        }
        for name in text.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match (resolve(table, "-y", name), computation(table, name)) {
                (Ok(i), _) => found.push(i),
                (_, Some(c)) => found.extend([c.left, c.right].iter().filter_map(|t| match t {
                    derive::Term::Column(i) => Some(*i),
                    _ => None,
                })),
                _ => {}
            }
        }
    }
    found.extend(args.z.iter().filter_map(|n| resolve(table, "-z", n).ok()));
    let mut seen = std::collections::HashSet::new();
    found.retain(|i| seen.insert(*i));
    found
}

/// Before any row is chosen: empty the cells that `--na` names, and leave a few
/// words out of a named column of numbers, with their lines in a note.
fn clean(args: &Args, table: &mut Table) {
    // A column that cannot be read as times is an error where a chart is drawn.
    if let Some(Ok(i)) = args.time.as_deref().map(|name| resolve(table, "--time", name)) {
        let _ = crate::data::moments::read_as_time(table, i);
    }
    dirty::name_missing(table, &args.na);
    let named = number_columns(args, table);
    // With no value named every column of numbers is open to be drawn: those
    // with a few odd cells too, but for a column named to part or name rows.
    let open = args.y.is_empty() && args.z.is_none();
    let parts: Vec<usize> = [&args.x, &args.by, &args.facet, &args.label]
        .into_iter()
        .flatten()
        .filter_map(|n| column_index(table, n))
        .collect();
    let others = (0..table.columns.len()).filter(|i| open && !named.contains(i) && !parts.contains(i));
    let looked: Vec<usize> = named.iter().copied().chain(others).collect();
    let left: Vec<_> = looked.iter().filter_map(|&i| Some((i, dirty::mostly_numbers(table, i)?))).collect();
    for (i, bad) in &left {
        let name = table.columns[*i].name.clone();
        table.notes.push(dirty::left_out(bad, (open || left.len() > 1).then_some(&name)));
    }
    let codes: Vec<String> = named.iter().filter_map(|&i| dirty::code_note(table, i)).collect();
    table.notes.extend(codes);
}

/// The zone of the chart: the time column it speaks of, the zone, its name.
type Zones = (Option<usize>, Zone, Option<String>);

/// The rows the chart is asked for: every flag that leaves some out.
fn narrow(args: &Args, table: &mut Table) -> Result<Zones> {
    if args.kind.as_deref() == Some("line") && args.x.is_none() {
        number_rows(table);
    }
    row_as_x(args, table);
    keep_wheres(table, args)?;
    one_moment(table, args)?;
    refuse_unread_dates(table, args)?;
    let (clock, zone, zone_name) = match &args.tz {
        Some(name) => (None, Zone::load(name)?, None),
        None => file_zone(table, args),
    };
    keep_range(table, args, &zone)?;
    if let Some(n) = args.last {
        let x = args.x.as_deref().map(|n| resolve(table, "-x", n));
        let x = x.transpose()?;
        last::keep_last(table, n, x);
    }
    Ok((clock, zone, zone_name))
}

/// A chart, and what of the table it was drawn from.
struct Drawn {
    frame: Frame,
    format: Format,
    kind: String,
    x: Option<usize>,
    ys: Vec<usize>,
    by: Option<usize>,
    /// The columns above are those of the table given, not of counts or of a
    /// second file.
    own: bool,
}

fn print(args: &Args, drawn: &Drawn) -> String {
    let frame = &drawn.frame;
    let mut out = match drawn.format {
        _ if args.stats_only => String::new(),
        Format::Text => frame.to_plain(),
        Format::Ansi => frame.to_ansi(),
        Format::Runs | Format::Live => return frame.to_runs_json(),
    };
    if !frame.meta.stats.is_empty() {
        // The blank line that parts them from a chart.
        if !args.stats_only {
            out.push('\n');
        }
        for line in &frame.meta.stats {
            out.push_str(line);
            out.push('\n');
        }
    }
    if args.ascii { crate::frame::ascii(&out) } else { out }
}

/// Draw rows that [`narrow`] left, and see that what is drawn can be read.
fn draw_table(args: &Args, table: Table, zones: Zones, stdout_is_terminal: bool) -> Result<Drawn> {
    let mut drawn = drawn_table(args, table, zones, stdout_is_terminal)?;
    chart::eye::readable(&mut drawn.frame);
    Ok(drawn)
}

fn drawn_table(args: &Args, mut table: Table, zones: Zones, stdout_is_terminal: bool) -> Result<Drawn> {
    let (clock, zone, zone_name) = zones;
    if let Some(kind) = args.kind.as_deref().filter(|k| chart::models::KINDS.contains(k)) {
        return models::draw(args, kind, &table, stdout_is_terminal);
    }
    if args.positive_label.is_some() {
        return Err(Error::new("--positive works with roc, pr and calibration"));
    }
    if let Some(kind) = args.kind.as_deref().filter(|k| chart::forms::KINDS.contains(k)) {
        return forms::draw(args, kind, &table, (zone, zone_name), stdout_is_terminal);
    }
    if args.turn.is_some() {
        return Err(Error::new("--turn works with surface only").hint("drop --turn"));
    }
    let mut x = args
        .x
        .as_deref()
        .map(|n| resolve(&table, "-x", n))
        .transpose()?;
    let by = args
        .by
        .as_deref()
        .map(|n| resolve(&table, "--by", n))
        .transpose()?;
    let facet = args
        .facet
        .as_deref()
        .map(|n| resolve(&table, "--facet", n))
        .transpose()?;
    let percent = args.unit.as_deref().is_some_and(|u| {
        ["%", "percent", "pct"].contains(&u.trim().to_lowercase().as_str())
    });
    let (mut ys, in_percent, elapsed) = resolve_ys(&mut table, &args.y, percent, args.unit.as_deref())?;
    // A ratio turned into percent is written with the sign, however it was asked.
    let unit = match in_percent.is_empty() {
        true => args.unit.clone(),
        false => Some("%".to_string()),
    };
    // The time between two columns says what it is measured in.
    let unit = unit.or_else(|| elapsed.as_ref().map(|e| e.unit.clone()));
    // A heatmap's y is a set of categories; its numbers come from -z.
    // A histogram's may name the groups, but not when it was meant as numbers.
    let names = |y: usize| match args.kind.as_deref() {
        Some("heat") | Some("timeline") | Some("checks") => true,
        Some("hist") => {
            let present = table.columns[y].values.iter().filter(|v| **v != Value::Null).count();
            let bad = bad_cells(&table, y, usize::MAX).len();
            bad * 2 >= present && !numbers(&table, &[]).is_empty()
        }
        _ => false,
    };
    for &y in ys.iter().filter(|&&y| !names(y)) {
        check_numeric(&table, y, "-y")?;
     }
    // Rows of several groups at the same times are a line each, named or not.
    let split = by.is_none().then(|| {
        let line = matches!(args.kind.as_deref(), None | Some("line")) && facet.is_none();
        // With both columns named the chart is what was asked: no split.
        let named = x.is_some() && !ys.is_empty() && !args.auto;
        let open = line && !named && args.vs.is_none() && args.z.is_none() && table.log_x.is_none();
        open.then(|| more::groups(&table, x, &ys)).flatten()
    });
    let by = match split.flatten() {
        Some((over, by)) => {
            x = x.or(over);
            Some(by)
        }
        None => by,
    };
    // No one chart fits a file passed alone: a look at all of it.
    let overview = |e: Error| if forms::alone(args) { Ok("overview") } else { Err(e) };
    let kind = match args.kind.as_deref() {
        Some(kind) => kind,
        // --log alone is also a distribution's.
        None if args.log && facet.is_none() && args.mark.is_empty() && by.is_none()
            && matches!(auto_kind(&table, x, &ys, by), Ok("hist")) => "hist",
        None if facet.is_some() || line_only(args) => "line",
        // A value per period is a bar each.
        None if args.per.is_some() && !ys.is_empty() => "bar",
        None if args.cycle.is_some() => "bar",
        None if by.is_none() && args.z.is_none() && is_plain(args) && table.log_x.is_none() => {
            let options = Options {
                width: width(args, stdout_is_terminal),
                unit: unit.clone(),
                zone: zone.clone(),
                ..Options::default()
            };
            match more::short(&table, x, &ys, &options) {
                Some((name, value)) => {
                    (x, ys) = (Some(name), vec![value]);
                    "bar"
                }
                None => auto_kind(&table, x, &ys, by).or_else(overview)?,
            }
        }
        None => auto_kind(&table, x, &ys, by).or_else(overview)?,
    };
    if kind == "overview" {
        table.notes.extend(near_number_hint(&table));
        return forms::draw(args, kind, &table, (zone, zone_name), stdout_is_terminal);
    }
    if args.target.is_some() && !matches!(kind, "line" | "bar" | "hist" | "scatter") {
        return Err(Error::new("--target works with line, bar, hist and scatter charts only")
            .hint("drop --target, or use trend line, trend bar, trend hist or trend scatter"));
    }
    // Rows of events by group and period become their counts (or totals), and
    // those are drawn as lines.
    let asked_line = args.kind.as_deref() == Some("line") && args.vs.is_none() && facet.is_none() && args.z.is_none();
    if asked_line && args.cycle.is_some() {
        return Err(Error::new("a line does not fold rows onto weekdays or hours")
            .hint("use trend bar FILE -x DATE --per weekday (or hour), or trend heat"));
    }
    // The grouped counts and totals that lines and bars by period always drew.
    let tallies = matches!(kind, "line" | "bar")
        && by.is_some()
        && args.vs.is_none()
        && args.facet.is_none()
        && args.z.is_none()
        && !args.mean
        && ys.len() == usize::from(args.sum);
    let time = x
        .or_else(|| (0..table.columns.len()).find(|&i| table.columns[i].kind == Kind::Time && Some(i) != by))
        .filter(|&time| Some(time) != by && table.columns[time].kind == Kind::Time);
    // Far more rows than the plot has room for: the mean of each period that
    // fits, and the chart says so. --raw draws the rows.
    let too_many = asked_line || kind == "line" && args.kind.is_none();
    let crowded = match (time, &ys[..]) {
        (Some(time), &[_]) if too_many && !tallies && facet.is_none() && draws_rows(args) => {
            crowded_period(&table, time, by, width(args, stdout_is_terminal))
        }
        _ => None,
    };
    let counted_by = match (args.per.or(crowded), time) {
        (Some(per), Some(time)) if tallies || asked_line || crowded.is_some() => {
            use crate::periodrows::Measure;
            if ys.len() > 1 {
                return Err(Error::new(format!("--per draws one y column, got {}", ys.len()))
                    .hint(format!("pass one: -y {}", quote_arg(&table.columns[ys[0]].name))));
            }
            if args.sum && args.mean {
                return Err(Error::new("--sum and --mean cannot be used together").hint("drop one"));
            }
            let y = ys.first().copied();
            if y.is_none() && (args.sum || args.mean) {
                return Err(Error::new("--sum and --mean need -y: without it rows are counted")
                    .hint("add -y COL, or drop the flag"));
            }
            let measure = match y {
                None => Measure::Count,
                Some(y) if args.sum => {
                    let column = &table.columns[y];
                    if chart::bar::is_ratio(&column.name) || chart::bar::is_yes_no(&table, column) {
                        return Err(Error::new("a ratio cannot be added up").hint("drop --sum for its mean"));
                    }
                    Measure::Sum
                }
                Some(_) => Measure::Mean,
            };
            if args.cumulative && measure == Measure::Mean {
                return Err(Error::new("--cumulative does not add up means")
                    .hint("add --sum, or drop --cumulative"));
            }
            let counts = crate::periodrows::by_period(&table, time, by, y, measure, per, &zone)?;
            Some((counts, measure))
        }
        _ => None,
    };
    let counted_by = counted_by.map(|(mut counts, measure)| {
        if let (Some(_), Some(note)) = (crowded, counts.notes.last_mut()) {
            *note += &format!(": {} rows are too many to draw; --raw draws them", crate::num::group_thousands(&table.row_count.to_string()));
        }
        (counts, measure)
    });
    // Groups ten times apart are flat lines on a plain axis.
    let tenfold = crowded.is_some() && !args.linear && counted_by.as_ref().is_some_and(|c| tenfold(&c.0));
    let by_counted = counted_by.is_some();
    let period_means = counted_by.as_ref().is_some_and(|c| c.1 == crate::periodrows::Measure::Mean);
    // New with an asked line: a period with no value stays a gap, undrawn over.
    let measured = by_counted && !tallies;
    let mut kind = if by_counted { "line" } else { kind };
    if args.sort && kind != "bar" {
        return Err(Error::new("--sort works with bar charts only").hint("drop --sort, or use trend bar"));
    }
    // Heat only when named: callers add --as-is to a kind left to be chosen,
    // and drop it when refused.
    if args.as_is && !order::KINDS.contains(&kind) && args.kind.as_deref() != Some("heat") {
        return Err(Error::new("--as-is works with bars, heat and values per group (hist, box, violin, ridge, swarm, ecdf) only")
            .hint("drop --as-is, or use trend bar or trend heat"));
    }
    if args.raw && !matches!(kind, "line" | "scatter") {
        return Err(Error::new("--raw works with line and scatter charts only").hint("drop --raw, or use trend line"));
    }
    if (args.auto && args.kind.is_some() || args.own_marks) && kind != "line" {
        let flag = if args.auto { "--auto" } else { "--mark auto" };
        return Err(Error::new(format!("{flag} works with line charts only")).hint(format!("drop {flag}, or use trend line")));
    }
    if args.no_gap && kind != "line" {
        return Err(Error::new("--no-gap works with line charts only").hint("drop --no-gap, or use trend line"));
    }
    if args.fine && !matches!(kind, "line" | "scatter") {
        return Err(Error::new("--fine works with line and scatter charts only")
            .hint("drop --fine, or use trend line or trend scatter"));
    }
    let by = match counted_by {
        Some((counts, _)) => {
            table = counts;
            (x, ys) = (Some(0), vec![table.columns.len() - 1]);
            by.map(|_| 1)
        }
        None => by,
    };
    if args.gap && args.no_gap {
        return Err(Error::new("--gap and --no-gap cannot be used together").hint("drop one"));
    }
    if args.log && args.linear {
        return Err(Error::new("--log and --linear cannot be used together").hint("drop one"));
    }
    // A flag from another kind is taken for what it plainly asks of this one;
    // what would draw a wrong chart is refused.
    let mut by = by;
    let mut facet = facet;
    let z = args
        .z
        .as_deref()
        .map(|n| resolve(&table, "-z", n))
        .transpose()?;
    if let Some(value) = z.filter(|_| matches!(kind, "line" | "bar" | "hist" | "spark")) {
        if !ys.is_empty() {
            return Err(Error::new("-z works with heat only").hint("drop -z, or use trend heat"));
        }
        check_numeric(&table, value, "-z")?;
        ys.push(value);
    } else if z.is_some() && kind != "heat" {
        return Err(Error::new("-z works with heat only").hint("drop -z, or use trend heat"));
    }
    // --by and --facet both split the rows by a column.
    if facet.is_some() && by.is_none() {
        match kind {
            "scatter" | "spark" | "heat" => by = facet.take(),
            "bar" | "change" | "range" | "timeline" | "checks" if x.is_none() || x == facet => {
                by = facet.take();
            }
            // A bar for each pair says what a panel each would.
            "bar" if args.per.is_none() && args.cycle.is_none() => by = facet.take(),
            _ => {}
        }
    }
    // Where bars or rows have no column of names, the split column is it.
    if matches!(kind, "bar" | "change")
        && by.is_some()
        && (x.is_none() || x == by)
        && args.cycle.is_none()
        && args.per.is_none()
    {
        x = by.take();
    }
    if kind == "heat" && ys.is_empty() {
        ys.extend(by.take());
    }
    let listed = order::listed(args, &table, kind, (x, &ys, z), [by, facet])?;
    // Names split by another column: a bar for each pair.
    let grouped = kind == "bar" && by.is_some() && x.is_some() && args.per.is_none() && args.cycle.is_none();
    if grouped {
        let not_yet = [
            ("--share", args.share),
            ("--target", args.target.is_some()),
            ("--vs", args.vs.is_some()),
            ("--sort", args.sort),
            ("--top", args.top.is_some()),
            ("--bars", args.bars),
            ("several -y columns", ys.len() > 1),
        ];
        if let Some((flag, _)) = not_yet.iter().find(|f| f.1) {
            return Err(Error::new(format!("{flag} does not work with bar -x and --by together"))
                .hint("drop it, or drop --by"));
        }
    }
    if kind != "line" {
        let open = more::KINDS.contains(&kind);
        let takes_by = grouped || open || matches!(kind, "scatter" | "spark" | "hist");
        if let (Some(cycle), Some(by)) = (args.cycle, by) {
            let name = table.columns[by].name.replace(char::is_control, " ");
            let one = (0..table.row_count)
                .find_map(|row| match &table.columns[by].values[row] {
                    Value::Text(s) => Some(s.replace(char::is_control, " ")),
                    _ => None,
                })
                .unwrap_or_else(|| "VALUE".to_string());
            let per = match cycle {
                Cycle::Weekday => "weekday",
                Cycle::Hour => "hour",
            };
            return Err(Error::new(format!("--by does not split a chart --per {per}")).hint(format!(
                "ask one chart per group with --where '{name}={one}', or a heat chart"
            )));
        }
        if by.is_some() && !takes_by {
            return Err(Error::new(format!("--by does not split a {kind} chart"))
                .hint("drop --by, or use trend line"));
        }
        // --linear asks for what these already are.
        if args.log && !open && !matches!(kind, "scatter" | "hist") {
            return Err(Error::new("--log works with line, scatter and hist charts only")
                .hint("drop --log, or use trend line"));
        }
    }
    for (flag, given) in [("--logx", args.logx), ("--logy", args.logy), ("--label", args.label.is_some())] {
        if given && kind != "scatter" {
            return Err(Error::new(format!("{flag} works with scatter only"))
                .hint(format!("drop {flag}, or use trend scatter")));
        }
        if given && args.linear && flag != "--label" {
            return Err(Error::new(format!("{flag} and --linear cannot be used together")).hint("drop one"));
        }
    }
    if args.bars && kind != "bar" {
        return Err(Error::new("--bars works with bar only").hint("drop --bars, or use trend bar"));
    }
    if args.levels && kind != "change" {
        return Err(Error::new("--levels works with change only").hint("drop --levels, or use trend change"));
    }
    if args.even && kind != "hist" {
        return Err(Error::new("--even works with hist only").hint("drop --even, or use trend hist"));
    }
    if args.even && args.log && kind == "hist" {
        return Err(Error::new("--even and --log cannot be used together").hint("drop one"));
    }
    if args.bins.is_some() && kind != "hist" {
        return Err(Error::new("--bins works with hist only").hint("drop --bins, or use trend hist"));
    }
    if args.bins.is_some() && args.log && kind == "hist" {
        return Err(Error::new("--bins and --log cannot be used together").hint("drop one"));
    }
    let limit = match args.target.as_deref().filter(|_| kind == "hist") {
        Some(t) => Some(parse_number(t).map(|n| n.0).ok_or_else(|| {
            Error::new(format!("--target {t}: a histogram takes a number"))
                .hint("for example: --target 400")
        })?),
        None => None,
    };
    let label = args
        .label
        .as_deref()
        .map(|n| resolve(&table, "--label", n))
        .transpose()?;
    if (args.per.is_some() || args.cycle.is_some()) && args.vs.is_some() {
        return Err(Error::new("--per and --vs cannot be used together")
            .hint("drop --per, or drop --vs"));
    }
    if args.vs.is_some() {
        if !matches!(kind, "line" | "bar") {
            return Err(Error::new("--vs works with line and bar charts only")
                .hint("drop --vs, or use trend line or trend bar"));
        }
        let split = [("--by", by.is_some()), ("--facet", facet.is_some())];
        if let Some((flag, _)) = split.iter().find(|f| f.1) {
            return Err(Error::new(format!("--vs and {flag} cannot be used together"))
                .hint(format!("drop {flag}")));
        }
    }
    if args.share && args.vs.is_some() {
        return Err(Error::new("--share and --vs cannot be used together")
            .hint("drop --share, or drop --vs"));
    }
    if args.share && kind != "bar" {
        return Err(Error::new("--share works with bar charts only")
            .hint("drop --share, or use trend bar"));
    }
    if args.gap && (kind != "line" || facet.is_some() || args.vs.is_some()) {
        return Err(Error::new("--gap works with several lines on one plot only")
            .hint("drop --gap, or use trend line without --facet and --vs"));
    }
    let dated = kind == "bar" && args.vs.is_none() && args.cycle.is_none();
    if !args.mark.is_empty() && (kind != "line" && !dated || facet.is_some()) {
        return Err(Error::new("--mark works with line charts only, and bars over periods")
            .hint("drop --mark, or use trend line without --facet"));
    }
    let compared = [("--index", args.index), ("--since", args.since.is_some())];
    if let Some((flag, _)) = compared.iter().find(|f| f.1) {
        if kind != "line" || facet.is_some() || args.vs.is_some() {
            return Err(Error::new(format!("{flag} works with lines on one plot only"))
                .hint(format!("drop {flag}, or use trend line without --facet and --vs")));
        }
        if args.gap {
            return Err(Error::new(format!("{flag} and --gap cannot be used together"))
                .hint("drop --gap"));
        }
    }
    let indexed = args.index || args.since.is_some();
    if indexed && args.log {
        return Err(Error::new("--log does not apply: percent changes go below 0")
            .hint("drop --log"));
    }
    if args.ci {
        order::intervals_fit(args, kind, by.is_some() || facet.is_some(), ys.len())?;
    }
    // `--target x`: the line where y equals x.
    let diagonal = matches!(kind, "line" | "scatter")
        && args.target.as_deref().is_some_and(|t| matches!(t.trim(), "x" | "X" | "y=x" | "y = x"));
    if diagonal && (indexed || args.cumulative || args.gap) {
        return Err(Error::new("--target x compares y with x as they are in the file")
            .hint("drop --index, --since, --cumulative and --gap"));
    }
    let level = match args.target.as_deref().filter(|_| matches!(kind, "line" | "scatter")) {
        Some(text) => {
            if facet.is_some() || args.vs.is_some() {
                return Err(Error::new("--target works with lines on one plot only")
                    .hint("drop --target, or use trend line without --facet and --vs"));
            }
            let number = parse_number(text).map(|n| n.0).filter(|n| n.is_finite());
            match number {
                _ if diagonal => None,
                None => {
                    return Err(Error::new(format!("--target {text}: a {kind} takes a number"))
                        .hint("for example: --target 500, or --target x for the line y = x"));
                }
                number => number,
            }
        }
        None => None,
    };
    let due = match &args.due {
        Some(text) => {
            if level.is_none() || kind != "line" {
                return Err(Error::new("--due goes with --target on a line")
                    .hint("for example: --target 500 --due 2027-03-31"));
            }
            let head = text.split([' ', 'T', 't']).next().unwrap_or(text);
            if let Some((a, b)) = crate::time::slash_fields(head) {
                if a != b && a <= 12 && b <= 12 {
                    return Err(
                        Error::new(format!("--due {head} could be month/day or day/month"))
                            .hint("write the date as 2027-03-31")
                    );
                }
            }
            let stamp = crate::time::parse_time(text, false)
                .or_else(|| crate::time::parse_time(text, true))
                .ok_or_else(|| {
                    Error::new(format!("--due {text}: not a date"))
                        .hint("for example: --due 2027-03-31")
                })?;
            Some(stamp.ms as f64)
        }
        None => None,
    };
    // The last row at or before --since, in the x the lines are drawn over.
    let since = match &args.since {
        Some(text) => {
            let at = range_column(&table, args)?;
            Some(between::last_by(&table, at, text, &zone)?.unwrap_or(f64::NEG_INFINITY))
        }
        None => None,
    };
    // Bars and histograms are already the marks these styles name.
    let own_mark = matches!(
        (kind, args.style),
        ("bar", Some(Style::Block)) | ("hist", Some(Style::Block | Style::Area))
    );
    if args.style.is_some() && kind != "line" && !own_mark {
        return Err(Error::new("--style works with line charts only")
            .hint("drop --style, or use trend line"));
    }
    if facet.is_some() {
        if !matches!(kind, "line" | "hist") {
            return Err(Error::new(format!("--facet does not split a {kind} chart"))
                .hint("drop --facet, or use trend line"));
        }
        if by.is_some() && kind != "line" {
            return Err(Error::new("--facet and --by cannot be used together")
                .hint("keep one: --facet for panels, --by for lines on one plot"));
        }
    }
    // Many series are unreadable on one plot: a panel each, unless the caller
    // said what they want. Marks need one plot.
    // --lead asks about lines on one plot; --free asks for panels.
    let led = args.lead.is_some() && !args.free;
    let compared = args.index || args.since.is_some() || led;
    let asked = args.top.is_some() || args.overlay || args.gap || !args.mark.is_empty() || compared || diagonal || args.ci;
    let groups = by.or(facet).filter(|_| kind == "hist");
    let split = by.filter(|_| kind == "line" && args.vs.is_none() && !asked);
    let many_asked = split.is_some_and(|by| args.free || args.auto && series_of(&table, by) > ONE_PLOT);
    if args.free && facet.is_none() && !many_asked && groups.is_none() {
        return Err(Error::new("--free works with --facet only")
            .hint("add --facet COL, or drop --free"));
    }
    let format = args.format.unwrap_or_else(|| {
        let colour = args.color.unwrap_or_else(|| {
            !args.ascii && stdout_is_terminal && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        });
        if colour {
            Format::Ansi
        } else {
            Format::Text
        }
    });
    let options = Options {
        panel: None,
        // Text with colour asked for is the colour drawing without its paint:
        // what a tool hands an assistant, so that the notes it reads are those
        // under the chart the person sees.
        surface: if format == Format::Text && args.color != Some(true) && args.out.is_none() {
            Surface::Plain
        } else {
            Surface::Colour
        },
        width: width(args, stdout_is_terminal),
        height: args.height,
        title: args.title.clone(),
        unit: unit.clone(),
        log: args.log || tenfold,
        logx: args.logx,
        logy: args.logy,
        even: args.even,
        limit,
        bars: args.bars,
        levels: args.levels,
        label,
        linear: args.linear || args.index || args.since.is_some(),
        index: args.index || args.since.is_some(),
        since,
        order: listed,
        intervals: Default::default(),
        bands: Vec::new(),
        level,
        diagonal,
        due,
        cumulative: false,
        again: Default::default(),
        marks: if args.fine {
            Resolution::Braille
        } else {
            Resolution::Quadrant
        },
        zone,
        theme: args.theme.unwrap_or(Theme::Ember),
        top: args.top,
        ascii: args.ascii,
        as_is: args.as_is,
        stats: args.stats,
        live: args.follow && stdout_is_terminal,
        track_rows: args.exploring,
        summary: !args.no_summary,
        no_gap: args.no_gap || diagonal || args.ci,
        overlay: args.overlay,
        raw: args.raw || measured || !args.auto,
        as_asked: !args.auto,
        own_marks: args.own_marks,
        apart: args.facet.is_some(),
        every_gap: measured,
        period_means,
        group_means: false,
        annotations: args.mark.clone(),
        versus: false,
        style: args.style.unwrap_or_default(),
        lead: args.lead,
        better: args.better,
        folded: None,
        counted: None,
        combine: match (args.sum, args.mean) {
            (true, _) => Combine::Sum,
            (_, true) => Combine::Mean,
            // Parts of a whole are totals, where the values add up.
            _ if args.share && !args.per.is_some() => {
                let plain = Options { unit: unit.clone(), better: args.better, ..Options::default() };
                match ys.first().is_some_and(|&y| chart::bar::averaged_by_name(&table.columns[y], &plain)) {
                    true => Combine::Auto,
                    false => Combine::Sum,
                }
            }
            _ => Combine::Auto,
        },
        pooled: false,
        rows: None,
        tallied: by_counted && !period_means,
    };
    // The time column whose rows are counted per period: bars with no -y, over
    // times, where there is no number to draw or a period was asked for. A
    // text column names the bars of `trend bar` without -x, as ever.
    let time_columns: Vec<bool> = table.columns.iter().map(|c| c.kind == Kind::Time).collect();
    let is_time = move |i: usize| time_columns.get(i) == Some(&true);
    let periodic = args.per.is_some() && !by_counted || args.cycle.is_some();
    // For the hour of the day, times of day written as text will do.
    let timed = |i: usize| {
        is_time(i) || args.cycle == Some(Cycle::Hour) && chart::bar::is_clock(&table.columns[i])
    };
    let counted = (kind == "bar" && (ys.is_empty() || periodic) && args.vs.is_none())
        .then(|| {
            let text = table.columns.iter().any(|c| c.kind == Kind::Text);
            // For the hour of the day a column that has hours comes first.
            let hours = |i: &usize| {
                table.columns[*i].values.iter().any(|v| {
                    matches!(v, Value::Time { ms, .. } if ms.rem_euclid(86_400_000) != 0)
                })
            };
            let first = || {
                let all = 0..table.columns.len();
                all.clone()
                    .filter(|_| args.cycle == Some(Cycle::Hour))
                    .find(|&i| is_time(i) && hours(&i))
                    .or_else(|| all.clone().find(|&i| timed(i) && !is_time(i)))
                    .or_else(|| all.clone().find(|&i| is_time(i)))
            };
            x.filter(|&i| timed(i)).or_else(|| {
                let open = x.is_none() && (args.kind.is_none() || periodic || !text);
                open.then(first).flatten()
            })
        })
        .flatten()
        // Pairs of names are not periods.
        .filter(|_| !grouped)
        // Ids are no values: beside only those, the rows are what there is.
        .filter(|_| {
            let id = |&i: &usize| id_name(&table.columns[i].name).is_some();
            periodic || numbers(&table, &[]).iter().all(id)
        });
    if kind == "bar"
        && !grouped
        && counted.is_none()
        && args.vs.is_none()
        && !ys.is_empty()
        && !args.share
        && args.target.is_none()
    {
        if let Some(i) = x.or_else(|| bar_name(&table, x, &ys)) {
            if table.columns[i].kind == Kind::Time {
                let mut stamps: Vec<i64> = table.columns[i]
                    .values
                    .iter()
                    .filter_map(|v| match v {
                        Value::Time { ms, .. } => Some(*ms),
                        _ => None,
                    })
                    .collect();
                stamps.sort_unstable();
                stamps.dedup();
                if stamps.len() > 40 {
                    kind = "line";
                }
            }
        }
    }
    if kind == "bar" && !args.mark.is_empty() && counted.is_none() {
        return Err(Error::new("--mark works with line charts only, and bars over periods")
            .hint("add --per week or --per month, or use trend line"));
    }
    if periodic && counted.is_none() {
        return Err(Error::new("--per groups rows by period of time: bar or line, and a column of times")
            .hint("trend bar FILE -x date --per month, or add -y COL for its mean per month")
            .hint("a column of whole years is read as times when it is named year or yr"));
    }
    // An id is not added up: where a name has several rows, they are counted.
    let mut id_counted = false;
    if matches!(kind, "bar" | "change") && args.vs.is_none() {
        let ids: Vec<usize> = ys
            .iter()
            .copied()
            .filter(|&y| id_name(&table.columns[y].name).is_some())
            .collect();
        let name = counted.filter(|_| args.sum).or_else(|| {
            bar_name(&table, x, &ys).filter(|_| counted.is_none())
        });
        let repeated = name.filter(|&n| counted.is_some() || chart::bar::repeats(&table, n));
        if let (Some(&id), Some(name)) = (ids.first(), repeated) {
            let id = table.columns[id].name.clone();
            if ys.len() > 1 || kind == "change" {
                return Err(Error::new(format!("{id} is an id and is not added up"))
                    .hint(column_list(&table))
                    .hint("leave -y out to count the rows per name"));
            }
            let rows = crate::num::group_thousands(&table.row_count.to_string());
            table.notes.push(chart::bar::id_note(&rows, &id));
            x = x.or(Some(name));
            ys.clear();
            id_counted = true;
        }
    }
    if args.sum && args.mean {
        return Err(Error::new("--sum and --mean cannot be used together").hint("drop one"));
    }
    let flags = [("--sum", args.sum && !by_counted), ("--mean", args.mean && !by_counted)];
    if let Some((flag, _)) = flags.iter().find(|f| f.1) {
        let heat = kind == "heat";
        if !heat && (!matches!(kind, "bar" | "change") || (ys.is_empty() && !id_counted)) {
            let does = if *flag == "--sum" { "totals" } else { "averages" };
            return Err(Error::new(format!(
                "{flag} {does} -y per name or period: it needs a bar chart and -y, or a heat map"
            ))
            .hint(format!("trend bar FILE -x NAME -y COL {flag}")));
        }
    }
    if counted.is_some() && ys.len() > 1 {
        return Err(Error::new(format!("--per draws one y column, got {}", ys.len()))
            .hint(format!("pass one: -y {}", quote_arg(&table.columns[ys[0]].name))));
    }
    if ys.iter().any(|&y| chart::bar::is_yes_no(&table, &table.columns[y])) {
        if kind != "bar" {
            return Err(Error::new("-y COL=VALUE is a percent of rows: it needs a bar chart")
                .hint("trend bar FILE -x NAME -y COL=VALUE, or add --per week for each week"));
        }
        if args.sum || args.share {
            return Err(Error::new("a percent of rows cannot be added up")
                .hint("drop --sum and --share"));
        }
    }
    let value = ys.first().copied().filter(|_| counted.is_some());
    if let Some(y) = value {
        if args.share && !args.sum {
            return Err(Error::new("--share does not apply to means").hint("add --sum, or drop --share"));
        }
        if args.sum && chart::bar::is_ratio(&table.columns[y].name) {
            return Err(Error::new("a ratio cannot be added up").hint("drop --sum for its mean"));
        }
    }
    if args.cycle.is_some() && args.share {
        return Err(Error::new("--share does not apply to an average day").hint("drop --share"));
    }
    if counted.is_some() && args.sort {
        return Err(Error::new("--sort does not apply: periods stay in time order")
            .hint("drop --sort"));
    }
    // Bars of seasons or fiscal years stay in their order.
    let in_order = !args.sort
        && bar_name(&table, x, &ys).is_some_and(|n| crate::data::is_period(&table.columns[n]));
    // More than one value per name, or a kind of its own.
    let several = kind == "bar"
        && (ys.len() > 1 || args.target.is_some() || args.share || args.as_is || in_order);
    // Asked before the columns are handed on: a heatmap of times alone.
    let bare = ys.is_empty() && z.is_none();
    // Rows that share an x: one column of values is a line per group, several
    // pool the rows and say so.
    let mut options = options;
    if args.cumulative {
        if kind != "line" || facet.is_some() || args.vs.is_some() {
            return Err(Error::new("--cumulative works with lines on one plot only")
                .hint("drop --cumulative, or use trend line without --facet and --vs"));
        }
        let spec = line_columns(&table, x, ys.clone(), by)?.0;
        let [y] = spec.ys[..] else {
            return Err(Error::new("--cumulative adds up one column")
                .hint("pick it with -y, and --by COL for one total per group"));
        };
        let name = table.columns[y].name.clone();
        pick::cumulate(&mut table, spec.x, y, spec.by);
        (x, ys, by) = (Some(spec.x), spec.ys, spec.by);
        options.cumulative = true;
        // `Distance (km)` says the unit of its total.
        let written = name.strip_suffix(')').and_then(|n| n.rsplit_once('('));
        if options.unit.is_none() {
            options.unit = written.map(|w| w.1.trim().to_string()).filter(|u| !u.is_empty());
        }
    }
    // Columns nobody named are looked at too, for a code that means missing.
    if args.y.is_empty() && args.z.is_none() && args.vs.is_none() && !by_counted {
        let taken = match kind {
            "line" => line_columns(&table, x, Vec::new(), by.or(facet)).map_or(Vec::new(), |s| s.0.ys),
            "scatter" => scatter_spec(&table, x, &[], by).map_or(Vec::new(), |s| vec![s.x, s.y]),
            "hist" => Some(numbers(&table, &[])).filter(|n| n.len() == 1).unwrap_or_default(),
            _ => Vec::new(),
        };
        let codes: Vec<String> =
            taken.iter().filter(|&&i| Some(i) != x).filter_map(|&i| dirty::code_note(&table, i)).collect();
        table.notes.extend(codes);
    }
    let mut interval_stats = Vec::new();
    if args.ci && kind == "line" {
        let spec = line_columns(&table, x, ys.clone(), by)?.0;
        let (bands, notes, stats) = chart::interval::of_lines(&mut table, spec.x, &spec.ys, spec.by)?;
        table.notes.extend(notes);
        (options.bands, interval_stats) = (bands, stats);
        // The values are means from here on: they are never added up.
        options.group_means = true;
        (x, ys, by) = (Some(spec.x), spec.ys, spec.by);
    }
    let open = kind == "line" && by.is_none() && facet.is_none() && args.vs.is_none() && !args.ci;
    if open {
        // Beside lines a thousand times larger one lies on the axis all along.
        if let Some((spec, _)) = line_columns(&table, x, ys.clone(), None).ok().filter(|_| args.y.is_empty() && !options.log) {
            let small = far_smaller(&table, &spec.ys);
            if !small.is_empty() {
                let names: Vec<String> = small.iter().map(|&i| quote_arg(&table.columns[i].name)).collect();
                let s = if small.len() == 1 { " is" } else { "s are" };
                table.notes.push(format!(
                    "{} column{s} over 1,000 times smaller and left out: -y {} draws it",
                    small.len(),
                    names.join(" -y ")
                ));
                (x, ys) = (Some(spec.x), spec.ys.into_iter().filter(|y| !small.contains(y)).collect());
            }
        }
        if let Ok((spec, _)) = line_columns(&table, x, ys.clone(), None) {
            if let Some(shared) = shared_x(&table, spec.x, &spec.ys) {
                let group = told_apart(&table, spec.x).filter(|_| table.log_x.is_none());
                // With both columns named the chart is what was asked.
                let named = args.x.is_some() && !args.y.is_empty() && !args.auto;
                match group {
                    Some((group, _)) if spec.ys.len() == 1 && !named => {
                        table.notes.push(format!("one line per {}", table.columns[group].name));
                        (x, by) = (Some(spec.x), Some(group));
                        ys = spec.ys;
                    }
                    _ if args.auto => {
                        // The dates of rows are counted before they become means.
                        let whole = table.clone();
                        let rows = averaged(&mut table, spec.x, &spec.ys, &options.zone);
                        table.notes.push(pooled_note(&whole, spec.x, shared, rows.as_ref().map(|r| r.by)));
                        options.pooled = rows.is_none();
                        options.rows = rows;
                    }
                    _ if args.raw => {
                        table.notes.push(pooled_note(&table, spec.x, shared, None));
                        options.pooled = true;
                    }
                    _ => {
                        let said = chart::meanrows::apply(&mut table, spec.x, &spec.ys);
                        table.notes.push(match group {
                            Some((group, _)) => {
                                format!("{said}; --by {} draws a line for each", quote_arg(&table.columns[group].name))
                            }
                            None => said,
                        });
                        options.group_means = true;
                    }
                }
                if options.rows.is_some() && options.annotations.is_empty() {
                    options.annotations = vec!["none".to_string()];
                }
                if options.pooled {
                    // The points on each side of y = x are counted all the same.
                    options.summary &= options.diagonal;
                    if options.annotations.is_empty() {
                        options.annotations = vec!["none".to_string()];
                    }
                }
            }
        }
    }
    // A split made by the file's shape, before the kind was chosen.
    if kind == "line" && args.by.is_none() && args.facet.is_none() {
        let said = |n: &String| n.starts_with("one line per ");
        if let Some(group) = by.filter(|_| !table.notes.iter().any(said)) {
            table.notes.push(format!("one line per {}", table.columns[group].name));
        }
    }
    let many = by
        .filter(|_| kind == "line" && args.vs.is_none() && !asked)
        .map(|by| (by, series_of(&table, by)))
        .filter(|&(_, series)| args.free || args.auto && series > ONE_PLOT);
    // Several rows of a group at one x are drawn as their mean there, but for
    // means of longer periods, which are taken from the rows themselves.
    let grouped_line = kind == "line" && facet.is_none() && args.vs.is_none() && !by_counted;
    if let Some(by) = by.filter(|_| grouped_line && !args.raw && !args.cumulative && !args.ci) {
        if let Ok((spec, _)) = line_columns(&table, x, ys.clone(), Some(by)) {
            let kept = args.auto && many.is_none() && chart::line::in_periods(&table, &spec, &options);
            options.group_means = !kept && chart::groupmeans::apply(&mut table, spec.x, by, spec.ys[0]);
            // Means that all rise are no running totals of a race.
            options.no_gap |= options.group_means;
        }
    }
    let drawn_ys = ys.clone();
    // --lead and --better describe the question, so every kind accepts them;
    // a kind with no use for them draws as it would without.
    let frame = match kind {
        _ if args.vs.is_some() => {
            versus_frame(args, &table, kind, x, &ys, &options, percent)?
        }
        _ if counted.is_some() => {
            let target = args.target.as_deref().map(|t| {
                parse_number(t).map(|n| n.0).ok_or_else(|| {
                    Error::new(format!("--target {t}: counted rows take a number"))
                        .hint("for example: --target 10")
                })
            });
            let ask = (args.share, target.transpose()?);
            let time = counted.unwrap_or_default();
            if let Some(cycle) = args.cycle {
                let value = value.map(|y| (y, args.sum));
                chart::bar::cycle(&table, time, cycle, value, ask.1, &options)?
            } else {
                match value.zip(args.per) {
                    Some((y, per)) => {
                        chart::bar::period_values(&table, time, per, (y, args.sum), ask, &options)?
                    }
                    None => chart::bar::periods(&table, time, args.per, ask, &options)?,
                }
            }
        }
        _ if grouped => {
            // `grouped` has both.
            let columns = (x.unwrap_or_default(), by.unwrap_or_default());
            chart::grouped::chart(&table, columns, ys.first().copied(), args.as_is, &options)?
        }
        _ if several || more::KINDS.contains(&kind) => {
            let asked = more::Asked {
                kind,
                x,
                ys: &ys,
                by,
                target: args.target.as_deref(),
                share: args.share,
                sort: args.sort,
                given_order: args.as_is || in_order,
            };
            more::render(&table, &asked, &options)?
        }
        "bar" => {
            for column in &mut table.columns {
                column.clock_hours();
            }
            // No kind asked and ids for numbers: names are counted, even
            // where each has one row.
            let ids = args.kind.is_none() && ys.is_empty() && only_ids(&table, &[]);
            let name = bar_name(&table, x, &ys).filter(|_| ids);
            let spec = match name {
                Some(name) => BarSpec { name, value: None, sort: args.sort },
                None => bar_spec(&table, x, &ys, args.sort)?,
            };
            if args.ci {
                let Some(value) = spec.value else {
                    return Err(Error::new("--ci is the interval of a mean, and rows are counted here")
                        .hint("name a number column: -y COL --mean"));
                };
                let (intervals, note, stats) = chart::interval::of_names(&table, spec.name, value)?;
                table.notes.insert(0, note);
                (options.intervals, interval_stats) = (intervals, stats);
            }
            chart::eye::bars(&table, (spec.name, spec.value), &options, &|options| {
                chart::bar::chart(&table, &(&spec).into(), options)
            })?
        }
        "hist" => {
            let ask = more::HistAsk {
                x,
                ys: &ys,
                by: groups,
                bins: args.bins,
                free: args.free,
            };
            more::hist(&table, &ask, &options)?
        }
        "scatter" => {
            let spec = scatter_spec(&table, x, &ys, by)?;
            // Groups share the plot, a colour each; --facet gives them a panel
            // each. Named points need the one plot.
            use chart::scatter::panels;
            let apart = args.facet.is_some() && by.is_some() && !args.overlay && options.label.is_none();
            // Dots that merge into a block count nothing: the number of points in
            // each cell is drawn. --raw draws the dots.
            let plain = by.is_none() && options.label.is_none() && options.annotations.is_empty() && options.level.is_none();
            let numbers = [spec.x, spec.y].iter().all(|&i| table.columns[i].kind == Kind::Number);
            let dots = args.raw || args.fine || args.log || args.logx || args.logy;
            let full = if plain && numbers && !dots { chart::scatter::filled(&table, &spec, &options) } else { None };
            if let Some((logx, logy)) = full {
                let options = Options { logx, logy, ..options.clone() };
                let ask = chart::forms::Ask { x: Some(spec.x), ys: vec![spec.y], ascii: args.ascii, ..Default::default() };
                table.notes.push("too many points for dots, so each cell shows how many it holds; --raw draws the dots".into());
                chart::forms::render("density", &table, &ask, &options)?
            } else if apart && (2..=panels::MOST).contains(&panels::groups(&table, &spec)) {
                panels::render(&table, &spec, &options)?
            } else {
                chart::scatter::render(&table, &spec, &options)?.0
            }
        }
        "heat" => {
            // One column of times and nothing else: count its rows by the hour.
            let times = |i: usize| table.columns[i].kind == Kind::Time;
            // Neither a y nor a value named: rows are counted over the
            // times, and no number is taken unasked.
            let hourly = match (x, ys.is_empty() && z.is_none()) {
                (Some(x), true) => times(x).then_some(x),
                (None, true) => (0..table.columns.len())
                    .find(|&i| times(i) && clocked(&table, i))
                    .or_else(|| {
                        heat_spec(&table, x, &ys, z).is_err().then_some(())?;
                        (0..table.columns.len()).find(|&i| times(i))
                    }),
                _ => None,
            };
            if let Some((time, value)) = folded(&table, x, &ys, z, args.sum || args.mean) {
                let (grid, spec, about) =
                    chart::heat::values_by_hour(&table, time, value, &options)?;
                let options = Options {
                    folded: Some(about),
                    ..options.clone()
                };
                chart::heat::render(&grid, &spec, &options)?.0
            } else if let Some(time) = hourly {
                let (mut grid, spec, about) =
                    chart::heat::counted_by_hour(&table, time, &options.zone)?;
                let mut options = Options {
                    folded: Some(about),
                    ..options.clone()
                };
                // Unfiltered rows of several events are named after none.
                if let Some(mix) = chart::heat::several_events(&table).filter(|_| args.wheres.is_empty()) {
                    let what = if table.log_x.is_some() { "lines" } else { "rows" };
                    let named = |u: &String| u.starts_with(char::is_alphabetic);
                    if options.unit.as_ref().is_none_or(named) {
                        options.unit = Some(what.to_string());
                    }
                    grid.notes.insert(0, mix);
                }
                chart::heat::render(&grid, &spec, &options)?.0
            } else {
                // No value named: the rows are what there is to count, unless
                // each cell has one row, which holds its value.
                let named = x.zip(ys.first().copied()).filter(|_| z.is_none() && ys.len() == 1);
                let spec = heat_spec(&table, x, &ys, z);
                let asked = args.sum || args.mean;
                let axes = named.or_else(|| spec.as_ref().ok().filter(|_| z.is_none()).map(|s| (s.x, s.y)));
                let count = axes.filter(|&(x, y)| {
                    spec.is_err() || !asked && chart::crosstab::shares_cells(&table, x, y)
                });
                if let Some((x, y)) = count {
                    let (grid, spec, rows) = chart::crosstab::counted(&table, x, y);
                    options.counted = Some(rows);
                    chart::heat::render(&grid, &spec, &options)?.0
                } else {
                    let spec = spec?;
                    if named.is_some() || axes.is_some_and(|(x, y)| asked && chart::crosstab::shares_cells(&table, x, y)) {
                        let name = table.columns[spec.z].name.replace(char::is_control, " ");
                        table.notes.push(format!("no -z given: the cells show {name}"));
                    }
                    chart::heat::render(&table, &spec, &options)?.0
                }
            }
        }
        "spark" => {
            let unasked = ys.is_empty();
            let spec = spark_spec(&table, x, ys, by)?;
            if unasked {
                let left: Vec<String> = numbers(&table, &[])
                    .into_iter()
                    .filter(|&i| !spec.ys.contains(&i) && Some(i) != spec.x && Some(i) != by)
                    .filter_map(|i| {
                        let column = &table.columns[i];
                        Some(format!("{} ({})", column.name, numbering(column)?))
                    })
                    .collect();
                if !left.is_empty() {
                    table.notes.push(if left.len() > 8 {
                        format!("left out: {}, and {} more", left[..8].join(", "), left.len() - 8)
                    } else {
                        format!("left out: {}", left.join(", "))
                    });
                }
            }
            chart::spark::render(&table, &spec, &options)?.0
        }
        _ => match facet {
            Some(facet) if by.is_some_and(|by| by != facet) || ys.len() > 1 => {
                let (spec, left_out) = line_columns(&table, x, ys, by)?;
                table.notes.extend(left_out);
                let raw = args.raw || args.cumulative;
                chart::facetby::render(&table, &spec, facet, (args.free, raw), &options)?
            }
            Some(facet) => {
                let spec = facet_spec(&table, x, ys.clone(), facet, args.free)?;
                table.notes.extend(line_columns(&table, x, ys, Some(facet))?.1);
                chart::facet::render(&table, &spec, &options)?
            }
            None => {
                let (spec, left_out) = line_columns(&table, x, ys, by)?;
                table.notes.extend(left_out);
                match many {
                    Some((by, series)) => {
                        table.notes.push(format!("{series} series as panels"));
                        let panels = FacetSpec {
                            x: spec.x,
                            y: spec.ys[0],
                            facet: by,
                            free: args.free,
                        };
                        let mut frame = chart::facet::render(&table, &panels, &options)?;
                        if options.stats {
                            let hint = "hint: --overlay draws the series on one plot";
                            frame.meta.stats.push(hint.to_string());
                        }
                        frame
                    }
                    None if args.gap => chart::line::render_gap(&table, &spec, &options)?,
                    None => chart::eye::lines(&table, &spec, &options, &|options| {
                        short_series(args, &table, &spec, options)
                    })?,
                }
            }
        },
    };
    let mut frame = frame;
    if options.group_means && !args.ci {
        let over = x.or_else(|| line_columns(&table, x, drawn_ys.clone(), by).ok().map(|s| s.0.x));
        if let Some(over) = over {
            frame.name_zone(&format!("mean at each {}", table.columns[over].name.replace(char::is_control, " ")));
        }
    }
    if options.pooled || options.rows.is_some() {
        unpooled(&mut frame.meta.stats);
    }
    if options.stats && options.group_means && !args.ci {
        frame.meta.stats.push("each value is the mean of a group's rows at one x; --raw draws the single rows".to_string());
    }
    if options.stats {
        frame.meta.stats.append(&mut interval_stats);
        // What became of the several values a name has in a named column.
        let spread = kind == "range" || drawn_ys.len() > 2;
        let name = bar_name(&table, x, &drawn_ys)
            .filter(|_| matches!(kind, "bar" | "change") && counted.is_none() && !spread);
        if name.is_some_and(|n| chart::bar::repeats(&table, n)) {
            for &y in &drawn_ys {
                let column = &table.columns[y];
                let what = column.name.replace(char::is_control, " ");
                let ratio = chart::bar::is_ratio(&column.name);
                let yes_no = chart::bar::is_yes_no(&table, column);
                let other = if ratio || yes_no { "" } else { "; --sum gives totals" };
                let why = match chart::fold::never_adds(&column.name, column.unit) {
                    true => "it does not add up",
                    false => "totals over unequal numbers of rows would not compare",
                };
                let pooled = chart::bar::ratio_of(&table, y).filter(|_| !args.mean);
                frame.meta.stats.push(match chart::bar::averaged(column, &options) {
                    _ if pooled.is_some() => format!(
                        "y: {what} per name is the sum of the one over the sum of the other; --mean gives the mean of the row ratios"
                    ),
                    _ if yes_no => format!("y: {what} is the percent of each name's rows"),
                    true if args.mean => {
                        format!("y: {what} is the mean of each name's rows, as --mean asks{other}")
                    }
                    true => format!(
                        "y: {what} is the mean of each name's rows ({why}){other}"
                    ),
                    false => {
                        format!("y: {what} is the total of each name's rows; --mean gives means")
                    }
                });
            }
        }
        for ratio in &in_percent {
            let line = format!("y: {ratio} × 100, because the unit is %");
            frame.meta.stats.push(line);
        }
        // Rows counted beside numbers that could have been added up instead.
        let counting = kind == "bar" && counted.is_none() && args.y.is_empty() && drawn_ys.is_empty();
        let name = bar_name(&table, x, &drawn_ys).filter(|_| counting);
        let counted_rows = |n: usize| {
            chart::bar::repeats(&table, n)
                && matches!(chart::bar::unasked_value(&table, n, None), Ok(None))
        };
        if name.is_some_and(counted_rows) {
            let values: Vec<&str> = numbers(&table, &name.into_iter().collect::<Vec<_>>())
                .into_iter()
                .filter(|&i| id_name(&table.columns[i].name).is_none())
                .map(|i| table.columns[i].name.as_str())
                .collect();
            if !values.is_empty() {
                frame.meta.stats.push(format!(
                    "y: none given, so rows were counted; to add a column up per name pass \
                     -y COL (numbers here: {})",
                    values.join(", ")
                ));
            }
        }
    }
    // The zone is named where the chart is over the times that carry it.
    if let Some((time, zone_name)) = clock.zip(zone_name) {
        let named = x.filter(|&i| is_time(i)).or(counted);
        let over = match kind {
            "scatter" | "hist" | "violin" | "ridge" | "box" | "swarm" | "ecdf" => named == Some(time),
            "heat" => named == Some(time) || x.is_none() && bare,
            // Bars of named things are not over time.
            "bar" | "change" | "range" => {
                named == Some(time)
                    || x.is_none() && !table.columns.iter().any(|c| c.kind == Kind::Text)
            }
            "spark" => false,
            _ => x.is_none_or(|x| x == time),
        };
        if over {
            frame.name_zone(&zone_name);
        }
    }
    // A percent of rows is said in full under the title: words for its unit
    // add nothing.
    let said = || frame.to_plain().replace('\n', " ").contains("percent of rows where");
    if let Some(tail) = args.unit_tail.as_ref().filter(|_| !said()) {
        frame.name_zone(tail);
    }
    let own = !by_counted && args.vs.is_none() && !args.cumulative;
    Ok(Drawn { frame, format, kind: kind.to_string(), x, ys: drawn_ys, by, own })
}

/// Run the command line. Returns the exit code: 0, or 2 with a message.
pub fn run(args: &[String], input: Input<'_>, output: Output<'_>, stderr: &mut dyn Write) -> i32 {
    run_with(args, input, output, stderr, false)
}

/// As [`run`], for the command line reading its real stdin: `--follow` over a
/// pipe ends at once when its last frame is drawn, though the pipe stays open.
pub fn run_stdin(args: &[String], input: Input<'_>, output: Output<'_>, stderr: &mut dyn Write) -> i32 {
    run_with(args, input, output, stderr, true)
}

fn run_with(
    args: &[String],
    input: Input<'_>,
    output: Output<'_>,
    stderr: &mut dyn Write,
    real_stdin: bool,
) -> i32 {
    if let Some(rest) = explore::asked(args) {
        return explore::run(&rest, input, output, stderr);
    }
    if real_stdin && input.is_terminal && output.is_terminal
        && matches!(args, [file] if !file.starts_with('-') && std::path::Path::new(file).is_file())
    {
        return explore::run(args, input, output, stderr);
    }
    let result = parse_args(args).and_then(|args| {
        if args.help {
            Ok(HELP.to_string())
        } else if args.version {
            Ok(format!("trend {}\n", env!("CARGO_PKG_VERSION")))
        } else if args.follow && (output.is_terminal || real_stdin && args.frames.is_some()) && !(args.file.is_none() && input.is_terminal) {
            let mut draw_frame = |reader: &mut (dyn Read + Send)| {
                let input = Input {
                    reader,
                    is_terminal: false,
                };
                draw(&args, input, true)
            };
            if real_stdin {
                follow::run_stdin(
                    args.file.as_deref(),
                    args.every.unwrap_or(std::time::Duration::from_secs(2)),
                    args.frames,
                    &mut draw_frame,
                    output.writer,
                    stderr,
                )
                .map(|()| String::new())
            } else {
                follow::run(
                    args.file.as_deref(),
                    input.reader,
                    args.every.unwrap_or(std::time::Duration::from_secs(2)),
                    args.frames,
                    &mut draw_frame,
                    output.writer,
                    stderr,
                )
                .map(|()| String::new())
            }
        } else {
            let text = draw(&args, input, output.is_terminal)?;
            if args.follow {
                let _ = writeln!(stderr, "--follow needs a terminal: drew one frame");
            }
            Ok(text)
        }
    });
    match result {
        Ok(text) => {
            // A closed pipe (`trend ... | head`) is not an error.
            let _ = output.writer.write_all(text.as_bytes());
            0
        }
        Err(e) => {
            let _ = writeln!(stderr, "{e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance() {
        assert_eq!(distance("revenu", "revenue"), 1);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn a_name_without_its_unit() {
        let t = load::parse_str("hour,p50_ms,p95_ms,cost,cost_usd,p5\n1,2,3,4,5,6\n", "x.csv").unwrap();
        assert_eq!(resolve(&t, "-y", "p50").unwrap(), 1);
        assert_eq!(resolve(&t, "-y", "cost").unwrap(), 3);
        assert_eq!(resolve(&t, "-y", "p5").unwrap(), 5);
        // Two could be meant, or the rest is no unit.
        assert!(resolve(&t, "-y", "p").is_err());
        assert!(resolve(&t, "-y", "ho").is_err());
    }

    #[test]
    fn argument_forms() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let got = a(&["line", "f.csv", "-y", "a,b", "-y=c", "--width=90", "--tz", "-06:00"]).unwrap();
        assert_eq!(got.kind.as_deref(), Some("line"));
        assert_eq!(got.file.as_deref(), Some("f.csv"));
        assert_eq!(got.y, ["a,b", "c"]);
        assert_eq!(got.width, Some(90));
        assert_eq!(got.tz.as_deref(), Some("-06:00"));
        assert_eq!(a(&["f.csv"]).unwrap().kind, None);
        assert_eq!(a(&["-"]).unwrap().file.as_deref(), Some("-"));
        assert!(a(&["--log=1"]).is_err());
        assert!(a(&["-y"]).is_err());
    }
}
