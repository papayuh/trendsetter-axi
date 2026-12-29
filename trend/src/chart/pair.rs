//! Two values for every name: before and after, or an amount and its target.
//!
//! Before and after is an arrow of two dots on a board. Against a target it is
//! a bar with a tick where the target is. Both print the two values and how
//! far apart they are.

use std::collections::HashMap;

use super::bar::{bar_labels, beside, gather, combined_note, name_of, paint, plain_notes, scale, value_labels, BarSpec, Data, WHOLE};
use super::board::{draw_key, make_room, Board, Column, Key, Plan, Reach, Span, Ticks};
use super::{column, fold, order, rows, words, wrap_notes, Better, Combine, End, Options};
use crate::canvas::Role;
use crate::data::{Table, Value};
use crate::error::Result;
use crate::frame::{Frame, Surface};
use crate::num::{tidy, Unit};
use crate::scale::{ticks_fit, XScale, XTick};
use crate::theme::Tone;
use crate::width::str_width;

/// What the second value is to the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The first is before, the second after.
    Change,
    /// The first is what was measured, the second what it should be.
    Target,
}

#[derive(Debug, Clone)]
pub struct PairSpec {
    pub name: usize,
    /// Before and after, or amount and target.
    pub values: [usize; 2],
    pub how: How,
    /// Keep the file's order.
    pub given: bool,
}

/// One drawn row.
#[derive(Debug, Clone)]
pub struct PairRow {
    pub name: String,
    pub values: [Option<f64>; 2],
    pub row: usize,
}

#[derive(Debug, Clone)]
pub struct PairMeta {
    pub rows: Vec<PairRow>,
    /// The first column of the panel or the bars.
    pub x: usize,
    /// How a value maps into cells from `x`; for bars, from zero.
    pub reach: Reach,
}

const DEFAULT_TOP: usize = 40;
/// The lines and the names of the sentence on who is over their target.
const SENTENCE_LINES: usize = 3;
const OVER_NAMED: usize = 5;

/// Every row's values and the words for the two sides.
#[derive(Clone)]
struct Pairs {
    title: String,
    heads: [String; 2],
    rows: Vec<Row>,
    unit: Option<Unit>,
    word: Option<String>,
    notes: Vec<String>,
    /// Places in a ranking: 1 is best, and less is up.
    ranks: bool,
}

const RANKS: [&str; 6] = ["rank", "ranking", "position", "place", "standing", "seed"];

/// Whether both columns are places in a ranking, by name and by value.
/// The most the largest of two columns may be of the smallest for both to be
/// of one size.
const ONE_SIZE: f64 = 3.0;

fn are_ranks(heads: &[String; 2], rows: &[Row]) -> bool {
    let named = |head: &String| {
        head.to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|w| RANKS.contains(&w))
    };
    let place = |v: f64| v >= 1.0 && v.fract() == 0.0 && v < 1e6;
    heads.iter().all(named) && rows.iter().all(|r| r.1.iter().flatten().all(|v| place(*v)))
}

const TARGETS: [&str; 14] = [
    "budget", "target", "goal", "plan", "planned", "quota", "limit", "slo", "sla", "expected",
    "threshold", "allowed", "forecast", "estimate",
];

/// The word for a target: that of its column's name where it has one, such as
/// `budget`, else `target`.
fn target_word(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| TARGETS.contains(w))
        .map_or("target".to_string(), |w| match w {
            "slo" | "sla" => w.to_uppercase(),
            _ => w.to_string(),
        })
}

/// The value of `goal` for each name, where every name has one value on all
/// its rows.
fn one_per_name(table: &Table, name: usize, goal: usize) -> Option<HashMap<String, f64>> {
    let mut all: HashMap<String, f64> = HashMap::new();
    for row in 0..table.row_count {
        if let Value::Num(v) = table.columns[goal].values[row] {
            let key = name_of(&table.columns[name], row);
            if *all.entry(key).or_insert(v) != v {
                return None;
            }
        }
    }
    Some(all)
}

/// Whether a column holds what a value should be.
pub fn is_target(name: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| TARGETS.contains(&w))
}

type Row = (String, [Option<f64>; 2]);

/// One row per name of either side, in the order they come, and what was
/// combined or left out.
fn join(sides: &[Data]) -> (Vec<Row>, Vec<String>) {
    let mut rows: Vec<Row> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let (mut missing, mut shared, mut too_large) = (0, false, 0);
    let mut mean = false;
    for (side, data) in sides.iter().enumerate() {
        missing += data.missing;
        shared |= data.shared_rows > 0;
        mean |= data.mean;
        too_large += data.too_large;
        for (name, v) in &data.bars {
            let i = *index.entry(name.clone()).or_insert_with(|| {
                rows.push((name.clone(), [None, None]));
                rows.len() - 1
            });
            rows[i].1[side] = Some(*v);
        }
    }
    let mut notes = Vec::new();
    let s = |n: usize| if n == 1 { "" } else { "s" };
    if shared {
        let held = sides.iter().flat_map(|d| d.held.values().copied());
        let note = combined_note(mean, false, held).replace("each bar", "each value");
        notes.push(note.replace("a longer bar", "a larger total"));
    }
    if missing > 0 {
        notes.push(format!("{missing} missing value{} skipped", s(missing)));
    }
    if too_large > 0 {
        notes.push(format!("{too_large} value{} beyond 1e300 not shown", s(too_large)));
    }
    (rows, notes)
}

