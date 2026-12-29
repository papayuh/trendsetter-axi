//! The door to the kinds with one row per name, for the command line: which
//! words name one, and which of them several value columns ask for.

use super::bar::{self, BarAsk, Order};
use super::checks::{self, CheckSpec};
use super::column::{self, ColumnSpec};
use super::dist;
use super::hist::{self, HistSpec};
use super::pair::{self, How, PairSpec};
use super::range::{self, RangeSpec, Source};
use super::runs::{self, RunSpec};
use super::split::{self, Groups, SplitSpec};
use super::Options;
use crate::cli::quote_arg;
use crate::data::{id_name, without_ids, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::num::parse_number;

/// Words that name a kind here.
pub const KINDS: [&str; 9] = ["change", "range", "timeline", "checks", "violin", "ridge", "box", "swarm", "ecdf"];

/// What the command line was given.
#[derive(Debug, Clone, Default)]
pub struct Asked<'a> {
    /// One of [`KINDS`], or `bar`.
    pub kind: &'a str,
    pub x: Option<usize>,
    pub ys: &'a [usize],
    pub by: Option<usize>,
    /// `--target`: a column, or one number for every bar.
    pub target: Option<&'a str>,
    /// `--share`: each bar's percent of the total.
    pub share: bool,
    /// `--sort`: largest first even when the names have an order.
    pub sort: bool,
    /// `--as-is`: keep the file's order.
    pub given_order: bool,
}

pub(super) fn number_columns(table: &Table, skip: &[usize]) -> Vec<usize> {
    (0..table.columns.len())
        .filter(|i| table.columns[*i].kind == Kind::Number && !skip.contains(i))
        .collect()
}

/// `MemberNo`, `Booking No.`: the number something goes by.
fn is_a_number_of(name: &str) -> bool {
    let name = name.trim().trim_end_matches('.');
    let camel = name.strip_suffix("No").is_some_and(|head| head.ends_with(char::is_lowercase));
    camel || name.to_lowercase().ends_with(" no")
}

/// Those of `columns` that no name marks as an id, all where none is left.
pub(super) fn not_ids(table: &Table, columns: Vec<usize>) -> Vec<usize> {
    let kept: Vec<usize> = columns
        .iter()
        .copied()
        .filter(|&c| id_name(&table.columns[c].name).is_none() && !is_a_number_of(&table.columns[c].name))
        .collect();
    if kept.is_empty() {
        columns
    } else {
        kept
    }
}

fn list(table: &Table, columns: &[usize]) -> String {
    let names: Vec<&str> = columns.iter().map(|&c| table.columns[c].name.as_str()).collect();
    names.join(", ")
}

/// The column of names: the one given, else the first text or time column.
fn name_column(table: &Table, asked: &Asked) -> Result<usize> {
    let first = |kind: Kind| {
        (0..table.columns.len()).find(|&i| table.columns[i].kind == kind && !asked.ys.contains(&i))
    };
    asked
        .x
        .or_else(|| first(Kind::Text))
        .or_else(|| first(Kind::Time))
        // The one column left beside the values.
        .or_else(|| {
            let mut rest = (0..table.columns.len()).filter(|i| !asked.ys.contains(i));
            rest.next().filter(|_| !asked.ys.is_empty() && rest.next().is_none())
        })
        .ok_or_else(|| {
            Error::new("cannot tell which column names the rows").hint("pass it with -x COL")
        })
}

/// `--target`: the column of that name, else a number.
fn goal(table: &Table, text: &str) -> Result<Goal> {
    if let Some(c) = table.columns.iter().position(|c| c.name == text) {
        return match table.columns[c].kind {
            Kind::Number => Ok(Goal::Column(c)),
            _ => Err(Error::new(format!("--target {text} is not a number column"))
                .hint(format!("number columns: {}", list(table, &number_columns(table, &[]))))),
        };
    }
    // Else a unique trimmed case-insensitive match.
    let want = text.trim().to_lowercase();
    let hits: Vec<usize> = table
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.name.trim().to_lowercase() == want)
        .map(|(i, _)| i)
        .collect();
    if hits.len() > 1 {
        let names: Vec<String> = hits.iter().map(|&i| table.columns[i].name.clone()).collect();
        return Err(Error::new(format!("--target {text} matches several columns"))
            .hint(format!("matches: {}", names.join(", "))));
    }
    if let Some(&i) = hits.first() {
        return match table.columns[i].kind {
            Kind::Number => Ok(Goal::Column(i)),
            _ => Err(Error::new(format!("--target {text} is not a number column"))
                .hint(format!("number columns: {}", list(table, &number_columns(table, &[]))))),
        };
    }
    match parse_number(text) {
        Some((v, _)) if v >= 0.0 => Ok(Goal::Value(v)),
        Some(_) => Err(Error::new("--target needs zero or more")
            .hint(format!("number columns: {}", list(table, &number_columns(table, &[]))))),
        None => Err(Error::new(format!("--target {text} is neither a column nor a number"))
            .hint(format!("number columns: {}", list(table, &number_columns(table, &[]))))),
    }
}

