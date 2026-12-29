//! Whether the headline holds, worked out again from the rows, and whether it
//! leaves out what the chart plainly shows. What fails is said anew from the
//! rows, or not at all.

use super::super::line::{self, Axis, LineSpec};
use super::super::{words, End, Options, HEADLINE};
use super::Line;
use crate::data::Table;
use crate::num::Unit;
use crate::time::{DateTime, Zone, DAY_MS};

/// A headline without what it says twice: `at 99% of 100% (99%)`.
pub(crate) fn tidy(said: &str) -> String {
    let mut out = said.to_string();
    let mut from = 0;
    while let Some(open) = out[from..].find(" (").map(|i| i + from) {
        let Some(shut) = out[open..].find(')').map(|i| i + open) else {
            break;
        };
        let held = &out[open + 2..shut];
        let number = held.starts_with(|c: char| c.is_ascii_digit()) && !held.contains(' ');
        let clause = out[..open].rfind("; ").map_or(0, |i| i + 2);
        if number && out[clause..open].split(' ').any(|w| w.trim_end_matches([',', ';', ':']) == held) {
            out.replace_range(open..=shut, "");
        } else {
            from = shut;
        }
    }
    out
}

fn mean(values: &[f64]) -> f64 {
    values.iter().map(|v| v / values.len() as f64).sum()
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    let middle = sorted.len() / 2;
    *sorted.select_nth_unstable_by(middle, f64::total_cmp).1
}

fn span(values: &[f64]) -> f64 {
    let (low, high) = crate::stats::range(values.iter().copied());
    high - low
}

/// What one value usually lies off the next.
fn step(values: &[f64]) -> f64 {
    let steps: Vec<f64> = values.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    if steps.is_empty() { 0.0 } else { median(&steps) }
}

/// The values at each end of a line that are taken for where it began and where
/// it stands: a tenth, and never one alone.
fn tail(n: usize) -> usize {
    (n / 10).max(3).min(n)
}

/// The line that went the wrong way while the others did not.
pub(super) struct Worse {
    pub(super) line: usize,
    from: f64,
    to: f64,
    /// The values each of the two is the mean of.
    of: usize,
    /// No other line moved by as much as a twentieth.
    alone: bool,
}

/// A change that is told: this part of where a line began, and this much of
/// what any other line changed.
const CHANGED: f64 = 0.1;
const FARTHER: f64 = 2.0;
const HELD: f64 = 0.05;

pub(super) fn worse(lines: &[Line], lower_is_better: bool) -> Option<Worse> {
    if lines.len() < 2 || lines.iter().any(|l| l.points.len() < 6) {
        return None;
    }
    let sign = if lower_is_better { 1.0 } else { -1.0 };
    let went: Vec<(f64, f64, f64)> = lines
        .iter()
        .map(|line| {
            let values = line.values();
            let k = tail(values.len());
            let (a, b) = (mean(&values[..k]), mean(&values[values.len() - k..]));
            // What the two means would differ by if nothing changed.
            let sure = (b - a).abs() > 3.0 * step(&values) / (k as f64).sqrt();
            let part = if a > 0.0 { (b - a) / a } else { 0.0 };
            (a, b, if sure { part * sign } else { 0.0 })
        })
        .collect();
    let most = (0..went.len()).max_by(|&i, &j| went[i].2.total_cmp(&went[j].2))?;
    let next = (0..went.len()).filter(|&i| i != most).map(|i| went[i].2).fold(0.0, f64::max);
    (went[most].2 >= CHANGED && went[most].2 >= FARTHER * next).then(|| Worse {
        line: most,
        from: went[most].0,
        to: went[most].1,
        of: tail(lines[most].points.len()),
        alone: went.iter().enumerate().all(|(i, w)| i == most || w.2.abs() < HELD),
    })
}

