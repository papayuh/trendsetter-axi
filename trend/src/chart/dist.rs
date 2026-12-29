//! What the kinds that draw how values are spread share: the groups, the
//! smoothed density, the numbers beside the panel and the words.
//!
//! One kind is one file: [`super::violin`] and the others. The groups are the
//! rows of a [`super::board`], several canvas rows each.

use std::collections::HashMap;
use std::ops::Range;

use super::bar::{name_of, plain_notes, value_labels};
use super::board::{make_room, Board, Column, Key, Plan, Reach, Span};
use super::hist::{decimals, grid, percentile};
use super::more::{not_ids, number_columns, Asked};
use super::{boxes, ecdf, fold, order, ridge, rows, swarm, violin, End, Options};
use crate::under::{edges, Axes, Axis, Panel, Under};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::clean;
use crate::num::{derived, format_value, full_grouped, group_thousands, Unit};
use crate::summary::{holders, sharers};
use crate::theme::Tone;
use crate::width::str_width;

/// The kinds drawn here.
pub const KINDS: [&str; 5] = ["violin", "ridge", "box", "swarm", "ecdf"];

const HUGE: f64 = 1e300;
/// A text column with this many names or fewer groups the values unasked.
const MOST_GROUPS: usize = 40;
/// Fewer values than this have no shape: they are drawn one by one.
pub const SHAPE: usize = 5;

/// The values of one group, or of one half of it.
#[derive(Debug, Clone, Default)]
pub struct Values {
    pub sorted: Vec<f64>,
    /// The row of the table each of them is from.
    pub rows: Vec<usize>,
}

impl Values {
    fn sort(&mut self) {
        let mut pairs: Vec<(f64, usize)> = self.sorted.drain(..).zip(self.rows.drain(..)).collect();
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        (self.sorted, self.rows) = pairs.into_iter().unzip();
    }

    /// The values that fall in the same place, a stretch of the sorted ones
    /// each. `place` never falls as its value grows.
    pub fn bins(&self, place: impl Fn(f64) -> usize) -> Vec<(usize, Range<usize>)> {
        let mut out: Vec<(usize, Range<usize>)> = Vec::new();
        for (i, &v) in self.sorted.iter().enumerate() {
            let at = place(v);
            match out.last_mut() {
                Some(bin) if bin.0 == at => bin.1.end = i + 1,
                _ => out.push((at, i..i + 1)),
            }
        }
        out
    }

    pub fn at(&self, q: f64) -> f64 {
        percentile(&self.sorted, q)
    }

    pub fn count(&self) -> usize {
        self.sorted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sorted.is_empty()
    }

    fn ends(&self) -> (f64, f64) {
        (self.sorted[0], self.sorted[self.sorted.len() - 1])
    }

    fn mean(&self) -> f64 {
        let n = self.count() as f64;
        self.sorted.iter().map(|v| v / n).sum()
    }

    /// The sample standard deviation, 0 for one value.
    fn deviation(&self) -> f64 {
        deviation(&self.sorted)
    }
}

fn deviation(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    if n < 2.0 {
        return 0.0;
    }
    let mean = values.iter().map(|v| v / n).sum::<f64>();
    (values.iter().map(|v| (v - mean).powi(2) / (n - 1.0)).sum::<f64>()).sqrt()
}

#[derive(Debug, Clone)]
pub struct Group {
    pub name: String,
    /// One for each of [`Set::parts`], which may be empty.
    pub parts: Vec<Values>,
}

impl Group {
    /// All values of the group.
    pub fn whole(&self) -> Values {
        if let [one] = &self.parts[..] {
            return one.clone();
        }
        let mut all = Values {
            sorted: self.parts.iter().flat_map(|p| p.sorted.iter().copied()).collect(),
            rows: self.parts.iter().flat_map(|p| p.rows.iter().copied()).collect(),
        };
        all.sort();
        all
    }
}

/// Without colour the rows of a group are told apart by their order.
pub fn order(set: &Set, opts: &Options) -> Option<String> {
    (set.split() && opts.surface == Surface::Plain)
        .then(|| format!("the rows of each group, from the top: {}", set.parts.join(", ")))
}

/// The values of a chart, by group.
#[derive(Debug, Clone)]
pub struct Set {
    pub groups: Vec<Group>,
    /// The values of `--by`; one unnamed part without it.
    pub parts: Vec<String>,
    /// Whether the groups have names of their own.
    pub named: bool,
    pub log: bool,
    pub title: String,
    pub subtitle: Vec<String>,
    /// One named half stands for the violin and blank ones were left out.
    one_of_many: bool,
    pub notes: Vec<String>,
    pub unit: Option<Unit>,
    pub word: Option<String>,
    /// The most decimals a figure worked out of the values has; `None` where
    /// they are on no grid.
    places: Option<usize>,
    from: Columns,
}

