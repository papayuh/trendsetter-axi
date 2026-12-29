//! The sentences of the kinds with one row per name. The rule of
//! [`crate::summary`] holds here too: a sentence is true for every input.

use super::{Better, End};
use crate::num::{group_thousands, tidy};
use crate::summary::{holders, sharers};

/// How the chart writes a value.
pub type Show<'a> = &'a dyn Fn(f64) -> String;

fn clean(name: &str) -> String {
    without_figure(&name.replace(char::is_control, " ")).to_string()
}

/// `highest Mon at 55`, but `23:00 is highest at 55`: two figures side by side
/// do not say which is the name.
pub(crate) fn end_at(word: &str, name: &str, value: &str) -> String {
    format!("{} is {word} at {value}", clean(name))
}

/// The part of a label before the figure it carries after a comma: `Pizza
/// slice` of `Pizza slice, 18% of all`. In a sentence that gives a figure of
/// its own, both would read as one. A date, `Jun 3, 2026`, stays whole.
pub(crate) fn without_figure(name: &str) -> &str {
    let Some((head, tail)) = name.split_once(", ") else {
        return name;
    };
    let digit = |c: char| c.is_ascii_digit();
    let share = tail.contains('%') && tail.contains(digit);
    let amount = tail.trim_start_matches(['$', '€', '£', '+', '−', '-', '~']).starts_with(digit)
        && tail.contains(' ')
        || tail.starts_with("n=")
        || tail.starts_with("n = ");
    let dated = head.ends_with(digit);
    match !head.trim().is_empty() && (share || amount && !dated) {
        true => head.trim_end(),
        false => name,
    }
}

/// A column's name as a sentence or a label writes it: underscores are spaces,
/// and a last word that says the `unit` given with `--unit` is left out where
/// another word remains. Names that are values of a column are not for this.
pub(crate) fn for_people(name: &str, unit: Option<&str>) -> String {
    spaced(name, unit)
}

/// [`for_people`], whatever the name is of.
pub(crate) fn spaced(name: &str, unit: Option<&str>) -> String {
    let name = clean(name);
    let mut words: Vec<&str> = name.split(['_', ' ']).filter(|w| !w.is_empty()).collect();
    // A computed column, `a / b`, is not measured in the unit of its last part.
    let computed = words.iter().any(|w| matches!(*w, "/" | "*" | "+" | "-"));
    let last = words.last().copied().unwrap_or_default();
    if words.len() > 1 && !computed && unit.is_some_and(|unit| says(last, unit)) {
        words.pop();
    } else if let Some(unit) = unit.filter(|_| !computed) {
        // A unit of several words, `million km²`, at the end of `extent_million_km2`.
        let wanted = spelled(unit);
        let said = (2..words.len()).find(|&k| spelled(&words[words.len() - k..].concat()) == wanted);
        if let Some(k) = said.filter(|_| wanted.chars().any(char::is_alphabetic)) {
            words.truncate(words.len() - k);
        }
    }
    if words.is_empty() {
        name
    } else {
        words.join(" ")
    }
}

/// The letters and digits of a unit or of the end of a name, without case, a
/// raised digit as the plain one: `km²` and `km2` are spelled alike.
fn spelled(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '²' => '2',
            '³' => '3',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a word of a name says `unit`: by their letters alone, without case.
fn says(word: &str, unit: &str) -> bool {
    let letters = |s: &str| -> String {
        s.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect()
    };
    // `p99` is no unit, and neither is a number.
    if word.chars().any(char::is_numeric) {
        return false;
    }
    let (word_letters, unit_letters) = (letters(word), letters(unit));
    match unit.trim() {
        "%" => word == "%" || matches!(word_letters.as_str(), "pct" | "percent"),
        "$" => word == "$" || word_letters == "usd",
        _ => !unit_letters.is_empty() && word_letters == unit_letters,
    }
}

/// `highest` and `lowest`, or `best` and `worst` where `better` says which
/// way is good.
pub(crate) fn end_word(end: End, better: Option<Better>) -> &'static str {
    match (better, end) {
        (None, End::Highest) => "highest",
        (None, End::Lowest) => "lowest",
        (Some(Better::Higher), End::Highest) | (Some(Better::Lower), End::Lowest) => "best",
        _ => "worst",
    }
}