/// A number as printed, and half of its last place.
fn printed(text: &str) -> Option<(f64, f64)> {
    let text = text.trim_end_matches([',', ';', ':', '.', ')']).trim_start_matches('(').replace('−', "-");
    let bare: String = text.chars().filter(|c| !matches!(c, '$' | '€' | '£' | ',' | '%')).collect();
    let (digits, size) = match bare.chars().last()? {
        'k' => (&bare[..bare.len() - 1], 1e3),
        'M' => (&bare[..bare.len() - 1], 1e6),
        'B' => (&bare[..bare.len() - 1], 1e9),
        _ => (&bare[..], 1.0),
    };
    let value: f64 = digits.parse().ok()?;
    let places = digits.split_once('.').map_or(0, |d| d.1.len());
    Some((value * size, 0.5 * 10f64.powi(-(places as i32)) * size))
}

fn is(text: &str, value: f64) -> Option<bool> {
    let (v, half) = printed(text)?;
    Some((v - value).abs() <= half * 1.0001 + value.abs() * 1e-9)
}

/// What a sentence writes for an x: only the parts it names.
#[derive(Debug, Default, PartialEq)]
struct When {
    month: Option<u32>,
    day: Option<u32>,
    year: Option<i64>,
    clock: Option<(u32, u32)>,
    number: Option<f64>,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl When {
    /// The x that `words` start with, and how many of them it takes.
    fn read(words: &[&str]) -> Option<(When, usize)> {
        let bare = |w: &str| w.trim_end_matches([',', ';', ':', '.', ')']).to_string();
        let mut when = When::default();
        let mut taken = 0;
        for word in words.iter().take(4) {
            let text = bare(word);
            let clock = text.split_once(':').and_then(|(h, m)| Some((h.parse().ok()?, m.get(..2)?.parse().ok()?)));
            let number = text.replace(',', "").parse::<f64>().ok();
            match (MONTHS.iter().position(|m| *m == text), clock, number) {
                (Some(m), _, _) if when.month.is_none() && taken == 0 => when.month = Some(m as u32 + 1),
                (_, Some(c), _) if when.clock.is_none() => when.clock = Some(c),
                (_, _, Some(n)) if when.month.is_some() && when.day.is_none() && n <= 31.0 => when.day = Some(n as u32),
                (_, _, Some(n)) if when.month.is_some() && when.year.is_none() && (1000.0..=9999.0).contains(&n) => {
                    when.year = Some(n as i64);
                }
                (_, _, Some(n)) if taken == 0 => when.number = Some(n),
                // `game 30`: the name of the x before it.
                _ if taken == 0 && words.get(1).is_some_and(|w| bare(w).replace(',', "").parse::<f64>().is_ok()) => {
                    let n = bare(words[1]).replace(',', "").parse().ok()?;
                    return Some((When { number: Some(n), ..When::default() }, 2));
                }
                _ => break,
            }
            taken += 1;
            // `Jan 5, 2025` goes on past its comma, `Jan 5, up to` does not.
            if when.number.is_some() || word.ends_with(';') || when.year.is_some() && when.clock.is_none() && word.ends_with(',') {
                break;
            }
        }
        (taken > 0).then_some((when, taken))
    }

    fn fits(&self, x: f64, zone: Option<&Zone>) -> bool {
        match (zone, self.number) {
            (None, Some(n)) => n == x,
            (None, None) => false,
            (Some(zone), number) => {
                let at = DateTime::from_ms(zone.wall_ms(x as i64));
                let year = self.year.or(number.map(|n| n as i64));
                self.month.is_none_or(|m| m == at.month)
                    && self.day.is_none_or(|d| d == at.day)
                    && year.is_none_or(|y| y == at.year)
                    && self.clock.is_none_or(|c| c == (at.hour, at.minute))
            }
        }
    }
}

/// The values a sentence gives with their x, as places in the line. `None`
/// where one of them is not there as it is said.
fn named(said: &str, points: &[(f64, f64)], zone: Option<&Zone>) -> Option<Vec<usize>> {
    let words: Vec<&str> = said.split(' ').collect();
    let mut found = Vec::new();
    for i in 0..words.len().saturating_sub(2) {
        if words[i].ends_with([',', ';']) || !matches!(words[i + 1], "on" | "at" | "in") || printed(words[i]).is_none() {
            continue;
        }
        let Some((when, _)) = When::read(&words[i + 2..]) else {
            continue;
        };
        let there: Vec<usize> = (0..points.len()).filter(|&k| when.fits(points[k].0, zone)).collect();
        let exact = there.iter().copied().find(|&k| is(words[i], points[k].1) == Some(true));
        // `405 in Jan` of daily values is the mean of that month.
        let pooled = || {
            let held: Vec<f64> = there.iter().map(|&k| points[k].1).collect();
            (held.len() > 1 && is(words[i], mean(&held)) == Some(true)).then(|| there[there.len() / 2])
        };
        found.push(exact.or_else(pooled)?);
    }
    Some(found)
}

/// The part of all a line spans that it may go beyond the two ends of a leg, and
/// how often what single values jitter: less than that is chance, of which a
/// short line has less.
const BEYOND: f64 = 0.25;
const CHANCE: f64 = 4.0;
const CHANCE_SHORT: f64 = 2.5;

/// What a value usually lies off the middle of the two beside it: a steady slope
/// has none of it.
fn jitter(values: &[f64]) -> f64 {
    let off: Vec<f64> = values.windows(3).map(|w| (w[1] - (w[0] + w[2]) / 2.0).abs()).collect();
    if off.is_empty() { 0.0 } else { median(&off) }
}

fn room(values: &[f64], calm: &[f64]) -> f64 {
    let chance = if values.len() < 30 { CHANCE_SHORT } else { CHANCE };
    (BEYOND * span(calm)).max(chance * jitter(values))
}

/// The line without what single values jump.
fn calmed(values: &[f64]) -> Vec<f64> {
    let k = if values.len() < 60 { 1 } else { 3 };
    (0..values.len()).map(|i| median(&values[i.saturating_sub(k)..(i + k + 1).min(values.len())])).collect()
}

/// Where a line goes farthest past both ends of the leg from `a` to `b`: how
/// far, and where.
fn beyond(values: &[f64], calm: &[f64], a: usize, b: usize) -> (f64, usize) {
    let (low, high) = (values[a].min(values[b]), values[a].max(values[b]));
    let over = |i: &usize| (calm[*i] - high).max(low - calm[*i]);
    let at = (a..=b).max_by(|i, j| over(i).total_cmp(&over(j))).unwrap_or(a);
    // The value there, not the middle of those around it.
    let up = calm[at] > high;
    let near = at.saturating_sub(3).max(a)..=(at + 3).min(b);
    let sign = if up { 1.0 } else { -1.0 };
    let spot = near.max_by(|&i, &j| (values[i] * sign).total_cmp(&(values[j] * sign))).unwrap_or(at);
    (over(&at), spot)
}

/// Whether a sentence that follows a line from its start to its end passes over
/// a turn as large as those it names.
fn passes_over(values: &[f64], turns: &[usize]) -> bool {
    let calm = calmed(values);
    let room = room(values, &calm);
    turns.windows(2).any(|w| w[0] < w[1] && beyond(values, &calm, w[0], w[1]).0 > room)
}

/// The turns a line is told by: its ends, and up to three between them, each
/// where it goes farthest past what is told without it.
fn turns(values: &[f64]) -> Option<Vec<usize>> {
    let calm = calmed(values);
    let room = room(values, &calm);
    let mut turns = vec![0, values.len() - 1];
    for _ in 0..4 {
        let far = turns.windows(2).map(|w| beyond(values, &calm, w[0], w[1])).max_by(|a, b| a.0.total_cmp(&b.0))?;
        if far.0 <= room {
            return Some(turns);
        }
        if turns.len() == 5 || turns.contains(&far.1) {
            return None;
        }
        turns.push(far.1);
        turns.sort_unstable();
    }
    None
}

/// How numbers and x are written on this chart.
struct Pen {
    axis: Axis,
    range: (f64, f64),
    unit: Option<Unit>,
    word: String,
    names: Vec<String>,
    years: bool,
}

impl Pen {
    fn of(table: &Table, spec: &LineSpec, opts: &Options, lines: &[Line]) -> Option<Pen> {
        let data = line::gather(table, spec, opts, usize::MAX).ok()?;
        let (unit, _) = line::units(table, spec, opts);
        let plain = |name: &str| words::spaced(&words::for_people(name, opts.unit.as_deref()), None);
        let names = lines.iter().map(|l| match spec.by {
            Some(_) => l.name.replace(char::is_control, " "),
            None => plain(&l.name),
        });
        let word = opts.unit.as_deref().filter(|u| unit.is_none() && !u.contains(' '));
        Some(Pen {
            names: names.collect(),
            range: data.ends(),
            years: data.years(),
            unit,
            word: word.map(|w| format!(" {w}")).unwrap_or_default(),
            axis: data.axis,
        })
    }