/// The columns a [`Set`] was read from.
#[derive(Debug, Clone, Default)]
struct Columns {
    x: Option<usize>,
    by: Option<usize>,
    /// Each with the name its group has where the columns are the groups.
    ys: Vec<(usize, String)>,
}

/// Draw one of [`KINDS`].
pub fn chart(table: &Table, asked: &Asked, opts: &Options) -> Result<Frame> {
    if asked.share || asked.target.is_some() {
        return Err(Error::new(format!("--share and --target do not work with {}", asked.kind)).hint("drop them"));
    }
    let set = Set::read(table, asked, opts)?;
    match asked.kind {
        "box" => Ok(boxes::render(set, opts)?.0),
        "swarm" => Ok(swarm::render(set, opts)?.0),
        "ecdf" => Ok(ecdf::render(set, opts)?.0),
        "ridge" => Ok(ridge::render(set, opts)?.0),
        _ => Ok(violin::render(set, opts)?.0),
    }
}

impl Set {
    pub fn read(table: &Table, asked: &Asked, opts: &Options) -> Result<Set> {
        let kind = asked.kind;
        // --by alone names the groups.
        let (x, by) = match (asked.x, asked.by) {
            (None, Some(by)) => (Some(by), None),
            (x, by) => (x, by.filter(|&b| Some(b) != x)),
        };
        let mut ys = asked.ys.to_vec();
        let unnamed = x.or_else(|| (ys.len() < 2).then(|| groups_unasked(table, &ys)).flatten());
        if ys.is_empty() {
            let skip: Vec<usize> = unnamed.into_iter().chain(by).collect();
            ys = not_ids(table, number_columns(table, &skip));
            if ys.len() > 1 {
                let names: Vec<&str> = ys.iter().map(|&c| table.columns[c].name.as_str()).collect();
                return Err(Error::new(format!("{kind} needs one y column, found {}", names.join(", ")))
                    .hint(format!("pass one: -y {}", names[0]))
                    .hint(format!("or several with one shape each: -y {},{}", names[0], names[1])));
            }
        }
        let x = unnamed;
        if ys.is_empty() {
            return Err(Error::new(format!("{kind} needs a number column")).hint("pass it with -y COL"));
        }
        if ys.len() > 1 && (x.is_some() || by.is_some()) {
            return Err(Error::new(format!("{kind} takes one y column beside groups, got {}", ys.len()))
                .hint(format!("pass one: -y {}", table.columns[ys[0]].name))
                .hint("or drop -x and --by for one shape per column"));
        }

        // A violin's halves are two names, and a blank cell is not one. Rows
        // without a half are left out beside named ones; where no row names
        // one, nothing is split.
        let halves = by.filter(|_| kind == "violin");
        let named = |b: usize, row: usize| table.columns[b].label(row).is_some();
        let names_one = halves.is_some_and(|b| {
            ys.iter().any(|&y| {
                table.columns[y].values.iter().enumerate().any(|(row, v)| {
                    matches!(v, Value::Num(v) if v.abs() <= HUGE) && named(b, row)
                })
            })
        });
        let by = by.filter(|_| halves.is_none() || names_one);
        let mut unassigned = 0usize;

        let (mut missing, mut too_large) = (0usize, 0usize);
        let mut parts: Vec<String> = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for &y in &ys {
            for (row, value) in table.columns[y].values.iter().enumerate() {
                let v = match value {
                    Value::Num(v) if v.abs() <= HUGE => *v,
                    Value::Num(_) => {
                        too_large += 1;
                        continue;
                    }
                    _ => {
                        missing += 1;
                        continue;
                    }
                };
                if halves.and(by).is_some_and(|b| !named(b, row)) {
                    unassigned += 1;
                    continue;
                }
                let name = match x {
                    Some(x) => name_of(&table.columns[x], row),
                    None if ys.len() > 1 => table.columns[y].name.replace(char::is_control, " "),
                    None => String::new(),
                };
                let part = by.map_or(String::new(), |b| name_of(&table.columns[b], row));
                let p = parts.iter().position(|s| *s == part).unwrap_or_else(|| {
                    parts.push(part);
                    parts.len() - 1
                });
                let g = *index.entry(name.clone()).or_insert_with(|| {
                    groups.push(Group { name, parts: Vec::new() });
                    groups.len() - 1
                });
                let held = &mut groups[g].parts;
                while held.len() <= p {
                    held.push(Values::default());
                }
                held[p].sorted.push(v);
                held[p].rows.push(row);
            }
        }
        if groups.is_empty() {
            return Err(Error::new("no values to plot").hint("pick another column with -y"));
        }
        // The parts in their natural order, else as they come in the file.
        let as_given = || (0..parts.len()).collect();
        let mut places = order::natural(&parts).filter(|_| !opts.as_is).unwrap_or_else(as_given);
        order::places_listed(&mut places, &opts.order, &parts);
        parts = places.iter().map(|&i| parts[i].clone()).collect();
        for group in &mut groups {
            group.parts.resize_with(places.len(), Values::default);
            group.parts = places.iter().map(|&i| std::mem::take(&mut group.parts[i])).collect();
            for part in &mut group.parts {
                part.sort();
            }
        }

        let mut notes = Vec::new();
        if missing > 0 {
            let s = if missing == 1 { "" } else { "s" };
            notes.push(format!("{} missing value{s} skipped", count(missing)));
        }
        if too_large > 0 {
            notes.push(format!("{too_large} beyond 1e300 not shown"));
        }
        if let Some(b) = halves {
            let column = table.columns[b].name.replace(char::is_control, " ");
            if !names_one {
                notes.push(format!("not split: {column} is blank on every row"));
            } else if unassigned > 0 {
                let s = if unassigned == 1 { "" } else { "s" };
                let mut said = format!("{} measurement{s} with a blank {column} left out", count(unassigned));
                if let [only] = &parts[..] {
                    said += &format!("; {only} is the one {column} named, so there are not two to compare");
                }
                notes.push(said);
            }
        }
        notes.extend(plain_notes(table));

        let mut all: Vec<f64> = groups.iter().flat_map(|g| g.parts.iter().flat_map(|p| p.sorted.iter().copied())).collect();
        all.sort_by(f64::total_cmp);
        let positive = all[0] > 0.0;
        let wide = super::logs::unasked(&all);
        let log = positive && !opts.linear && (opts.log || wide);
        if opts.log && !log {
            notes.push("not on a log scale: some values are zero or below".to_string());
        }

        // The groups in their own order, else by their median.
        let names: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        let natural = if x.is_some() && !opts.as_is { order::natural(&names) } else { Some((0..names.len()).collect()) };
        let mut subtitle = Vec::new();
        match natural.filter(|_| opts.as_is || !opts.asked()) {
            Some(places) => groups = places.iter().map(|&i| groups[i].clone()).collect(),
            None => {
                let mut ranked: Vec<(f64, Group)> =
                    groups.into_iter().map(|g| (g.whole().at(0.5), g)).collect();
                ranked.sort_by(|a, b| match opts.leading() {
                    End::Highest => b.0.total_cmp(&a.0),
                    End::Lowest => a.0.total_cmp(&b.0),
                });
                groups = ranked.into_iter().map(|r| r.1).collect();
                if groups.len() > 1 && opts.order.is_empty() {
                    let end = if opts.leading() == End::Highest { "highest" } else { "lowest" };
                    subtitle.push(format!("{end} median first"));
                }
            }
        }
        order::listed(&mut groups, &opts.order, |g| &g.name);
        if log {
            subtitle.push("log scale".to_string());
        }

        let first = table.columns[ys[0]].unit;
        let own = first.filter(|_| ys.iter().all(|&c| table.columns[c].unit == first));
        let (unit, word) = match &opts.unit {
            Some(u) => {
                let symbol = Unit::from_symbol(u);
                (symbol, Some(u.clone()).filter(|u| symbol.is_none() && !u.is_empty()))
            }
            None => (own, None),
        };
        subtitle.splice(0..0, word.clone());
        let value = match ys[..] {
            [y] => table.columns[y].name.clone(),
            _ => ys.iter().map(|&y| table.columns[y].name.as_str()).collect::<Vec<_>>().join(", "),
        };
        let title = match (x, by) {
            (Some(x), Some(b)) => format!("{value} by {} and {}", table.columns[x].name, table.columns[b].name),
            (Some(x), None) => format!("{value} by {}", table.columns[x].name),
            _ => value,
        };
        let parts_left = parts.len();
        Ok(Set {
            groups,
            parts,
            named: x.is_some() || ys.len() > 1,
            log,
            title: opts.title.clone().unwrap_or(title),
            subtitle,
            notes,
            unit,
            word,
            places: grid(&all).map(|_| decimals(&all) + 1),
            one_of_many: unassigned > 0 && parts_left == 1,
            from: Columns {
                x,
                by,
                ys: ys.iter().map(|&y| (y, table.columns[y].name.replace(char::is_control, " "))).collect(),
            },
        })
    }