/// The unit asked for, or the one the data is written in, and a unit that is a
/// word.
fn units(opts: &Options, own: Option<Unit>) -> (Option<Unit>, Option<String>) {
    match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            let word = symbol.is_none().then(|| u.clone());
            (symbol, word.filter(|u| !u.is_empty()))
        }
        None => (own, None),
    }
}

/// Two gathered sides, before first, as arrows: what `--vs` draws for bars.
pub(super) fn render_sides(
    sides: [(&str, Data); 2],
    title: String,
    unit: Option<Unit>,
    more_notes: Vec<String>,
    opts: &Options,
) -> Result<(Frame, PairMeta)> {
    let heads = [sides[0].0.to_string(), sides[1].0.to_string()];
    let sides = sides.map(|s| s.1);
    let (rows, mut notes) = join(&sides);
    notes.extend(more_notes);
    let inner = opts.content();
    let (unit, word) = units(&inner, unit);
    let pairs = Pairs {
        title,
        heads,
        rows,
        unit,
        word,
        notes,
        ranks: false,
    };
    // Two files are set side by side by their levels.
    let inner = Options { levels: true, ..inner };
    finished(&inner, opts, |opts| Ok(change(pairs.clone(), false, opts)))
}

/// Draw, again without the sentence if that breaks the line budget, and put
/// the card around.
fn finished(
    inner: &Options,
    opts: &Options,
    draw: impl Fn(&Options) -> Result<(Frame, PairMeta)>,
) -> Result<(Frame, PairMeta)> {
    let (mut frame, mut meta) = draw(inner)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(&inner.without_summary())?;
    }
    let by = opts.card(&mut frame);
    meta.x += by;
    for row in &mut meta.rows {
        row.row += by;
    }
    Ok((frame, meta))
}

fn read(table: &Table, spec: &PairSpec, opts: &Options) -> Result<Pairs> {
    let heads = spec.values.map(|c| {
        let name = &table.columns[c].name;
        match spec.how {
            // What is measured against what is read as words.
            How::Target => words::spaced(name, None),
            How::Change => name.replace(char::is_control, " "),
        }
    });
    // A unit of the data only when both columns are written in it.
    let [a, b] = spec.values.map(|c| table.columns[c].unit);
    let (unit, word) = units(opts, a.filter(|_| a == b));
    let of = |value| BarSpec {
        name: spec.name,
        value: Some(value),
        sort: false,
    };
    let mut sides = vec![gather(table, &of(spec.values[0]), usize::MAX, opts)?];
    let mut once = None;
    if spec.how == How::Target {
        // One target on every row of a name is that name's target, whatever
        // is done to the amounts; else it is put together as they are.
        let same = one_per_name(table, spec.name, spec.values[1]);
        let mut goal = opts.clone();
        goal.combine = match sides[0].mean {
            true => Combine::Mean,
            false => Combine::Sum,
        };
        if same.is_some() {
            goal.combine = Combine::Mean;
        }
        let mut data = gather(table, &of(spec.values[1]), usize::MAX, &goal)?;
        if let Some(same) = same {
            for bar in &mut data.bars {
                bar.1 = same[&bar.0];
            }
            if data.shared_rows > 0 {
                once = Some(format!(
                    "the {} is the same on every row of a {} and is counted once",
                    target_word(&heads[1]),
                    words::spaced(&table.columns[spec.name].name, None),
                ));
                data.shared_rows = 0;
                data.mean = false;
            }
        }
        sides.push(data);
    } else {
        sides.push(gather(table, &of(spec.values[1]), usize::MAX, opts)?);
    }
    let (rows, mut notes) = join(&sides);
    if opts.combine == Combine::Sum {
        for note in &mut notes {
            if let Some(at) = note.find(": more rows") {
                note.truncate(at);
            }
        }
    }
    notes.extend(once);
    if let Some(ratio) = sides.iter().find_map(|d| d.ratio) {
        for note in notes.iter_mut().filter(|n| n.starts_with("each value is the")) {
            *note = ratio.note(table, sides[0].held.values().copied());
        }
    }
    notes.extend(plain_notes(table));
    let lone = rows.iter().filter(|r| r.1.contains(&None)).count();
    if lone > 0 {
        notes.push(format!("{lone} with only one of the two values"));
    }
    let title = match spec.how {
        How::Change => format!("{} to {} by {}", heads[0], heads[1], table.columns[spec.name].name),
        How::Target => format!("{} against {} by {}", heads[0], heads[1], table.columns[spec.name].name),
    };
    Ok(Pairs {
        ranks: spec.how == How::Change && are_ranks(&heads, &rows),
        title,
        heads,
        rows,
        unit,
        word,
        notes,
    })
}

/// Whether the change of these rows is said as a percent: not of values that
/// are percents, and not where a base is zero or below. One form for the whole
/// column.
fn relative(rows: &[Row], unit: Option<Unit>) -> bool {
    unit != Some(Unit::Percent)
        && rows.iter().all(|(_, v)| match *v {
            [Some(a), Some(b)] => a > 0.0 && b >= 0.0,
            _ => true,
        })
}