fn other(end: End) -> End {
    match end {
        End::Highest => End::Lowest,
        End::Lowest => End::Highest,
    }
}

/// `2.3×`, `3×`; whole numbers from 10 up.
pub fn times(ratio: f64) -> String {
    if ratio >= 1e6 {
        return format!("{}×", crate::num::format_value(ratio));
    }
    let one = format!("{ratio:.1}");
    if one.parse::<f64>().is_ok_and(|v| v < 10.0) {
        format!("{}×", one.trim_end_matches(".0"))
    } else {
        format!("{}×", group_thousands(&format!("{ratio:.0}")))
    }
}

/// A share of a whole as a percent: one decimal below 10.
pub fn percent(p: f64) -> String {
    let one = format!("{p:.1}");
    if p > 0.0 && one == "0.0" {
        "<0.1%".to_string()
    } else if one.parse::<f64>().is_ok_and(|v| v < 10.0) {
        format!("{one}%")
    } else {
        format!("{p:.0}%")
    }
}

/// The counts a rate is made of: `38 of 260`.
pub(crate) type Counts<'a> = &'a dyn Fn(&str) -> Option<(u64, u64)>;

/// What the sentence of a ranking is told besides the bars.
pub(crate) struct Rank<'a> {
    pub lead: End,
    pub better: Option<Better>,
    /// The names have an order of their own: the other end is named, not the
    /// next one.
    pub ordered: bool,
    /// The name of the period that is not over: never the lowest.
    pub open: Option<&'a str>,
    /// The bars count rows, called this.
    pub counted: Option<&'a str>,
    /// Shares of the total were asked for.
    pub share: bool,
    /// The bars are a long list whose values add up.
    pub top3: bool,
    /// How many bars of a long list are drawn and the percent they hold.
    pub held: Option<(usize, f64)>,
    pub counts: Option<Counts<'a>>,
}

impl Rank<'_> {
    pub(crate) fn of(lead: End, better: Option<Better>) -> Self {
        Rank {
            lead,
            better,
            ordered: false,
            open: None,
            counted: None,
            share: false,
            top3: false,
            held: None,
            counts: None,
        }
    }
}

/// The names that have the value at one end of `rows`, and that value.
fn at_end<'a>(rows: &[(&'a str, f64)], end: End) -> (Vec<&'a str>, f64) {
    holders(rows, end == End::Highest)
}