    /// What the cells beside the name of a group stand for, of one part of it
    /// where it is split.
    pub(super) fn under(&self, group: usize, part: Option<usize>, reach: &Reach) -> Option<impl Under + 'static> {
        let name = &self.groups[group].name;
        let &(y, _) = match self.from.ys[..] {
            [ref one] => one,
            _ => self.from.ys.iter().find(|y| y.1 == *name)?,
        };
        let (min, max) = (reach.scale.min, reach.scale.max);
        let ends = if reach.log { (10f64.powf(min), 10f64.powf(max)) } else { (min, max) };
        let edges = edges(reach.scale.cells, ends, reach.log, |v| reach.cell(v));
        let across = Axes { across: Some(Axis::Edges { column: y, edges }), ..Axes::default() };
        let of = self.from.x.map(|x| (x, name.clone()));
        // Unsplit beside left-out rows, only the one named half is under the shape.
        let part = part.or(self.one_of_many.then_some(0));
        let part = self.from.by.zip(part).map(|(by, p)| (by, self.parts[p].clone()));
        Some(Panel { of: part, under: Panel { of, under: across } })
    }

    /// How a part reads under a hand: its name, then the column its values are
    /// from, ` · ` between.
    pub(super) fn read_as(&self, group: usize, part: usize) -> String {
        let name = &self.groups[group].name;
        let mut words: Vec<&str> = [name.as_str(), &self.parts[part]].into_iter().filter(|s| !s.is_empty()).collect();
        // Where the columns are the groups, the name is the column.
        if let [(_, column)] = &self.from.ys[..] {
            words.push(column);
        }
        clean(&words.join(" · "))
    }

    /// `3 to 8`, or `3` where they are all alike.
    pub(super) fn ends_said(&self, values: &[f64]) -> String {
        match (values.first(), values.last()) {
            (Some(a), Some(b)) if a < b => format!("{} to {}", self.show(*a), self.show(*b)),
            (Some(a), _) => self.show(*a),
            _ => String::new(),
        }
    }

    /// The columns a picked range is summed up by.
    pub(super) fn summed_by(&self) -> Vec<usize> {
        self.from.ys.iter().map(|y| y.0).collect()
    }

    pub fn split(&self) -> bool {
        self.parts.len() > 1
    }

    /// Keep the first `shown` groups and say what was left out.
    pub fn keep(&mut self, shown: usize, opts: &Options) {
        let names: Vec<&str> = self.groups.iter().map(|g| g.name.as_str()).collect();
        let said = fold::rows(&names, shown, "groups", &self.notes, opts);
        self.notes.extend(said);
        self.groups.truncate(shown);
    }

    fn round(&self, v: f64) -> f64 {
        self.round_to(v, self.places)
    }

    fn round_to(&self, v: f64, places: Option<usize>) -> f64 {
        match places {
            Some(d) if v.abs() < 1e15 => {
                let power = 10f64.powi(d.min(8) as i32);
                (v * power + v.signum() * v.abs() * power * 1e-12).round() / power
            }
            _ => v,
        }
    }

    /// One number in a sentence, with the unit.
    pub fn show(&self, v: f64) -> String {
        self.written(self.round(v))
    }

    /// A quartile in full: it lies on a quarter between two values, which
    /// takes one decimal more than the figures of a sentence.
    pub(super) fn quartile(&self, v: f64) -> String {
        self.written(self.round_to(v, self.places.map(|d| d + 1)))
    }

    pub(super) fn without_unit(&self, v: f64, quartile: bool) -> String {
        let places = self.places.map(|d| d + usize::from(quartile));
        self.written_number(self.round_to(v, places))
    }

    fn written_number(&self, v: f64) -> String {
        let text = match self.places {
            Some(_) if (v == 0.0 || v.abs() >= 1e-4) && v.abs() < 1e15 => crate::num::short(v),
            _ => format_value(v),
        };
        text.replace('-', "−")
    }

    fn written(&self, v: f64) -> String {
        let text = self.written_number(v);
        let text = self.unit.map_or(text.clone(), |u| u.apply(&text));
        self.word.as_ref().map_or(text.clone(), |w| format!("{text} {w}"))
    }

    /// Numbers of one column, written alike.
    pub fn labels(&self, values: &[f64], unit: Option<Unit>) -> Vec<String> {
        let values: Vec<f64> = values.iter().map(|&v| self.round(v)).collect();
        value_labels(&values, unit)
    }

    /// The axis over all values drawn.
    pub(super) fn span(&self) -> Span {
        let ends = self.groups.iter().flat_map(|g| &g.parts).filter(|p| !p.is_empty());
        let ends = ends.flat_map(|p| [p.ends().0, p.ends().1]);
        if self.log {
            Span::of(ends, true)
        } else {
            Span::tight(ends)
        }
    }

    /// Which groups lie highest and lowest; of one group, where its middle is.
    pub fn sentence(&self, opts: &Options) -> String {
        if let ([group], true) = (&self.groups[..], self.parts.len() < 3) {
            let whole = group.whole();
            if self.parts.len() == 2 {
                return self.halves();
            }
            if whole.count() == 1 {
                return format!("Only one value: {}", self.show(whole.at(0.5)));
            }
            if whole.ends().0 == whole.ends().1 {
                return format!("All {} values are {}", count(whole.count()), self.show(whole.at(0.5)));
            }
            return format!(
                "Half of the {} values lie from {} to {}, the median is {}",
                count(whole.count()),
                self.show(whole.at(0.25)),
                self.show(whole.at(0.75)),
                self.show(whole.at(0.5))
            );
        }
        if self.parts.len() == 2 {
            return self.halves();
        }
        let named: Vec<(String, f64)> = self.pieces().map(|(name, v)| (name, v.at(0.5))).collect();
        let medians: Vec<(&str, f64)> = named.iter().map(|(n, m)| (n.as_str(), *m)).collect();
        let highest = opts.leading() == End::Highest;
        let (top, high) = holders(&medians, highest);
        let (bottom, low) = holders(&medians, !highest);
        if high == low {
            return format!("All {} medians are {}", medians.len(), self.show(high));
        }
        let (first, last) = if highest { ("highest", "lowest") } else { ("lowest", "highest") };
        let has = if top.len() > 1 { "have" } else { "has" };
        format!(
            "{} {has} the {first} median, {}, and {} the {last}, {}",
            sharers(&top, medians.len()),
            self.show(high),
            sharers(&bottom, medians.len()),
            self.show(low)
        )
    }

    /// Every part that holds values, by its full name.
    pub fn pieces(&self) -> impl Iterator<Item = (String, &Values)> {
        self.groups.iter().flat_map(|g| {
            self.parts.iter().zip(&g.parts).filter(|(_, v)| !v.is_empty()).map(|(part, v)| {
                let name: Vec<&str> = [g.name.as_str(), part].into_iter().filter(|s| !s.is_empty()).collect();
                (name.join(", "), v)
            })
        })
    }

    /// Of two halves: where their medians lie furthest apart.
    fn halves(&self) -> String {
        let apart = self
            .groups
            .iter()
            .filter(|g| g.parts.len() == 2 && g.parts.iter().all(|p| !p.is_empty()))
            .map(|g| (g, g.parts[0].at(0.5), g.parts[1].at(0.5)))
            .reduce(|a, b| if (b.1 - b.2).abs() > (a.1 - a.2).abs() { b } else { a });
        let Some((g, a, b)) = apart else {
            return String::new();
        };
        if a == b {
            return format!("The medians of {} and {} are equal", self.parts[0], self.parts[1]);
        }
        let medians = format!("median is {} for {} and {} for {}", self.show(a), self.parts[0], self.show(b), self.parts[1]);
        match self.groups.len() {
            1 if g.name.is_empty() => format!("The {medians}"),
            1 => format!("{}: the {medians}", g.name),
            _ => format!("{} differs most: the {medians}", g.name),
        }
    }

    /// The exact numbers of every part.
    pub fn stats(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for group in &self.groups {
            for (part, values) in self.parts.iter().zip(&group.parts) {
                let name: Vec<&str> = [group.name.as_str(), part].into_iter().filter(|s| !s.is_empty()).collect();
                let name = if name.is_empty() { "all".to_string() } else { name.join(", ") };
                if values.is_empty() {
                    lines.push(format!("{name}: n=0"));
                    continue;
                }
                let mut line = format!("{name}: n={}", values.count());
                let figures = [
                    ("min", values.at(0.0)),
                    ("q1", values.at(0.25)),
                    ("median", values.at(0.5)),
                    ("q3", values.at(0.75)),
                    ("max", values.at(1.0)),
                    ("mean", values.mean()),
                    ("sd", values.deviation()),
                ];
                for (head, v) in figures {
                    line.push_str(&format!(" {head}={}", full_grouped(derived(v))));
                }
                lines.push(line);
            }
        }
        lines
    }
}