/// How far `to` is from `from`: points for percents, a percent where
/// `relative`, else the difference itself.
fn deltas(rows: &[Row], unit: Option<Unit>, relative: bool) -> Vec<String> {
    let differences: Vec<f64> = rows
        .iter()
        .map(|(_, v)| match *v {
            [Some(a), Some(b)] => b - a,
            _ => 0.0,
        })
        .collect();
    let points = unit == Some(Unit::Percent);
    let plain = value_labels(&differences, unit.filter(|_| !points));
    rows.iter()
        .zip(&differences)
        .zip(plain)
        .map(|(((_, v), &d), label)| {
            let [Some(a), Some(_)] = *v else {
                return "–".to_string();
            };
            let sign = if d > 0.0 { "+" } else { "" };
            if d == 0.0 {
                "0".to_string()
            } else if relative {
                let p = d / a * 100.0;
                if p >= 1000.0 {
                    return words::times(1.0 + d / a);
                }
                let text = words::percent(p.abs());
                let sign = if d > 0.0 { "+" } else { "−" };
                match text.strip_prefix('<') {
                    Some(least) => format!("<{sign}{least}"),
                    None => format!("{sign}{text}"),
                }
            } else if points {
                format!("{sign}{label} pt")
            } else {
                format!("{sign}{label}")
            }
        })
        .collect()
}

/// Both sides on one scale: suffix and decimals are shared.
fn printed(pairs: &Pairs, shown: usize) -> [Vec<String>; 2] {
    let flat: Vec<f64> = pairs.rows[..shown]
        .iter()
        .flat_map(|(_, v)| v.map(|v| v.unwrap_or(0.0)))
        .collect();
    let labels = value_labels(&flat, pairs.unit);
    [0, 1].map(|side| {
        pairs.rows[..shown]
            .iter()
            .enumerate()
            .map(|(i, (_, v))| match v[side] {
                Some(_) => labels[2 * i + side].clone(),
                None => "–".to_string(),
            })
            .collect()
    })
}

pub fn render(table: &Table, spec: &PairSpec, opts: &Options) -> Result<(Frame, PairMeta)> {
    let inner = opts.content();
    let pairs = read(table, spec, &inner)?;
    finished(&inner, opts, |opts| {
        let draw = match spec.how {
            How::Change => change,
            How::Target => target,
        };
        Ok(draw(pairs.clone(), spec.given, opts))
    })
}

/// Order rows by `key`, largest first, unless their names have an order.
/// Returns whether it sorted by the key.
fn arrange(
    rows: &mut Vec<Row>,
    given: bool,
    key: impl Fn(&[Option<f64>; 2]) -> f64,
) -> bool {
    if given {
        return false;
    }
    let names: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    match order::natural(&names) {
        Some(places) => {
            *rows = places.iter().map(|&i| rows[i].clone()).collect();
            false
        }
        None => {
            rows.sort_by(|a, b| key(&b.1).total_cmp(&key(&a.1)));
            rows.len() > 1
        }
    }
}

/// The rows that fit: title, subtitle, blank, key, axis, blank and a note go
/// around them.
fn cap(opts: &Options, summary: usize, total: usize) -> usize {
    let fits = opts.height.map_or(usize::MAX, |h| h.saturating_sub(7 + summary));
    opts.top.unwrap_or(DEFAULT_TOP).min(fits).max(1).min(total)
}

fn showing(rows: &Pairs, shown: usize, notes: &mut Vec<String>, opts: &Options) {
    let names: Vec<&str> = rows.rows.iter().map(|r| r.0.as_str()).collect();
    notes.extend(fold::rows(&names, shown, "rows", notes, opts));
}

/// `▲2` for two places up.
fn places_moved(v: &[Option<f64>; 2]) -> String {
    match *v {
        [Some(a), Some(b)] if b < a => format!("▲{}", a - b),
        [Some(a), Some(b)] if b > a => format!("▼{}", b - a),
        [Some(_), Some(_)] => "=".to_string(),
        [None, Some(_)] => "new".to_string(),
        _ => "gone".to_string(),
    }
}

/// Ticks on whole numbers only: there is no place 1.5.
fn whole_ticks(scale: &XScale, limit: usize) -> Vec<XTick> {
    let (lo, hi) = (scale.min.ceil() as i64, scale.max.floor() as i64);
    let every = |step: i64| -> Vec<XTick> {
        // 1, 5, 10: the first place is always named.
        std::iter::once(lo)
            .chain((lo / step + 1..=hi / step).map(|k| k * step).filter(|v| *v > lo))
            .map(|v| XTick::plain(v as f64, v.to_string()))
            .collect()
    };
    [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 10_000, 100_000]
        .into_iter()
        .map(every)
        .find(|t| ticks_fit(t, scale, limit))
        .unwrap_or_else(|| every(1_000_000))
}