/// The sentence of a ranking: who leads and at what, then the next one or the
/// other end, then whether some stand apart. `rows` are in the order drawn.
///
/// `show` writes the leading value, `bare` the ones after it, without the
/// word of the unit.
pub(crate) fn ranking(rows: &[(&str, f64)], rank: &Rank, show: Show, bare: Show) -> String {
    let rows: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1.is_finite()).collect();
    let n = rows.len();
    let Some(&first) = rows.first() else {
        return String::new();
    };
    let count = |v: f64| group_thousands(&format!("{v:.0}"));
    let total: f64 = rows.iter().map(|r| r.1).sum();
    let value = |v: f64| match rank.counted {
        Some(_) => count(v),
        None => bare(v),
    };
    if n == 1 {
        return format!("{}: {}", clean(first.0), show(first.1));
    }
    if rows.iter().all(|r| r.1 == first.1) {
        return format!("every bar is {}", show(first.1));
    }
    // A period that is not over is not the lowest of anything yet.
    let ranked: Vec<(&str, f64)> = rows
        .iter()
        .copied()
        .filter(|r| rank.lead == End::Highest || Some(r.0) != rank.open)
        .collect();
    let (top, lead) = at_end(&ranked, rank.lead);
    let word = end_word(rank.lead, rank.better);
    let tied = top.len() > 1;
    let who = sharers(&top, n);
    let is = if tied { "are" } else { "is" };
    let common = match (rank.better, rank.lead) {
        (None, End::Highest) => "most common",
        (None, End::Lowest) => "least common",
        _ => word,
    };
    let of_total = |v: f64| percent(v / total * 100.0);
    let head = match rank.counted {
        Some(unit) => {
            let each = if tied { " each" } else { "" };
            format!(
                "{who} {is} {common}: {} of {} {unit}{each} ({})",
                count(lead),
                count(total),
                of_total(lead)
            )
        }
        None => {
            let counts = rank.counts.filter(|_| !tied).and_then(|of| of(top[0]));
            let counts = counts.map_or(String::new(), |(a, b)| {
                format!(" ({} of {})", count(a as f64), count(b as f64))
            });
            // `9 of 23 are highest at 5` is no way to say it.
            match top.len() > crate::summary::NAMED {
                true => format!("{who} share the {word}, {}", show(lead)),
                false => format!("{who} {is} {word} at {}{counts}", show(lead)),
            }
        }
    };
    if n == 2 && !tied {
        let &(second, v) = rows.iter().find(|r| r.0 != top[0]).unwrap_or(&first);
        let comparative = match word {
            "highest" => "higher",
            "lowest" => "lower",
            "best" => "better",
            _ => "worse",
        };
        return match rank.counted {
            Some(_) => format!("{head}, {} {}", clean(second), count(v)),
            None => {
                let counts = rank.counts.and_then(|of| of(top[0]));
                let counts = counts.map_or(String::new(), |(a, b)| {
                    format!(" ({} of {})", count(a as f64), count(b as f64))
                });
                format!("{who} is {comparative}: {}{counts} against {} for {}", show(lead), bare(v), clean(second))
            }
        };
    }
    if rank.share && rank.counted.is_none() && total > 0.0 {
        let takes = if tied { "take" } else { "takes" };
        let each = if tied { " each" } else { "" };
        let mut said = match (rank.better, rank.lead) {
            (None, End::Highest) => format!("{who} {takes} {} of the total{each}", of_total(lead)),
            (None, End::Lowest) => {
                format!("{who} {takes} the least: {} of the total{each}", of_total(lead))
            }
            _ => format!("{head}; {} of the total{each}", of_total(lead)),
        };
        if n >= 4 && rank.lead == End::Highest && rank.better.is_none() {
            said.push_str(&format!("; the top three {}", of_total(largest_three(&rows))));
        }
        return said;
    }
    if let Some(close) = near_ties(&ranked, rank, n, show, bare) {
        return close;
    }
    let mut said = head;
    if rank.ordered {
        let over: Vec<(&str, f64)> =
            rows.iter().copied().filter(|r| Some(r.0) != rank.open).collect();
        let far = other(rank.lead);
        let (last, v) = at_end(&over, far);
        if !last.is_empty() && v != lead {
            let comma = if tied || last.len() > 1 { ";" } else { "," };
            let verb = match last.len() {
                1 => "",
                _ => " are",
            };
            said.push_str(&format!(
                "{comma} {}{verb} {} at {}",
                sharers(&last, n),
                end_word(far, rank.better),
                value(v)
            ));
        }
    } else {
        let rest: Vec<(&str, f64)> = ranked.iter().copied().filter(|r| r.1 != lead).collect();
        let (next, v) = at_end(&rest, rank.lead);
        if !next.is_empty() {
            let is = if next.len() > 1 { "are" } else { "is" };
            said.push_str(&format!("; {} {is} next at {}", sharers(&next, n), value(v)));
        }
    }
    if rank.top3 && rank.lead == End::Highest && total > 0.0 {
        said.push_str(&format!("; the top 3 hold {} of the total", of_total(largest_three(&rows))));
    }
    if let Some((shown, part)) = rank.held {
        said.push_str(&format!("; the {shown} shown hold {} of the total", percent(part)));
    }
    let below = rows.iter().filter(|r| r.1 < 0.0).count();
    if below > 0 {
        let are = if below == 1 { "is" } else { "are" };
        said.push_str(&format!("; {below} of {n} {are} below zero"));
    }
    if let Some(apart) = stands_apart(&rows, rank.lead) {
        said.push_str(&format!("; {apart}"));
    }
    said
}

/// Bars whose value is within this part of the leading one run close to it,
/// and how near the second must be for the first to lead by next to nothing.
const NEAR: f64 = 0.15;
const LEVEL: f64 = 0.03;