/// The text column that groups the values when none is named: the first with a
/// few names that repeat.
fn groups_unasked(table: &Table, ys: &[usize]) -> Option<usize> {
    (0..table.columns.len()).find(|&i| {
        let column = &table.columns[i];
        if column.kind != Kind::Text || ys.contains(&i) {
            return false;
        }
        let mut seen: Vec<&str> = Vec::new();
        for value in &column.values {
            if let Value::Text(s) = value {
                if !seen.contains(&s.as_str()) {
                    seen.push(s);
                    if seen.len() > MOST_GROUPS {
                        return false;
                    }
                }
            }
        }
        seen.len() > 1 && seen.len() * 2 <= table.row_count
    })
}

pub(super) fn count(n: usize) -> String {
    group_thousands(&n.to_string())
}

/// A Gaussian kernel density of values, or of their powers of ten.
#[derive(Debug, Clone)]
pub struct Density {
    /// Rising.
    values: Vec<f64>,
    /// The standard deviation of the kernel.
    pub width: f64,
}

/// `erfc`, to 1.2e-7 of itself (Numerical Recipes, `erfcc`).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    const C: [f64; 10] = [
        -1.265_512_23, 1.000_023_68, 0.374_091_96, 0.096_784_18, -0.186_288_06, 0.278_868_07,
        -1.135_203_98, 1.488_515_87, -0.822_152_23, 0.170_872_77,
    ];
    let sum = C.iter().rev().fold(0.0, |sum, c| sum * t + c);
    let tail = t * (sum - z * z).exp();
    if x >= 0.0 {
        tail
    } else {
        2.0 - tail
    }
}