/// The unit a column's name ends with in brackets: `Best 2025 (s)`.
fn named_unit(head: &str) -> Option<String> {
    let (_, unit) = head.trim_end().strip_suffix(')')?.rsplit_once('(')?;
    let unit = unit.trim();
    let fits = unit.chars().count() <= 6 && unit.chars().any(char::is_alphabetic) && !unit.contains('%');
    fits.then(|| unit.to_string())
}

/// Whether two columns of one unit hold values of one size, the largest under
/// three times the smallest: their change is then told in the unit, as the
/// people who read such values think of it, with the percent beside it. The
/// word to write after a difference, where the unit is not a symbol.
fn in_unit(pairs: &Pairs) -> Option<Option<String>> {
    let [a, b] = &pairs.heads;
    let word = match (pairs.unit, &pairs.word) {
        (Some(Unit::Percent), _) => return None,
        (Some(_), _) => None,
        (None, Some(word)) => Some(word.clone()),
        (None, None) => Some(named_unit(a).filter(|u| named_unit(b).as_ref() == Some(u))?),
    };
    let values = || pairs.rows.iter().flat_map(|r| r.1.into_iter().flatten());
    let least = values().fold(f64::INFINITY, f64::min);
    let most = values().fold(0.0, f64::max);
    (least > 0.0 && most < ONE_SIZE * least).then_some(word)
}

/// What a change in a unit is counted in, for the line under the title.
fn counted_in(word: Option<&str>) -> String {
    let unit = match word {
        None => "amounts",
        Some("s" | "sec" | "secs") => "seconds",
        Some("ms") => "milliseconds",
        Some("min" | "mins") => "minutes",
        Some("h" | "hr" | "hrs") => "hours",
        Some(other) => other,
    };
    format!("change in {unit}")
}