enum Goal {
    Column(usize),
    Value(f64),
}

/// Percentiles from columns named so, or worked out of one column of values.
fn range(table: &Table, asked: &Asked, opts: &Options) -> Result<Frame> {
    // The groups may be named by --by as well as by -x.
    let grouped = Asked {
        x: asked.x.or(asked.by),
        ..asked.clone()
    };
    let name = name_column(table, &grouped).ok();
    let skip: Vec<usize> = name.into_iter().collect();
    let mut ys = asked.ys.to_vec();
    if ys.is_empty() {
        ys = not_ids(table, number_columns(table, &skip));
        let named: Vec<usize> = ys.iter().copied().filter(|&c| place(table, c).is_some()).collect();
        if named.len() > 1 {
            ys = named;
        }
    }
    let source = match ys[..] {
        [] => return Err(Error::new("range needs a number column").hint("pass it with -y COL")),
        [one] => Source::Values(one),
        _ => {
            let odd: Vec<usize> = ys.iter().copied().filter(|&c| place(table, c).is_none()).collect();
            if !odd.is_empty() {
                return Err(Error::new(format!(
                    "range takes one column of values, or columns of percentiles; not one: {}",
                    list(table, &odd)
                ))
                .hint("name percentiles p50, p95, median, min, max"));
            }
            ys.sort_by(|&a, &b| {
                let of = |c| place(table, c).unwrap_or(0.0);
                of(a).total_cmp(&of(b))
            });
            Source::Columns(ys)
        }
    };
    let spec = RangeSpec {
        name,
        source,
        given: asked.given_order,
    };
    Ok(range::render(table, &spec, opts)?.0)
}

/// What ran when, from a start and an end or a length.
fn timeline(table: &Table, asked: &Asked, opts: &Options) -> Result<Frame> {
    let text = |c: &usize| {
        table.columns[*c].kind == Kind::Text && !asked.ys.contains(c) && !runs::is_status(table, *c)
    };
    let name = match asked.x.or(asked.by).or_else(|| (0..table.columns.len()).find(text)) {
        Some(name) => name,
        None => name_column(table, asked)?,
    };
    if asked.ys.len() > 2 {
        return Err(Error::new("timeline takes a start and an end or a duration")
            .hint("pass two: -y START,END"));
    }
    let Some((start, until, status)) = runs::columns(table, name, asked.ys) else {
        return Err(Error::new("timeline needs a start and an end or a duration")
            .hint("pass them with -y START,END or -y START,DURATION"));
    };
    let spec = RunSpec {
        name,
        start,
        until,
        status,
        given: asked.given_order,
    };
    Ok(runs::render(table, &spec, opts)?.0)
}

/// Passed or failed, run after run.
fn checks(table: &Table, asked: &Asked, opts: &Options) -> Result<Frame> {
    if asked.ys.len() > 2 {
        return Err(Error::new("checks takes a run and a result").hint("pass two: -y RUN,STATUS"));
    }
    let Some((name, run, outcome)) = checks::columns(table, asked.x.or(asked.by), asked.ys) else {
        return Err(Error::new("checks needs a column of runs and one of results")
            .hint("pass them with -x TEST -y RUN,STATUS"));
    };
    let spec = CheckSpec {
        name,
        run,
        outcome,
        given: asked.given_order,
    };
    Ok(checks::render(table, &spec, opts)?.0)
}

/// The columns a histogram was asked with. Any flag may name the values and any
/// may name the groups: which is which follows from what the columns hold.
#[derive(Debug, Clone, Default)]
pub struct HistAsk<'a> {
    pub x: Option<usize>,
    pub ys: &'a [usize],
    /// `--by`, or `--facet`.
    pub by: Option<usize>,
    pub bins: Option<usize>,
    pub free: bool,
}