impl Density {
    /// Silverman's rule: 0.9 · min(sd, IQR / 1.34) · n^(-1/5), as R's
    /// `bw.nrd0`. `None` where there is no spread to smooth.
    pub fn of(values: &Values, log: bool) -> Option<Density> {
        if values.count() < SHAPE {
            return None;
        }
        let values: Vec<f64> = match log {
            true => values.sorted.iter().map(|v| v.log10()).collect(),
            false => values.sorted.clone(),
        };
        let sd = deviation(&values);
        let half = (percentile(&values, 0.75) - percentile(&values, 0.25)) / 1.34;
        let spread = if half > 0.0 { sd.min(half) } else { sd };
        let width = 0.9 * spread * (values.len() as f64).powf(-0.2);
        (width.is_finite() && width > 0.0 && values[values.len() - 1] > values[0])
            .then_some(Density { values, width })
    }

    /// The part of the smoothed values under `t`.
    fn under(&self, t: f64) -> f64 {
        const FAR: f64 = 6.0;
        let from = self.values.partition_point(|&v| v < t - FAR * self.width);
        let to = self.values.partition_point(|&v| v <= t + FAR * self.width);
        let near: f64 = self.values[from..to]
            .iter()
            .map(|v| 0.5 * erfc((v - t) / (self.width * std::f64::consts::SQRT_2)))
            .sum();
        (from as f64 + near) / self.values.len() as f64
    }