fn change(mut pairs: Pairs, given: bool, opts: &Options) -> (Frame, PairMeta) {
    let draws_bars = !opts.levels && !pairs.ranks;
    let unit_change = in_unit(&pairs).filter(|_| draws_bars);
    let relative = relative(&pairs.rows, pairs.unit) && unit_change.is_none();
    // By what the change column says. Rows with one side have no change: they
    // go last.
    // Where no row went the way asked about, the one furthest the other way is
    // the news and goes first.
    let went = |up: bool| {
        pairs.rows.iter().any(|(_, v)| matches!(*v, [Some(a), Some(b)] if a != b && (b > a) == up))
    };
    let lead = match opts.leading() {
        End::Highest if !went(true) && went(false) => End::Lowest,
        End::Lowest if !went(false) && went(true) => End::Highest,
        asked => asked,
    };
    let turn = if lead == End::Highest { 1.0 } else { -1.0 };
    let moved = |v: &[Option<f64>; 2]| match *v {
        [Some(a), Some(b)] if relative => turn * (b - a) / a,
        [Some(a), Some(b)] => turn * (b - a),
        _ => f64::NEG_INFINITY,
    };
    let ranks = pairs.ranks;
    let sorted = if ranks {
        // A ranking is its own order: the best now first, those gone last.
        let place = |v: &[Option<f64>; 2]| v[1].unwrap_or(f64::INFINITY);
        if !given {
            pairs.rows.sort_by(|a, b| place(&a.1).total_cmp(&place(&b.1)));
        }
        !given
    } else {
        arrange(&mut pairs.rows, given, moved)
    };
    let total = pairs.rows.len();
    let [before, after] = pairs.heads.clone();
    let draw_moves = !opts.levels && !ranks;
    let sentence = || {
        let both: Vec<(&str, f64, f64)> = pairs
            .rows
            .iter()
            .filter_map(|(n, v)| Some((n.as_str(), v[0]?, v[1]?)))
            .collect();
        if ranks {
            return words::places(&both);
        }
        let points = pairs.unit == Some(Unit::Percent);
        let (bare, full) = (shower(&pairs, false), shower(&pairs, true));
        // Beside bars of the change each value is written on its own scale,
        // as the rows write it.
        // As the rows write it; a difference on its own scale.
        let columns = levels(&pairs.rows, pairs.unit);
        let own = |v: f64, word: bool| {
            let row = pairs.rows.iter().zip(&columns).find_map(|(r, text)| {
                (0..2).find(|&i| r.1[i] == Some(v)).map(|i| text[i].clone())
            });
            let text = row.unwrap_or_else(|| level(v, pairs.unit));
            match pairs.word.as_ref().filter(|_| word) {
                Some(word) => format!("{text} {word}"),
                None => text,
            }
        };
        let said = |v: f64, word: bool| match (draw_moves, word) {
            (true, _) => own(v, word),
            (false, true) => full(v),
            (false, false) => bare(v),
        };
        words::change(
            &both,
            (points, relative),
            (lead, opts.better),
            &|v| said(v, false),
            &|v| said(v, true),
            &|v| match unit_change.as_ref().and_then(Option::as_ref) {
                Some(word) => format!("{} {word}", bare(v)),
                None => said(v, false),
            },
        )
    };
    let summary = match draw_moves {
        true => opts.summary_within(SENTENCE_LINES, sentence),
        false => opts.summary_lines(sentence),
    };
    let shown = cap(opts, summary.len(), total);
    let mut notes = std::mem::take(&mut pairs.notes);
    showing(&pairs, shown, &mut notes, opts);
    // The unit is not said twice: a change counted in it names it.
    let twice = |w: &String| {
        draw_moves && matches!(&unit_change, Some(Some(word)) if word == w && counted_in(Some(word)).ends_with(w.as_str()))
    };
    let mut subtitle: Vec<String> = pairs.word.clone().filter(|w| !twice(w)).into_iter().collect();
    let words = subtitle.len();
    if sorted {
        subtitle.push(if ranks {
            format!("by {after}")
        } else {
            match (opts.better, lead) {
                (None, End::Highest) => "largest rise first",
                (None, End::Lowest) => "largest fall first",
                (Some(Better::Higher), End::Highest) | (Some(Better::Lower), End::Lowest) => {
                    "most improved first"
                }
                _ => "most worsened first",
            }
            .to_string()
        });
    }
    if draw_moves {
        let furthest = pairs.rows.iter().map(|r| moved(&r.1)).fold(0.0, f64::max);
        let lit: Vec<bool> = pairs.rows[..shown]
            .iter()
            .map(|r| furthest > 0.0 && moved(&r.1) == furthest)
            .collect();
        let points = pairs.unit == Some(Unit::Percent);
        subtitle.insert(
            words,
            match (points, relative, &unit_change) {
                (true, _, _) => "change in points".to_string(),
                (_, true, _) => "percent change".to_string(),
                (_, _, Some(word)) => counted_in(word.as_deref()),
                _ => "change in amounts: a percent needs a value above zero before".to_string(),
            },
        );
        return moves(&pairs, shown, &lit, (subtitle, summary, notes), (relative, &unit_change), opts);
    }
    let [a, b] = printed(&pairs, shown);
    let rows = &pairs.rows[..shown];
    let column = |head: &str, cells, role, rank| Column {
        head: head.to_string(),
        cells,
        role,
        rank,
        series: Vec::new(),
    };
    // Up is the first hue and down a blue: the second, or the third on a light
    // ground, where the second is a red that would say worse.
    let down = if opts.theme.light() { 2 } else { 1 };
    let way = |v: &[Option<f64>; 2]| match *v {
        [Some(a), Some(b)] if a == b => None,
        [Some(a), Some(b)] => Some(if (b > a) != ranks { 0 } else { down }),
        _ => None,
    };
    let changes = if ranks {
        rows.iter().map(|r| places_moved(&r.1)).collect()
    } else {
        deltas(rows, pairs.unit, relative)
    };
    let columns = vec![
        column(&before, a, Role::Subtitle, 0),
        column(&after, b, Role::Empty, 2),
        Column {
            series: rows.iter().map(|r| way(&r.1)).collect(),
            ..column("change", changes, Role::Empty, 1)
        },
    ];
    let values = || rows.iter().flat_map(|r| r.1.into_iter().flatten());
    let plan = Plan {
        title: opts.title.clone().unwrap_or(pairs.title.clone()),
        subtitle,
        summary,
        notes,
        names: rows.iter().map(|r| r.0.clone()).collect(),
        columns,
        key: vec![
            Key { glyph: '○', tone: Tone::Text, text: before },
            Key { glyph: '●', tone: Tone::Title, text: after },
        ],
        span: if ranks { Span::tight(values()) } else { Span::of(values(), false) },
        unit: pairs.unit,
        ticks: ranks.then_some(&whole_ticks as Ticks),
        fit: None,
        width: opts.width,
        wrap: opts.height.is_none(),
    };
    let mut board = plan.lay_out(opts);
    let plain = opts.surface == Surface::Plain;
    // Where an end was asked about, the arrows that lead it stand out.
    let furthest = pairs.rows.iter().map(|r| moved(&r.1)).fold(0.0, f64::max);
    for (i, (_, v)) in rows.iter().enumerate() {
        let row = board.rows[i];
        let [from, to] = v.map(|v| v.map(|v| board.reach.cell(v)));
        let calm = opts.asked() && !ranks && !(furthest > 0.0 && moved(v) == furthest);
        let tone = match way(v) {
            Some(_) if calm => Tone::Area,
            way => way.map_or(Tone::Text, Tone::Series),
        };
        if let (Some(from), Some(to)) = (from, to) {
            let stroke = if plain { '─' } else { '━' };
            board.stroke(from.min(to), from.max(to), row, stroke, tone);
        }
        if let Some(from) = from {
            board.put(from, row, '○', if to.is_some() { tone } else { Tone::Text });
        }
        // The later value is on top when both fall in one cell.
        if let Some(to) = to {
            board.put(to, row, '●', tone);
        }
    }
    let stats = stats(&pairs, opts);
    finish(board, rows, stats, opts)
}

/// A value of a row, on a scale of its own pair: `$1.20M`.
fn level(v: f64, unit: Option<Unit>) -> String {
    bar_labels(&[v], unit, &[], WHOLE).swap_remove(0)
}