/// The most values of a number column that is still taken for a set of names.
const FEW: usize = 8;

fn few_values(table: &Table, column: usize) -> bool {
    let mut seen: Vec<f64> = Vec::new();
    for v in &table.columns[column].values {
        if let Value::Num(v) = v {
            if !seen.contains(v) {
                seen.push(*v);
            }
            if seen.len() > FEW {
                return false;
            }
        }
    }
    true
}

pub fn hist(table: &Table, ask: &HistAsk, opts: &Options) -> Result<Frame> {
    let number = |c: &usize| table.columns[*c].kind == Kind::Number;
    let mut values: Vec<usize> = ask.ys.iter().copied().filter(number).collect();
    let mut names: Vec<usize> = ask.by.into_iter().collect();
    names.extend(ask.ys.iter().copied().filter(|c| !number(c)));
    if let Some(x) = ask.x {
        if !number(&x) {
            names.push(x);
        } else if values.is_empty() {
            values.push(x);
        } else if bar::counts(&table.columns[values[0]].name) && values.len() == 1 {
            // Bins that were counted already.
            if opts.log || opts.even || opts.limit.is_some() {
                return Err(Error::new("--log, --even and --target bin values, and these are counted already")
                    .hint("drop the flag"));
            }
            let ask = BarAsk {
                name: x,
                value: Some(values[0]),
                order: Order::Auto,
                share: false,
                target: None,
            };
            return bar::chart(table, &ask, opts);
        } else if names.is_empty() && few_values(table, x) {
            names.push(x);
        } else if !values.contains(&x) {
            values.insert(0, x);
        }
    }
    names.dedup();
    if names.len() > 1 {
        return Err(Error::new(format!("hist splits by one column, got {}", list(table, &names)))
            .hint(format!("pass one: --by {}", table.columns[names[0]].name)));
    }
    if values.is_empty() {
        values = without_ids(table, number_columns(table, &names));
        if values.is_empty() {
            let of = |c: &crate::data::Column| format!("{} ({})", c.name, c.kind.name());
            let all: Vec<String> = table.columns.iter().map(of).collect();
            return Err(Error::new("no number column to plot")
                .hint(format!("columns: {}", all.join(", ")))
                .hint("pass one with -y COL"));
        }
        if values.len() > FEW || (values.len() > 1 && !names.is_empty()) {
            return Err(Error::new(format!("hist needs one y column, found {}", list(table, &values)))
                .hint(format!("pass one: -y {}", table.columns[values[0]].name)));
        }
    }
    let groups = match (values.as_slice(), names.first()) {
        (&[column], None) => {
            let spec = HistSpec { column, bins: ask.bins };
            return Ok(hist::render(table, &spec, opts)?.0);
        }
        (&[value], Some(&by)) => Groups::By { value, by },
        (_, None) => Groups::Columns(values),
        _ => {
            return Err(Error::new(format!("--by takes one y column, got {}", list(table, &values)))
                .hint(format!("pass one: -y {}", table.columns[values[0]].name)));
        }
    };
    let spec = SplitSpec { groups, bins: ask.bins, free: ask.free };
    Ok(split::render(table, &spec, opts)?.0)
}

/// The names and the values when a chart nobody named a kind for is best drawn
/// as a few bars: a short series over dates or steps, each value on its bar.
/// Not where all values are far from zero, since the bars would look alike.
pub fn short(table: &Table, x: Option<usize>, ys: &[usize], opts: &Options) -> Option<(usize, usize)> {
    let first = |kind: Kind| (0..table.columns.len()).find(|&i| table.columns[i].kind == kind);
    let two = table.columns.len() == 2 && number_columns(table, &[]).len() == 2;
    let name = x
        .or_else(|| first(Kind::Time))
        .or_else(|| first(Kind::Text))
        .or_else(|| two.then_some(0))?;
    let value = match ys {
        [] => match without_ids(table, number_columns(table, &[name]))[..] {
            [one] if id_name(&table.columns[one].name).is_none() => one,
            _ => return None,
        },
        &[one] => one,
        _ => return None,
    };
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &table.columns[value].values {
        if let Value::Num(v) = v {
            (low, high) = (low.min(*v), high.max(*v));
        }
    }
    // Several rows for a step are several series, not one to add up.
    let mut seen = std::collections::HashSet::new();
    if !(0..table.row_count).all(|row| seen.insert(table.columns[name].label(row))) {
        return None;
    }
    let spread = low <= high * 0.6 || low * 0.6 >= high;
    let spec = ColumnSpec {
        name,
        value: Some(value),
    };
    (spread && column::suits(table, &spec, opts)).then_some((name, value))
}