    fn value(&self, v: f64) -> String {
        line::value_text(v, self.unit).replace('-', "−")
    }

    fn x(&self, x: f64) -> String {
        line::short_x(&self.axis, self.range, x)
    }

    /// `on Mar 8`, `in 2019`, `at 307`
    fn at(&self, x: f64) -> String {
        let said = self.x(x);
        let day = said.split(' ').nth(1).is_some_and(|d| d.trim_end_matches(',').len() < 3);
        let word = match &self.axis {
            _ if self.years => "in",
            Axis::Time { .. } if said.contains(':') && !said.contains(' ') => "at",
            Axis::Time { .. } if day => "on",
            Axis::Time { .. } => "in",
            _ => "at",
        };
        format!("{word} {said}")
    }
}

fn zone_of(pen: &Pen) -> Option<&Zone> {
    match &pen.axis {
        Axis::Time { zone, .. } => Some(zone),
        _ => None,
    }
}

/// How near a turn lies to the highest or lowest value that it stands for, as a
/// part of all the line spans.
const SLACK: f64 = 0.02;

/// The course of a lone line: where it began, its turns, where it ends.
fn course(pen: &Pen, points: &[(f64, f64)]) -> String {
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let fits = |said: &String| said.chars().count() <= HEADLINE;
    let last = pen.value(values[values.len() - 1]) + &pen.word;
    // A course that leaves out the highest or the lowest value is none.
    let (low, high) = crate::stats::range(values.iter().copied());
    let near = SLACK * (high - low);
    let whole = |t: &Vec<usize>| {
        t.iter().any(|&i| values[i] >= high - near) && t.iter().any(|&i| values[i] <= low + near)
    };
    let path = turns(&values).filter(|t| t.len() > 2 && whole(t)).map(|turns| {
        let mut said = String::new();
        for (k, w) in turns.windows(2).take(turns.len() - 2).enumerate() {
            let way = if values[w[1]] > values[w[0]] { "rose" } else { "fell" };
            said += &match k {
                0 => format!("{way} from {} {}", pen.value(values[0]), pen.at(points[0].0)),
                _ => format!(", {way}"),
            };
            said += &format!(" to {} {}", pen.value(values[w[1]]), pen.at(points[w[1]].0));
        }
        format!("{said} and ended at {last}")
    });
    let end = |sign: f64| {
        let all = (0..values.len()).rev();
        let i = all.max_by(|&i, &j| (values[i] * sign).total_cmp(&(values[j] * sign))).unwrap_or(0);
        format!("{} {}", pen.value(values[i]), pen.at(points[i].0))
    };
    let ends = format!("high {}, low {}", end(1.0), end(-1.0));
    [path.unwrap_or_default(), format!("{ends}; ends at {last}"), ends.clone()]
        .into_iter()
        .find(|said| !said.is_empty() && fits(said))
        .unwrap_or_default()
}

/// Who lies highest and who lowest over all their values.
fn averages(pen: &Pen, lines: &[Line], opts: &Options) -> String {
    let means: Vec<f64> = lines.iter().map(|l| mean(&l.values())).collect();
    let by = |i: &usize, j: &usize| means[*i].total_cmp(&means[*j]);
    let (Some(high), Some(low)) = ((0..means.len()).max_by(by), (0..means.len()).min_by(by)) else {
        return String::new();
    };
    let (top, end) = (pen.value(means[high]), pen.value(means[low]));
    if top == end {
        return String::new();
    }
    let said = match (lines.len(), opts.leading()) {
        (2, _) => format!("{} averages higher than {}: {top} against {end}", pen.names[high], pen.names[low]),
        (_, End::Highest) => format!("{} averages highest at {top}, {} lowest at {end}", pen.names[high], pen.names[low]),
        (_, End::Lowest) => format!("{} averages lowest at {end}, {} highest at {top}", pen.names[low], pen.names[high]),
    };
    if said.chars().count() > HEADLINE { String::new() } else { said }
}

/// What one row of a line is called where its rows are even.
fn row_word(pen: &Pen, points: &[(f64, f64)]) -> &'static str {
    let steps: Vec<f64> = points.windows(2).map(|w| (w[1].0 - w[0].0) / DAY_MS as f64).collect();
    match (&pen.axis, median(&steps)) {
        (Axis::Time { .. }, s) if (0.9..1.1).contains(&s) => "days",
        (Axis::Time { .. }, s) if (6.9..7.1).contains(&s) => "weeks",
        (Axis::Time { .. }, s) if (27.0..32.0).contains(&s) => "months",
        _ => "values",
    }
}