/// Before and after of every row as written: in millions, thousands and the
/// like with two decimals for all, and one more on a row where that would print
/// both alike.
fn levels(rows: &[Row], unit: Option<Unit>) -> Vec<[String; 2]> {
    let all: Vec<f64> = rows.iter().flat_map(|r| r.1.into_iter().flatten()).collect();
    let most = all.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let scale = (most >= WHOLE)
        .then(|| value_labels(&[most], None).swap_remove(0).pop())
        .flatten()
        .and_then(|suffix| {
            let power = "kMBT".find(suffix)? as i32 + 1;
            Some((10f64.powi(3 * power), suffix))
        })
        // A value that would read as nothing keeps its own scale.
        .filter(|s| all.iter().all(|v| *v == 0.0 || v.abs() / s.0 >= 0.1));
    let Some((divisor, suffix)) = scale else {
        // One set of decimals for the column.
        let shared = bar_labels(&all, unit, &[], WHOLE);
        // The labels follow the values in the order they were gathered, so
        // they can be taken in lockstep instead of searched for.
        let mut shared = shared.into_iter();
        return rows
            .iter()
            .map(|(_, v)| {
                let mut of = |v: Option<f64>| {
                    v.map_or("–".to_string(), |_| shared.next().unwrap())
                };
                [of(v[0]), of(v[1])]
            })
            .collect();
    };
    let written = |v: Option<f64>, decimals: usize| {
        v.map_or("–".to_string(), |v| {
            let text = format!("{:.decimals$}{suffix}", v.abs() / divisor);
            let text = unit.map_or(text.clone(), |u| u.apply(&text));
            format!("{}{text}", if v < 0.0 { "−" } else { "" })
        })
    };
    rows.iter()
        .map(|(_, v)| {
            let alike = v[0] != v[1] && written(v[0], 2) == written(v[1], 2);
            let decimals = if alike { 3 } else { 2 };
            [written(v[0], decimals), written(v[1], decimals)]
        })
        .collect()
}

/// The most cells of a unit's word that is written after every change.
const SHORT_UNIT: usize = 4;

/// The change of each name as a bar from a line of no change, rises to the
/// right and falls to the left, with the change and both values beside it.
fn moves(
    pairs: &Pairs,
    shown: usize,
    lit: &[bool],
    (subtitle, summary, mut notes): (Vec<String>, Vec<String>, Vec<String>),
    (relative, unit_change): (bool, &Option<Option<String>>),
    opts: &Options,
) -> (Frame, PairMeta) {
    let width = opts.width;
    let rows_shown = &pairs.rows[..shown];
    let by: Vec<f64> = rows_shown
        .iter()
        .map(|(_, v)| match *v {
            [Some(a), Some(b)] if relative => (b - a) / a,
            [Some(a), Some(b)] => tidy(b - a),
            _ => 0.0,
        })
        .collect();
    let levels: Vec<String> = levels(&pairs.rows, pairs.unit)
        .into_iter()
        .take(shown)
        .map(|[a, b]| format!("{a} → {b}"))
        .collect();
    let column = |head: &str, cells, role, rank| Column {
        head: head.to_string(),
        cells,
        role,
        rank,
        series: Vec::new(),
    };
    let mut changes = deltas(rows_shown, pairs.unit, relative);
    // The line under the title says what the change is in: a long word is not
    // said again on every row.
    if let Some(word) = unit_change.iter().flatten().find(|w| str_width(w) <= SHORT_UNIT) {
        for text in changes.iter_mut().filter(|t| *t != "0" && *t != "–") {
            text.push(' ');
            text.push_str(word);
        }
    }
    let mut columns = vec![column("change", changes, Role::Empty, 9)];
    if unit_change.is_some() {
        columns.push(column("percent", deltas(rows_shown, pairs.unit, true), Role::Subtitle, 7));
    }
    columns.push(column("before → after", levels, Role::Subtitle, 5));
    let names: Vec<String> = rows_shown.iter().map(|r| r.0.clone()).collect();
    let least = 10.max(width / 5);
    notes.extend(make_room(&mut columns, &names, width, least));
    let right: usize = columns.iter().map(|c| c.width() + 2).sum();
    let column_of_names = rows::names(&names, width, 2 + right + least, opts.height.is_none());
    let x = column_of_names.cells + 2;
    let cells = width.saturating_sub(x + right).max(4);
    let fall = by.iter().fold(0.0f64, |m, v| m.max(-v));
    let rise = by.iter().fold(0.0f64, |m, v| m.max(*v));
    // The line of no change has a column of its own.
    let (value, value_cells, before) = scale(fall, rise, cells - 1);
    let zero = x + before + 1;

    let body: usize = (0..names.len()).map(|i| column_of_names.rows(i)).sum();
    let title = opts.title.clone().unwrap_or(pairs.title.clone());
    let rows::Page { mut canvas, top } =
        rows::page(&title, &subtitle, &summary, 1 + body, &notes, width);
    let mut edge = width - right;
    for column in &columns {
        edge += column.width() + 2;
        canvas.text(edge - str_width(&column.head), top, &column.head, Role::Subtitle, None);
    }
    let down = if opts.theme.light() { 2 } else { 1 };
    let mut drawn = Vec::new();
    let mut y = top + 1;
    for (i, (_, v)) in rows_shown.iter().enumerate() {
        column_of_names.draw(&mut canvas, i, 0, y);
        if by[i] != 0.0 {
            let from = if by[i] < 0.0 { zero - 1 } else { zero };
            paint(&mut canvas, y, by[i], "", (value, value_cells), from, None);
        }
        if opts.surface == Surface::Colour {
            let tone = match (lit[i], by[i] < 0.0) {
                (false, _) if lit.contains(&true) => Tone::Rest,
                (false, _) => Tone::Area,
                (true, false) => Tone::Series(0),
                (true, true) => Tone::Series(down),
            };
            for cell in x..x + cells {
                let ch = canvas.get(cell, y).ch;
                if ch != ' ' {
                    let role = Role::Paint { fg: tone, bg: Tone::Ground };
                    canvas.put(cell, y, ch, role, Some(0));
                }
            }
        }
        for line in y..y + column_of_names.rows(i) {
            canvas.put(zero - 1, line, '┃', Role::Title, None);
        }
        let mut edge = width - right;
        for column in &columns {
            edge += column.width() + 2;
            let text = &column.cells[i];
            canvas.text(edge - str_width(text), y, text, column.role, None);
        }
        drawn.push(PairRow {
            name: column_of_names.shown(i),
            values: *v,
            row: y,
        });
        y += column_of_names.rows(i);
    }
    let meta = PairMeta {
        rows: drawn,
        x,
        reach: Reach {
            scale: XScale { min: -fall, max: rise, cells },
            log: false,
        },
    };
    (rows::frame(canvas, notes, stats(pairs, opts), opts), meta)
}