fn place(table: &Table, column: usize) -> Option<f64> {
    range::place_of(&table.columns[column].name)
}

pub fn render(table: &Table, asked: &Asked, opts: &Options) -> Result<Frame> {
    if dist::KINDS.contains(&asked.kind) {
        return dist::chart(table, asked, opts);
    }
    let percentiles = asked.ys.len() > 1 && asked.ys.iter().all(|&c| place(table, c).is_some());
    if asked.share && (asked.kind == "range" || (asked.kind == "bar" && percentiles)) {
        return Err(Error::new("--share does not apply to ranges").hint("drop --share"));
    }
    if asked.kind == "range" || (asked.kind == "bar" && percentiles) {
        return range(table, asked, opts);
    }
    if opts.log {
        return Err(Error::new(format!("--log does not work with {}", asked.kind)).hint("drop --log"));
    }
    if asked.kind == "timeline" {
        return timeline(table, asked, opts);
    }
    if asked.kind == "checks" {
        return checks(table, asked, opts);
    }
    if asked.by.is_some() {
        return Err(Error::new(format!("--by does not work with {}", asked.kind)).hint("drop --by"));
    }
    let name = name_column(table, asked)?;
    let mut ys = asked.ys.to_vec();
    let goal = asked.target.map(|t| goal(table, t)).transpose()?;
    if asked.share && (ys.len() > 1 || matches!(goal, Some(Goal::Column(_)))) {
        return Err(Error::new("--share works with one bar column only")
            .hint("drop the extra column or target, or drop --share"));
    }
    if asked.kind == "bar" && ys.len() <= 1 {
        if ys.is_empty() {
            let goal = match goal {
                Some(Goal::Column(c)) => Some(c),
                _ => None,
            };
            ys.extend(bar::unasked_value(table, name, goal)?);
        }
        let target = match goal {
            Some(Goal::Column(c)) => {
                let Some(&y) = ys.first() else {
                    return Err(Error::new("bar needs a value column beside its target")
                        .hint("pass it with -y COL"));
                };
                let spec = PairSpec {
                    name,
                    values: [y, c],
                    how: How::Target,
                    given: asked.given_order,
                };
                return Ok(pair::render(table, &spec, opts)?.0);
            }
            Some(Goal::Value(v)) => Some(v),
            None => None,
        };
        let ask = BarAsk {
            name,
            value: ys.first().copied(),
            order: match (asked.given_order, asked.sort) {
                (true, _) => Order::Given,
                (false, true) => Order::Largest,
                _ => Order::Auto,
            },
            share: asked.share,
            target,
        };
        return Ok(bar::render_ask(table, &ask, opts)?.0);
    }
    if ys.is_empty() {
        ys = not_ids(table, number_columns(table, &[name]));
        if ys.len() == 2 && opts.combine == super::Combine::Auto && bar::repeats(table, name) {
            let (a, b) = (quote_arg(&table.columns[ys[0]].name), quote_arg(&table.columns[ys[1]].name));
            return Err(Error::new(format!("{}: several rows share a name, and no columns are named", asked.kind))
                .hint(format!("name them: -y {a},{b} adds up the rows of a name, --mean averages them")));
        }
    }
    let [mut a, mut b] = ys[..] else {
        return Err(Error::new(format!(
            "{} compares two value columns, got {}: {}",
            asked.kind,
            ys.len(),
            list(table, &ys)
        ))
        .hint("pass two: -y BEFORE,AFTER or -y AMOUNT,TARGET"));
    };
    let named = |c: usize| pair::is_target(&table.columns[c].name);
    // Two measures over years or periods are two lines, never a before/after change.
    if asked.kind != "change" && !named(a) && !named(b) && holds_periods(&table.columns[name]) {
        let spec = super::line::LineSpec {
            x: name,
            ys: vec![a, b],
            by: None,
            auto_ys: false,
        };
        return super::line::render(table, &spec, opts);
    }
    let how = match (asked.kind, named(a), named(b)) {
        ("change", _, _) => How::Change,
        (_, false, true) => How::Target,
        (_, true, false) => {
            std::mem::swap(&mut a, &mut b);
            How::Target
        }
        _ => How::Change,
    };
    let spec = PairSpec {
        name,
        values: [a, b],
        how,
        given: asked.given_order,
    };
    // Only the kind that asks what changed draws the change itself.
    let opts = &Options {
        levels: opts.levels || asked.kind != "change",
        ..opts.clone()
    };
    Ok(pair::render(table, &spec, opts)?.0)
}