    /// The mean density over each cell of an axis, as far as the values reach:
    /// no peak between two cells is missed, and nothing is drawn past the
    /// lowest and the highest value.
    pub fn over(&self, reach: &Reach) -> Vec<Option<f64>> {
        let scale = &reach.scale;
        let (low, high) = (self.values[0], self.values[self.values.len() - 1]);
        let (first, last) = (scale.dot(low) / 2, scale.dot(high) / 2);
        let edge = |cell: usize| {
            let at = (2.0 * cell as f64 - 0.5) / (2 * scale.cells - 1) as f64;
            (scale.min + at * (scale.max - scale.min)).clamp(low, high)
        };
        // A cell the values only touch has the density at that end.
        let least = self.width * 1e-3;
        let mut out = vec![None; scale.cells];
        let mut before = self.under(edge(first));
        for (cell, slot) in out.iter_mut().enumerate().take(last + 1).skip(first) {
            let (a, b) = (edge(cell), edge(cell + 1));
            let after = self.under(b);
            *slot = Some(match b - a > least {
                true => (after - before) / (b - a),
                false => (self.under(a + least) - self.under(a)) / least,
            });
            before = after;
        }
        out
    }
}

/// How the smoothing is told: its width in the values' unit, or as a factor on
/// a log scale.
pub(super) fn smoothing(set: &Set, widths: &[f64]) -> Option<String> {
    let (low, high) = crate::stats::range(widths.iter().copied());
    if widths.is_empty() {
        return None;
    }
    let texts: Vec<String> = [low, high]
        .iter()
        .map(|&w| match set.log {
            true => format!("{:.2}", 10f64.powf(w)),
            false => {
                let text = format_value(w);
                set.unit.map_or(text.clone(), |u| u.apply(&text))
            }
        })
        .collect();
    let word = set.word.as_ref().filter(|_| !set.log).map_or(String::new(), |w| format!(" {w}"));
    let by = if set.log { "by a factor of" } else { "by" };
    Some(match texts[0] == texts[1] {
        true => format!("smoothed {by} {}{word} (Silverman)", texts[0]),
        false => format!("smoothed {by} {}–{}{word} (Silverman)", texts[0], texts[1]),
    })
}