fn finish(
    board: Board,
    rows: &[Row],
    stats: Vec<String>,
    opts: &Options,
) -> (Frame, PairMeta) {
    let meta = PairMeta {
        rows: rows
            .iter()
            .enumerate()
            .map(|(i, (_, v))| PairRow {
                name: board.names.shown(i),
                values: *v,
                row: board.rows[i],
            })
            .collect(),
        x: board.x,
        reach: board.reach,
    };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}

/// Values in the sentence, on the scale of the numbers in the chart.
fn shower(pairs: &Pairs, unit: bool) -> impl Fn(f64) -> String + '_ {
    let all: Vec<f64> = pairs.rows.iter().flat_map(|r| r.1.into_iter().flatten()).collect();
    move |v| {
        let mut all = all.clone();
        all.push(v);
        let text = value_labels(&all, pairs.unit).pop().unwrap_or_default();
        match pairs.word.as_ref().filter(|_| unit) {
            Some(word) => format!("{text} {word}"),
            None => text,
        }
    }
}

fn stats(pairs: &Pairs, opts: &Options) -> Vec<String> {
    if !opts.stats {
        return Vec::new();
    }
    let show = |v: Option<f64>| v.map_or("none".to_string(), crate::num::full_grouped);
    let [a, b] = &pairs.heads;
    pairs
        .rows
        .iter()
        .map(|(name, v)| format!("{name}: {a}={} {b}={}", show(v[0]), show(v[1])))
        .collect()
}

