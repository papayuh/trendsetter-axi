//! `trend overview`: every column of a file in one line each, for a first look
//! at it: its type, what is missing, how its values are spread, and two charts
//! worth drawing next. Also what a file passed alone gets where its columns do
//! not say which chart to draw.

use std::collections::HashMap;

use super::forms::{clean, count, many, Ask, Sheet, HUGE};
use super::hist::{grid, percentile};
use super::words::percent;
use super::{time_range, wrap_notes, Options};
use crate::canvas::Role;
use crate::data::{is_period, numbering, Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::num::{format_value, full};
use crate::scale::Grain;
use crate::width::{str_width, truncate};

/// Columns shown unless `--top` says otherwise.
const MOST: usize = 30;
/// Cells of the small histogram.
const STRIP: usize = 16;
/// Narrower than this it shows no shape.
const LEAST_STRIP: usize = 8;
/// Names told of a text column.
const NAMES: usize = 3;
/// A longer name of a value is cut.
const NAME: usize = 24;
const GAP: usize = 2;
const MISSING: &str = "missing";
const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const ASCII: [char; 8] = ['.', ':', '-', '=', '+', '*', '#', '@'];

/// What the values of a column come to.
enum Held {
    Numbers(Vec<f64>),
    /// Each name and its rows, most first.
    Names(Vec<(String, usize)>),
    Times(Vec<i64>),
    Nothing,
}

struct Line {
    column: usize,
    missing: usize,
    held: Held,
}

impl Line {
    fn of(table: &Table, column: usize) -> Line {
        let held = &table.columns[column];
        let missing = held.values.iter().filter(|v| **v == Value::Null).count();
        let all = held.values.iter();
        let held = match held.kind {
            _ if missing == held.values.len() => Held::Nothing,
            Kind::Number => {
                let mut values: Vec<f64> = all
                    .filter_map(|v| match v {
                        Value::Num(n) if n.abs() <= HUGE => Some(*n),
                        _ => None,
                    })
                    .collect();
                values.sort_by(f64::total_cmp);
                if values.is_empty() { Held::Nothing } else { Held::Numbers(values) }
            }
            Kind::Time => Held::Times(
                all.filter_map(|v| match v {
                    Value::Time { ms, .. } => Some(*ms),
                    _ => None,
                })
                .collect(),
            ),
            Kind::Text => {
                let mut at: HashMap<&str, usize> = HashMap::new();
                let mut names: Vec<(String, usize)> = Vec::new();
                for v in all {
                    let Value::Text(name) = v else { continue };
                    let i = *at.entry(name).or_insert_with(|| {
                        names.push((clean(name), 0));
                        names.len() - 1
                    });
                    names[i].1 += 1;
                }
                // Names with as many rows stay in the order of the file.
                names.sort_by_key(|n| std::cmp::Reverse(n.1));
                Held::Names(names)
            }
        };
        Line { column, missing, held }
    }

    /// Distinct values.
    fn different(&self) -> usize {
        match &self.held {
            Held::Numbers(v) => 1 + v.windows(2).filter(|w| w[0] != w[1]).count(),
            Held::Names(n) => n.len(),
            _ => 0,
        }
    }
}

/// Rows in bins of one width from the least value to the greatest. Every bin
/// holds as many possible values as the next, so that whole numbers and ratings
/// show no comb.
fn bins(sorted: &[f64], most: usize) -> Vec<usize> {
    let (lo, hi) = (sorted[0], sorted[sorted.len() - 1]);
    if lo == hi {
        return vec![sorted.len()];
    }
    let steps = grid(sorted).map(|step| (step, ((hi - lo) / step).round())).filter(|s| s.1 < 1e9);
    let (width, bins) = match steps {
        Some((step, steps)) => {
            let possible = steps as usize + 1;
            let each = possible.div_ceil(most);
            (step * each as f64, possible.div_ceil(each))
        }
        None => ((hi - lo) / most as f64, most),
    };
    // Half a step, so that the dust of `0.1 + 0.2` moves no value over an edge.
    let half = steps.map_or(0.0, |s| s.0 / 2.0);
    let mut counts = vec![0; bins];
    for v in sorted {
        counts[(((v - lo + half) / width) as usize).min(bins - 1)] += 1;
    }
    counts
}

/// The small histogram: a bin that holds a row is never blank.
fn strip(sorted: &[f64], cells: usize, ascii: bool) -> String {
    let counts = bins(sorted, cells);
    let top = counts.iter().copied().max().unwrap_or(1).max(1);
    let wide = (cells / counts.len()).clamp(1, 2);
    let levels = if ascii { ASCII } else { LEVELS };
    let glyph = |c: usize| match c {
        0 => ' ',
        c => levels[(c * levels.len()).div_ceil(top) - 1],
    };
    counts.iter().flat_map(|&c| std::iter::repeat_n(glyph(c), wide)).collect()
}

/// A number of a column as it is read: years without a comma, the unit beside.
fn say(column: &Column, v: f64) -> String {
    if is_period(column) && v.fract() == 0.0 {
        return format!("{v}");
    }
    let number = format_value(v);
    column.unit.map_or(number.clone(), |u| u.apply(&number))
}

/// `Adelie 44%, Gentoo 36%, Chinstrap 20%`, as many as there is room for.
fn names(held: &[(String, usize)], room: usize) -> String {
    let rows: usize = held.iter().map(|h| h.1).sum();
    if held.len() > 1 && held[0].1 == 1 {
        return truncate(&format!("{} different values", count(held.len())), room);
    }
    let shares = |shown: usize| {
        let mut parts: Vec<String> = held[..shown]
            .iter()
            .map(|(name, n)| format!("{} {}", truncate(name, NAME), percent(*n as f64 / rows as f64 * 100.0)))
            .collect();
        if held.len() > shown {
            parts.push(format!("{} more", count(held.len() - shown)));
        }
        parts.join(", ")
    };
    let most = held.len().min(NAMES);
    let fits = (1..=most).rev().map(shares).find(|text| str_width(text) <= room);
    truncate(&fits.unwrap_or_else(|| shares(1)), room)
}

/// The first and the last time.
fn times(all: &[i64], opts: &Options) -> String {
    let (first, last) = all.iter().fold((i64::MAX, i64::MIN), |(a, b), &t| (a.min(t), b.max(t)));
    time_range(first, last, Grain::of(all.iter().copied(), &opts.zone), &opts.zone)
}

/// The columns of the table of lines, for a width.
struct Plan {
    name: usize,
    kind: bool,
    strip: usize,
    /// Cells for each of low, median and high; the outer two may be left out.
    number: usize,
    ends: bool,
}

impl Plan {
    fn rest(&self) -> usize {
        self.name + GAP + if self.kind { 6 + GAP } else { 0 } + MISSING.len() + GAP
    }

    fn of(width: usize, name: usize, number: usize) -> Plan {
        // The type goes first, then the ends: the shape and the middle stay.
        let tries = [(true, true), (false, true), (false, false)];
        let mut plan = Plan { name, kind: false, strip: 0, number, ends: false };
        for (kind, ends) in tries {
            plan = Plan { kind, ends, ..plan };
            let numbers = (number + GAP) * if ends { 3 } else { 1 };
            let left = width.saturating_sub(plan.rest() + numbers);
            plan.strip = left.min(STRIP);
            if left >= LEAST_STRIP {
                break;
            }
        }
        plan
    }
}

/// Two commands worth trying on this file.
fn next(table: &Table, lines: &[Line]) -> Vec<String> {
    let name = |l: &Line| crate::cli::quote_arg(&table.columns[l.column].name);
    let source = match table.source_name.as_str() {
        "stdin" => String::new(),
        file => format!(" {}", crate::cli::quote_arg(file)),
    };
    let measured = |l: &&Line| {
        let column = &table.columns[l.column];
        matches!(l.held, Held::Numbers(_)) && l.different() > 1 && numbering(column).is_none() && !is_period(column)
    };
    let mut numbers: Vec<&Line> = lines.iter().filter(measured).collect();
    // Codes and yes or no come after what was measured.
    numbers.sort_by_key(|l| l.different() < 10);
    let time = lines.iter().find(|l| matches!(l.held, Held::Times(_)));
    let texts = || lines.iter().filter(|l| matches!(l.held, Held::Names(_)));
    let group = texts().find(|l| (2..=12).contains(&l.different()));
    let mut found = Vec::new();
    if let (Some(t), Some(n)) = (time, numbers.first()) {
        found.push(format!("trend line{source} -x {} -y {}", name(t), name(n)));
    }
    if let (Some(g), Some(n)) = (group, numbers.first()) {
        found.push(format!("trend box{source} -x {} -y {}", name(g), name(n)));
    }
    if numbers.len() > 2 {
        found.push(format!("trend corr{source}"));
    }
    if let [a, b, ..] = numbers[..] {
        found.push(format!("trend scatter{source} -x {} -y {}", name(a), name(b)));
    }
    if let Some(g) = group {
        found.push(format!("trend bar{source} -x {}", name(g)));
    }
    if let Some(n) = numbers.first() {
        found.push(format!("trend hist{source} -y {}", name(n)));
    }
    let rest = texts().filter(|l| group.is_none_or(|g| g.column != l.column));
    found.extend(rest.map(|t| format!("trend bar{source} -x {}", name(t))));
    found.truncate(2);
    found
}

/// What `--stats` tells of one column, in full.
fn told(table: &Table, line: &Line, opts: &Options) -> String {
    let column = &table.columns[line.column];
    let rows = table.row_count - line.missing;
    let what = match &line.held {
        Held::Numbers(v) => format!(
            "low={}, median={}, high={}, different={}",
            full(v[0]),
            full(percentile(v, 0.5)),
            full(v[v.len() - 1]),
            line.different()
        ),
        Held::Names(n) => {
            let top: Vec<String> = n.iter().take(NAMES).map(|(name, rows)| format!("{name} {rows}")).collect();
            format!("different={}, most: {}", n.len(), top.join(", "))
        }
        Held::Times(t) => times(t, opts),
        Held::Nothing => "no values".to_string(),
    };
    format!("{}: {}, n={rows}, missing={}, {what}", clean(&column.name), column.kind.name(), line.missing)
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.x.is_some() || ask.by.is_some() || ask.z.is_some() {
        return Err(Error::new("overview does not take -x, --by or -z")
            .hint("trend overview FILE, or -y COL,COL for some of its columns"));
    }
    let asked: Vec<usize> = match ask.ys.is_empty() {
        true => (0..table.columns.len()).collect(),
        false => ask.ys.clone(),
    };
    let width = opts.width;
    let lines: Vec<Line> = asked.iter().map(|&c| Line::of(table, c)).collect();
    let next = next(table, &lines);
    let next: Vec<String> = next.into_iter().flat_map(|n| wrap_notes(&[n], width.saturating_sub(GAP))).collect();
    let below = if next.is_empty() { 0 } else { 2 + next.len() };

    let holed = lines.iter().filter(|l| l.missing > 0).count();
    let mut subtitle = vec![many(table.row_count, "row", "rows"), many(lines.len(), "column", "columns")];
    if holed > 0 {
        subtitle.push(format!("{} with missing values", count(holed)));
    }
    let worst = lines.iter().rev().max_by_key(|l| l.missing).filter(|l| l.missing > 0);
    let sentence = || match worst {
        Some(l) => format!(
            "{} has the most missing: {} of {} ({}).",
            clean(&table.columns[l.column].name),
            count(l.missing),
            many(table.row_count, "row", "rows"),
            percent(l.missing as f64 / table.row_count.max(1) as f64 * 100.0)
        ),
        None => "No column has missing values.".to_string(),
    };

    let mut shown = lines.len().min(opts.top.unwrap_or(MOST));
    if let Some(height) = opts.height {
        // Title, subtitle, sentence, blank, heads, and the note of what is left.
        let taken = 5 + usize::from(opts.summary) + below + 2;
        shown = shown.min(height.saturating_sub(taken).max(1));
    }
    let mut notes = table.notes.clone();
    if shown < lines.len() {
        notes.push(format!(
            "{} not shown; --top {} shows all",
            many(lines.len() - shown, "more column", "more columns"),
            lines.len()
        ));
    }
    let title = opts.title.clone().unwrap_or_else(|| match table.source_name.as_str() {
        "stdin" => "Overview".to_string(),
        file => clean(std::path::Path::new(file).file_name().and_then(|n| n.to_str()).unwrap_or(file)),
    });

    let drawn = &lines[..shown];
    let labels: Vec<String> = drawn.iter().map(|l| clean(&table.columns[l.column].name)).collect();
    let longest = labels.iter().map(|n| str_width(n)).max().unwrap_or(0).max("column".len());
    let middle: Vec<Option<[String; 3]>> = drawn
        .iter()
        .map(|l| match &l.held {
            Held::Numbers(v) => {
                let column = &table.columns[l.column];
                Some([v[0], percentile(v, 0.5), v[v.len() - 1]].map(|v| say(column, v)))
            }
            _ => None,
        })
        .collect();
    let number = middle.iter().flatten().flatten().map(|t| str_width(t)).max().unwrap_or(0).max("median".len());
    let plan = Plan::of(width, longest.min((width * 3 / 10).max(8)), number);

    let mut sheet = Sheet::new(&title, &subtitle, sentence, 1 + shown + below, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let miss = plan.rest() - GAP - MISSING.len();
    let from = plan.rest();
    let mut head = |x: usize, text: &str| canvas.text(x, top, text, Role::TickLabel, None);
    head(0, "column");
    if plan.kind {
        head(plan.name + GAP, "type");
    }
    head(miss, MISSING);
    let ends: Vec<usize> = (1..=3).map(|k| from + plan.strip + k * (GAP + plan.number)).collect();
    let heads: &[(usize, &str)] = match plan.ends {
        true => &[(0, "low"), (1, "median"), (2, "high")],
        false => &[(1, "median")],
    };
    if number > 0 && middle.iter().any(Option::is_some) {
        for (k, (_, text)) in heads.iter().enumerate() {
            head(ends[k] - str_width(text), text);
        }
    }
    for (i, line) in drawn.iter().enumerate() {
        let y = top + 1 + i;
        let column = &table.columns[line.column];
        canvas.text(0, y, &truncate(&labels[i], plan.name), Role::Empty, None);
        if plan.kind {
            let kind = if matches!(line.held, Held::Nothing) { "empty" } else { column.kind.name() };
            canvas.text(plan.name + GAP, y, kind, Role::Note, None);
        }
        let gone = match line.missing {
            0 => "–".to_string(),
            n => percent(n as f64 / table.row_count as f64 * 100.0),
        };
        let role = if line.missing == 0 { Role::Note } else { Role::Empty };
        canvas.text(miss + MISSING.len() - str_width(&gone), y, &gone, role, None);
        let room = width.saturating_sub(from);
        match (&line.held, &middle[i]) {
            (Held::Numbers(v), Some(told)) => {
                canvas.text(from, y, &strip(v, plan.strip.max(1), ask.ascii), Role::Mark, Some(0));
                for (k, (which, _)) in heads.iter().enumerate() {
                    let role = if *which == 1 { Role::Empty } else { Role::Note };
                    canvas.text(ends[k] - str_width(&told[*which]), y, &told[*which], role, None);
                }
            }
            (Held::Names(n), _) => canvas.text(from, y, &names(n, room), Role::Empty, None),
            (Held::Times(t), _) => canvas.text(from, y, &truncate(&times(t, opts), room), Role::Empty, None),
            _ => canvas.text(from, y, "no values", Role::Note, None),
        }
    }
    if !next.is_empty() {
        let y = top + shown + 2;
        canvas.text(0, y, "try next", Role::Note, None);
        for (i, line) in next.iter().enumerate() {
            canvas.text(GAP, y + 1 + i, line, Role::Empty, None);
        }
    }
    let stats = match opts.stats {
        true => lines.iter().map(|l| told(table, l, opts)).collect(),
        false => Vec::new(),
    };
    Ok(sheet.done(stats, opts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_fall_evenly_into_bins() {
        let all: Vec<f64> = (0..48).map(f64::from).collect();
        assert_eq!(bins(&all, 16), vec![3; 16]);
        assert_eq!(bins(&[0.0, 0.0, 1.0], 16), [2, 1]);
        assert_eq!(bins(&[7.0, 7.0], 16), [2]);
        // Steps of a tenth, whose sums are not exact.
        let tenths: Vec<f64> = (0..32).map(|i| f64::from(i) * 0.1).map(|v| (v * 10.0).round() / 10.0).collect();
        assert_eq!(bins(&tenths, 16), vec![2; 16]);
    }

    #[test]
    fn a_bin_with_a_row_is_never_blank() {
        let mut v = vec![0.0; 1000];
        v.extend([1.0, 3.0]);
        assert_eq!(strip(&v, 8, false), "██▁▁  ▁▁");
        assert_eq!(strip(&v, 8, true), "@@..  ..");
    }
}