/// `checkout rose 45%, from 110 in the first 7 days to 160 in the last 7`
fn got_worse(pen: &Pen, lines: &[Line], worse: &Worse, width: usize) -> String {
    let (from, to) = (pen.value(worse.from), pen.value(worse.to));
    let verb = if worse.to > worse.from { "rose" } else { "fell" };
    let by = match pen.unit {
        Some(Unit::Percent) => {
            let (Some(a), Some(b)) = (printed(&from), printed(&to)) else {
                return String::new();
            };
            format!("{} points", crate::num::format_value((crate::stats::difference(b.0, a.0)).abs()))
        }
        _ => {
            let part = (worse.to - worse.from).abs() / worse.from * 100.0;
            if part < 10.0 { format!("{part:.1}%") } else { format!("{part:.0}%") }
        }
    };
    let (n, word) = (worse.of, row_word(pen, &lines[worse.line].points));
    let lead = format!("{} {verb} {by}, from {from}{} in the first {n} {word} to {to} in the last {n}", pen.names[worse.line], pen.word);
    let others = match lines.len() {
        _ if !worse.alone => String::new(),
        2 => format!("; {} did not", pen.names[1 - worse.line]),
        _ => "; the others did not".to_string(),
    };
    // What the others did is said where it takes no second line.
    let whole = Some(format!("{lead}{others}")).filter(|s| s.chars().count() <= HEADLINE.min(width.saturating_sub(2)));
    whole.or(Some(lead).filter(|s| s.chars().count() <= HEADLINE)).unwrap_or_default()
}