fn target(mut pairs: Pairs, given: bool, opts: &Options) -> (Frame, PairMeta) {
    let width = opts.width;
    // Furthest over first: by percent, or by the difference where a percent
    // would mislead.
    let turned: Vec<Row> = pairs.rows.iter().map(|(n, v)| (n.clone(), [v[1], v[0]])).collect();
    let percents = relative(&turned, pairs.unit);
    let sorted = arrange(&mut pairs.rows, given, |v| match *v {
        [Some(a), Some(t)] if percents && t > 0.0 => (a - t) / t,
        [Some(a), Some(t)] => a - t,
        _ => f64::NEG_INFINITY,
    });
    order::listed(&mut pairs.rows, &opts.order, |r| &r.0);
    let sorted = sorted && opts.order.is_empty();
    let total = pairs.rows.len();
    let [amount, goal] = pairs.heads.clone();
    let what = target_word(&goal);
    // A column named for what it is needs no more than that word at its head.
    const HEADS: [&str; 6] = ["budget", "target", "goal", "limit", "quota", "plan"];
    let lower = goal.to_lowercase();
    let head = HEADS.iter().find(|h| lower.contains(*h)).map_or(goal.clone(), |h| h.to_string());
    let summary = opts.summary_within(SENTENCE_LINES, || {
        let both: Vec<(&str, f64, f64)> = pairs
            .rows
            .iter()
            .filter_map(|(n, v)| Some((n.as_str(), v[0]?, v[1]?)))
            .collect();
        let show = |v: f64| column::exact(tidy(v), pairs.unit, pairs.word.as_deref());
        // As many names as the sentence has room for.
        let said = |most| words::target(&both, &what, (percents, most), &show);
        (1..=OVER_NAMED)
            .rev()
            .map(said)
            .find(|s| {
                let lines = wrap_notes(std::slice::from_ref(s), opts.width).len();
                lines <= SENTENCE_LINES && s.chars().count() <= super::HEADLINE
            })
            .unwrap_or_else(|| said(1))
    });
    let shown = cap(opts, summary.len(), total);
    let mut notes = std::mem::take(&mut pairs.notes);
    showing(&pairs, shown, &mut notes, opts);
    let mut subtitle: Vec<String> = pairs.word.clone().into_iter().collect();
    if sorted {
        subtitle.push(format!("furthest over {what} first"));
    }
    let [a, b] = printed(&pairs, shown);
    let rows_shown = &pairs.rows[..shown];
    // Against the target: the share of it that is over or under.
    let turned: Vec<Row> = rows_shown
        .iter()
        .map(|(n, v)| (n.clone(), [v[1], v[0]]))
        .collect();
    // The target is drawn too: its number goes first where room is short.
    let mut columns = [
        (amount.clone(), a, Role::Empty, 9),
        (head.clone(), b, Role::Subtitle, 1),
        (
            "over".to_string(),
            deltas(&turned, pairs.unit, relative(&turned, pairs.unit)),
            Role::Empty,
            5,
        ),
    ]
    .map(|(head, cells, role, rank)| Column {
        head,
        cells,
        role,
        rank,
        series: Vec::new(),
    })
    .to_vec();
    let names: Vec<String> = rows_shown.iter().map(|r| r.0.clone()).collect();
    let least = 8.max(width / 6);
    notes.extend(make_room(&mut columns, &names, width, least));
    let right: usize = columns.iter().map(|c| c.width() + 2).sum();
    let column_of_names = rows::names(&names, width, 2 + right + least, opts.height.is_none());
    let x = column_of_names.cells + 2;
    let cells = width.saturating_sub(x + right).max(4);
    let most = rows_shown
        .iter()
        .flat_map(|r| r.1.into_iter().flatten())
        .fold(0.0f64, f64::max);
    let per = if most > 0.0 { cells as f64 / most } else { 0.0 };

    let body: usize = (0..names.len()).map(|i| column_of_names.rows(i)).sum();
    let title = opts.title.clone().unwrap_or(pairs.title.clone());
    let rows::Page { mut canvas, top } =
        rows::page(&title, &subtitle, &summary, 1 + body, &notes, width);

    let colour = opts.surface == Surface::Colour;
    let paint = |tone: Tone| {
        if colour {
            Role::Paint {
                fg: tone,
                bg: Tone::Ground,
            }
        } else {
            Role::Mark
        }
    };
    let over = format!("over {head}");
    let any_over = rows_shown.iter().any(|(_, v)| matches!(*v, [Some(a), Some(b)] if a > b));
    let key = |glyph, tone, text: &str| Key {
        glyph,
        tone,
        text: text.to_string(),
    };
    let mut keys = vec![
        key('■', if any_over { Tone::Rest } else { Tone::Area }, &amount),
        key('┃', Tone::Title, &head),
        key('■', Tone::Series(0), &over),
    ];
    // Without colour a bar over its target only shows by its length.
    keys.truncate(if colour && any_over { 3 } else { 2 });
    // Too long a key gives up its last piece: the bars explain that one.
    let long = |keys: &[Key]| keys.iter().map(|k| 4 + str_width(&k.text)).sum::<usize>();
    if long(&keys) > x + cells + 2 {
        keys.truncate(2);
    }
    draw_key(&mut canvas, &keys, (x, x + cells), top, opts.surface);
    let mut edge = width - right;
    for column in &columns {
        edge += column.width() + 2;
        canvas.text(edge - str_width(&column.head), top, &column.head, Role::Subtitle, None);
    }

    let mut drawn = Vec::new();
    let mut y = top + 1;
    for (i, (_, v)) in rows_shown.iter().enumerate() {
        column_of_names.draw(&mut canvas, i, 0, y);
        let tone = match *v {
            [Some(a), Some(b)] if a > b => Tone::Series(0),
            _ if any_over => Tone::Rest,
            _ => Tone::Area,
        };
        // The cell the target's end falls in. An amount over its target is
        // drawn past the tick, any other up to it, however close they are.
        let tick = v[1]
            .filter(|t| *t >= 0.0)
            .map(|t| (t, ((t * per).ceil() as usize).clamp(1, cells) - 1));
        if let Some(v) = v[0].filter(|v| *v > 0.0) {
            // An over one leaves the last cell for the bar.
            let tick = tick.map(|(t, at)| (t, if v > t { at.min(cells - 2) } else { at }));
            let eighths = beside(((v * per * 8.0).round() as usize).max(1), v, tick);
            for k in 0..eighths.div_ceil(8) {
                let ch = super::across(eighths - 8 * k);
                canvas.put(x + k, y, ch, paint(tone), Some(0));
            }
        }
        if let Some((t, at)) = tick {
            let over = v[0].is_some_and(|v| v > t);
            let at = if over { at.min(cells - 2) } else { at };
            canvas.put(x + at, y, '┃', paint(Tone::Title), Some(0));
        }
        let mut edge = width - right;
        for column in &columns {
            edge += column.width() + 2;
            let text = &column.cells[i];
            canvas.text(edge - str_width(text), y, text, column.role, None);
        }
        drawn.push(PairRow {
            name: column_of_names.shown(i),
            values: *v,
            row: y,
        });
        y += column_of_names.rows(i);
    }
    let stats = stats(&pairs, opts);
    let meta = PairMeta {
        rows: drawn,
        x,
        reach: Reach {
            scale: XScale {
                min: 0.0,
                max: most,
                cells,
            },
            log: false,
        },
    };
    (rows::frame(canvas, notes, stats, opts), meta)
}