/// The exact numbers of every part, with the width each was smoothed by.
pub(super) fn with_widths(set: &Set, densities: &[Vec<Option<Density>>]) -> Vec<String> {
    let mut stats = set.stats();
    for (line, density) in stats.iter_mut().zip(densities.iter().flatten()) {
        if let Some(d) = density {
            let of = if set.log { " decades" } else { "" };
            line.push_str(&format!(" bandwidth={}{of}", full_grouped(derived(d.width))));
        }
    }
    stats
}

/// What is said of the groups that have no shape.
pub(super) fn bare(set: &Set, densities: &[Vec<Option<Density>>]) -> Option<String> {
    let held = set.groups.iter().flat_map(|g| &g.parts).zip(densities.iter().flatten());
    let bare: Vec<&Values> = held.filter(|(p, d)| !p.is_empty() && d.is_none()).map(|(p, _)| p).collect();
    let few = bare.iter().any(|p| p.count() < SHAPE);
    let equal = bare.iter().any(|p| p.count() >= SHAPE);
    match (few, equal) {
        (false, false) => None,
        (true, false) => Some(format!("under {SHAPE} values: drawn one by one")),
        (false, true) => Some("all values equal: one mark".to_string()),
        (true, true) => Some(format!("under {SHAPE} values, or all equal: drawn as they are")),
    }
}

/// The canvas rows of a group and the blank ones after it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Band {
    pub rows: usize,
    pub gap: usize,
}

impl Band {
    pub fn total(&self, groups: usize) -> usize {
        groups * (self.rows + self.gap) - self.gap.min(groups * self.gap)
    }
}

/// The largest band, of those given from large to small, with which `groups`
/// fit in `rows`; and how many of the groups do.
pub(super) fn band(sizes: &[Band], groups: usize, rows: usize) -> (Band, usize) {
    let last = sizes[sizes.len() - 1];
    let band = sizes.iter().copied().find(|b| b.total(groups) <= rows).unwrap_or(last);
    let shown = ((rows + band.gap) / (band.rows + band.gap)).clamp(1, groups);
    (band, shown)
}

/// The rows there are for groups under `--height`, `less` of them needed for
/// the rest of the chart, else `usual`.
pub(super) fn room(opts: &Options, less: usize, usual: usize) -> usize {
    opts.height.map_or(usual, |h| h.saturating_sub(less).max(1))
}

/// Draw within `--height`: how much the header, the axis and the notes take is
/// known once they are drawn. What is still too tall loses its sentence.
pub(super) fn within<M>(opts: &Options, draw: impl Fn(&Options, usize) -> (Frame, M)) -> (Frame, M) {
    let mut less = 8;
    let mut done = draw(opts, less);
    for _ in 0..4 {
        match opts.height {
            Some(most) if done.0.canvas.height > most => less += done.0.canvas.height - most,
            _ => return done,
        }
        done = draw(opts, less);
    }
    if opts.over_budget(done.0.canvas.height) {
        done = draw(&opts.without_summary(), less);
    }
    done
}

/// A line of numbers beside a group: which row of its band, and the hue.
pub(super) struct Line<'a> {
    pub group: usize,
    pub row: usize,
    pub values: &'a Values,
    pub series: Option<usize>,
}

/// The names in their bands, the name on `at` of each.
pub(super) fn names(set: &Set, band: Band, at: usize, width: usize) -> Vec<String> {
    let real: Vec<String> = set.groups.iter().map(|g| g.name.clone()).collect();
    let fitted = rows::names(&real, width, width * 3 / 5, band.rows > at + 1);
    let mut out = vec![String::new(); band.total(real.len())];
    for (i, lines) in fitted.lines.iter().enumerate() {
        for (k, line) in lines.iter().enumerate() {
            out[i * (band.rows + band.gap) + at + k] = line.clone();
        }
    }
    out
}