/// How far single values may jump, beside all that is drawn, for the last one to
/// say where a line stands; and how far off its last tenth it may lie.
const JUMPS: f64 = 0.03;
const OFF: f64 = 0.25;

/// Whether the headline ranks lines by one last value of many that jump, though
/// their last tenth says otherwise.
fn by_one_value(said: &str, lines: &[Line], names: &[String]) -> bool {
    if !said.contains(" end") || said.contains("mean") {
        return false;
    }
    let all = crate::stats::range(lines.iter().flat_map(|l| l.points.iter().map(|p| p.1)));
    let jumpy = lines.iter().any(|l| step(&l.values()) > JUMPS * (all.1 - all.0));
    let tails: Vec<f64> = lines.iter().map(|l| { let v = l.values(); median(&v[v.len() - tail(v.len())..]) }).collect();
    let last = |i: usize| lines[i].points[lines[i].points.len() - 1].1;
    let told = (0..lines.len()).filter(|&i| said.contains(names[i].as_str()));
    let off = told.clone().any(|i| (last(i) - tails[i]).abs() > OFF * span(&lines[i].values()));
    let order = |of: &dyn Fn(usize) -> f64| {
        let by = |i: &usize, j: &usize| of(*i).total_cmp(&of(*j));
        ((0..lines.len()).max_by(by), (0..lines.len()).min_by(by))
    };
    jumpy && (off || order(&last) != order(&|i| tails[i]))
}