/// `the top 7 of 12 are close: 4.00 to 4.52`: where several bars are about as
/// high as the first, or one is, who leads is not the news. Only of amounts
/// above zero, whose size says what is close.
fn near_ties(rows: &[(&str, f64)], rank: &Rank, n: usize, show: Show, bare: Show) -> Option<String> {
    if rank.ordered || rank.counted.is_some() || rows.len() < 3 || rows.iter().any(|r| r.1 <= 0.0) {
        return None;
    }
    let mut sorted = rows.to_vec();
    match rank.lead {
        End::Highest => sorted.sort_by(|a, b| b.1.total_cmp(&a.1)),
        End::Lowest => sorted.sort_by(|a, b| a.1.total_cmp(&b.1)),
    }
    let lead = sorted[0].1;
    let off = |v: f64| (v - lead).abs() / lead.max(v);
    let near = sorted.iter().take_while(|r| off(r.1) <= NEAR).count();
    let last = sorted[near - 1].1;
    // Where the values go on down evenly there is no group to speak of.
    let parted = near == sorted.len() || (sorted[near].1 - last).abs() >= (last - lead).abs() / 2.0;
    let (low, high) = if last < lead { (last, lead) } else { (lead, last) };
    if near >= 3 && parted && low < high {
        let who = match (near == n, rank.lead) {
            (true, _) => format!("all {n}"),
            (_, End::Highest) => format!("the top {near} of {n}"),
            (_, End::Lowest) => format!("the lowest {near} of {n}"),
        };
        return Some(format!("{who} are close: {} to {}", bare(low), show(high)));
    }
    let (first, second) = (sorted[0], sorted[1]);
    let third = sorted[2].1;
    if first.1 == second.1 || off(second.1) > LEVEL || third == second.1 {
        return None;
    }
    let word = end_word(rank.lead, rank.better);
    Some(format!("{} is {word} at {}, just ahead of {} at {}", clean(first.0), show(lead), clean(second.0), bare(second.1)))
}

fn largest_three(rows: &[(&str, f64)]) -> f64 {
    let mut all: Vec<f64> = rows.iter().map(|r| r.1).collect();
    all.sort_by(|a, b| b.total_cmp(a));
    all.iter().take(3).sum()
}

/// The fewest bars of which some can be said to stand apart, the part of the
/// whole range their gap takes, and how many times the next gap it is.
const APART_FROM: usize = 5;
const APART_OF_RANGE: f64 = 0.4;
const APART_OF_NEXT: f64 = 3.0;
/// A side of up to this many is named, a larger one counted.
const APART_NAMED: usize = 4;

/// `C, E and D stand apart from A, B and F`: where one gap between sorted
/// values is most of what separates any two of them.
pub(crate) fn stands_apart(rows: &[(&str, f64)], lead: End) -> Option<String> {
    let n = rows.len();
    if n < APART_FROM {
        return None;
    }
    let mut sorted: Vec<f64> = rows.iter().map(|r| r.1).collect();
    sorted.sort_by(f64::total_cmp);
    let range = sorted[n - 1] - sorted[0];
    let mut gaps: Vec<(f64, usize)> =
        sorted.windows(2).enumerate().map(|(i, w)| (w[1] - w[0], i)).collect();
    gaps.sort_by(|a, b| b.0.total_cmp(&a.0));
    let ((gap, at), next) = (gaps[0], gaps[1].0);
    let slack = range * 1e-9;
    let wide = range > 0.0
        && gap + slack >= APART_OF_RANGE * range
        && gap + slack >= APART_OF_NEXT * next;
    if !wide || at + 1 < 2 || n - at - 1 < 2 {
        return None;
    }
    let edge = sorted[at];
    let side = |high: bool| -> Vec<&str> {
        rows.iter().filter(|r| (r.1 > edge) == high).map(|r| r.0).collect()
    };
    let (near, far) = (side(lead == End::Highest), side(lead != End::Highest));
    let listed = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| clean(n)).collect();
        let (last, rest) = names.split_last().map(|(l, r)| (l.clone(), r.join(", "))).unwrap_or_default();
        format!("{rest} and {last}")
    };
    let near = match near.len() {
        k if k <= APART_NAMED => listed(&near),
        k => format!("the {k} {}", end_word(lead, None)),
    };
    let far = match far.len() {
        k if k <= APART_NAMED => listed(&far),
        k => format!("the other {k}"),
    };
    Some(format!("{near} stand apart from {far}"))
}