/// Whether `col` holds years or other time periods (as distinct from plain
/// categories compared before/after).
fn holds_periods(col: &crate::data::Column) -> bool {
    if col.kind == Kind::Time || crate::data::is_period(col) || crate::data::year_name(&col.name) {
        return true;
    }
    let labels: Vec<String> = col
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Text(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        })
        .collect();
    if labels.is_empty() {
        return false;
    }
    const MONTHS: [&str; 12] = [
        "january", "february", "march", "april", "may", "june", "july", "august",
        "september", "october", "november", "december",
    ];
    let is_month = |s: &str| {
        let low = s.trim_end_matches('.').to_lowercase();
        low.len() >= 3 && MONTHS.iter().any(|m| m.starts_with(&low))
    };
    if labels.iter().all(|s| is_month(s)) {
        return true;
    }
    labels.iter().all(|s| {
        let low = s.to_lowercase();
        let lead_year = {
            let digits: String = low.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.len() == 4 && matches!(digits.parse::<u32>(), Ok(y) if (1000..=2999).contains(&y))
        };
        let quarter = low
            .strip_prefix('q')
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| ('1'..='4').contains(&c));
        let week = low.starts_with("week") || low.starts_with("wk");
        lead_year || quarter || week
    })
}

/// The column that splits a table into series when nobody named one: every time
/// comes back once per value of the only text column. Drawn as one line, the
/// rows would jump from group to group.
///
/// With no x named and no time, the x is the first of two number columns, an
/// epoch or a round, when it comes back for every group in the same way. It
/// is returned with the column that splits, to be drawn over.
pub fn groups(table: &Table, x: Option<usize>, ys: &[usize]) -> Option<(Option<usize>, usize)> {
    let of = |kind: Kind| (0..table.columns.len()).filter(move |&i| table.columns[i].kind == kind);
    let rounds = || {
        let numbers = number_columns(table, &[]);
        (ys.is_empty() && numbers.len() == 2).then(|| numbers[0])
    };
    let known = x.or_else(|| of(Kind::Time).next());
    let found = if known.is_none() { rounds() } else { None };
    let x = known.or(found)?;
    if table.columns[x].kind == Kind::Text || ys.len() > 1 {
        return None;
    }
    // Ids are no values to draw a line of.
    let rest = number_columns(table, &[x]);
    let ids = !rest.is_empty() && rest.iter().all(|&c| id_name(&table.columns[c].name).is_some());
    if ys.is_empty() && ids {
        return None;
    }
    if ys.is_empty() && without_ids(table, number_columns(table, &[x])).len() != 1 {
        return None;
    }
    let mut texts = of(Kind::Text);
    let by = texts.next().filter(|_| texts.next().is_none())?;
    let mut times = std::collections::HashMap::new();
    let mut pairs = std::collections::HashSet::new();
    for row in 0..table.row_count {
        // Alike where [`Column::label`] is: a time to the minute, a day apart
        // from its first minute. Text for each row is slow over many.
        let time = match table.columns[x].values[row] {
            Value::Time { ms, .. } => {
                let day = ms.div_euclid(1000).rem_euclid(86_400) == 0;
                (ms.div_euclid(60_000) as u64, day)
            }
            Value::Num(v) => (v.to_bits(), false),
            _ => return None,
        };
        let Value::Text(group) = &table.columns[by].values[row] else {
            return None;
        };
        if !pairs.insert((time, group.as_str())) {
            return None;
        }
        *times.entry(time).or_insert(0usize) += 1;
    }
    // Half of the times or more have two groups, or the text is only a remark.
    let shared = times.values().filter(|&&n| n > 1).count();
    (shared * 2 >= times.len() && times.len() > 1).then_some((found, by))
}