/// Whether what a headline of a known shape says is not so. One of another
/// shape is not judged.
fn is_false(said: &str, lines: &[Line], names: &[String]) -> bool {
    if said.contains("mean") {
        return false;
    }
    let clause = said.split("; ").next().unwrap_or_default();
    // `A ends highest at 12, B lowest at 3` and the same of averages.
    let told = |word: &str, of: &dyn Fn(&Line) -> f64| -> Option<bool> {
        let (first, rest) = clause.split_once(word)?;
        let who = names.iter().position(|n| n == first)?;
        let (end, rest) = rest.split_once(" at ")?;
        let (value, rest) = rest.split_once(", ").unwrap_or((rest, ""));
        let values: Vec<f64> = lines.iter().map(of).collect();
        let (low, high) = crate::stats::range(values.iter().copied());
        let want = |end: &str| match end { "highest" => Some(high), "lowest" => Some(low), _ => None };
        // Among lines drawn some may be left out, and are named in no headline.
        let holds = |i: usize, end: &str, value: &str| {
            Some(is(value, values[i])? && (values[i] - want(end)?).abs() <= values[i].abs() * 1e-9)
        };
        let mut ok = holds(who, end, value)?;
        if let Some((other, value)) = rest.split_once(" at ") {
            let (other, end) = other.rsplit_once(' ')?;
            ok &= holds(names.iter().position(|n| n == other)?, end, value)?;
        }
        Some(ok)
    };
    let last = |l: &Line| l.points[l.points.len() - 1].1;
    let judged = told(" ends ", &last).or_else(|| told(" averages ", &|l| mean(&l.values())));
    judged == Some(false)
}

/// Whether a line said not to have moved toward a goal moves there all the
/// while, but for one jump the other way.
fn moves_after_all(points: &[(f64, f64)], target: f64) -> bool {
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let way = (target - values[values.len() - 1]).signum();
    let steps: Vec<f64> = values.windows(2).map(|w| (w[1] - w[0]) * way).collect();
    let forward: f64 = steps.iter().filter(|s| **s > 0.0).sum();
    let back = steps.iter().filter(|s| **s < 0.0).map(|s| -s);
    let (all, one) = (back.clone().sum::<f64>(), back.fold(0.0, f64::max));
    steps.len() >= 6 && one > 0.0 && all - one < 0.5 * forward
}