/// A short series, each value with the name of its step. `doses` is for steps
/// that are amounts, where the last ones may add little.
pub fn columns(rows: &[(&str, f64)], doses: bool, show: Show) -> String {
    let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else {
        return String::new();
    };
    let n = rows.len();
    let top = rows.iter().fold(first, |m, &r| if r.1 > m.1 { r } else { m });
    let low = rows.iter().fold(first, |m, &r| if r.1 < m.1 { r } else { m });
    if top.1 == low.1 {
        return format!("every value is {}", show(top.1));
    }
    let ends = format!("{}, {} lowest at {}", end_at("highest", top.0, &show(top.1)), clean(low.0), show(low.1));
    if low.1 < 0.0 && top.1 > 0.0 {
        let above = rows.iter().filter(|r| r.1 > 0.0).count();
        return format!("{above} of {n} above zero; {ends}");
    }
    let rises = rows.windows(2).all(|w| w[0].1 < w[1].1);
    let falls = rows.windows(2).all(|w| w[0].1 > w[1].1);
    if !(rises || falls) || n < 4 {
        return ends;
    }
    let (verb, noun) = if rises { ("rose", "rise") } else { ("fell", "fall") };
    let at = |name: &str| format!("{} {}", crate::summary::on_day(name), clean(name));
    let head = format!(
        "{verb} at every step, from {} {} to {} {}",
        show(first.1),
        at(first.0),
        show(last.1),
        at(last.0)
    );
    // Where most of it is done, when that is well before the end.
    let done = rows
        .iter()
        .position(|r| (r.1 - first.1) / (last.1 - first.1) >= 0.9)
        .filter(|&i| doses && i + 2 < n);
    match done {
        Some(i) => format!("{head}; 90% of that {noun} is reached by {}", clean(rows[i].0)),
        None => head,
    }
}

/// How groups of sorted values compare: by their medians, and for two of them
/// by how much of the higher lies above all of the lower.
pub fn groups(groups: &[(&str, &[f64])], show: Show) -> String {
    let median = |v: &[f64]| super::hist::percentile(v, 0.5);
    let mut all: Vec<(&str, &[f64])> = groups.iter().copied().filter(|g| !g.1.is_empty()).collect();
    all.sort_by(|a, b| median(a.1).total_cmp(&median(b.1)));
    let (Some(&low), Some(&high)) = (all.first(), all.last()) else {
        return String::new();
    };
    if all.len() < 2 {
        return String::new();
    }
    let (a, b) = (median(low.1), median(high.1));
    if a == b {
        return format!("the medians are equal at {}", show(a));
    }
    if all.len() > 4 {
        return format!(
            "medians run from {} ({}) to {} ({})",
            show(a),
            clean(low.0),
            show(b),
            clean(high.0)
        );
    }
    // The medians beside their groups, in the order given: the unit once.
    let given = groups.iter().filter(|g| !g.1.is_empty());
    let said: Vec<String> = given
        .enumerate()
        .map(|(i, g)| {
            let value = show(median(g.1));
            let value = match (i, value.split_once(' ')) {
                (0, _) | (_, None) => value,
                (_, Some((number, _))) => number.to_string(),
            };
            format!("{value} for {}", clean(g.0))
        })
        .collect();
    let head = format!("the median is {}", said.join(if said.len() == 2 { " and " } else { ", " }));
    if all.len() > 2 {
        return head;
    }
    let most = low.1[low.1.len() - 1];
    let over = high.1.len() - high.1.partition_point(|&v| v <= most);
    let share = over as f64 / high.1.len() as f64 * 100.0;
    if over == high.1.len() {
        format!("{head}; the two do not overlap")
    } else if (50.0..99.5).contains(&share) {
        format!("{head}; {} of {} is above every {}", percent(share), clean(high.0), clean(low.0))
    } else {
        head
    }
}