/// The columns median, middle half and values.
pub(super) fn columns(set: &Set, band: Band, lines: &[Line]) -> Vec<Column> {
    let rows = band.total(set.groups.len());
    let held: Vec<&Line> = lines.iter().filter(|l| !l.values.is_empty()).collect();
    let figures = |q: f64, unit| set.labels(&held.iter().map(|l| l.values.at(q)).collect::<Vec<_>>(), unit);
    let place = |l: &Line| l.group * (band.rows + band.gap) + l.row;
    let column = |head: &str, texts: Vec<String>, rank: u8, hue: bool| {
        let mut cells = vec![String::new(); rows];
        let mut series = vec![None; rows];
        for (line, text) in held.iter().zip(texts) {
            cells[place(line)] = text;
            series[place(line)] = line.series.filter(|_| hue);
        }
        let role = if hue { Role::Empty } else { Role::Subtitle };
        Column { head: head.to_string(), cells, role, rank, series }
    };
    let quarter = figures(0.25, None);
    let three = figures(0.75, None);
    let middle = quarter.iter().zip(&three).map(|(a, b)| format!("{a}–{b}")).collect();
    let counts = held.iter().map(|l| count(l.values.count())).collect();
    vec![
        column("median", figures(0.5, set.unit), 9, true),
        column("middle half", middle, 5, false),
        column("values", counts, 3, false),
    ]
}

/// The board of a chart, its panel empty.
pub(super) fn board(
    set: &Set,
    names: Vec<String>,
    mut columns: Vec<Column>,
    key: Vec<Key>,
    summary: Vec<String>,
    opts: &Options,
) -> Board {
    // The shapes are what the chart is for: numbers go before they are small.
    let mut notes = set.notes.clone();
    notes.extend(make_room(&mut columns, &names, opts.width, opts.width * 2 / 5));
    let plan = Plan {
        title: set.title.clone(),
        subtitle: set.subtitle.clone(),
        summary,
        notes,
        names,
        columns,
        key,
        span: set.span(),
        unit: set.unit,
        ticks: None,
        fit: None,
        width: opts.width,
        wrap: false,
    };
    plan.lay_out(opts)
}

pub(super) fn key(glyph: char, tone: Tone, text: impl Into<String>) -> Key {
    Key { glyph, tone, text: text.into() }
}

/// The keys that fit in `width`, the last ones left out first.
pub(super) fn fit_keys(mut keys: Vec<Key>, width: usize) -> Vec<Key> {
    while keys.iter().map(|k| 4 + str_width(&k.text)).sum::<usize>() > width + 2 {
        keys.pop();
    }
    keys
}

const EIGHTHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// How plain text shows a part of a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Texture {
    /// Blocks: the middle half.
    Solid,
    /// Dots: what lies outside it.
    Dotted,
    /// A line: the median.
    Line,
}

/// The glyph of plain text for `eighths` of a cell, standing or hanging. Both
/// ways have the same steps, so that a shape is as thick below its middle as
/// above it.
fn plain_glyph(eighths: usize, hang: bool, texture: Texture) -> char {
    let at = eighths.clamp(1, 8) - 1;
    match (texture, hang) {
        (Texture::Solid, false) => ['▁', '▁', '▄', '▄', '▄', '▄', '█', '█'][at],
        (Texture::Solid, true) => ['▔', '▔', '▀', '▀', '▀', '▀', '█', '█'][at],
        (Texture::Dotted, false) => ['⣀', '⣤', '⣶', '⣿'][at / 2],
        (Texture::Dotted, true) => ['⠉', '⠛', '⠿', '⣿'][at / 2],
        (Texture::Line, _) => '┃',
    }
}

/// Paint `eighths` of a panel cell from its bottom, or from its top with
/// `hang`. A hanging part is the panel standing in the paint: the few glyphs
/// that hang leave a gap over them in Apple Terminal.
pub(super) fn fill(
    board: &mut Board,
    (cell, row): (usize, usize),
    eighths: usize,
    hang: bool,
    tone: Tone,
    texture: Texture,
) {
    let eighths = eighths.min(8);
    if eighths == 0 {
        return;
    }
    let plain = plain_glyph(eighths, hang, texture);
    if board.surface == Surface::Plain {
        return board.put(cell, row, plain, tone);
    }
    let (ch, fg, bg) = match (eighths, hang) {
        (8, _) => ('█', tone, tone),
        (_, false) => (EIGHTHS[eighths - 1], tone, Tone::Panel),
        (_, true) => (EIGHTHS[7 - eighths], Tone::PanelInk, tone),
    };
    let x = board.x + cell;
    board.canvas.put(x, row, ch, Role::Paint { fg, bg }, None);
    if EIGHTHS[..7].contains(&ch) {
        board.canvas.underline(x, row);
    }
    board.canvas.in_plain(x, row, plain);
}