/// The headline to print in place of `said`: `None` keeps it, an empty one
/// leaves it out.
pub(super) fn better_said(
    said: &str,
    table: &Table,
    spec: &LineSpec,
    opts: &Options,
    lines: &[Line],
    worse: Option<&Worse>,
    jumbled: bool,
) -> Option<String> {
    let whole = opts.top.is_none() && opts.annotations.iter().all(|a| !a.contains('='));
    if let Some(target) = opts.level {
        let (stands, _) = said.split_once(": over the last ").filter(|s| s.1.ends_with("it has not moved toward it"))?;
        return moves_after_all(&lines[0].points, target).then(|| stands.to_string());
    }
    if !whole || opts.lead.is_some() && lines.len() < 2 {
        return None;
    }
    let pen = Pen::of(table, spec, opts, lines)?;
    if let Some(worse) = worse {
        let name = &pen.names[worse.line];
        let told = said.starts_with(name.as_str()) && !said.contains(" ends ") && !said.contains(" averages ");
        return (!told).then(|| got_worse(&pen, lines, worse, opts.width)).filter(|s| !s.is_empty());
    }
    if let [one] = lines {
        // Told from its start to its end, turn by turn.
        let name = &pen.names[0];
        let rest = said.strip_prefix(name.as_str()).unwrap_or(said).trim_start_matches([' ', ':']);
        let follows = ["from ", "rose ", "fell "].iter().any(|w| rest.starts_with(w)) && !rest.contains(" in the first ");
        let vague = rest.contains("among other turns") || rest.starts_with("no clear change: ");
        if !(follows || vague) || opts.log || one.points.len() < 6 || rest.contains("about ") {
            return None;
        }
        let values = one.values();
        let ends = rest.contains("; high ") || rest.contains("; low ");
        let spots = match rest.starts_with("no clear") || rest.contains(", from ") && !ends {
            true => Some(Vec::new()),
            false => named(rest, &one.points, zone_of(&pen)),
        };
        // A value that is not there at the time it is said to be.
        let Some(mut spots) = spots else {
            return Some(course(&pen, &one.points));
        };
        spots.extend([0, values.len() - 1]);
        spots.sort_unstable();
        spots.dedup();
        // The highest and the lowest value are told: no turn is larger.
        let all = crate::stats::range(values.iter().copied());
        if [all.0, all.1].iter().all(|v| spots.iter().any(|&i| values[i] == *v)) {
            return None;
        }
        return passes_over(&values, &spots).then(|| course(&pen, &one.points));
    }
    let jumbled = jumbled && (said.is_empty() || said.contains(" end"));
    if jumbled || by_one_value(said, lines, &pen.names) {
        return Some(averages(&pen, lines, opts));
    }
    is_false(said, lines, &pen.names).then(String::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_not_said_twice() {
        assert_eq!(tidy("at 99% of 100% (99%); grew 1% a day"), "at 99% of 100%; grew 1% a day");
        assert_eq!(tidy("at 45 of 90 (50%)"), "at 45 of 90 (50%)");
        assert_eq!(tidy("peak 7 (2 times) on Jan 7"), "peak 7 (2 times) on Jan 7");
    }

    #[test]
    fn an_x_is_read_as_it_is_written() {
        let read = |s: &str| When::read(&s.split(' ').collect::<Vec<_>>());
        let day = When { month: Some(1), day: Some(5), year: Some(2025), ..When::default() };
        assert_eq!(read("Jan 5, 2025, down to 4"), Some((day, 3)));
        let day = When { month: Some(1), day: Some(5), ..When::default() };
        assert_eq!(read("Jan 5, down to 4"), Some((day, 2)));
        assert_eq!(read("game 30, then"), Some((When { number: Some(30.0), ..When::default() }, 2)));
        assert_eq!(read("1,307 down"), Some((When { number: Some(1307.0), ..When::default() }, 1)));
    }

    #[test]
    fn a_peak_between_two_named_values_is_passed_over() {
        let values: Vec<f64> = (0..40).map(|i| if i < 20 { 1191.0 + 25.0 * f64::from(i) } else { 1691.0 - 10.0 * f64::from(i - 20) }).collect();
        assert!(passes_over(&values, &[0, 35, 39]));
        assert!(!passes_over(&values, &[0, 20, 39]));
        assert_eq!(turns(&values), Some(vec![0, 20, 39]));
    }

    #[test]
    fn one_line_that_climbs_is_the_worse_one() {
        let line = |name: &str, rise: f64| Line {
            name: name.to_string(),
            points: (0..30).map(|i| (f64::from(i), 100.0 + rise * f64::from(i) + f64::from(i % 3))).collect(),
        };
        let lines = [line("a", 0.0), line("b", 2.0), line("c", 0.05)];
        assert_eq!(worse(&lines, true).map(|w| (w.line, w.alone)), Some((1, true)));
        assert!(worse(&lines, false).is_none());
        // Two that climbed alike: neither is the one.
        assert!(worse(&[line("a", 2.0), line("b", 2.1)], true).is_none());
    }
}