/// How many went the way asked about and who went furthest, or that they went
/// no common way. Rows are `(name, before, after)`. `points`
/// is for values that are percents; `relative` when the changes are shown as
/// percents, so that furthest is by percent; `bare` writes a value without its
/// unit.
pub(crate) fn change<'a>(
    rows: &[(&'a str, f64, f64)],
    (points, relative): (bool, bool),
    (lead, better): (End, Option<Better>),
    bare: Show,
    show: Show,
    differ: Show,
) -> String {
    let n = rows.len();
    if n == 0 {
        return String::new();
    }
    let went = |end: End| -> Vec<(&'a str, f64, f64)> {
        rows.iter()
            .copied()
            .filter(|r| if end == End::Highest { r.2 > r.1 } else { r.2 < r.1 })
            .collect()
    };
    let verb = |end: End| match (better, end_word(end, better)) {
        (None, _) if end == End::Highest => "rose",
        (None, _) => "fell",
        (_, "best") => "improved",
        _ => "worsened",
    };
    let first = match went(lead).is_empty() {
        true => other(lead),
        false => lead,
    };
    if went(first).is_empty() {
        return "nothing changed".to_string();
    }
    // Who went furthest one way, how that is said, and whether several did.
    let most = |side: Vec<(&'a str, f64, f64)>| {
        let far = |r: &(&str, f64, f64)| {
            let by = tidy((r.2 - r.1).abs());
            if relative {
                by / r.1
            } else {
                by
            }
        };
        let furthest = side.iter().map(&far).fold(0.0, f64::max);
        let held: Vec<(&'a str, f64, f64)> =
            side.iter().copied().filter(|r| far(r) == furthest).collect();
        let top = held[0];
        let by = tidy((top.2 - top.1).abs());
        let more = if top.2 > top.1 { "more" } else { "less" };
        let how = if points {
            format!("{} pt {more}", bare(by).trim_end_matches('%'))
        } else if relative && by / top.1 >= 10.0 && top.2 > top.1 {
            format!("{} as much", times(top.2 / top.1))
        } else if relative {
            format!("{} {more}", percent(by / top.1 * 100.0))
        } else {
            format!("{} {more}", differ(by))
        };
        let names: Vec<&'a str> = held.iter().map(|r| r.0).collect();
        (names, top, how)
    };
    let (ups, downs) = (went(End::Highest).len(), went(End::Lowest).len());
    // Among many that went either way in like numbers, no one stands for all.
    if ups > 0 && downs > 0 && n >= SIDES_FROM && !lopsided(ups, downs) {
        let (some, others) = (went(first).len(), went(other(first)).len());
        let sides = format!("{some} {}, {others} {}", verb(first), verb(other(first)));
        let by = |r: &(&str, f64, f64)| if relative { (r.2 - r.1).abs() / r.1 } else { (r.2 - r.1).abs() };
        let far = rows.iter().map(&by).fold(0.0, f64::max);
        let mut held = rows.iter().filter(|r| by(r) == far);
        return match (held.next(), held.next()) {
            (Some(top), None) => {
                let measure = if relative { " by percent" } else { "" };
                format!("{sides}, {} moved most{measure} ({} to {})", clean(top.0), bare(top.1), show(top.2))
            }
            _ => sides,
        };
    }
    let side = went(first);
    let k = side.len();
    let by_amount = side.iter().map(|r| tidy((r.2 - r.1).abs())).fold(0.0, f64::max);
    let (names, top, how) = most(side);
    if n == 1 {
        return format!("{} {}, {} to {} ({how})", clean(names[0]), verb(first), bare(top.1), show(top.2));
    }
    let who = match k {
        _ if k == n && n == 2 => "both".to_string(),
        _ if k == n => format!("all {n}"),
        _ => format!("{k} of {n}"),
    };
    // Furthest by percent is not always furthest by amount.
    let measure = match relative && tidy((top.2 - top.1).abs()) < by_amount {
        true => " by percent",
        false => "",
    };
    let told = match names[..] {
        [one] => format!("{} most{measure} ({} to {})", clean(one), bare(top.1), show(top.2)),
        _ => format!("{} most{measure} ({how} each)", sharers(&names, n)),
    };
    format!("{who} {}, {told}", verb(first))
}

/// The fewest rows of which it is asked whether they went one way together.
const SIDES_FROM: usize = 5;

/// Whether `a` against `b` is further from even than a fair coin lands nine
/// times in ten: the two-sided sign test at 0.1.
fn lopsided(a: usize, b: usize) -> bool {
    let n = a + b;
    let (mut term, mut tail) = (1.0f64, 0.0);
    for i in 0..=a.min(b) {
        if i > 0 {
            term *= (n - i + 1) as f64 / i as f64;
        }
        tail += term;
    }
    2.0 * tail / 2f64.powi(n as i32) <= 0.1
}

/// Who climbed and who fell most in a ranking, where 1 is best. Rows are
/// `(name, before, after)`.
pub fn places(rows: &[(&str, f64, f64)]) -> String {
    let Some(&start) = rows.first() else {
        return String::new();
    };
    let up = |r: (&str, f64, f64)| r.1 - r.2;
    let best = rows.iter().fold(start, |m, &r| if up(r) > up(m) { r } else { m });
    let worst = rows.iter().fold(start, |m, &r| if up(r) < up(m) { r } else { m });
    let mut parts = Vec::new();
    if up(best) > 0.0 {
        parts.push(format!("{} climbed most, from {} to {}", clean(best.0), best.1, best.2));
    }
    if up(worst) < 0.0 {
        parts.push(format!("{} fell most, from {} to {}", clean(worst.0), worst.1, worst.2));
    }
    if parts.is_empty() {
        return "no place changed".to_string();
    }
    if let Some(first) = rows.iter().find(|r| r.2 == 1.0) {
        let how = if first.1 == 1.0 { "stays" } else { "is now" };
        parts.push(format!("{} {how} first", clean(first.0)));
    }
    parts.join("; ")
}

/// The most names over a limit that are listed.
const OVER_NAMED: usize = 5;

/// How many bars are over one line, and which, the farthest over first. None
/// over: who is closest. `what` is `limit`, or `target` where more is better.
pub(crate) fn limit(rows: &[(&str, f64)], limit: f64, what: &str, show: Show) -> String {
    let n = rows.len();
    if n == 0 {
        return String::new();
    }
    let mut over: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1 > limit).collect();
    over.sort_by(|a, b| b.1.total_cmp(&a.1));
    let line = format!("the {what} of {}", show(limit));
    if over.is_empty() {
        let (closest, v) = holders(rows, true);
        let is = if closest.len() > 1 { "are" } else { "is" };
        return format!("none is over {line}; {} {is} closest at {}", sharers(&closest, n), show(v));
    }
    let count = over.len();
    let mut names: Vec<String> = over.iter().take(OVER_NAMED).map(|r| clean(r.0)).collect();
    if count > OVER_NAMED {
        names.push(format!("and {} more", count - OVER_NAMED));
    }
    let names = names.join(", ").replace(", and ", " and ");
    let head = match count {
        1 if n == 1 => "1 of 1 is".to_string(),
        _ if count == n => format!("all {n} are"),
        1 => format!("1 of {n} is"),
        _ => format!("{count} of {n} are"),
    };
    format!("{head} over {line}: {names}")
}

/// Who is over their target and by how much, at most `most` of them by name,
/// in the order of the rows. Rows are `(name, amount, target)`; `what` is the
/// word for the target.
pub(crate) fn target(
    rows: &[(&str, f64, f64)],
    what: &str,
    (percents, most): (bool, usize),
    show: Show,
) -> String {
    let n = rows.len();
    if n == 0 {
        return String::new();
    }
    let part = |r: &(&str, f64, f64)| {
        let by = (r.1 - r.2).abs();
        let share = match percents && r.2 > 0.0 {
            true => format!(" ({})", percent(by / r.2 * 100.0)),
            false => String::new(),
        };
        (show(by), share)
    };
    let over: Vec<&(&str, f64, f64)> = rows.iter().filter(|r| r.1 > r.2).collect();
    if over.is_empty() {
        let near = |r: &(&str, f64, f64)| match percents && r.2 > 0.0 {
            true => (r.1 - r.2) / r.2,
            false => r.1 - r.2,
        };
        let closest = rows.iter().fold(rows[0], |m, r| if near(r) > near(&m) { *r } else { m });
        let (by, share) = part(&closest);
        let how = match closest.1 == closest.2 {
            true => format!("is exactly on it at {}", show(closest.1)),
            false => format!("is closest, {by}{share} under"),
        };
        return format!("none of {n} is over their {what}; {} {how}", clean(closest.0));
    }
    let count = over.len();
    let mut names: Vec<String> = over
        .iter()
        .take(most)
        .map(|r| {
            let (by, share) = part(r);
            format!("{} by {by}{share}", clean(r.0))
        })
        .collect();
    if count > most {
        names.push(format!("and {} more", count - most));
    }
    let verb = if count == 1 { "is" } else { "are" };
    format!("{count} of {n} {verb} over their {what}: {}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_of_several_words_is_dropped_from_the_end_of_a_name() {
        for (name, unit, want) in [
            ("min_extent_million_km2", Some("million km²"), "min extent"),
            ("weight_kg", Some("kg"), "weight"),
            ("million_km2", Some("million km²"), "million km2"),
            ("latency_p99", Some("p99"), "latency p99"),
            ("starts_thousands", None, "starts thousands"),
            ("a_per_b", Some("%"), "a per b"),
        ] {
            assert_eq!(for_people(name, unit), want, "{name}");
        }
    }

    #[test]
    fn column_sentences() {
        let show = |v: f64| format!("{v}");
        let say = |rows: &[(&str, f64)], doses| columns(rows, doses, &show);
        assert_eq!(say(&[], false), "");
        assert_eq!(say(&[("a", 2.0), ("b", 2.0)], false), "every value is 2");
        assert_eq!(
            say(&[("Jan", -2.0), ("Feb", 0.0), ("Mar", 4.0)], false),
            "1 of 3 above zero; Mar is highest at 4, Jan lowest at -2"
        );
        let sizes = [("1", 0.0), ("2", 60.0), ("4", 95.0), ("8", 99.0), ("16", 100.0)];
        assert_eq!(
            say(&sizes, true),
            "rose at every step, from 0 at 1 to 100 at 16; 90% of that rise is reached by 4"
        );
        assert_eq!(say(&sizes, false), "rose at every step, from 0 at 1 to 100 at 16");
        assert_eq!(say(&[("a", 9.0), ("b", 3.0), ("c", 5.0)], true), "a is highest at 9, b lowest at 3");
    }

    #[test]
    fn group_sentences() {
        let show = |v: f64| format!("{v}");
        let say = |all: &[(&str, &[f64])]| groups(all, &show);
        assert_eq!(say(&[("hit", &[1.0])]), "");
        assert_eq!(say(&[("a", &[1.0, 3.0]), ("b", &[2.0])]), "the medians are equal at 2");
        assert_eq!(
            say(&[("miss", &[8.0, 9.0]), ("hit", &[1.0, 2.0])]),
            "the median is 8.5 for miss and 1.5 for hit; the two do not overlap"
        );
        assert_eq!(
            say(&[("hit", &[1.0, 2.0]), ("miss", &[1.0, 8.0, 9.0, 9.0])]),
            "the median is 1.5 for hit and 8.5 for miss; 75% of miss is above every hit"
        );
        assert_eq!(
            say(&[("a", &[1.0]), ("b", &[2.0]), ("c", &[3.0])]),
            "the median is 1 for a, 2 for b, 3 for c"
        );
    }

    #[test]
    fn ranking_sentences() {
        let show = |v: f64| format!("{v}");
        let say = |rows: &[(&str, f64)]| ranking(rows, &Rank::of(End::Highest, None), &show, &show);
        assert_eq!(say(&[]), "");
        assert_eq!(say(&[("a", 3.0)]), "a: 3");
        assert_eq!(say(&[("a", 3.0), ("b", 3.0)]), "every bar is 3");
        assert_eq!(say(&[("a", 9.0), ("b", 3.0)]), "a is higher: 9 against 3 for b");
        assert_eq!(say(&[("a", 9.0), ("b", 9.0), ("c", 1.0)]), "a and b are highest at 9; c is next at 1");
        assert_eq!(times(9.96), "10×");
        assert_eq!(times(1234.0), "1,234×");
        assert_eq!(percent(0.01), "<0.1%");
        assert_eq!(percent(9.97), "10%");
    }
}
