//! Horizontal bars: one row per name, labelled directly, no axis.
//!
//! Positive bars grow right from zero in eighths of a cell. Negative bars grow
//! left in half cells, because `▐` is the only right-anchored partial block
//! the fonts share. Both sides use one scale.

use crate::under::{self, Axes};
use crate::time::Written;
use std::collections::{HashMap, HashSet};

use super::pair::{self, PairMeta};
use super::column::{self, ColumnSpec};
use super::interval::{self, Interval};
use super::{fold, across, order, rows, words, Better, Combine, End, Options};
use crate::theme::Tone;
use crate::canvas::{Canvas, Role};
use crate::data::{id_name, numbering, year_name, Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, parse_number, full_grouped, group_thousands, tidy, Unit};
use crate::scale::{full_date, month_day, month_year, place_ticks, ticks_fit, Grain, XScale, XTick};
use super::rows::Names;
use crate::summary;
use crate::time::{now_ms, parse_time, slash_fields, DateTime, Per, Zone};
use crate::versus::{shared_unit, NAMES};
use crate::width::{str_width, truncate};

/// How the name of a ratio asked for in percent ends.
pub(super) const IN_PERCENT: &str = ", in percent";

/// Which columns to draw.
#[derive(Debug, Clone)]
pub struct BarSpec {
    pub name: usize,
    /// `None` counts the rows of each name.
    pub value: Option<usize>,
    /// Largest first.
    pub sort: bool,
}

/// One drawn bar.
#[derive(Debug, Clone)]
pub struct BarRow {
    /// The name as drawn, truncated if it was too long.
    pub name: String,
    pub value: f64,
    /// Canvas row.
    pub row: usize,
}

/// Where the bars are and how values map into them.
#[derive(Debug, Clone)]
pub struct BarMeta {
    pub bars: Vec<BarRow>,
    /// Positive bars start in this column; negative bars end just before it.
    pub zero: usize,
    /// Cells shared by the negative and positive sides.
    pub cells: usize,
    /// Zero when every value is zero.
    pub cells_per_unit: f64,
    /// The target the bars are measured from, when they show the distance from
    /// it: it has the column before `zero`, and `cells` leaves that one out.
    pub gap: Option<f64>,
    /// The ends of the axis, where the rows are dots on one that does not
    /// start at zero; `zero` is then its first cell.
    pub axis: Option<(f64, f64)>,
}

const DEFAULT_TOP: usize = 40;
const DAY: i64 = 86_400_000;
/// Bars that end within this many cells of each other and of the target say
/// nothing drawn from zero.
const ALIKE: f64 = 3.0;
/// Names give way before the bar area gets narrower than this.
const MIN_BAR_CELLS: usize = 8;
/// Larger magnitudes would overflow the sums and the scale.
const HUGE: f64 = 1e300;
/// Names and values are plain default-foreground text.
const TEXT: Role = Role::Empty;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub(crate) fn name_of(column: &Column, row: usize) -> String {
    let year = year_name(&column.name);
    let text = match (&column.values[row], column.label(row)) {
        (Value::Time { .. }, Some(s)) if year => s.chars().take(4).collect(),
        (_, label) => label.unwrap_or_else(|| "(none)".to_string()),
    };
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Whether a column of this name holds a ratio, as `-y 'a/b'` makes one.
pub(crate) fn is_ratio(name: &str) -> bool {
    name.contains(" / ")
}

/// A column that is one column over another, `times` over: what `-y a/b`
/// makes. Over several rows it is the sum of the first over the sum of the
/// second, so that a row of few weighs as little as it is.
#[derive(Clone, Copy)]
pub(crate) struct Ratio {
    value: usize,
    over: usize,
    under: usize,
    times: f64,
}

/// The ratio a column was computed as, from its name.
pub(crate) fn ratio_of(table: &Table, value: usize) -> Option<Ratio> {
    let name = &table.columns[value].name;
    let (name, mut times) = match name.strip_suffix(IN_PERCENT) {
        Some(rest) => (rest, 100.0),
        None => (name.as_str(), 1.0),
    };
    let (left, right) = name.split_once(" / ")?;
    let find = |n: &str| {
        let n = n.trim();
        table.columns.iter().position(|c| c.name == n).or_else(|| {
            let mut hits = table
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.name.trim().eq_ignore_ascii_case(n))
                .map(|(i, _)| i);
            let first = hits.next()?;
            hits.next().is_none().then_some(first)
        })
    };
    let mut side = |text: &str| {
        find(text).or_else(|| {
            let (a, b) = text.split_once(" * ")?;
            let (column, number) = match (find(a), find(b)) {
                (Some(column), None) => (column, b),
                (None, Some(column)) => (column, a),
                _ => return None,
            };
            times *= number.trim().parse::<f64>().ok()?;
            Some(column)
        })
    };
    let (over, under) = (side(left)?, side(right)?);
    Some(Ratio { value, over, under, times })
}

/// The ratio to take over several rows together, unless `--mean` asks for the
/// mean of their ratios or `--sum` for their total.
pub(super) fn pooled_ratio(table: &Table, value: Option<usize>, opts: &Options) -> Option<Ratio> {
    value.filter(|_| opts.combine == Combine::Auto).and_then(|v| ratio_of(table, v))
}

impl Ratio {
    /// The two numbers of a row that has a ratio.
    pub(crate) fn parts(&self, table: &Table, row: usize) -> Option<(f64, f64)> {
        let number = |column: usize| match &table.columns[column].values[row] {
            Value::Num(v) => Some(*v),
            Value::Text(s) => parse_number(s).map(|n| n.0),
            _ => None,
        };
        matches!(table.columns[self.value].values[row], Value::Num(_))
            .then_some(())
            .and_then(|()| Some((number(self.over)?, number(self.under)?)))
    }

    /// The ratio of two sums; `None` where the second comes to nothing.
    pub(crate) fn of(&self, (over, under): (f64, f64)) -> Option<f64> {
        let v = tidy(over) * self.times / tidy(under);
        v.is_finite().then(|| derived(v))
    }

    pub(super) fn note(&self, table: &Table, held: impl IntoIterator<Item = usize>) -> String {
        let (mut low, mut high) = (usize::MAX, 0);
        for n in held {
            (low, high) = (low.min(n), high.max(n));
        }
        let name = |c: usize| words::spaced(&table.columns[c].name, None);
        let rows = match low == high {
            true => group_thousands(&low.to_string()),
            false => format!(
                "{} to {}",
                group_thousands(&low.to_string()),
                group_thousands(&high.to_string())
            ),
        };
        format!(
            "each rate is its {} over its {}, added up over {rows} rows",
            name(self.over),
            name(self.under)
        )
    }
}

/// Whether some name of this column stands on more than one row.
pub(crate) fn repeats(table: &Table, name: usize) -> bool {
    let mut seen = HashSet::new();
    !(0..table.row_count).all(|row| seen.insert(name_of(&table.columns[name], row)))
}

/// What bars measure when nobody named a column: `None`, the rows of each
/// name, where a name has several or there is no number; else the one number
/// column that is no id. `goal` is the column of `--target`. A lone number
/// column that only rises by one is a row number where it stands first, and
/// else a value: counts of 1, 2 and 3 are counts.
pub(crate) fn unasked_value(
    table: &Table,
    name: usize,
    goal: Option<usize>,
) -> Result<Option<usize>> {
    let repeated = repeats(table, name);
    let numbers: Vec<usize> = (0..table.columns.len())
        .filter(|&i| i != name && Some(i) != goal)
        .filter(|&i| table.columns[i].kind == Kind::Number && !table.columns[i].is_empty())
        .collect();
    // Several rows to a name: they are counted, unless the one column that is
    // no id holds counts already.
    if repeated {
        let mut named = numbers
            .iter()
            .copied()
            .filter(|&i| id_name(&table.columns[i].name).is_none());
        let one = named.next().filter(|_| named.next().is_none());
        return Ok(one.filter(|&i| holds_counts(&table.columns[i].name)));
    }
    let mut values: Vec<usize> = numbers
        .iter()
        .copied()
        .filter(|&i| numbering(&table.columns[i]).is_none())
        .collect();
    if let (true, &[one]) = (values.is_empty(), &numbers[..]) {
        if one != 0 && id_name(&table.columns[one].name).is_none() {
            values.push(one);
        }
    }
    let list = |of: &[usize]| {
        let names: Vec<&str> = of.iter().map(|&i| table.columns[i].name.as_str()).collect();
        names.join(", ")
    };
    let columns = || {
        let all: Vec<String> = table
            .columns
            .iter()
            .map(|c| format!("{} ({})", c.name, c.kind.name()))
            .collect();
        format!("columns: {}", all.join(", "))
    };
    match values[..] {
        [] if numbers.is_empty() => Ok(None),
        [] => {
            let why: Vec<String> = numbers
                .iter()
                .filter_map(|&i| {
                    let column = &table.columns[i];
                    Some(format!("{} is {}", column.name, numbering(column)?))
                })
                .collect();
            Err(Error::new(format!("no column of values for the bars: {}", why.join(", ")))
                .hint(columns())
                .hint("name the column of values with -y COL"))
        }
        [one] => Ok(Some(one)),
        _ => Err(Error::new(format!(
            "bar needs one y column, found {}: {}",
            values.len(),
            list(&values)
        ))
        .hint(format!("pass one: -y {}", table.columns[values[0]].name))),
    }
}

/// Whether a column's name says it holds counts that add up over rows.
pub(crate) fn holds_counts(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    let named = counts(name) || lower == "hits" || lower.ends_with("_total");
    named && !fold::never_adds(name, None)
}

/// The note on rows counted per name: `635 rows counted`, `rows` being how
/// many, of one file or of two.
pub(super) fn counted_note(rows: &str) -> String {
    let s = if rows == "1" { "" } else { "s" };
    format!("{rows} row{s} counted")
}

/// Why rows were counted though an id was named.
pub(crate) fn id_note(rows: &str, id: &str) -> String {
    format!("{}: {} is an id and is not added up", counted_note(rows), words::spaced(id, None))
}

/// The note on counted rows, unless the table already has a longer one.
pub(super) fn note_counted(notes: &mut Vec<String>, table: &Table, rows: &str) {
    if !table.notes.iter().any(|n| n.contains(" counted: ")) {
        notes.push(counted_note(rows));
    }
}

/// The notes of a table with every column name in them written for people.
pub(super) fn plain_notes(table: &Table) -> Vec<String> {
    let mut names: Vec<&str> = table
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .filter(|n| n.contains('_'))
        .collect();
    // The longest first: one name may be part of another.
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    table
        .notes
        .iter()
        .map(|note| {
            names
                .iter()
                .fold(note.clone(), |note, name| note.replace(name, &words::spaced(name, None)))
        })
        .collect()
}

/// Whether the several values of a name give their mean: always, unless their
/// total was asked for. What the column is called decides nothing.
pub(crate) fn averaged(_: &Column, opts: &Options) -> bool {
    opts.combine != Combine::Sum
}

/// The kinds that add up amounts (a calendar, a map, a ranking), and `--share`:
/// their mean only where the column surely does not add up.
pub(crate) fn averaged_by_name(column: &Column, opts: &Options) -> bool {
    let unit = match opts.unit.as_deref().map(str::trim) {
        Some("percent" | "pct") => Some(Unit::Percent),
        Some(u) => Unit::from_symbol(u),
        None => column.unit,
    };
    match opts.combine {
        Combine::Sum => false,
        Combine::Mean => true,
        // `insects per plot` says each value is already one plot's worth.
        Combine::Auto => {
            let per = |u: &str| u.split_whitespace().any(|w| w == "per");
            // Nothing is best or worst by a total over unequal numbers of
            // rows, and times taken are compared row by row.
            opts.better.is_some()
                || takes_time(&column.name, opts.unit.as_deref())
                || opts.unit.as_deref().is_some_and(per)
                || fold::never_adds(&column.name, unit.or(column.unit))
        }
    }
}

pub(crate) fn is_yes_no(table: &Table, column: &Column) -> bool {
    yes_no_of(table, column).is_some()
}

/// The column and the value of a column of `-y COL=VALUE`.
fn yes_no_of<'a>(table: &Table, column: &'a Column) -> Option<(&'a str, &'a str)> {
    if column.unit != Some(Unit::Percent) {
        return None;
    }
    let (of, value) = column.name.split_once('=')?;
    let share = |v: &Value| matches!(v, Value::Num(v) if *v == 0.0 || *v == 100.0) || *v == Value::Null;
    (table.columns.iter().any(|c| c.name == of) && column.values.iter().all(share))
        .then_some((of, value))
}

/// Whether a column or its unit says its values are how long something took.
fn takes_time(name: &str, unit: Option<&str>) -> bool {
    const UNITS: [&str; 8] = ["s", "sec", "ms", "min", "minutes", "h", "hours", "days"];
    const ENDS: [&str; 7] = ["_s", "_sec", "_ms", "_min", "_minutes", "_hours", "_days"];
    const HOLDS: [&str; 3] = ["duration", "latency", "elapsed"];
    let name = name.trim().to_lowercase();
    unit.is_some_and(|u| UNITS.contains(&u.trim()))
        || ENDS.iter().any(|end| name.ends_with(end))
        || HOLDS.iter().any(|word| name.contains(word))
}

/// What each bar was made of: `each bar is the mean of 9 to 14 rows`, `held`
/// being the rows of each.
/// `asked`: the caller asked for totals or shares, so nothing is said of them.
pub(super) fn combined_note(mean: bool, asked: bool, held: impl IntoIterator<Item = usize>) -> String {
    let held: Vec<usize> = held.into_iter().filter(|&n| n > 0).collect();
    let low = held.iter().copied().min().unwrap_or(0);
    let high = held.iter().copied().max().unwrap_or(0);
    let what = if mean { "mean" } else { "total" };
    let text = |n: usize| group_thousands(&n.to_string());
    let said = match low == high {
        true => format!("each bar is the {what} of {} rows", text(low)),
        false => format!("each bar is the {what} of {} to {} rows", text(low), text(high)),
    };
    // Totals over groups this unlike compare the rows more than the values.
    match !mean && !asked && low < high && high >= 2 * low {
        true => format!("{said}: more rows make a longer bar"),
        false => said,
    }
}

/// The note of a mean nobody asked for, over amounts that add up as well.
pub(super) fn with_sum(note: String, column: Option<&Column>, opts: &Options) -> String {
    let adds = opts.combine == Combine::Auto && opts.rows.is_none() && column.is_some_and(|c| !averaged_by_name(c, opts));
    match adds && note.contains(" the mean of ") {
        true => format!("{note}; --sum adds them up"),
        false => note,
    }
}

pub(super) struct Data {
    /// `(name, value)` in the order to draw.
    pub bars: Vec<(String, f64)>,
    pub total: usize,
    pub missing: usize,
    pub too_large: usize,
    pub shared_rows: usize,
    /// The rows each name is made of.
    pub held: HashMap<String, usize>,
    /// Those names show the mean of their rows, not the total.
    pub mean: bool,
    /// They are a ratio of two sums.
    pub ratio: Option<Ratio>,
    /// The rows the bars are made of.
    pub rows: usize,
}

pub(super) fn gather(table: &Table, spec: &BarSpec, cap: usize, opts: &Options) -> Result<Data> {
    let names = &table.columns[spec.name];
    let mut bars: Vec<(String, f64)> = Vec::new();
    let mut rows_of: Vec<usize> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let (mut missing, mut too_large) = (0, 0);
    let values = spec.value.map(|c| table.columns[c].values.as_slice());
    let ratio = pooled_ratio(table, spec.value, opts);
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for row in 0..table.row_count {
        let value = match values.map(|v| &v[row]) {
            None => 1.0,
            Some(cell) => match *cell {
                Value::Num(v) if v.abs() <= HUGE => v,
                Value::Num(_) => {
                    too_large += 1;
                    continue;
                }
                _ => {
                    missing += 1;
                    continue;
                }
            },
        };
        let name = name_of(names, row);
        let i = *index.entry(name.clone()).or_insert_with(|| {
            bars.push((name, 0.0));
            rows_of.push(0);
            bars.len() - 1
        });
        bars[i].1 += value;
        rows_of[i] += 1;
        if let Some((over, under)) = ratio.and_then(|r| r.parts(table, row)) {
            parts.resize(bars.len().max(parts.len()), (0.0, 0.0));
            parts[i].0 += over;
            parts[i].1 += under;
        }
    }
    let ratio = ratio.filter(|_| rows_of.iter().any(|&n| n > 1));
    let mean = (ratio.is_some()
        || spec.value.is_some_and(|c| averaged(&table.columns[c], opts)))
        && rows_of.iter().any(|&n| n > 1);
    // 0.1 and 0.2 come to 0.3, which is not over a target of 0.3.
    for (bar, &n) in bars.iter_mut().zip(&rows_of).filter(|(_, &n)| n > 1) {
        bar.1 = match mean {
            true => derived(tidy(bar.1) / n as f64),
            false => tidy(bar.1),
        };
    }
    if let Some(ratio) = ratio {
        for (i, (bar, &n)) in bars.iter_mut().zip(&rows_of).enumerate() {
            if let Some(v) = parts.get(i).filter(|_| n > 1).and_then(|&p| ratio.of(p)) {
                bar.1 = v;
            }
        }
    }
    if bars.is_empty() {
        let column = &table.columns[spec.value.unwrap_or(spec.name)].name;
        return Err(
            Error::new(format!("column '{column}' has no values to plot"))
                .hint("pick another column with -y"),
        );
    }
    let repeated = rows_of.iter().filter(|&&n| n > 1).count();
    if repeated > 0 && !mean && spec.value.is_some_and(|c| is_ratio(&table.columns[c].name)) {
        let n = group_thousands(&repeated.to_string());
        let names_have = if repeated == 1 { "name has" } else { "names have" };
        return Err(Error::new(format!(
            "a ratio cannot be added up: {n} {names_have} more than one row"
        ))
        .hint(
            "sum the two columns per name first, or draw the ratio over time: \
             trend line FILE -y 'A/B'",
        ));
    }
    let shared_rows = match spec.value {
        Some(_) => rows_of.iter().filter(|&&n| n > 1).sum(),
        None => 0,
    };
    let held = bars.iter().map(|b| b.0.clone()).zip(rows_of.iter().copied()).collect();
    if spec.sort {
        bars.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    let total = bars.len();
    bars.truncate(cap);
    Ok(Data {
        bars,
        total,
        missing,
        too_large,
        shared_rows,
        held,
        mean,
        rows: rows_of.iter().sum(),
        ratio,
    })
}

/// The scale as `(value, cells)`: a length is `v / value * cells`. Also the
/// cells left of zero.
pub(super) fn scale(negative: f64, positive: f64, cells: usize) -> (f64, f64, usize) {
    match (negative > 0.0, positive > 0.0) {
        (false, false) => (1.0, 0.0, 0),
        (false, true) => (positive, cells as f64, 0),
        (true, false) => (negative, cells as f64, cells),
        (true, true) => {
            // Zero sits on a cell edge: take the edge that wastes least.
            let ideal = cells as f64 * (negative / (negative + positive));
            let per_unit = |z: usize| (z as f64 / negative).min((cells - z) as f64 / positive);
            let low = (ideal.floor() as usize).clamp(1, cells - 1);
            let high = (ideal.ceil() as usize).clamp(1, cells - 1);
            let z = if per_unit(high) > per_unit(low) {
                high
            } else {
                low
            };
            if z as f64 / negative <= (cells - z) as f64 / positive {
                (negative, z as f64, z)
            } else {
                (positive, (cells - z) as f64, z)
            }
        }
    }
}

/// Sub-cells for a value: the nearest, and never none for a nonzero value.
fn steps(value: f64, unit: (f64, f64), per_cell: f64) -> usize {
    if value == 0.0 {
        return 0;
    }
    ((value.abs() / unit.0 * unit.1 * per_cell).round() as usize).max(1)
}

/// The most decimals a label is given to keep it from reading as another.
const MOST_EXACT: usize = 6;

/// Value labels that share one scale: the suffix comes from the largest
/// magnitude and every label carries the same number of decimals.
pub(super) fn value_labels(values: &[f64], unit: Option<Unit>) -> Vec<String> {
    value_labels_with(values, unit, &[])
}

/// The decimals `v` was written with, counted in the unit of suffix `j`.
fn written(v: f64, j: usize) -> usize {
    if v == 0.0 {
        return 0;
    }
    let text = v.abs().to_string();
    match text.split_once('.') {
        Some((_, decimals)) => decimals.len() + 3 * j,
        None => (3 * j).saturating_sub(text.len() - text.trim_end_matches('0').len()),
    }
}

/// [`value_labels`] beside the targets the values are held against. Where
/// rounding would give two different values one label, or move a value onto or
/// across a target, every label has the decimals the values were written with.
fn value_labels_with(values: &[f64], unit: Option<Unit>, targets: &[f64]) -> Vec<String> {
    // The dust of a sum or a difference is not something that was written, and
    // it makes no two values different.
    let clean: Vec<f64> = values.iter().map(|&v| tidy(v)).collect();
    const SUFFIXES: [&str; 5] = ["", "k", "M", "B", "T"];
    let most = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let signed = |v: f64, digits: String| {
        let text = unit.map_or(digits.clone(), |u| u.apply(&digits));
        // A value that rounds to nothing has no sign.
        if v < 0.0 && digits.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
            format!("−{text}")
        } else {
            text
        }
    };
    // Past these no shared fixed-point scale stays readable.
    if most != 0.0 && !(1e-4..1e15).contains(&most) {
        return values
            .iter()
            .map(|&v| signed(v, format!("{:.2e}", v.abs()).replace('-', "−")))
            .collect();
    }
    let exponent = |v: f64| {
        if v == 0.0 {
            0
        } else {
            v.log10().floor() as i32
        }
    };
    let mut j = if most < 10_000.0 {
        0
    } else {
        ((exponent(most) / 3) as usize).min(4)
    };
    let (divisor, mut decimals, floor) = loop {
        let divisor = 10f64.powi(3 * j as i32);
        let top = most / divisor;
        // Four significant digits, at most two decimals beside a suffix.
        let mut decimals = (3 - exponent(top)).max(0) as usize;
        let mut floor = 0;
        if j > 0 {
            decimals = decimals.min(2);
            floor = (2 - exponent(top)).max(0) as usize;
            let rounded: f64 = format!("{top:.decimals$}").parse().unwrap_or(top);
            if rounded >= 1000.0 && j < 4 {
                j += 1;
                continue;
            }
        }
        break (divisor, decimals, floor);
    };
    let money = matches!(unit, Some(Unit::Prefix(_)));
    // Money has two decimals under a thousand and three figures above; what
    // is not nothing never reads as nothing.
    let nothing = |v: f64| v != 0.0 && format!("{:.2}", v.abs()) == "0.00";
    let cut = money && !(j == 0 && values.iter().any(|&v| nothing(v)));
    let mut floor = floor;
    if cut {
        decimals = match j {
            0 => decimals.min(2),
            _ => (2 - exponent(most / divisor)).max(0) as usize,
        };
        floor = floor.min(decimals);
    }
    let digits = |v: f64, decimals: usize| crate::num::fixed(v.abs() / divisor, decimals);
    // Drop decimals that are zero on every label.
    while decimals > floor && values.iter().all(|&v| digits(v, decimals).ends_with('0')) {
        decimals -= 1;
    }
    if cut && j == 0 && decimals == 1 {
        decimals = 2;
    }
    let print = |decimals: usize| -> Vec<String> {
        values
            .iter()
            .map(|&v| {
                if v == 0.0 {
                    return signed(v, "0".to_string());
                }
                let mut s = group_thousands(&digits(v, decimals));
                s.push_str(SUFFIXES[j]);
                signed(v, s)
            })
            .collect()
    };
    let labels = print(decimals);
    let mut said: HashMap<&str, f64> = HashMap::new();
    let shared = labels
        .iter()
        .zip(&clean)
        .any(|(label, &v)| *said.entry(label.as_str()).or_insert(v) != v);
    let moved = clean.iter().any(|&v| {
        let read = digits(v, decimals).parse::<f64>().unwrap_or(0.0).copysign(v);
        targets.iter().any(|&t| {
            let t = tidy(t);
            read.partial_cmp(&(t / divisor)) != v.partial_cmp(&t)
        })
    });
    // Money is written so even where two then read alike.
    if !(shared && !cut || moved) {
        return labels;
    }
    let exact = clean.iter().map(|&v| written(v, j)).max().unwrap_or(0);
    // Thousands with more than two decimals are read worse than the number.
    let whole = clean.iter().map(|&v| written(v, 0)).max().unwrap_or(0);
    if j == 1 && exact > 2 && whole <= 2 {
        return values
            .iter()
            .map(|&v| signed(v, group_thousands(&format!("{:.whole$}", v.abs()))))
            .collect();
    }
    print(exact.min(MOST_EXACT).max(decimals))
}

/// Values of five digits and more are written whole below this, where no two
/// then read alike.
pub(super) const WHOLE: f64 = 1e5;

/// [`value_labels_with`], but `18,420` rather than `18.42k` for values whose
/// largest is from ten thousand up to `under`.
pub(super) fn bar_labels(
    values: &[f64],
    unit: Option<Unit>,
    targets: &[f64],
    under: f64,
) -> Vec<String> {
    let most = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if (10_000.0..under).contains(&most) {
        let whole = |v: f64| format!("{:.0}", tidy(v.abs())).parse::<f64>().unwrap_or(0.0).copysign(v);
        let labels: Vec<String> = values
            .iter()
            .map(|&v| column::exact(whole(v) + 0.0, unit, None))
            .collect();
        let mut said: HashMap<&str, f64> = HashMap::new();
        let alike = labels.iter().zip(values).any(|(label, &v)| {
            *said.entry(label.as_str()).or_insert(tidy(v)) != tidy(v)
        });
        let lost = values.iter().any(|&v| v != 0.0 && whole(v) == 0.0);
        let moved = values.iter().any(|&v| {
            targets.iter().any(|&t| whole(v).partial_cmp(&tidy(t)) != tidy(v).partial_cmp(&tidy(t)))
        });
        // Money is written whole even where two then read alike.
        let money = matches!(unit, Some(Unit::Prefix(_)));
        if !(lost || moved || alike && !money) {
            return labels;
        }
        // Else in full, where that is short: a suffix would tell them apart
        // only with a row of decimals.
        let full: Vec<String> =
            values.iter().map(|&v| column::exact(tidy(v), unit, None)).collect();
        // Short, and every value as it is: none rounded across a target.
        let kept = |(label, &v): (&String, &f64)| {
            let short = label.split_once('.').is_none_or(|(_, d)| {
                d.chars().take_while(char::is_ascii_digit).count() <= 2
            });
            let digits: String = label.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
            short && digits.parse() == Ok(tidy(v).abs())
        };
        if full.iter().zip(values).all(kept) {
            return full;
        }
    }
    value_labels_with(values, unit, targets)
}

/// A ratio said per thousand or million of what it is per.
struct PerMany {
    times: f64,
    unit: String,
    decimals: usize,
}

impl PerMany {
    fn label(&self, v: f64) -> String {
        let text = group_thousands(&format!("{:.*}", self.decimals, v.abs()));
        format!("{}{text}", if v < 0.0 { "−" } else { "" })
    }
}

/// `request` after a count of a thousand: `requests`. Only a plain word of
/// four letters or more that takes an `s`; anything else stays as written.
fn several(word: &str) -> String {
    let plain = word.len() >= 4 && word.bytes().all(|b| b.is_ascii_lowercase());
    match plain && !word.ends_with(['s', 'x', 'h', 'y']) {
        true => format!("{word}s"),
        false => word.to_string(),
    }
}

/// The scale for a unit of the form `thing per other` whose largest value is
/// under 0.1: the power of 1,000 that brings it to at least 1.
fn scaled_per(unit: &str, most: f64) -> Option<PerMany> {
    let (thing, other) = unit.split_once(" per ")?;
    let other = other.trim();
    if !(most > 0.0 && most < 0.1) || other.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (times, many) = [(1e3, "1,000"), (1e6, "1,000,000")]
        .into_iter()
        .find(|s| most * s.0 >= 1.0)?;
    let other = match other.chars().next() {
        Some(sign @ ('$' | '€' | '£' | '¥')) => {
            format!("{sign}{many}{}", &other[sign.len_utf8()..])
        }
        _ => format!("{many} {}", several(other)),
    };
    // Three digits of the largest.
    let decimals = (2 - (most * times).log10().floor() as i32).max(0) as usize;
    Some(PerMany {
        times,
        unit: format!("{} per {other}", thing.trim()),
        decimals,
    })
}

/// A label of an amount drawn by its size, with its sign.
fn with_sign(label: String, negative: bool) -> String {
    match negative && !label.is_empty() && label != "0" {
        true => format!("−{label}"),
        false => label,
    }
}

/// The sentence on amounts that are all negative and ranked by size. The rows
/// hold the sizes.
fn sizes_said(
    rows: &[(&str, f64)],
    share: bool,
    held: Option<(usize, f64)>,
    show: &dyn Fn(f64) -> String,
) -> String {
    let show = |v: f64| with_sign(show(v), true);
    let total: f64 = rows.iter().map(|r| r.1).sum();
    let part = |v: f64| words::percent(v / total * 100.0);
    let (top, most) = summary::holders(rows, true);
    let is = if top.len() > 1 { "are" } else { "is" };
    let mut said = format!(
        "{} {is} largest at {}",
        summary::sharers(&top, rows.len()),
        show(most)
    );
    if share && total > 0.0 {
        let each = if top.len() > 1 { " each" } else { "" };
        said.push_str(&format!(", {}{each} of the total", part(most)));
    }
    let rest: Vec<(&str, f64)> = rows.iter().copied().filter(|r| r.1 < most).collect();
    if !rest.is_empty() {
        let (next, v) = summary::holders(&rest, true);
        let verb = if next.len() > 1 { "are" } else { "is" };
        said.push_str(&format!("; {} {verb} next at {}", summary::sharers(&next, rows.len()), show(v)));
    }
    if rows.len() > 3 && total > 0.0 {
        let mut sizes: Vec<f64> = rows.iter().map(|r| r.1).collect();
        sizes.sort_by(|a, b| b.total_cmp(a));
        said.push_str(&format!("; the top 3 hold {} of the total", part(sizes[..3].iter().sum())));
    }
    if let Some((shown, held)) = held {
        said.push_str(&format!("; the {shown} shown hold {} of the total", words::percent(held)));
    }
    said
}

/// One bar from the zero column, and its value past the end: eighths of a cell
/// rightward and halves leftward. `line` is the column of a target; a bar over
/// it is drawn past it and any other ends before it, however close they are.
pub(super) fn paint(
    canvas: &mut Canvas,
    row: usize,
    v: f64,
    label: &str,
    per: (f64, f64),
    zero: usize,
    line: Option<(f64, usize)>,
) {
    if v < 0.0 {
        let halves = steps(v, per, 2.0);
        let cells = halves.div_ceil(2);
        let start = zero.saturating_sub(cells);
        for k in 0..cells {
            // The far end is the first cell.
            let ch = if k == 0 && halves % 2 == 1 { '▐' } else { '█' };
            canvas.put(start + k, row, ch, Role::Mark, Some(1));
        }
        let at = start.saturating_sub(1 + str_width(label));
        canvas.text(at, row, label, TEXT, None);
        return;
    }
    let eighths = beside(steps(v, per, 8.0), v, line.map(|(t, at)| (t, at - zero)));
    let cells = eighths.div_ceil(8);
    for k in 0..cells {
        canvas.put(zero + k, row, across(eighths - 8 * k), Role::Mark, Some(0));
    }
    // The value never covers the line.
    let mut at = zero + cells + 1;
    if let Some((_, line)) = line {
        if (at..at + str_width(label)).contains(&line) {
            at = line + 2;
        }
    }
    canvas.text(at, row, label, TEXT, None);
}

/// Whether bars from zero over `cells` would all look alike beside the target,
/// though they are not all on it: then their distances from it are drawn.
fn alike(values: &[f64], target: f64, cells: usize) -> bool {
    if values.len() < 2 || target <= 0.0 || values.iter().any(|&v| v <= 0.0) {
        return false;
    }
    let low = values.iter().fold(target, |m, &v| m.min(v));
    let high = values.iter().fold(target, |m, &v| m.max(v));
    (high - low) / high * (cells as f64) < ALIKE && values.iter().any(|&v| tidy(v) != tidy(target))
}

/// The eighths of a bar beside a target tick in cell `at`: past it when the
/// value is over the target, else up to it at most.
pub(super) fn beside(eighths: usize, v: f64, target: Option<(f64, usize)>) -> usize {
    match target {
        Some((t, at)) if v > t => eighths.max((at + 1) * 8 + 1),
        Some((_, at)) => eighths.min(at * 8),
        None => eighths,
    }
}

/// The latest of the periods the names of `column` are, when now is in it: a
/// row that is in it. Times are periods of the grain they are written with,
/// text may name days, months or years.
pub(super) fn open_row(column: &Column, zone: &Zone) -> Option<usize> {
    let naive = !column
        .values
        .iter()
        .any(|v| matches!(v, Value::Time { naive: false, .. }));
    let zone = if naive { &Zone::Utc } else { zone };
    let now = zone.wall_ms(now_ms());
    let times: Vec<(i64, usize)> = column
        .values
        .iter()
        .enumerate()
        .filter_map(|(row, v)| match v {
            Value::Time { ms, .. } => Some((*ms, row)),
            _ => None,
        })
        .collect();
    if times.is_empty() {
        if !column.values.iter().all(|v| matches!(v, Value::Text(_) | Value::Null)) {
            return None;
        }
        let rows: Vec<usize> = (0..column.values.len())
            .filter(|&r| column.values[r] != Value::Null)
            .collect();
        let names: Vec<String> = rows.iter().map(|&r| name_of(column, r)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        return order::unfinished(&names, now.div_euclid(86_400_000)).map(|i| rows[i]);
    }
    let &(last, row) = times.iter().max()?;
    let grain = Grain::of(times.iter().map(|t| t.0), zone);
    let wall = zone.wall_ms(last);
    let same = |per: Per| per.index(wall) == per.index(now);
    let open = match grain {
        _ if column.written() == Written::Quarter => same(Per::Quarter),
        _ if column.written() == Written::Week => same(Per::Week),
        Grain::Year => same(Per::Year),
        Grain::Month => same(Per::Month),
        Grain::Day => same(Per::Day),
        Grain::Hour => wall.div_euclid(3_600_000) == now.div_euclid(3_600_000),
        Grain::Minute => wall.div_euclid(60_000) == now.div_euclid(60_000),
        Grain::Fine => false,
    };
    open.then_some(row)
}

/// Rows counted per period, as the bars to draw.
struct Counted {
    /// Under each column, what that leaves out, the name in full, the count.
    slots: Vec<(String, Option<String>, String, f64)>,
    /// The year every name leaves unsaid.
    shared: Option<String>,
    per: Per,
    /// The rows of each period.
    members: Vec<Vec<usize>>,
    /// The times as the clock shows them.
    walls: Vec<i64>,
    /// Rows that have no time.
    without: usize,
    first: DateTime,
    last: DateTime,
}

/// The most bars a chart without `--per` chooses a period for, and the fewest
/// rows a bar should average.
const CHOSEN: i64 = 40;
/// Periods that each hold this many rows do not have one with none by chance.
const MANY: f64 = 10.0;
const FILLED: usize = 2;
/// The most periods that are drawn at all.
const MOST_PERIODS: i64 = 2000;

/// The finest period that gives at most 40 bars and two rows to a bar. Where
/// the rows are too few for that at any, the coarsest that still gives two
/// bars.
fn choose(walls: &[i64], first: i64, last: i64) -> Per {
    let bars = |p: Per| p.index(last) - p.index(first) + 1;
    let fits = |p: &Per| bars(*p) <= CHOSEN;
    let filled = |p: &Per| walls.len() >= FILLED * bars(*p) as usize;
    Per::ALL
        .into_iter()
        .find(|p| fits(p) && filled(p))
        .or_else(|| Per::ALL.into_iter().rev().find(|p| fits(p) && bars(*p) > 1))
        .unwrap_or(if bars(Per::Day) == 1 { Per::Day } else { Per::Year })
}

fn count_periods(table: &Table, time: usize, per: Option<Per>, zone: &Zone) -> Result<Counted> {
    let column = &table.columns[time];
    // Naive times are counted as written; zoned ones in --tz.
    let naive = |v: &Value| matches!(v, Value::Time { naive: true, .. });
    let zone = if column.values.iter().any(naive) { &Zone::Utc } else { zone };
    let walls: Vec<i64> = column
        .values
        .iter()
        .filter_map(|v| match v {
            Value::Time { ms, .. } => Some(zone.wall_ms(*ms)),
            _ => None,
        })
        .collect();
    let (Some(&min), Some(&max)) = (walls.iter().min(), walls.iter().max()) else {
        return Err(Error::new(format!("column '{}' has no times", column.name))
            .hint("pass a column of times with -x"));
    };
    let per = per.unwrap_or_else(|| match column.written() {
        Written::Quarter => Per::Quarter,
        Written::Week => Per::Week,
        Written::Date => choose(&walls, min, max),
    });
    let from = per.index(min);
    let n = per.index(max) - from + 1;
    if n > MOST_PERIODS {
        return Err(Error::new(format!(
            "--per {}: {n} bars are more than can be drawn",
            per.name()
        ))
        .hint("pick a longer period: --per week, month, quarter, year or decade"));
    }
    let mut members = vec![Vec::new(); n as usize];
    for (row, v) in column.values.iter().enumerate() {
        if let Value::Time { ms, .. } = v {
            members[(per.index(zone.wall_ms(*ms)) - from) as usize].push(row);
        }
    }
    let (first, last) = (DateTime::from_ms(min), DateTime::from_ms(max));
    let one_year = per.start(from).year == per.start(from + n - 1).year;
    let slots = members
        .iter()
        .map(Vec::len)
        .enumerate()
        .map(|(i, c)| {
            let d = per.start(from + i as i64);
            let year = d.year.to_string();
            let month = month_year(&d);
            let month = month.split(' ').next().unwrap_or_default().to_string();
            let with_year = |s: String, sep: &str| {
                if one_year {
                    s
                } else {
                    format!("{s}{sep}{year}")
                }
            };
            let (short, group, full) = match per {
                Per::Day | Per::Week => (
                    d.day.to_string(),
                    Some(with_year(month, " ")),
                    with_year(month_day(&d), ", "),
                ),
                Per::Month => (
                    month.clone(),
                    (!one_year).then(|| year.clone()),
                    with_year(month, " "),
                ),
                Per::Quarter => {
                    let quarter = format!("Q{}", (d.month - 1) / 3 + 1);
                    let full = with_year(quarter.clone(), " ");
                    (quarter, (!one_year).then(|| year.clone()), full)
                }
                Per::Year => (year.clone(), None, year.clone()),
                Per::Decade => (format!("{year}s"), None, format!("{year}s")),
            };
            (short, group, full, c as f64)
        })
        .collect();
    Ok(Counted {
        slots,
        shared: (one_year && !matches!(per, Per::Year | Per::Decade))
            .then(|| per.start(from).year.to_string()),
        per,
        without: table.row_count - walls.len(),
        members,
        walls,
        first,
        last,
    })
}

/// A `--mark DATE=LABEL` among bars over periods: a rule where the date
/// falls.
#[derive(Debug, Clone)]
pub(super) struct PeriodMark {
    /// The period that holds the date.
    at: usize,
    /// The date is not that period's first day, so it is on neither side.
    split: bool,
    /// `Oct 5`, with the year where the periods span several.
    date: String,
    label: Option<String>,
}

impl PeriodMark {
    fn text(&self) -> String {
        self.label.clone().unwrap_or_else(|| self.date.clone())
    }

    /// `Oct 5 (later bell)`.
    fn named(&self) -> String {
        match &self.label {
            Some(label) => format!("{} ({label})", self.date),
            None => self.date.clone(),
        }
    }

    /// The periods that stand before the date and from it on, among `whole`.
    fn sides(&self, whole: &[bool]) -> (Vec<usize>, Vec<usize>) {
        let held = |range: std::ops::Range<usize>| range.filter(|&i| whole[i]).collect::<Vec<_>>();
        let from = self.at + usize::from(self.split);
        (held(0..self.at), held(from..whole.len()))
    }
}

fn period_mark(specs: &[String], counted: &Counted) -> Result<Option<PeriodMark>> {
    let specs: Vec<&String> = specs.iter().filter(|s| *s != "none").collect();
    let spec = match specs[..] {
        [] => return Ok(None),
        [spec] => spec,
        _ => {
            return Err(Error::new("--mark may be given once on bars")
                .hint("pick the one date the bars should mark, as --mark '2026-10-05=label'"));
        }
    };
    let (head, label) = match spec.split_once('=') {
        // The bars show which is highest; a date is not called the peak unproved.
        Some((head, label)) if super::annotate::claims_extreme(label).is_some() => (head.trim(), None),
        Some((head, label)) => (head.trim(), Some(label.replace(char::is_control, " "))),
        None => (spec.trim(), None),
    };
    if let Some((a, b)) = slash_fields(head) {
        if a != b && a <= 12 && b <= 12 {
            return Err(Error::new(format!("--mark {head} could be month/day or day/month"))
                .hint("write the date as 2026-01-02"));
        }
    }
    let time = parse_time(head, false).ok_or_else(|| {
        Error::new(format!("--mark {head} is not a date"))
            .hint("on bars over periods: --mark '2026-10-05=label'")
    })?;
    let per = counted.per;
    let wall = time.ms;
    let at = per.index(wall) - per.index(counted.first.to_ms());
    if at < 0 || at >= counted.slots.len() as i64 {
        let from = DateTime::from_ms(per.start(per.index(counted.first.to_ms())).to_ms());
        return Err(Error::new(format!(
            "--mark {head} is outside the periods drawn ({} to {})",
            full_date(&from),
            full_date(&counted.last)
        ))
        .hint("mark a date among the periods drawn, as --mark '2026-10-05=label'"));
    }
    let day = DateTime::from_ms(wall);
    let date = match counted.first.year == counted.last.year {
        true => month_day(&day),
        false => format!("{}, {}", month_day(&day), day.year),
    };
    Ok(Some(PeriodMark {
        at: at as usize,
        split: per.start(per.index(wall)).to_ms() != wall,
        date,
        label,
    }))
}

/// A mean to one decimal: `155.3`.
fn one_decimal(v: f64) -> String {
    let text = format!("{:.1}", (v * 10.0).round() / 10.0);
    group_thousands(text.strip_suffix(".0").unwrap_or(&text))
}

/// `37% fewer`, with whether that is the better way.
fn against(before: f64, from: f64, alike: bool, (more, less): (&str, &str), better: Option<Better>) -> String {
    if alike {
        return "about the same".to_string();
    }
    let word = if from > before { more } else { less };
    let how = match before > 0.0 && from >= 0.0 {
        true => format!("{} {word}", words::percent((from - before).abs() / before * 100.0)),
        false => word.to_string(),
    };
    match better {
        Some(b) if (b == Better::Higher) == (from > before) => format!("{how}: better"),
        Some(_) => format!("{how}: worse"),
        None => how,
    }
}

/// [`against`] for two percents: how many points apart.
fn points_between(before: f64, from: f64, alike: bool, better: Option<Better>) -> String {
    if alike {
        return "about the same".to_string();
    }
    let word = if from > before { "higher" } else { "lower" };
    let apart = (from - before).abs();
    let points = format!("{apart:.1}");
    let how = match points.as_str() {
        "0.0" => format!("less than 0.1 points {word}"),
        "1.0" => format!("1 point {word}"),
        _ => format!("{} points {word}", points.trim_end_matches(".0")),
    };
    match better {
        Some(b) if (b == Better::Higher) == (from > before) => format!("{how}: better"),
        Some(_) => format!("{how}: worse"),
        None => how,
    }
}

/// What a mark's two sides are called: `before Oct 5 (later bell)` and `from
/// then on`.
fn sides_said(mark: &PeriodMark, per: Per, before: &str, from: &str) -> String {
    let name = per.name();
    match mark.split {
        false => format!("{before} before {}, {from} from then on", mark.named()),
        true => format!("{before} before the {name} of {}, {from} after it", mark.named()),
    }
}

/// The mean count of the whole periods before the mark against from it on.
fn mark_said(
    rows: &[(&str, f64)],
    whole: &[bool],
    per: Per,
    mark: &PeriodMark,
    what: &str,
    better: Option<Better>,
) -> String {
    let (before, from) = mark.sides(whole);
    let name = per.name();
    if before.is_empty() || from.is_empty() {
        let side = if before.is_empty() { "before" } else { "after" };
        return format!("no whole {name} {side} {}", mark.named());
    }
    let mean = |of: &[usize]| of.iter().map(|&i| rows[i].1).sum::<f64>() / of.len() as f64;
    let (b, f) = (mean(&before), mean(&from));
    let how = against(b, f, one_decimal(b) == one_decimal(f), ("more", "fewer"), better);
    let said = sides_said(mark, per, &format!("{} {what} a {name}", one_decimal(b)), &one_decimal(f));
    let held = match mark.split {
        true => format!("; the {name} with the mark had {}", one_decimal(rows[mark.at].1)),
        false => String::new(),
    };
    format!("{said}: {how}{held}")
}

/// One bar for each period from the first row to the last, with how many rows
/// are in it: upright where every count fits over its column, else as rows.
pub fn periods(
    table: &Table,
    time: usize,
    per: Option<Per>,
    ask: (bool, Option<f64>),
    opts: &Options,
) -> Result<Frame> {
    let (share, target) = ask;
    let counted = count_periods(table, time, per, &opts.zone)?;
    let per = counted.per;
    let mut notes = Vec::new();
    let last = &counted.last;
    // The last period counted may be before the one that now is in.
    let zone = &opts.zone;
    let naive = table.columns[time]
        .values
        .iter()
        .any(|v| matches!(v, Value::Time { naive: true, .. }));
    let now = if naive { now_ms() } else { zone.wall_ms(now_ms()) };
    let not_over = per.index(last.to_ms()) == per.index(now);
    let (first_full, last_full) = filled(&counted.walls, per);
    let ends = short_ends(&counted, (first_full, last_full), not_over);
    if per == Per::Week {
        notes.push("weeks from Monday".to_string());
    }
    notes.extend(ends);
    if counted.without > 0 {
        let what = plural(counted.without, "row", "rows");
        notes.push(format!("{what} with no time skipped"));
    }
    notes.extend(table.notes.iter().cloned());

    let n = counted.slots.len();
    let column = |name: &str, kind, values| Column {
        name: name.to_string(),
        kind,
        values,
        unit: None,
    };
    let bars = Table {
        columns: vec![
            column(
                per.name(),
                Kind::Text,
                counted.slots.iter().map(|s| Value::Text(s.2.clone())).collect(),
            ),
            column("rows", Kind::Number, counted.slots.iter().map(|s| Value::Num(s.3)).collect()),
        ],
        row_count: n,
        source_name: table.source_name.clone(),
        notes,
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    let rows: Vec<(&str, f64)> = counted.slots.iter().map(|s| (s.2.as_str(), s.3)).collect();
    let open = not_over.then(|| rows[n - 1].0);
    let whole: Vec<bool> = (0..n)
        .map(|i| (i > 0 || first_full) && (i + 1 < n || (last_full && !not_over)))
        .collect();
    let unranked: Vec<String> =
        rows.iter().zip(&whole).filter(|r| !*r.1).map(|r| r.0 .0.to_string()).collect();
    let mut said = summary::periods(&rows, per.name(), &whole, &|name| when(name, per));
    if opts.asked() {
        said = asked_periods(said, &rows, &whole, per, opts);
    }
    // Rows are what the unit says they are.
    let unit = opts.unit.as_deref().filter(|u| !u.is_empty() && Unit::from_symbol(u).is_none());
    let named = |text: String| match unit {
        Some(unit) => {
            let one = unit.strip_suffix('s').unwrap_or(unit);
            text.replace("(1 row)", &format!("(1 {one})"))
                .replace(" 1 row ", &format!(" 1 {one} "))
                .replace("rows", unit)
        }
        None => text,
    };
    let mark = period_mark(&opts.annotations, &counted)?;
    // A period without any row among periods of many is no count of none: it
    // is left out of every figure.
    let full_ones = rows.iter().zip(&whole).filter(|r| *r.1 && r.0 .1 > 0.0);
    let many = full_ones.clone().count() > 1 && full_ones.clone().all(|r| r.0 .1 >= MANY);
    let empty: Vec<usize> = (1..n.saturating_sub(1)).filter(|&i| many && rows[i].1 == 0.0).collect();
    let whole: Vec<bool> = (0..n).map(|i| whole[i] && !empty.contains(&i)).collect();
    if !empty.is_empty() {
        let kept = |i: &usize| !empty.contains(i);
        let held: Vec<(&str, f64)> = (0..n).filter(kept).map(|i| rows[i]).collect();
        let full: Vec<bool> = (0..n).filter(kept).map(|i| whole[i]).collect();
        said = summary::periods(&held, per.name(), &full, &|name| when(name, per));
        if opts.asked() {
            said = asked_periods(said, &held, &full, per, opts);
        }
        // The periods there are, those left out too.
        let among = |k: usize| format!(" in {} {}s", group_thousands(&k.to_string()), per.name());
        said = said.replacen(&among(held.len()), &among(n), 1);
    }
    // The periods that are lit: those the sentence's later side is of.
    let mut lit: Option<Vec<String>> = None;
    let change = match &mark {
        Some(mark) => {
            let (before, from) = mark.sides(&whole);
            if !before.is_empty() && !from.is_empty() {
                lit = Some(from.iter().map(|&i| rows[i].0.to_string()).collect());
            }
            Some(mark_said(&rows, &whole, per, mark, unit.unwrap_or("rows"), opts.better))
        }
        None => halves_said(&rows, &whole, per, unit.unwrap_or("rows")).inspect(|_| {
            // Those without rows are not among the whole ones.
            let full: Vec<usize> = (0..n).filter(|&i| whole[i]).collect();
            let later = &full[full.len() - full.len() / 2..];
            lit = Some(later.iter().map(|&i| rows[i].0.to_string()).collect());
        }),
    };
    if let Some(change) = change {
        // The most, or the end asked about, follows the change.
        let mut clauses = said.split("; ");
        let total = clauses.next().unwrap_or_default();
        let total = total.split_once(", ").map_or(total, |t| t.0);
        said = [Some(change.as_str()), clauses.next(), Some(total)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("; ");
    }
    let sentence = summary::not_over(named(said), open);
    let mut bars = bars;
    bars.notes = bars.notes.into_iter().map(named).collect();
    // The rows themselves, not what the unit calls them.
    if !empty.is_empty() {
        let names: Vec<&str> = empty.iter().map(|&i| rows[i].0).collect();
        let (the, of) = match per {
            Per::Week if names.len() == 1 => ("the week of ", names[0].to_string()),
            Per::Week => ("the weeks of ", names.join(" and ")),
            _ => ("", names.join(" and ")),
        };
        bars.notes.push(match names.len() {
            1 => format!("{the}{of} has no rows and is left out"),
            2 | 3 => format!("{the}{of} have no rows and are left out"),
            k => format!("{k} {}s have no rows and are left out", per.name()),
        });
    }
    let mut told_whole = Vec::new();
    let full: Vec<f64> = rows.iter().zip(&whole).filter(|r| *r.1).map(|r| r.0 .1).collect();
    if opts.stats && !full.is_empty() && full.len() < n {
        let k = full.len();
        let mean = full.iter().map(|v| v / k as f64).sum::<f64>();
        let mean = full_grouped(derived(mean));
        told_whole.push(format!("whole {}s: n={k} mean={mean}", per.name()));
    }
    let slots: Vec<column::CountedSlot> = counted
        .slots
        .iter()
        .enumerate()
        .map(|(i, s)| (s.0.clone(), s.1.clone(), s.2.clone(), (!empty.contains(&i)).then_some(s.3)))
        .collect();
    let mut opts = opts.clone();
    opts.title.get_or_insert_with(|| format!("{} per {}", unit.unwrap_or("rows"), per.name()));
    // The unit names the rows; no value carries it.
    let opts = Options {
        unit: opts.unit.take().filter(|u| Unit::from_symbol(u).is_some()),
        ..opts
    };
    let mut opts = opts;

    let plain = !share && target.is_none() && opts.top.is_none();
    if plain {
        let names: Vec<String> = rows.iter().map(|r| r.0.to_string()).collect();
        let values: Vec<f64> = rows.iter().map(|r| r.1).collect();
        let mut lines = told_whole.clone();
        if opts.stats {
            lines.extend(stats("rows", &names, &values, open, (n, true)));
        }
        let upright = column::Counted {
            slots: &slots,
            head: Vec::new(),
            shared: counted.shared.clone(),
            summary: &sentence,
            unranked: &unranked,
            stats: lines,
            lit: lit.as_deref(),
            signed: false,
            rule: mark.as_ref().map(|m| (m.at, m.split, m.text())),
        };
        let spec = ColumnSpec { name: 0, value: Some(1) };
        if let Some(frame) = column::render_counted(&bars, &spec, &upright, &opts) {
            return Ok(frame);
        }
    }
    // Every period is shown, however many there are.
    if opts.height.is_none() {
        opts.top.get_or_insert(n);
    }
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Given,
        share,
        target,
    };
    let told = Told {
        summary: &sentence,
        shared: counted.shared.clone(),
        open,
        unranked: unranked.clone(),
        values: None,
        empty: empty.iter().map(|&i| rows[i].0.to_string()).collect(),
        lit: lit.clone(),
        rule: mark.as_ref().map(|m| (m.at, format!("{} · {}", m.date, m.text()))),
    };
    let mut frame = render_told(&bars, &ask, &opts, Some(&told))?.0;
    frame.meta.stats.splice(0..0, told_whole);
    Ok(frame)
}

/// The counts of the later half of the whole periods against the half before,
/// a period: what says whether there are more than there used to be. `None`
/// with fewer than four.
fn halves_said(rows: &[(&str, f64)], whole: &[bool], per: Per, what: &str) -> Option<String> {
    let full: Vec<f64> = rows.iter().zip(whole).filter(|r| *r.1).map(|r| r.0 .1).collect();
    let later = full.len() / 2;
    if later < 2 {
        return None;
    }
    let (before, recent) = full.split_at(full.len() - later);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (b, r) = (mean(before), mean(recent));
    let written = |v: f64| {
        let text = format!("{:.1}", (v * 10.0).round() / 10.0);
        group_thousands(text.strip_suffix(".0").unwrap_or(&text))
    };
    let how = match () {
        () if written(r) == written(b) => "about the same".to_string(),
        () if b == 0.0 => "more".to_string(),
        () => {
            let part = words::percent((r - b).abs() / b * 100.0);
            format!("{part} {}", if r > b { "more" } else { "fewer" })
        }
    };
    let name = per.name();
    Some(format!(
        "{} {what} a {name} over the last {later} whole {name}s, {} over the {} before: {how}",
        written(r),
        written(b),
        before.len()
    ))
}

/// The counts per period with the clause the question asks for in place of
/// the most and the fewest: the total and the mean, then that end.
fn asked_periods(
    said: String,
    rows: &[(&str, f64)],
    whole: &[bool],
    per: Per,
    opts: &Options,
) -> String {
    let Some((total, _)) = said.split_once("; ") else {
        return said;
    };
    let lead = opts.leading();
    // A period cut short has few rows for that alone.
    let ranked: Vec<(&str, f64)> = rows
        .iter()
        .zip(whole)
        .filter(|r| lead == End::Highest || *r.1)
        .map(|r| *r.0)
        .collect();
    let (at, v) = summary::holders(&ranked, lead == End::Highest);
    if at.is_empty() {
        return total.to_string();
    }
    let word = match (opts.better, lead) {
        (None, End::Highest) => "most",
        (None, End::Lowest) => "least",
        _ => words::end_word(lead, opts.better),
    };
    let v = group_thousands(&format!("{v:.0}"));
    let which = match at[..] {
        [name] => when(name, per),
        _ if at.len() <= summary::NAMED => {
            let (last, others) = at.split_last().map(|(l, o)| (*l, o.join(", "))).unwrap_or_default();
            when(&format!("{others} and {last}"), per)
        }
        _ => format!("in {} {}s", at.len(), per.name()),
    };
    // What was asked for comes first.
    format!("{word} {v} {which}; {total}")
}

/// What is said of a first or a last period that the rows do not fill: how
/// much of it they hold. Nothing where both are whole.
fn short_ends(counted: &Counted, (first_full, last_full): (bool, bool), not_over: bool) -> Option<String> {
    let per = counted.per;
    let n = counted.slots.len();
    let (from, to) = (counted.first.to_ms(), counted.last.to_ms());
    let grain = Grain::of(counted.walls.iter().copied(), &Zone::Utc);
    let many = |k: i64, what: &str| {
        let s = if k == 1 { "" } else { "s" };
        format!("{} {what}{s}", group_thousands(&k.to_string()))
    };
    // What of a period lies between two of its times, both included.
    let held = |a: i64, b: i64| {
        let (x, y) = (DateTime::from_ms(a), DateTime::from_ms(b));
        match grain {
            Grain::Year => many(y.year - x.year + 1, "year"),
            Grain::Month => {
                let month = |d: &DateTime| d.year * 12 + i64::from(d.month);
                many(month(&y) - month(&x) + 1, "month")
            }
            _ => many(b.div_euclid(DAY) - a.div_euclid(DAY) + 1, "day"),
        }
    };
    let rows = |i: usize| many(counted.slots[i].3 as i64, "row");
    let clock = |ms: i64| {
        let d = DateTime::from_ms(ms);
        format!("{:02}:{:02}", d.hour, d.minute)
    };
    let name = per.name();
    let end = per.start(per.index(from) + 1).to_ms() - 1;
    let start = per.start(per.index(to)).to_ms();
    let mut said = Vec::new();
    if n == 1 {
        if !(first_full && last_full) {
            said.push(match per {
                Per::Day => format!("the day's rows run from {} to {}", clock(from), clock(to)),
                _ => format!("the {name} holds {} ({})", held(from, to), rows(0)),
            });
        }
    } else {
        if !first_full {
            said.push(match per {
                Per::Day => format!("the first day's rows start at {} ({})", clock(from), rows(0)),
                _ => format!("the first {name} holds {} ({})", held(from, end), rows(0)),
            });
        }
        if !last_full {
            said.push(match per {
                Per::Day => format!("the last day's rows end at {} ({})", clock(to), rows(n - 1)),
                _ => format!("the last {name} holds {} ({})", held(start, to), rows(n - 1)),
            });
        } else if not_over {
            said.push(format!("the last {name} is not over ({})", rows(n - 1)));
        }
    }
    (!said.is_empty()).then(|| said.join(" and "))
}

/// Whether the rows reach both ends of the first and last period: a row one
/// usual step further out would be in another period.
fn filled(walls: &[i64], per: Per) -> (bool, bool) {
    let mut times = walls.to_vec();
    times.sort_unstable();
    times.dedup();
    if times.is_empty() {
        return (true, true);
    }
    let mut grain = Grain::of(times.iter().copied(), &Zone::Utc);
    // A week or longer is filled by its days: rows at any hour of its last day
    // reach its end.
    if per != Per::Day && matches!(grain, Grain::Hour | Grain::Minute | Grain::Fine) {
        for t in &mut times {
            *t = t.div_euclid(DAY) * DAY;
        }
        times.dedup();
        grain = Grain::Day;
    }
    let (first, last) = (times[0], times[times.len() - 1]);
    let month = |ms: i64| {
        let d = DateTime::from_ms(ms);
        d.year * 12 + i64::from(d.month) - 1
    };
    // Months and years differ in length, so they are stepped in the calendar.
    let months = matches!(grain, Grain::Month | Grain::Year);
    let mut gaps: Vec<i64> = times
        .windows(2)
        .map(|w| if months { month(w[1]) - month(w[0]) } else { w[1] - w[0] })
        .collect();
    gaps.sort_unstable();
    let step = gaps.get(gaps.len().saturating_sub(1) / 2).copied().unwrap_or(match grain {
        Grain::Year => 12,
        Grain::Month => 1,
        Grain::Day => 86_400_000,
        Grain::Hour => 3_600_000,
        Grain::Minute => 60_000,
        Grain::Fine => 1,
    });
    let on = |ms: i64, by: i64| {
        if !months {
            return ms + by;
        }
        let d = DateTime::from_ms(ms);
        let at = month(ms) + by;
        let (year, m) = (at.div_euclid(12), at.rem_euclid(12) as u32 + 1);
        let day = d.day.min(crate::time::month_len(year, m));
        DateTime { year, month: m, day, ..d }.to_ms()
    };
    let starts = per.start(per.index(first)).to_ms();
    let ends = per.start(per.index(last) + 1).to_ms();
    (on(first, -step) < starts, on(last, step) >= ends)
}

/// A time as fine as the data is written.
fn dated(wall: i64, grain: Grain) -> String {
    let d = DateTime::from_ms(wall);
    match grain {
        Grain::Year => d.year.to_string(),
        Grain::Month => month_year(&d),
        _ => full_date(&d),
    }
}

/// One period with a value.
struct Period<'a> {
    name: &'a str,
    value: f64,
    rows: usize,
    full: bool,
}

/// What a yes-or-no column is called where it is told: by the value, which
/// names the thing (`No-show`), but a bare yes or no needs its column too
/// (`correct = no`). `None` for any other column.
pub(super) fn called(table: &Table, column: &Column) -> Option<String> {
    let (of, value) = yes_no_of(table, column)?;
    let bare = ["yes", "true", "1", "no"].contains(&value.to_lowercase().as_str());
    Some(match bare {
        true => format!("{} = {value}", words::spaced(of, None)),
        false => value.to_string(),
    })
}

/// The counts a rate is made of: `49 of 821`.
fn of((matched, all): (u64, u64)) -> String {
    format!("{} of {}", group_thousands(&matched.to_string()), group_thousands(&all.to_string()))
}

/// The values of the periods as their bars and the sentence both write them:
/// never scaled, so that the two cannot differ. From ten thousand up each is
/// written whole; below that they share their decimals.
pub(super) fn period_labels(values: &[f64], unit: Option<Unit>) -> Vec<String> {
    let most = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if most < 10_000.0 {
        let mut labels = value_labels(values, unit);
        // Money has its cents in two digits or not at all.
        let cents = |l: &String| l.split_once('.').map(|(_, d)| d.to_string());
        let short = labels.iter().any(|l| l.ends_with(['k', 'M', 'B', 'T']));
        let parts = labels.iter().filter_map(cents).map(|d| d.len()).max();
        if matches!(unit, Some(Unit::Prefix(_))) && !short && parts == Some(1) {
            for label in &mut labels {
                label.push_str(if label.contains('.') { "0" } else { ".00" });
            }
        }
        return labels;
    }
    values
        .iter()
        .map(|&v| match v.abs() >= 999.5 {
            true => column::exact(v, unit, None),
            false => value_labels(&[v], unit).pop().unwrap_or_default(),
        })
        .collect()
}

/// How many rows the bars stand for, in a sentence of its own: `each decade
/// holds 10 rows; the 1900s hold 9`. `first` and `last` say how far the rows of
/// an end period that is not full go; also whether each of them was said here.
fn counts_said(
    periods: &[Period],
    (per, one): (Per, &str),
    gaps: bool,
    ends: [Option<(&str, String)>; 2],
) -> (String, [bool; 2]) {
    let mut merged = [false; 2];
    let many = |k: usize| match k {
        1 => format!("1 {one}"),
        _ => format!("{} {one}s", group_thousands(&k.to_string())),
    };
    let Some(low) = periods.iter().map(|p| p.rows).min() else {
        return (String::new(), merged);
    };
    let high = periods.iter().map(|p| p.rows).max().unwrap_or(low);
    let with = |k: usize| periods.iter().filter(|p| p.rows == k).count();
    let usual = periods.iter().map(|p| p.rows).max_by_key(|&k| with(k)).unwrap_or(low);
    let odd: Vec<&Period> = periods.iter().filter(|p| p.rows != usual).collect();
    let valued = if gaps { " with a value" } else { "" };
    let each = format!("each {}{valued} holds {}", per.name(), many(usual));
    if low == high {
        return (each, merged);
    }
    if odd.len() > 2 || with(usual) <= odd.len() {
        let range = format!("{} to {}", group_thousands(&low.to_string()), many(high));
        return (format!("{range} a {}", per.name()), merged);
    }
    let (the, hold) = match per {
        Per::Decade => ("the ", "hold"),
        _ => ("", "holds"),
    };
    let odd: Vec<String> = odd
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let k = group_thousands(&p.rows.to_string());
            let mut text = match i {
                0 => format!("{the}{} {hold} {k}", p.name),
                _ => format!("{the}{} {k}", p.name),
            };
            for (end, merged) in ends.iter().zip(&mut merged) {
                if let Some((_, how)) = end.as_ref().filter(|e| e.0 == p.name) {
                    text.push_str(&format!(" ({how})"));
                    *merged = true;
                }
            }
            text
        })
        .collect();
    (format!("{each}; {}", odd.join(" and ")), merged)
}

/// `in the 1990s`, `in Mar 1950`, `on Jan 5`.
fn when(name: &str, per: Per) -> String {
    match per {
        Per::Decade => format!("in the {name}"),
        Per::Day => format!("on {name}"),
        Per::Week => format!("in the week of {name}"),
        _ => format!("in {name}"),
    }
}

/// Where the values went from the first period to the last, then the highest
/// and the lowest where those are other periods. Totals of a period that is not
/// full are compared with nothing. `None` with fewer than two to compare.
#[allow(clippy::too_many_arguments)]
fn change_said(
    periods: &[Period],
    y_name: &str,
    per: Per,
    one: &str,
    sum: bool,
    percent: bool,
    asked: Option<(End, Option<Better>)>,
    // The values are sizes of amounts below zero.
    size: bool,
    show: &dyn Fn(f64) -> String,
    // Of a rate, what each period's is made of.
    counts: Option<&HashMap<String, (u64, u64)>>,
    // A rate's values are percents of rows, and are said to be.
    rate: bool,
) -> Option<String> {
    let ranked: Vec<&Period> = periods.iter().filter(|p| !sum || p.full).collect();
    let (first, last) = (*ranked.first()?, *ranked.last()?);
    if ranked.len() < 2 {
        return None;
    }
    let partial = periods.iter().any(|p| !p.full);
    let full = if sum && partial { "full " } else { "" };
    let holds = |k: usize| match k {
        1 => format!("1 {one}"),
        _ => format!("{} {one}s", group_thousands(&k.to_string())),
    };
    let at = |p: &Period| match counts.and_then(|c| c.get(p.name)) {
        Some(&held) => format!("{} ({})", when(p.name, per), of(held)),
        None if p.full => when(p.name, per),
        None => format!("{} ({})", when(p.name, per), holds(p.rows)),
    };
    let most = ranked.iter().fold(f64::NEG_INFINITY, |m, p| m.max(p.value));
    let least = ranked.iter().fold(f64::INFINITY, |m, p| m.min(p.value));
    let (a, b) = (show(first.value), show(last.value));
    let of_rows = if rate { " of rows" } else { "" };
    // The ends of a rate are named without their counts: the line is long.
    let end_at = |p: &Period| match rate && p.full {
        true => when(p.name, per),
        false => at(p),
    };
    let mut said = vec![if most == least {
        format!("{y_name} stayed at {a}{of_rows} in every {full}{}", per.name())
    } else if a == b {
        format!("{y_name} was {a}{of_rows} both {} and {}", at(first), at(last))
    } else {
        let points = summary::in_points(y_name, ranked.iter().map(|p| p.value), percent);
        // Of amounts below zero it is the size that rose or fell.
        let how = match size {
            true => summary::moved(&a.replacen('−', "", 1), &b.replacen('−', "", 1), points)
                .replacen("rose", "rose in size", 1)
                .replacen("fell", "fell in size", 1),
            false => summary::moved(&a, &b, points),
        };
        let comma = if rate { "," } else { "" };
        format!("{y_name} {how}{comma} from {a}{of_rows} {} to {b} {}", at(first), at(last))
    }];
    let mut ends = Vec::new();
    let both = [(most, "highest"), (least, "lowest")];
    let wanted = match asked {
        Some((End::Highest, better)) => vec![(most, words::end_word(End::Highest, better))],
        Some((End::Lowest, better)) => vec![(least, words::end_word(End::Lowest, better))],
        None => both.to_vec(),
    };
    for (end, word) in wanted {
        let held: Vec<&Period> = ranked.iter().copied().filter(|p| p.value == end).collect();
        // What the change has said already, unless it is what was asked.
        let told = asked.is_none()
            && held.iter().all(|p| p.name == first.name || p.name == last.name);
        if most == least || told {
            continue;
        }
        let whole = if full.is_empty() { String::new() } else { format!("full {} ", per.name()) };
        let text = show(end);
        let was = if ends.is_empty() { "was " } else { "" };
        ends.push(match held[..] {
            [p] => format!("the {word} {whole}{was}{text} {}", end_at(p)),
            _ if held.len() <= 3 => {
                let names: Vec<String> = held
                    .iter()
                    .map(|p| match p.full {
                        true => p.name.to_string(),
                        false => format!("{} ({})", p.name, holds(p.rows)),
                    })
                    .collect();
                let first = when(&names[0], per);
                format!("the {word} {whole}{was}{text} {first} and {}", names[1..].join(" and "))
            }
            _ => format!("the {word} {whole}{was}{text} in {} {}s", held.len(), per.name()),
        });
    }
    if !ends.is_empty() {
        said.push(ends.join(", "));
    }
    said.extend(periods.iter().filter(|p| sum && !p.full).take(2).map(|p| {
        format!("{} (not full, {}) at {}", p.name, holds(p.rows), show(p.value))
    }));
    Some(said.join("; "))
}

/// The highest and the lowest period, and any that is not full. Totals of a
/// period that is not full are not ranked: more rows would change them.
fn values_said(periods: &[Period], per: &str, sum: bool, show: &dyn Fn(f64) -> String) -> String {
    let ranked: Vec<&Period> = periods.iter().filter(|p| !sum || p.full).collect();
    let partial = periods.iter().any(|p| !p.full);
    let rows = |p: &Period| plural(p.rows, "row", "rows");
    let aside = |p: &Period| {
        let not = if sum { "not full, " } else { "" };
        format!("{} ({not}{}) at {}", p.name, rows(p), show(p.value))
    };
    let mut said = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    let full = if sum && partial { "full " } else { "" };
    let most = ranked.iter().fold(f64::NEG_INFINITY, |m, p| m.max(p.value));
    let least = ranked.iter().fold(f64::INFINITY, |m, p| m.min(p.value));
    let name = |p: &Period| match p.full {
        true => p.name.to_string(),
        false => format!("{} ({})", p.name, rows(p)),
    };
    match ranked[..] {
        [] => said.push(format!("no {per} is full")),
        [one] => {
            named.push(one.name);
            let only = if sum && partial { format!(", the only full {per},") } else { String::new() };
            said.push(format!("{}{only} at {}", name(one), show(one.value)));
        }
        _ if most == least => {
            named.extend(ranked.iter().map(|p| p.name));
            said.push(format!("every {full}{per} is {}", show(most)));
        }
        _ => {
            for (end, word) in [(most, "highest"), (least, "lowest")] {
                let at: Vec<&&Period> = ranked.iter().filter(|p| p.value == end).collect();
                let v = show(end);
                let is = if said.is_empty() { "is " } else { "" };
                said.push(match at[..] {
                    [p] if full.is_empty() => format!("{} {is}{word} at {v}", name(p)),
                    [p] => format!("{} {is}the {word} full {per} at {v}", name(p)),
                    _ if at.len() <= 3 => {
                        let names: Vec<String> = at.iter().map(|p| name(p)).collect();
                        let are = if said.is_empty() { "are " } else { "" };
                        format!("{} {are}{word} {full}at {v}", names.join(" and "))
                    }
                    _ => format!("{} {full}{per}s are {word} at {v}", at.len()),
                });
                if at.len() <= 3 {
                    named.extend(at.iter().map(|p| p.name));
                }
            }
        }
    }
    said.extend(
        periods
            .iter()
            .filter(|p| !p.full && !named.contains(&p.name))
            .take(2)
            .map(aside),
    );
    said.join("; ")
}

/// One bar for each period: the mean of a column over its rows, or the total.
/// A period with no value is a named gap.
pub fn period_values(
    table: &Table,
    time: usize,
    per: Per,
    (y, sum): (usize, bool),
    ask: (bool, Option<f64>),
    opts: &Options,
) -> Result<Frame> {
    let (share, target) = ask;
    let counted = count_periods(table, time, Some(per), &opts.zone)?;
    let y_column = &table.columns[y];
    let y_name = called(table, y_column)
        .filter(|_| !sum)
        .unwrap_or_else(|| words::spaced(&y_column.name, opts.unit.as_deref()));
    let (mut missing, mut too_large) = (0, 0);
    let ratio = pooled_ratio(table, Some(y), opts).filter(|_| !sum);
    // The value of each period and the rows it is made of.
    let values: Vec<(Option<f64>, usize)> = counted
        .members
        .iter()
        .map(|rows| {
            let mut held = Vec::with_capacity(rows.len());
            for &row in rows {
                match y_column.values[row] {
                    Value::Num(v) if v.abs() <= HUGE => held.push(v),
                    Value::Num(_) => too_large += 1,
                    _ => missing += 1,
                }
            }
            let n = held.len();
            let total: f64 = held.iter().sum();
            let value = (n > 0).then(|| tidy(if sum { total } else { total / n as f64 }));
            let value = match ratio {
                Some(ratio) if n > 0 => {
                    let parts = rows.iter().filter_map(|&row| ratio.parts(table, row));
                    ratio.of(parts.fold((0.0, 0.0), |m, p| (m.0 + p.0, m.1 + p.1))).or(value)
                }
                _ => value,
            };
            (value, n)
        })
        .collect();
    // Spending written as negative amounts is drawn and ranked by its size,
    // the sign kept in every number.
    let money = match &opts.unit {
        Some(u) => matches!(Unit::from_symbol(u), Some(Unit::Prefix(_))),
        None => matches!(y_column.unit, Some(Unit::Prefix(_))),
    };
    let by_size = sum
        && (money || fold::adds_up(&y_column.name, None))
        && target.is_none()
        && values.iter().all(|v| v.0.is_none_or(|v| v <= 0.0))
        && values.iter().any(|v| v.0.is_some_and(|v| v < 0.0));
    let values: Vec<(Option<f64>, usize)> = match by_size {
        true => values.into_iter().map(|(v, n)| (v.map(|v| -v + 0.0), n)).collect(),
        false => values,
    };
    if values.iter().all(|v| v.0.is_none()) {
        return Err(Error::new(format!("column '{}' has no values to plot", y_column.name))
            .hint("pick another column with -y"));
    }
    let naive = table.columns[time]
        .values
        .iter()
        .any(|v| matches!(v, Value::Time { naive: true, .. }));
    let now = if naive { now_ms() } else { opts.zone.wall_ms(now_ms()) };
    let n = values.len();
    let (min, max) = (counted.first.to_ms(), counted.last.to_ms());
    let open = per.index(max) == per.index(now);
    let (first_full, last_full) = filled(&counted.walls, per);
    let full = |i: usize| (i > 0 || first_full) && (i + 1 < n || (last_full && !open));
    let periods: Vec<Period> = values
        .iter()
        .enumerate()
        .filter_map(|(i, &(value, rows))| {
            Some(Period {
                name: &counted.slots[i].2,
                value: value?,
                rows,
                full: full(i),
            })
        })
        .collect();

    let grain = Grain::of(counted.walls.iter().copied(), &Zone::Utc);
    // A row stands for a year where each is a year of its own.
    let mut years = counted.walls.clone();
    years.sort_unstable();
    years.dedup();
    let yearly = grain == Grain::Year && years.len() == counted.walls.len() && per != Per::Year;
    let one = if yearly { "year" } else { "row" };
    let how_far = [
        (!first_full).then(|| {
            let how = format!("rows run from {}", dated(min, grain));
            (counted.slots[0].2.as_str(), how)
        }),
        (!last_full || open).then(|| {
            let over = if open { "not over: " } else { "" };
            let how = format!("{over}rows run to {}", dated(max, grain));
            (counted.slots[n - 1].2.as_str(), how)
        }),
    ];
    let has_gap = values.iter().any(|v| v.0.is_none());
    let (held, merged) = counts_said(&periods, (per, one), has_gap, how_far.clone());
    let mut notes = vec![held];
    for (i, end) in how_far.iter().enumerate() {
        if let Some((name, how)) = end.as_ref().filter(|_| !merged[i]) {
            let not = if i == 1 && open { "not over" } else { "not full" };
            notes.push(format!("{name} is {not}: {}", how.trim_start_matches("not over: ")));
        }
    }
    let gaps: Vec<String> = (0..n)
        .filter(|&i| values[i].0.is_none())
        .map(|i| counted.slots[i].2.clone())
        .collect();
    if !gaps.is_empty() {
        let which = if gaps.len() <= 3 {
            gaps.join(", ")
        } else {
            format!("{} {}s", group_thousands(&gaps.len().to_string()), per.name())
        };
        notes.push(format!("–: no value in {which}"));
    }
    if missing > 0 {
        notes.push(format!("{} with no {y_name} skipped", plural(missing, "row", "rows")));
    }
    if too_large > 0 {
        notes.push(format!("{} beyond 1e300 not shown", plural(too_large, "value", "values")));
    }
    if counted.without > 0 {
        notes.push(format!("{} with no time skipped", plural(counted.without, "row", "rows")));
    }
    notes.extend(plain_notes(table));

    let how = if sum { "sum" } else { "mean" };
    let mut head = vec![match ratio {
        Some(_) => format!("{y_name} per {}", per.name()),
        None => format!("{how} of {y_name} per {}", per.name()),
    }];
    if by_size {
        head.push("every amount is negative: bars show their size".to_string());
    }
    if let Some(ratio) = ratio {
        notes.push(ratio.note(table, values.iter().map(|v| v.1).filter(|&n| n > 0)));
    }
    let rate = (!sum)
        .then(|| {
            let counts = counted.slots.iter().zip(&counted.members).map(|(slot, rows)| {
                let held = rows.iter().filter_map(|&row| match y_column.values[row] {
                    Value::Num(v) => Some(u64::from(v > 0.0)),
                    _ => None,
                });
                let (matched, all) = held.fold((0, 0), |m, one| (m.0 + one, m.1 + 1));
                (slot.2.clone(), matched, all)
            });
            period_rates(table, time, y, counts)
        })
        .flatten();
    let (unit, unit_word) = match &opts.unit {
        _ if rate.is_some() => (Some(Unit::Percent), None),
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, (symbol.is_none() && !u.is_empty()).then(|| u.clone()))
        }
        None => (y_column.unit, None),
    };
    let drawn: Vec<f64> = periods.iter().map(|p| p.value).collect();
    let mut labels = period_labels(&drawn, unit);
    if rate.is_some() {
        labels = rate_labels(&drawn, labels);
        head = vec![rate.as_ref().map(|r| r.said.clone()).unwrap_or_default(), format!("by {}", per.name())];
        for note in &mut notes {
            *note = note.replace("is the mean of", "covers");
        }
        notes.extend(rate.iter().flat_map(|r| r.reasons.iter().cloned()));
    }
    let show = |v: f64| {
        let at = drawn.iter().position(|&d| d == v);
        let text = at.map_or_else(String::new, |i| with_sign(labels[i].clone(), by_size));
        unit_word.as_ref().map_or(text.clone(), |w| format!("{text} {w}"))
    };
    let percent = unit == Some(Unit::Percent);
    let asked = opts.asked().then(|| (opts.leading(), opts.better));
    let mark = period_mark(&opts.annotations, &counted)?;
    // With the counts where the sentence still fits with them.
    let told_with = |counts: Option<&HashMap<String, (u64, u64)>>| {
        let said = change_said(&periods, &y_name, per, one, sum, percent, asked, by_size, &show, counts, rate.is_some())
            .unwrap_or_else(|| values_said(&periods, per.name(), sum, &show));
        let mut lit: Option<Vec<String>> = None;
        let said = match &mark {
            Some(mark) => {
                let whole: Vec<bool> = (0..n).map(|i| full(i) && values[i].0.is_some()).collect();
                let (before, from) = mark.sides(&whole);
                let first = if before.is_empty() || from.is_empty() {
                    let side = if before.is_empty() { "before" } else { "after" };
                    format!("no whole {} with a value {side} {}", per.name(), mark.named())
                } else {
                    lit = Some(from.iter().map(|&i| counted.slots[i].2.clone()).collect());
                    // Totals: a period's mean. Means: the mean over the rows.
                    let side = |of: &[usize]| match sum {
                        true => of.iter().filter_map(|&i| values[i].0).sum::<f64>() / of.len() as f64,
                        false => {
                            let held: Vec<f64> = of
                                .iter()
                                .flat_map(|&i| &counted.members[i])
                                .filter_map(|&row| match y_column.values[row] {
                                    Value::Num(v) if v.abs() <= HUGE => Some(v),
                                    _ => None,
                                })
                                .collect();
                            let plain = held.iter().sum::<f64>() / held.len() as f64;
                            let pooled = ratio.and_then(|r| {
                                let rows = of.iter().flat_map(|&i| &counted.members[i]);
                                let parts = rows.filter_map(|&row| r.parts(table, row));
                                r.of(parts.fold((0.0, 0.0), |m, p| (m.0 + p.0, m.1 + p.1)))
                            });
                            pooled.unwrap_or(plain)
                        }
                    };
                    let (b, f) = (side(&before), side(&from));
                    let text = |v: f64| {
                        let text = period_labels(&[v], unit).swap_remove(0);
                        let text = match &rate {
                            // As the columns of a rate write theirs.
                            Some(_) => {
                                let largest = drawn.iter().fold(v, |m, &d| m.max(d));
                                rate_labels(&[v, largest], vec![text, String::new()]).swap_remove(0)
                            }
                            None => text,
                        };
                        unit_word.as_ref().map_or(text.clone(), |w| format!("{text} {w}"))
                    };
                    let (b_text, f_text) = (text(b), text(f));
                    // A rate's two sides with what each is made of.
                    let held = |of_side: &[usize]| {
                        let each = of_side.iter().filter_map(|&i| counts?.get(&counted.slots[i].2));
                        let sum = each.fold((0, 0), |m, c| (m.0 + c.0, m.1 + c.1));
                        counts.map_or_else(String::new, |_| format!(" ({})", of(sum)))
                    };
                    let what = match sum {
                        true => format!("{b_text} {y_name} a {}", per.name()),
                        false => format!("mean {y_name} of {b_text}{}", held(&before)),
                    };
                    let f_said = format!("{f_text}{}", held(&from));
                    match &rate {
                        // A change of a percent is told in points.
                        Some(_) => {
                            let how = points_between(b, f, b_text == f_text, opts.better);
                            let joined = |b_held: &str, f_held: &str| {
                                let what = format!("{y_name} was {b_text} of rows{b_held}");
                                let at = mark.named();
                                match mark.split {
                                    false => format!("{what} before {at} and {f_text}{f_held} from then on: {how}"),
                                    true => format!(
                                        "{what} before the {} of {at} and {f_text}{f_held} after it: {how}",
                                        per.name()
                                    ),
                                }
                            };
                            let full = joined(&held(&before), &held(&from));
                            match full.chars().count() <= super::HEADLINE {
                                true => full,
                                false => joined("", ""),
                            }
                        }
                        None => {
                            let how = against(b, f, b_text == f_text, ("higher", "lower"), opts.better);
                            format!("{}: {how}", sides_said(mark, per, &what, &f_said))
                        }
                    }
                };
                let rest = said.split_once("; ").map(|s| s.1);
                std::iter::once(first.as_str()).chain(rest).collect::<Vec<_>>().join("; ")
            }
            None => said,
        };
        (said, lit)
    };
    let counted_in = rate.as_ref().map(|r| &r.rates.0);
    let (mut said, mut lit) = told_with(counted_in);
    if counted_in.is_some() && crate::chart::wrap_notes(std::slice::from_ref(&said), opts.width).len() > 3 {
        (said, lit) = told_with(None);
    }
    let sentence = summary::not_over(said, open.then(|| counted.slots[n - 1].2.as_str()));
    let unranked: Vec<String> =
        periods.iter().filter(|p| sum && !p.full).map(|p| p.name.to_string()).collect();

    let stats = if opts.stats {
        let rows: usize = periods.iter().map(|p| p.rows).sum();
        let mut lines = vec![format!(
            "{how} of {y_name} per {}: periods={n} rows={rows}",
            per.name()
        )];
        lines.extend(values.iter().enumerate().map(|(i, &(value, rows))| {
            let name = &counted.slots[i].2;
            let part = if full(i) { "" } else { ", not full" };
            match value {
                Some(v) => format!(
                    "{name}: {} ({}{part})",
                    full_grouped(derived(if by_size { -v + 0.0 } else { v })),
                    plural(rows, "row", "rows")
                ),
                None => format!("{name}: no value"),
            }
        }));
        lines
    } else {
        Vec::new()
    };

    // The columns of a rate write what its rows would: one decimal from 10 up.
    let coarse = rate.is_some() && drawn.iter().any(|&v| v >= 10.0);
    let written_as = |v: f64| match coarse {
        true => (v * 10.0 + 1e-7).round() / 10.0,
        false => v,
    };
    let slots: Vec<column::CountedSlot> = counted
        .slots
        .iter()
        .zip(&values)
        .map(|(s, v)| (s.0.clone(), s.1.clone(), s.2.clone(), v.0.map(written_as)))
        .collect();
    let column = |name: &str, kind, values| Column {
        name: name.to_string(),
        kind,
        values,
        unit: y_column.unit,
    };
    let bars = Table {
        columns: vec![
            column(
                per.name(),
                Kind::Text,
                slots.iter().map(|s| Value::Text(s.2.clone())).collect(),
            ),
            column(
                &y_column.name,
                Kind::Number,
                // A gap keeps its row: it is labelled `–` and has no bar.
                slots.iter().map(|s| Value::Num(s.3.unwrap_or(0.0))).collect(),
            ),
        ],
        row_count: n,
        source_name: table.source_name.clone(),
        notes,
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    let mut opts = opts.clone();
    opts.title.get_or_insert_with(|| format!("{y_name} by {}", per.name()));
    if !share && target.is_none() && opts.top.is_none() {
        let upright = column::Counted {
            slots: &slots,
            head: head.clone(),
            shared: counted.shared.clone(),
            summary: &sentence,
            unranked: &unranked,
            stats: stats.clone(),
            lit: lit.as_deref(),
            signed: by_size,
            rule: mark.as_ref().map(|m| (m.at, m.split, m.text())),
        };
        let spec = ColumnSpec { name: 0, value: Some(1) };
        if let Some(frame) = column::render_counted(&bars, &spec, &upright, &opts) {
            return Ok(frame);
        }
    }
    if opts.height.is_none() {
        opts.top.get_or_insert(n);
    }
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Given,
        share,
        target,
    };
    let written: Vec<(String, String)> =
        periods
        .iter()
        .zip(&labels)
        .map(|(p, l)| (p.name.to_string(), with_sign(l.clone(), by_size)))
        .collect();
    let told = Told {
        summary: &sentence,
        shared: counted.shared.clone(),
        open: None,
        unranked: unranked.clone(),
        values: Some(ValuesTold { rates: rate, head, gaps, stats, sum, labels: written }),
        empty: Vec::new(),
        lit: lit.clone(),
        rule: mark.as_ref().map(|m| (m.at, format!("{} · {}", m.date, m.text()))),
    };
    Ok(render_told(&bars, &ask, &opts, Some(&told))?.0)
}

/// A period that comes round again (`--per weekday`, `--per hour`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cycle {
    /// The day of the week.
    Weekday,
    /// The hour of the day.
    Hour,
}

const WEEKDAYS: [&str; 7] =
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The hour of a time of day written as text: `07:00`, `7:05:30`.
fn clock_hour(text: &str) -> Option<usize> {
    let mut parts = text.trim().split(':');
    let (hour, minute) = (parts.next()?, parts.next()?);
    let second = parts.next();
    let two = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    let written = (1..=2).contains(&hour.len()) && hour.bytes().all(|b| b.is_ascii_digit());
    if !written || !two(minute) || second.is_some_and(|s| !two(&s[..s.len().min(2)])) {
        return None;
    }
    hour.parse().ok().filter(|&h| h < 24 && parts.next().is_none())
}

/// Whether every value of a column is a time of day written as text.
pub(crate) fn is_clock(column: &Column) -> bool {
    let mut any = false;
    column.values.iter().all(|v| match v {
        Value::Text(s) => {
            any = true;
            clock_hour(s).is_some()
        }
        v => *v == Value::Null,
    }) && any
}

/// The wall time of each row of a column of times: naive ones as written,
/// zoned ones in `--tz`.
fn walls_of(column: &Column, zone: &Zone) -> Vec<Option<i64>> {
    let naive = column.values.iter().any(|v| matches!(v, Value::Time { naive: true, .. }));
    let zone = if naive { &Zone::Utc } else { zone };
    column
        .values
        .iter()
        .map(|v| match v {
            Value::Time { ms, .. } => Some(zone.wall_ms(*ms)),
            _ => None,
        })
        .collect()
}

/// The rows of one weekday or hour.
#[derive(Default, Clone)]
struct Round {
    rows: usize,
    values: usize,
    total: f64,
    /// The two sums of a ratio.
    parts: (f64, f64),
}

/// One bar for each weekday, or each hour of the day: the rows or the total of
/// a column on an average day, or the mean of the column over the rows.
pub fn cycle(
    table: &Table,
    time: usize,
    cycle: Cycle,
    value: Option<(usize, bool)>,
    target: Option<f64>,
    opts: &Options,
) -> Result<Frame> {
    let column = &table.columns[time];
    let clock = column.kind != Kind::Time;
    let dated = match clock {
        false => time,
        true => (0..table.columns.len())
            .find(|&i| table.columns[i].kind == Kind::Time)
            .ok_or_else(|| {
                Error::new(format!("--per hour: no column of dates says how many days '{}' covers", column.name))
                    .hint("add a date column, or one column of dates with times")
            })?,
    };
    let walls = walls_of(&table.columns[dated], &opts.zone);
    let hourless = walls.iter().flatten().all(|w| w.rem_euclid(DAY) == 0);
    if cycle == Cycle::Hour && !clock && hourless {
        return Err(Error::new(format!("--per hour: the times in '{}' carry no hour", column.name))
            .hint("pass the column that does with -x, such as -x time"));
    }
    let days: Vec<i64> = walls.iter().flatten().map(|w| w.div_euclid(DAY)).collect();
    let (Some(&first), Some(&last)) = (days.iter().min(), days.iter().max()) else {
        return Err(Error::new(format!("column '{}' has no times", table.columns[dated].name))
            .hint("pass a column of times with -x"));
    };
    let y = value.map(|v| &table.columns[v.0]);
    let sum = value.is_some_and(|v| v.1);
    let mean = value.is_some() && !sum;
    // Day 0 was a Thursday.
    let weekday = |day: i64| (day + 3).rem_euclid(7) as usize;
    let places = match cycle {
        Cycle::Weekday => 7,
        Cycle::Hour => 24,
    };
    let mut rounds = vec![Round::default(); places];
    let ratio = pooled_ratio(table, value.map(|v| v.0), opts).filter(|_| mean);
    let (mut without, mut missing, mut too_large) = (0, 0, 0);
    for row in 0..table.row_count {
        let at = walls[row].and_then(|wall| match (cycle, clock) {
            (Cycle::Weekday, _) => Some(weekday(wall.div_euclid(DAY))),
            (Cycle::Hour, false) => Some((wall.rem_euclid(DAY) / 3_600_000) as usize),
            (Cycle::Hour, true) => match &column.values[row] {
                Value::Text(s) => clock_hour(s),
                _ => None,
            },
        });
        let Some(at) = at else {
            without += 1;
            continue;
        };
        rounds[at].rows += 1;
        if let Some((over, under)) = ratio.and_then(|r| r.parts(table, row)) {
            rounds[at].parts.0 += over;
            rounds[at].parts.1 += under;
        }
        match y.map(|y| &y.values[row]) {
            None => {}
            Some(&Value::Num(v)) if v.abs() <= HUGE => {
                rounds[at].values += 1;
                rounds[at].total += v;
            }
            Some(Value::Num(_)) => too_large += 1,
            Some(_) => missing += 1,
        }
    }
    let all_days = (last - first + 1) as usize;
    let mut of_weekday = [0usize; 7];
    for day in first..=last {
        of_weekday[weekday(day)] += 1;
    }
    // The bars: weekdays the file spans, hours from the first with a row to
    // the last.
    let shown: Vec<usize> = match cycle {
        Cycle::Weekday => (0..7).filter(|&d| of_weekday[d] > 0).collect(),
        Cycle::Hour => {
            let held: Vec<usize> = (0..24).filter(|&h| rounds[h].rows > 0).collect();
            (held.first().copied().unwrap_or(0)..=held.last().copied().unwrap_or(0)).collect()
        }
    };
    // A rate has nothing to draw where no row is: it is named under the bars.
    let a_rate = value.is_some_and(|(y, sum)| !sum && yes_no_of(table, &table.columns[y]).is_some());
    let (shown, empty): (Vec<usize>, Vec<usize>) =
        shown.into_iter().partition(|&at| !a_rate || rounds[at].rows > 0);
    let days_of = |at: usize| match cycle {
        Cycle::Weekday => of_weekday[at],
        Cycle::Hour => all_days,
    };
    let full = |at: usize| match cycle {
        Cycle::Weekday => WEEKDAYS[at].to_string(),
        Cycle::Hour => format!("{at:02}:00"),
    };
    // Where each bar stands for as many days, the totals themselves compare.
    let times = shown.first().map_or(0, |&at| days_of(at));
    // A target is for one day, so it stays beside the average day.
    let totals = sum && target.is_none() && shown.iter().all(|&at| days_of(at) == times);
    let values: Vec<Option<f64>> = shown
        .iter()
        .map(|&at| {
            let r = &rounds[at];
            match value {
                None => Some(derived(r.rows as f64 / days_of(at) as f64)),
                Some(_) if totals => Some(tidy(r.total)),
                Some(_) if sum => Some(derived(tidy(r.total) / days_of(at) as f64)),
                Some(_) => (r.values > 0).then(|| {
                    let mean = derived(tidy(r.total) / r.values as f64);
                    ratio.and_then(|ratio| ratio.of(r.parts)).unwrap_or(mean)
                }),
            }
        })
        .collect();
    let present: Vec<(usize, f64)> =
        shown.iter().zip(&values).filter_map(|(&at, v)| Some((at, (*v)?))).collect();
    if present.is_empty() {
        let name = y.map_or(column.name.as_str(), |y| y.name.as_str());
        return Err(Error::new(format!("column '{name}' has no values to plot"))
            .hint("pick another column with -y"));
    }

    let rate = value.filter(|_| mean).and_then(|(y, _)| {
        let counts = shown.iter().map(|&at| {
            let r = &rounds[at];
            let name = match cycle {
                Cycle::Weekday => WEEKDAYS[at].to_string(),
                Cycle::Hour => format!("{at:02}:00"),
            };
            (name, (r.total / 100.0).round() as u64, r.values as u64)
        });
        period_rates(table, time, y, counts)
    });
    let (unit, unit_word) = match &opts.unit {
        _ if rate.is_some() => (Some(Unit::Percent), None),
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, (symbol.is_none() && !u.is_empty()).then(|| u.clone()))
        }
        None => (y.and_then(|y| y.unit), None),
    };
    let drawn: Vec<f64> = present.iter().map(|p| p.1).collect();
    let mut labels = period_labels(&drawn, unit);
    if rate.is_some() {
        labels = rate_labels(&drawn, labels);
    }
    let show = |v: f64| {
        let at = drawn.iter().position(|&d| d == v);
        let text = at.map_or_else(String::new, |i| labels[i].clone());
        match unit_word.as_ref().filter(|_| value.is_some()) {
            Some(word) => format!("{text} {word}"),
            None => text,
        }
    };
    let rows_word = unit_word.clone().unwrap_or_else(|| "rows".to_string());
    let kind = match cycle {
        Cycle::Weekday => "weekday",
        Cycle::Hour => "hour",
    };
    let named: Vec<(String, f64)> = present.iter().map(|&(at, v)| (full(at), v)).collect();
    let pairs: Vec<(&str, f64)> = named.iter().map(|p| (p.0.as_str(), p.1)).collect();
    let sentence = {
        let lead = opts.leading();
        let (top, most) = summary::holders(&pairs, lead == End::Highest);
        let word = words::end_word(lead, opts.better);
        let tied = top.len() > 1;
        let who = summary::sharers(&top, pairs.len());
        let is = if tied { "are" } else { "is" };
        let at = present.iter().find(|p| p.1 == most).map_or(0, |p| p.0);
        let what = match value {
            None => format!(" {rows_word}"),
            Some(_) => String::new(),
        };
        let how = match cycle {
            _ if mean => match tied {
                true => " on average over the rows of each".to_string(),
                false => format!(
                    " on average over its {} rows",
                    group_thousands(&rounds[at].values.to_string())
                ),
            },
            Cycle::Weekday => match tied {
                true => " on an average day of each".to_string(),
                false => {
                    let k = days_of(at);
                    let s = if k == 1 { "" } else { "s" };
                    format!(" on an average {0} ({k} {0}{s})", WEEKDAYS[at])
                }
            },
            Cycle::Hour => {
                let s = if all_days == 1 { "" } else { "s" };
                format!(
                    " in that hour on an average day ({} day{s})",
                    group_thousands(&all_days.to_string())
                )
            }
        };
        let low = pairs.iter().all(|p| p.1 == pairs[0].1);
        let money = matches!(unit, Some(Unit::Prefix(_)));
        // Beside the bar's number, the total or the average day of it.
        let beside: Vec<f64> = present
            .iter()
            .map(|&(at, _)| match totals {
                true => derived(tidy(rounds[at].total) / days_of(at) as f64),
                false => tidy(rounds[at].total),
            })
            .collect();
        // No finer than the bars print their own.
        let decimals = labels
            .iter()
            .filter_map(|l| l.split_once('.'))
            .map(|(_, d)| d.chars().take_while(char::is_ascii_digit).count())
            .max()
            .unwrap_or(0) as i32;
        let short = labels.iter().any(|l| l.ends_with(['k', 'M', 'B', 'T']));
        let beside_labels: Vec<String> = beside
            .iter()
            .map(|&v| {
                let power = 10f64.powi(decimals);
                let v = match money && !short {
                    true => derived((v * power).round() / power),
                    false => v,
                };
                let mut label = period_labels(&[v], unit).swap_remove(0);
                // With the cents the bars have.
                if money && !short && decimals == 2 && !label.contains('.') {
                    label.push_str(".00");
                }
                label
            })
            .collect();
        let other_of = |name: &str| {
            let i = named.iter().position(|p| p.0 == name).unwrap_or(0);
            match &unit_word {
                Some(word) => format!("{} {word}", beside_labels[i]),
                None => beside_labels[i].clone(),
            }
        };
        // What stands after a total or an average day.
        let summed = |name: &str, tied: bool| {
            let at = present.iter().find(|p| full(p.0) == name).map_or(0, |p| p.0);
            let k = days_of(at);
            match (totals, tied) {
                (true, false) => format!(" ({} a day)", other_of(name)),
                (false, false) => format!(" ({} over {k})", other_of(name)),
                (_, true) => " each".to_string(),
            }
        };
        if let Some(rate) = &rate {
            rate.sentence(&pairs, (lead, opts.better), kind, &show)
        } else if sum && !low && pairs.len() > 1 {
            let far = match lead {
                End::Highest => End::Lowest,
                End::Lowest => End::Highest,
            };
            let (others, v) = summary::holders(&pairs, far == End::Highest);
            let many = |k: usize, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
            let span = match (totals, cycle) {
                (false, _) if tied => " on an average day of each".to_string(),
                (false, _) => format!(" on an average {}", top[0]),
                (true, Cycle::Hour) => format!(" over the {}", many(all_days, "day")),
                (true, Cycle::Weekday) if times == 1 => String::new(),
                (true, Cycle::Weekday) if tied => format!(" over the {times} of each"),
                (true, Cycle::Weekday) => format!(" over the {}", many(times, top[0])),
            };
            let brackets = |name: &str, tied: bool| match totals && times == 1 {
                true => String::new(),
                false => summed(name, tied),
            };
            let verb = if others.len() > 1 { " are" } else { "" };
            format!(
                "{who} {is} {word}: {}{span}{}; {}{verb} {} at {}{}",
                show(most),
                brackets(top[0], tied),
                summary::sharers(&others, pairs.len()),
                words::end_word(far, opts.better),
                show(v),
                brackets(others[0], others.len() > 1)
            )
        } else if pairs.len() == 1 {
            format!("{who}: {}{what}{how}", show(most))
        } else if low {
            format!("every {kind} has {}{what}{}", show(most), if mean { " on average" } else { " on an average day" })
        } else {
            let far = match lead {
                End::Highest => End::Lowest,
                End::Lowest => End::Highest,
            };
            let (other, v) = summary::holders(&pairs, far == End::Highest);
            let verb = if other.len() > 1 { " are" } else { "" };
            format!(
                "{who} {is} {word}: {}{what}{how}; {}{verb} {} at {}",
                show(most),
                summary::sharers(&other, pairs.len()),
                words::end_word(far, opts.better),
                show(v)
            )
        }
    };

    let day_name = |day: i64| month_day(&DateTime::from_ms(day * DAY));
    let y_name = y.map(|y| match yes_no_of(table, y) {
        Some((of, _)) => words::spaced(of, None),
        None => words::spaced(&y.name, opts.unit.as_deref()),
    });
    let head = match (&y_name, cycle) {
        (None, Cycle::Weekday) => format!("{rows_word} on an average Monday, Tuesday and so on"),
        (None, Cycle::Hour) => format!("{rows_word} in each hour on an average day"),
        (Some(_), Cycle::Weekday) if totals && times == 1 => "total of each weekday".to_string(),
        (Some(_), Cycle::Weekday) if totals => format!("total of the {times} of each weekday"),
        (Some(_), Cycle::Hour) if totals => {
            format!("total of each hour over {}", plural(all_days, "day", "days"))
        }
        (Some(_), Cycle::Weekday) if sum => "an average Monday, Tuesday and so on".to_string(),
        (Some(y), Cycle::Hour) if sum => format!("{y} in each hour on an average day"),
        _ if rate.is_some() => format!("by {kind}"),
        (Some(y), _) if ratio.is_some() => format!("{y} by {kind}"),
        (Some(y), _) => format!("mean {y} by {kind}"),
    };
    let mut head = vec![head];
    if let Some(rate) = &rate {
        head.insert(0, rate.said.clone());
    }
    head.extend(unit_word.clone().filter(|_| value.is_some()));
    let mut notes = Vec::new();
    if mean {
        let held = shown.iter().map(|&at| rounds[at].values);
        notes.push(match ratio {
            Some(ratio) => ratio.note(table, held),
            None if rate.is_some() => combined_note(true, false, held).replace("is the mean of", "covers"),
            None => combined_note(true, false, held),
        });
        notes.extend(rate.iter().flat_map(|r| r.reasons.iter().cloned()));
    } else {
        notes.push(format!("{} to {}", day_name(first), day_name(last)));
        let counts: Vec<usize> = shown.iter().map(|&at| days_of(at)).collect();
        if counts.windows(2).any(|w| w[0] != w[1]) {
            let each: Vec<String> = shown
                .iter()
                .map(|&at| {
                    let k = of_weekday[at];
                    format!("{k} {}{}", WEEKDAYS[at], if k == 1 { "" } else { "s" })
                })
                .collect();
            notes.push(each.join(", "));
        }
        let mut held: Vec<i64> = days.clone();
        held.sort_unstable();
        held.dedup();
        if held.len() < all_days {
            let k = all_days - held.len();
            let s = if k == 1 { "" } else { "s" };
            notes.push(format!("{k} day{s} with no rows counted as zero"));
        }
    }
    if !empty.is_empty() {
        let named: Vec<String> = empty.iter().map(|&at| full(at)).collect();
        let on = if cycle == Cycle::Weekday { "on" } else { "at" };
        notes.push(format!("no rows {on} {}", named.join(", ")));
    }
    if without > 0 {
        notes.push(format!("{} with no time skipped", plural(without, "row", "rows")));
    }
    if missing > 0 {
        let y = y_name.clone().unwrap_or_default();
        notes.push(format!("{} with no {y} skipped", plural(missing, "row", "rows")));
    }
    if too_large > 0 {
        notes.push(format!("{} beyond 1e300 not shown", plural(too_large, "value", "values")));
    }
    notes.extend(plain_notes(table));

    let slots: Vec<column::CountedSlot> = shown
        .iter()
        .zip(&values)
        .map(|(&at, v)| {
            let short = match cycle {
                Cycle::Weekday => WEEKDAYS[at][..3].to_string(),
                Cycle::Hour => format!("{at:02}"),
            };
            (short, None, full(at), *v)
        })
        .collect();
    let stats: Vec<String> = match opts.stats {
        false => Vec::new(),
        true => shown
            .iter()
            .zip(&values)
            .map(|(&at, v)| {
                let v = v.map_or("no value".to_string(), full_grouped);
                let rows = plural(rounds[at].rows, "row", "rows");
                format!("{}: {v} ({rows}, {} days)", full(at), days_of(at))
            })
            .collect(),
    };
    let gaps: Vec<String> =
        slots.iter().filter(|s| s.3.is_none()).map(|s| s.2.clone()).collect();
    if !gaps.is_empty() {
        notes.push(format!("–: no value in {}", gaps.join(", ")));
    }
    let made = |name: &str, kind, values| Column {
        name: name.to_string(),
        kind,
        values,
        unit: y.and_then(|y| y.unit),
    };
    let value_name = y.map_or("rows", |y| y.name.as_str());
    let bars = Table {
        columns: vec![
            made(kind, Kind::Text, slots.iter().map(|s| Value::Text(s.2.clone())).collect()),
            made(
                value_name,
                Kind::Number,
                slots.iter().map(|s| Value::Num(s.3.unwrap_or(0.0))).collect(),
            ),
        ],
        row_count: slots.len(),
        source_name: table.source_name.clone(),
        notes,
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    let told = y.and_then(|y| called(table, y)).filter(|_| a_rate);
    let titled = told.as_deref().unwrap_or(value_name);
    let mut opts = opts.clone();
    opts.title.get_or_insert_with(|| match cycle {
        Cycle::Weekday => format!("{titled} by weekday"),
        Cycle::Hour => format!("{titled} by hour of the day"),
    });
    // Columns have no room for the counts a rate is read with.
    if target.is_none() && opts.top.is_none() && rate.is_none() {
        let upright = column::Counted {
            slots: &slots,
            head: head.clone(),
            shared: None,
            summary: &sentence,
            unranked: &[],
            stats: stats.clone(),
            lit: None,
            signed: false,
            rule: None,
        };
        let spec = ColumnSpec { name: 0, value: Some(1) };
        if let Some(frame) = column::render_counted(&bars, &spec, &upright, &opts) {
            return Ok(frame);
        }
    }
    if opts.height.is_none() {
        opts.top.get_or_insert(slots.len());
    }
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Given,
        share: false,
        target,
    };
    let written: Vec<(String, String)> =
        named.iter().zip(&labels).map(|(p, l)| (p.0.clone(), l.clone())).collect();
    let told = Told {
        summary: &sentence,
        shared: None,
        open: None,
        unranked: gaps.clone(),
        values: Some(ValuesTold { rates: rate, head, gaps, stats, sum: false, labels: written }),
        empty: Vec::new(),
        lit: None,
        rule: None,
    };
    Ok(render_told(&bars, &ask, &opts, Some(&told))?.0)
}

/// What rows of periods are told that their table does not say.
struct Told<'a> {
    summary: &'a str,
    shared: Option<String>,
    /// The name of the period that is not over.
    open: Option<&'a str>,
    /// The periods that are never the lowest: those not full.
    unranked: Vec<String>,
    /// What bars of a value per period say in place of what counts do.
    values: Option<ValuesTold>,
    /// Periods without rows that are left out.
    empty: Vec<String>,
    /// The bars that are lit in place of the leading one.
    lit: Option<Vec<String>>,
    /// A rule before this bar, and what it says.
    rule: Option<(usize, String)>,
}

struct ValuesTold {
    /// The counts of a rate.
    rates: Option<PeriodRates>,
    /// The first parts of the subtitle.
    head: Vec<String>,
    /// The periods with no value.
    gaps: Vec<String>,
    stats: Vec<String>,
    /// The values add up to a whole.
    sum: bool,
    /// Every bar's value as written, by the bar's name; none for a gap.
    labels: Vec<(String, String)>,
}

/// A number as the stats lines write it: the value formatter, except that no
/// digit of the integer part is rounded away.
pub(crate) fn stat(v: f64) -> String {
    if (999.5..1e15).contains(&v.abs()) {
        group_thousands(&format!("{v:.0}"))
    } else {
        format_value(v)
    }
}

/// How the stats name the bar at an end of the values: `name`, and how many
/// more have the same value. `open`, the period that is not over, is said to be
/// when it is one of them.
pub(super) fn end_name(bars: &[(&str, f64)], end: f64, open: Option<&str>) -> String {
    let mut at = bars.iter().filter(|b| b.1 == end).map(|b| b.0);
    let first = at.next().unwrap_or_default();
    let more = at.count();
    let mut said = match more {
        0 => format!("({first})"),
        _ => format!("({first} and {} more)", group_thousands(&more.to_string())),
    };
    if let Some(open) = open.filter(|&o| bars.iter().any(|b| b.0 == o && b.1 == end)) {
        said.push_str(&format!(" ({} is not over)", open.replace(char::is_control, " ")));
    }
    said
}

/// A total as written: money of a thousand and more whole, else two decimals
/// at most.
fn amount(v: f64, unit: Option<Unit>, word: Option<&str>) -> String {
    let money = matches!(unit, Some(Unit::Prefix(_)));
    let v = match money && v.abs() >= 1000.0 {
        true => v.round(),
        false => (v * 100.0).round() / 100.0,
    };
    let mut text = column::exact(v, unit, None);
    if money && text.split_once('.').is_some_and(|(_, d)| d.len() == 1) {
        text.push('0');
    }
    word.map_or(text.clone(), |w| format!("{text} {w}"))
}

/// The lowercase words of a column's name, `paidBy` being two.
fn name_words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut small = false;
    for c in name.chars() {
        if !c.is_alphanumeric() || c.is_uppercase() && small {
            words.push(String::new());
        }
        small = c.is_lowercase();
        if c.is_alphanumeric() {
            words.last_mut().into_iter().for_each(|w| w.extend(c.to_lowercase()));
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

/// What was done with the money, where the file says: spent by the name of the
/// values, else paid by that or by a column of who paid.
fn paid_word(table: &Table, value: Option<usize>, unit: Option<Unit>) -> Option<&'static str> {
    if !matches!(unit, Some(Unit::Prefix(_))) {
        return None;
    }
    let own = name_words(&table.columns[value?].name);
    let has = |words: &[String], any: &[&str]| words.iter().any(|w| any.contains(&w.as_str()));
    if has(&own, &["spend", "spent", "cost", "costs", "expense", "expenses"]) {
        return Some("spent");
    }
    let paid = |words: &[String]| has(words, &["paid"]);
    let by = table.columns.iter().any(|c| paid(&name_words(&c.name)));
    (paid(&own) || by).then_some("paid")
}

/// Who the total came from: one note, where one column names a few and they
/// share it unevenly. Of several such columns the one that names who is taken;
/// with none or two of those, nothing is said.
fn split_note(
    table: &Table,
    name: usize,
    value: usize,
    total: f64,
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<String> {
    const FLAGS: [&str; 8] = ["yes", "no", "true", "false", "y", "n", "0", "1"];
    const DATES: [&str; 6] = ["date", "day", "week", "month", "quarter", "year"];
    let parts = |i: usize| -> Option<Vec<(String, f64)>> {
        let column = &table.columns[i];
        let words = name_words(&column.name);
        if i == name || i == value || column.kind != Kind::Text || column.name.contains('=') {
            return None;
        }
        if words.iter().any(|w| w == "id" || DATES.contains(&w.as_str())) {
            return None;
        }
        let mut parts: Vec<(String, f64, usize)> = Vec::new();
        for row in 0..table.row_count {
            let Value::Text(text) = &column.values[row] else {
                return None;
            };
            let at = match parts.iter().position(|p| p.0 == *text) {
                Some(at) => at,
                None if parts.len() < 6 => {
                    parts.push((text.clone(), 0.0, 0));
                    parts.len() - 1
                }
                None => return None,
            };
            if let Value::Num(v) = table.columns[value].values[row] {
                parts[at].1 += v;
            }
            parts[at].2 += 1;
        }
        let flag = |p: &(String, f64, usize)| FLAGS.contains(&p.0.to_lowercase().as_str());
        if parts.len() < 2 || parts.iter().any(|p| p.2 < 2 || p.1 < 0.0 || flag(p)) {
            return None;
        }
        // Every part of the total, and nothing else.
        let sum: f64 = parts.iter().map(|p| p.1).sum();
        ((sum - total).abs() <= total.abs() * 1e-9)
            .then(|| parts.into_iter().map(|p| (p.0, p.1)).collect())
    };
    let mut found: Vec<(usize, Vec<(String, f64)>)> =
        (0..table.columns.len()).filter_map(|i| parts(i).map(|p| (i, p))).collect();
    if found.len() > 1 {
        const WHO: [&str; 5] = ["by", "who", "payer", "owner", "buyer"];
        found.retain(|f| {
            name_words(&table.columns[f.0].name).iter().any(|w| WHO.contains(&w.as_str()))
        });
    }
    let [(i, parts)] = &mut found[..] else {
        return None;
    };
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top = parts.first()?.1;
    if top * parts.len() as f64 <= 1.5 * total {
        return None;
    }
    let each: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(k, (who, v))| {
            let who = who.replace(char::is_control, " ");
            // The unit's word is said once.
            let sum = amount(*v, unit, word.filter(|_| k == 0));
            match k {
                0 => format!("{who} {sum} ({})", words::percent(v / total * 100.0)),
                _ => format!("{who} {sum}"),
            }
        })
        .collect();
    let head = table.columns[*i].name.replace('_', " ");
    Some(format!("by {head}: {}", each.join(", ")))
}

fn adds_to_total(column: Option<&Column>, unit: Option<Unit>, mean: bool, shared: usize) -> bool {
    !mean && column.is_some_and(|c| totals(c, unit, mean) && (shared > 0 || fold::adds_up(&c.name, unit)))
}

/// Whether the bars of a column add up to a total worth saying: not means,
/// ratios or whatever [`fold::never_adds`].
pub(crate) fn totals(column: &Column, unit: Option<Unit>, mean: bool) -> bool {
    !mean && !is_ratio(&column.name) && !fold::never_adds(&column.name, unit)
}

/// How the header of the stats counts its bars and names their mean: `n=` and
/// `mean=`, but where a bar is made of several rows, or the bars add up to
/// nothing, the mean is said to be that of the bars.
pub(super) fn counted_bars(n: usize, rows: usize, adds: bool) -> (String, &'static str) {
    if adds && rows == n {
        (format!("n={n}"), "mean")
    } else {
        let s = if rows == 1 { "" } else { "s" };
        let rows = group_thousands(&rows.to_string());
        (format!("bars={n} from {rows} row{s}"), "mean of the bars")
    }
}

/// A summary of the bars shown, in the line chart's style, then each bar.
/// `open` is the name of the period that is not over.
fn stats(
    value: &str,
    names: &[String],
    values: &[f64],
    open: Option<&str>,
    (rows, adds): (usize, bool),
) -> Vec<String> {
    let n = values.len();
    // The first of equal extremes.
    let pick = |better: fn(f64, f64) -> bool| {
        (1..n).fold(0, |m, i| if better(values[i], values[m]) { i } else { m })
    };
    let (low, high) = (pick(|a, b| a < b), pick(|a, b| a > b));
    let sum: f64 = values.iter().sum();
    let mean: f64 = values.iter().map(|v| v / n as f64).sum();
    let value = value.replace(char::is_control, " ");
    let (count, of) = counted_bars(n, rows, adds);
    let bars: Vec<(&str, f64)> =
        names.iter().map(String::as_str).zip(values.iter().copied()).collect();
    let mut lines = vec![format!(
        "{value}: {count} min={} {} max={} {} {of}={}{}",
        full_grouped(values[low]),
        end_name(&bars, values[low], open),
        full_grouped(values[high]),
        end_name(&bars, values[high], None),
        full_grouped(derived(mean)),
        if adds { format!(" sum={}", full_grouped(tidy(sum))) } else { String::new() }
    )];
    lines.extend(
        names
            .iter()
            .zip(values)
            .map(|(name, &v)| format!("{name}: {}", full_grouped(v))),
    );
    lines.push(crate::stats::bar_totals(names, values, (low, high), open, adds));
    lines
}

/// The order of the bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    /// That of the names when they have one, as months do; else largest first.
    #[default]
    Auto,
    Largest,
    /// As in the file.
    Given,
}

/// Everything a bar chart can be asked for.
#[derive(Debug, Clone)]
pub struct BarAsk {
    pub name: usize,
    /// `None` counts the rows of each name.
    pub value: Option<usize>,
    pub order: Order,
    /// Print each bar's share of the total. Counted rows do so unasked.
    pub share: bool,
    /// A line across every bar, zero or above: an SLO, a limit.
    pub target: Option<f64>,
}

impl From<&BarSpec> for BarAsk {
    fn from(spec: &BarSpec) -> Self {
        BarAsk {
            name: spec.name,
            value: spec.value,
            order: if spec.sort { Order::Largest } else { Order::Auto },
            share: false,
            target: None,
        }
    }
}

/// The fewest bars whose rising values make the file's order worth keeping.
const A_RUN: usize = 5;

/// Whether the values only rise, over enough bars, in the order they came.
/// (Falling values keep that order when sorted anyway.)
fn climbs(bars: &[(String, f64)]) -> bool {
    bars.len() >= A_RUN
        && bars.windows(2).all(|w| w[0].1 <= w[1].1)
        && bars[0].1 < bars[bars.len() - 1].1
}

/// Time names as a time axis would write them.
struct Times {
    /// From the label rows are grouped by to the name printed.
    names: HashMap<String, String>,
    /// What every name leaves unsaid: the year or the day they share.
    shared: Option<String>,
    /// The labels, earliest first.
    order: Vec<String>,
}

fn times(column: &Column, zone: &Zone) -> Option<Times> {
    let naive = !column
        .values
        .iter()
        .any(|v| matches!(v, Value::Time { naive: false, .. }));
    let zone = if naive { Zone::Utc } else { zone.clone() };
    let mut rows: Vec<(i64, String)> = column
        .values
        .iter()
        .enumerate()
        .filter_map(|(row, v)| match v {
            Value::Time { ms, .. } => Some((*ms, name_of(column, row))),
            _ => None,
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let grain = Grain::of(rows.iter().map(|r| r.0), &zone);
    let at = |ms: i64| DateTime::from_ms(zone.wall_ms(ms));
    let (first, last) = (at(rows.first()?.0), at(rows.last()?.0));
    let one_year = first.year == last.year;
    let one_day = one_year && (first.month, first.day) == (last.month, last.day);
    let written = column.written();
    let write = |ms: i64| {
        if let Some((name, year)) = written.period(zone.wall_ms(ms)) {
            return format!("{name} {year}");
        }
        let d = at(ms);
        let month = month_year(&d);
        let month = month.split(' ').next().unwrap_or_default();
        let clock = if grain == Grain::Fine {
            format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second)
        } else {
            format!("{:02}:{:02}", d.hour, d.minute)
        };
        match grain {
            Grain::Year => d.year.to_string(),
            Grain::Month if one_year => month.to_string(),
            Grain::Month => month_year(&d),
            Grain::Day if one_year => month_day(&d),
            Grain::Day => full_date(&d),
            _ if one_day => clock,
            _ if one_year => format!("{}, {clock}", month_day(&d)),
            _ => format!("{}, {clock}", full_date(&d)),
        }
    };
    let shared = match grain {
        _ if written != Written::Date => None,
        Grain::Year => None,
        Grain::Month | Grain::Day => one_year.then(|| first.year.to_string()),
        _ if one_day => Some(full_date(&first)),
        _ => one_year.then(|| first.year.to_string()),
    };
    let mut order: Vec<String> = Vec::new();
    let mut names = HashMap::new();
    for (ms, label) in rows {
        names.entry(label).or_insert_with_key(|label| {
            order.push(label.clone());
            write(ms)
        });
    }
    Some(Times {
        names,
        shared,
        order,
    })
}

/// Sort with the leading end first; rows alike keep their order.
fn by_value(bars: &mut [(String, f64)], lead: End) {
    bars.sort_by(|a, b| match lead {
        End::Highest => b.1.total_cmp(&a.1),
        End::Lowest => a.1.total_cmp(&b.1),
    });
}

/// Times run as they came when that is one way, else earliest first.
fn arrange_times(bars: &mut [(String, f64)], order: Order, times: &Times, lead: End) -> (bool, bool) {
    if order == Order::Largest {
        by_value(bars, lead);
        return (bars.len() > 1, false);
    }
    let place: HashMap<&str, usize> = times
        .order
        .iter()
        .enumerate()
        .map(|(i, label)| (label.as_str(), i))
        .collect();
    let of = |b: &(String, f64)| place.get(b.0.as_str()).copied().unwrap_or(usize::MAX);
    let one_way = bars.windows(2).all(|w| of(&w[0]) <= of(&w[1]))
        || bars.windows(2).all(|w| of(&w[0]) >= of(&w[1]));
    if order == Order::Auto && !one_way {
        bars.sort_by_key(of);
    }
    (false, true)
}

/// Put `(name, value)` rows in order. Returns whether they are now sorted by
/// value, and whether the names have an order of their own.
fn arrange(bars: &mut [(String, f64)], order: Order, lead: End) -> (bool, bool) {
    let names: Vec<String> = bars.iter().map(|b| b.0.clone()).collect();
    let natural = order::natural(&names);
    let ordered = natural.is_some();
    match (order, natural) {
        (Order::Given, _) => (false, ordered),
        (Order::Auto, Some(places)) => {
            let sorted: Vec<(String, f64)> = places.iter().map(|&i| bars[i].clone()).collect();
            bars.clone_from_slice(&sorted);
            (false, true)
        }
        (Order::Auto | Order::Largest, _) => {
            by_value(bars, lead);
            (bars.len() > 1, false)
        }
    }
}

/// Whether a column of this name holds counts, which add up to a whole.
pub(super) fn counts(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    matches!(name.as_str(), "n" | "count" | "counts" | "total" | "occurrences" | "votes")
        || name.ends_with("_count")
        || name.starts_with("num_")
}

pub fn render(table: &Table, spec: &BarSpec, opts: &Options) -> Result<(Frame, BarMeta)> {
    render_ask(table, &BarAsk::from(spec), opts)
}

/// Upright columns for a short series over dates or steps, as long as each can
/// carry its value; else rows.
pub fn chart(table: &Table, ask: &BarAsk, opts: &Options) -> Result<Frame> {
    let spec = ColumnSpec {
        name: ask.name,
        value: ask.value,
    };
    let plain = ask.order == Order::Auto && !ask.share && ask.target.is_none() && opts.top.is_none() && opts.order.is_empty() && opts.intervals.is_empty();
    match column::render(table, &spec, opts).filter(|_| plain) {
        Some((frame, _)) => Ok(frame),
        None => Ok(render_ask(table, ask, opts)?.0),
    }
}

pub fn render_ask(table: &Table, ask: &BarAsk, opts: &Options) -> Result<(Frame, BarMeta)> {
    render_told(table, ask, opts, None)
}

fn render_told(
    table: &Table,
    ask: &BarAsk,
    opts: &Options,
    told: Option<&Told>,
) -> Result<(Frame, BarMeta)> {
    let inner = opts.content();
    let (mut frame, mut meta) = draw(table, ask, &inner, told)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(table, ask, &inner.without_summary(), told)?;
    }
    let by = opts.card(&mut frame);
    for bar in &mut meta.bars {
        bar.row += by;
    }
    meta.zero += by;
    Ok((frame, meta))
}

/// The bars the sentence leads with, to stand out by their colour: all that
/// are at the leading end, none where every bar is alike. A name in `unranked`
/// is not ranked.
fn leaders(bars: &[(String, f64)], lead: End, unranked: &[String]) -> Vec<String> {
    let ranked = || bars.iter().filter(|b| !unranked.contains(&b.0));
    let end = ranked().map(|b| b.1).fold(None, |m: Option<f64>, v| {
        Some(m.map_or(v, |m| match lead {
            End::Highest => m.max(v),
            End::Lowest => m.min(v),
        }))
    });
    let alike = bars.windows(2).all(|w| w[0].1 == w[1].1);
    match end.filter(|_| !alike) {
        Some(end) => ranked().filter(|b| b.1 == end).map(|b| b.0.clone()).collect(),
        None => Vec::new(),
    }
}

/// Names past this many, with no order of their own, are a long list: its
/// leading ones are drawn and the rest told in one row.
const LONG: usize = 20;
const LONG_SHOWN: usize = 12;
/// A rate over fewer than this many says little.
const FEW: u64 = 20;

/// Each name's two counts, and what the lower one of them counts.
type Rates = (HashMap<String, (u64, u64)>, String);

/// A computed ratio as written: three significant figures at most, those
/// within a tenth of the largest with the decimals it needs. A target keeps
/// its own text.
fn three_figures(values: &[f64], targets: &[f64], labels: Vec<String>, unit: Option<Unit>) -> Vec<String> {
    let most = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let decimals = |v: f64| (2 - v.abs().log10().floor() as i32).clamp(0, 12) as usize;
    values
        .iter()
        .zip(labels)
        .map(|(&v, label)| {
            // Thousands and more are written short already.
            if v == 0.0 || v.abs() >= 1000.0 || targets.contains(&v) {
                return label;
            }
            let shared = if v.abs() * 10.0 >= most && most < 1000.0 { most } else { v };
            let mut d = decimals(shared);
            if matches!(unit, Some(Unit::Prefix(_))) && v.abs() >= 0.005 {
                d = d.min(2);
            }
            let power = 10f64.powi(d as i32);
            // Half goes up, past what binary arithmetic loses.
            let rounded = (v.abs() * power * (1.0 + 1e-12) + 0.5).floor() / power;
            let text = format!("{rounded:.d$}");
            let text = unit.map_or(text.clone(), |u| u.apply(&text));
            format!("{}{text}", if v < 0.0 { "−" } else { "" })
        })
        .collect()
}

/// The fewest cells the bars of a ratio keep beside the two columns it is of.
const PARTS_LEAST: usize = 24;
/// The most cells the head over one of them takes.
const PART_HEAD: usize = 10;

/// The heads of the two columns of a ratio, and each name's two values.
type Parts = ([String; 2], HashMap<String, [String; 2]>);

/// A column's name as the head over its values: its unit without brackets, the
/// last words where all do not fit.
fn part_head(name: &str) -> String {
    let plain = name.replace(['(', ')', '[', ']'], " ").replace(char::is_control, " ").to_lowercase();
    let words: Vec<&str> = plain
        .split(['_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "usd" => "$",
            "eur" => "€",
            "gbp" => "£",
            w => w,
        })
        .collect();
    let from = (0..words.len())
        .find(|&i| str_width(&words[i..].join(" ")) <= PART_HEAD)
        .unwrap_or(words.len().saturating_sub(1));
    truncate(&words[from..].join(" "), PART_HEAD)
}

/// The two columns a ratio is of, for bars of one row to a name: their heads
/// and each name's two values as the file has them.
fn ratio_parts(table: &Table, name: usize, value: usize) -> Option<Parts> {
    let ratio = ratio_of(table, value)?;
    let sides = [ratio.over, ratio.under];
    let heads = sides.map(|c| part_head(&table.columns[c].name));
    let mut held = HashMap::new();
    for row in 0..table.row_count {
        let said = sides.map(|c| match &table.columns[c].values[row] {
            Value::Num(v) => full_grouped(*v),
            _ => "–".to_string(),
        });
        held.insert(name_of(&table.columns[name], row), said);
    }
    Some((heads, held))
}

/// Percents of a rate as written: with one decimal where the largest is 10 or
/// more, else as they are, with two at most.
fn rate_labels(values: &[f64], labels: Vec<String>) -> Vec<String> {
    if values.iter().all(|v| v.abs() < 10.0) {
        return labels;
    }
    values
        .iter()
        .zip(labels)
        .map(|(&v, label)| {
            // Half goes up, past what binary arithmetic loses.
            let one = format!("{:.1}%", (v * 10.0 + 1e-7).round() / 10.0);
            // What is not nothing never reads as nothing.
            match v > 0.0 && one == "0.0%" {
                true => label,
                false => one,
            }
        })
        .collect()
}

/// What bars of the rate of a yes-or-no column per period are told of.
struct PeriodRates {
    /// `percent of rows where Status is No-show`.
    said: String,
    rates: Rates,
    head: Option<String>,
    /// What says the rows behind the matched ones.
    reasons: Vec<String>,
}

impl PeriodRates {
    /// The sentence of bars by name, the highest with its counts and the other
    /// end.
    fn sentence(
        &self,
        pairs: &[(&str, f64)],
        (lead, better): (End, Option<Better>),
        kind: &str,
        show: &dyn Fn(f64) -> String,
    ) -> String {
        let (top, most) = summary::holders(pairs, lead == End::Highest);
        let who = summary::sharers(&top, pairs.len());
        let counts = match top[..] {
            [one] => self.rates.0.get(one).map_or_else(String::new, |&(a, b)| {
                format!(" ({} of {})", group_thousands(&a.to_string()), group_thousands(&b.to_string()))
            }),
            _ => " each".to_string(),
        };
        if pairs.len() == 1 {
            return format!("{who}: {}{counts}", show(most));
        }
        if pairs.iter().all(|p| p.1 == most) {
            return format!("every {kind} has {}", show(most));
        }
        let far = if lead == End::Highest { End::Lowest } else { End::Highest };
        let (others, v) = summary::holders(pairs, far == End::Highest);
        format!(
            "{who} {} {} at {}{counts}; {} {} {} at {}",
            if top.len() > 1 { "are" } else { "is" },
            words::end_word(lead, better),
            show(most),
            summary::sharers(&others, pairs.len()),
            if others.len() > 1 { "are" } else { "is" },
            words::end_word(far, better),
            show(v)
        )
    }
}

/// The rate of `y` in each period, from the rows of it that have a value and
/// those of them that match.
fn period_rates(
    table: &Table,
    time: usize,
    y: usize,
    periods: impl Iterator<Item = (String, u64, u64)>,
) -> Option<PeriodRates> {
    let column = &table.columns[y];
    let (of, value) = yes_no_of(table, column)?;
    let counts = periods.filter(|p| p.2 > 0).map(|p| (p.0, (p.1, p.2))).collect();
    Some(PeriodRates {
        said: format!("percent of rows where {} is {value}", words::spaced(of, None)),
        rates: (counts, "rows".to_string()),
        head: counts_head(table, column),
        reasons: reasons(table, time, column, None),
    })
}

/// The two counts each name's rate is made of, and what the lower one counts:
/// for a ratio of two columns of counts, shown in percent, with one row to a
/// name.
fn rate_counts(table: &Table, name: usize, value: usize, pooled: bool) -> Option<Rates> {
    let column = &table.columns[value];
    if yes_no_of(table, column).is_some() {
        let mut counts: HashMap<String, (u64, u64)> = HashMap::new();
        for (row, value) in column.values.iter().enumerate() {
            if let Value::Num(v) = *value {
                let count = counts.entry(name_of(&table.columns[name], row)).or_default();
                count.0 += u64::from(v > 0.0);
                count.1 += 1;
            }
        }
        return Some((counts, "rows".to_string()));
    }
    column.name.strip_suffix(IN_PERCENT)?;
    let ratio = ratio_of(table, value)?;
    let (a, b) = (&table.columns[ratio.over], &table.columns[ratio.under]);
    let mut counts: HashMap<String, (u64, u64)> = HashMap::new();
    let mut seen = HashSet::new();
    for row in 0..table.row_count {
        let key = name_of(&table.columns[name], row);
        let first = seen.insert(key.clone());
        let (Value::Num(x), Value::Num(y)) = (&a.values[row], &b.values[row]) else {
            continue;
        };
        let count = |v: f64| v >= 0.0 && v.fract() == 0.0 && v < 1e15;
        if !first && !pooled {
            // Several rows to a name: a mean of rates has no counts.
            return None;
        }
        if count(*x) && count(*y) && x <= y {
            let held = counts.entry(key).or_default();
            held.0 += *x as u64;
            held.1 += *y as u64;
        } else {
            return None;
        }
    }
    Some((counts, words::spaced(&b.name, None)))
}

/// What the column of a rate's counts holds: `failed of jobs` for a value of
/// rows that have ids, `crashes of sessions` for two columns.
fn counts_head(table: &Table, column: &Column) -> Option<String> {
    if let Some((_, value)) = yes_no_of(table, column) {
        let noun = table.columns.iter().find_map(|c| {
            let name = c.name.trim();
            let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase());
            let word = match name.strip_suffix("_id") {
                Some(word) => word,
                None => name,
            };
            let mut seen = HashSet::new();
            let ids = (plain || name.ends_with("_id"))
                && c.values.len() > 1
                && numbering(c).is_some()
                && (0..c.values.len()).all(|r| seen.insert(c.label(r)));
            ids.then(|| if word.ends_with('s') { word.to_string() } else { format!("{word}s") })
        });
        let value = called(table, column).unwrap_or_else(|| value.to_string());
        return Some(format!("{value} of {}", noun.unwrap_or_else(|| "rows".to_string())));
    }
    let (a, b) = column.name.strip_suffix(IN_PERCENT)?.split_once(" / ")?;
    Some(format!("{} of {}", words::spaced(a, None), words::spaced(b, None)))
}

/// The most values of a column of reasons that are named, the most such
/// columns, and the longest a value is written.
const TOLD: usize = 3;
const REASON_COLUMNS: usize = 2;
const REASON_CELLS: usize = 40;
/// Points by which the lit name's share of a value tells something more.
const APART: usize = 10;

/// What a text column says of the rows a rate counts, where it is all but
/// theirs: filled in at least half of them and in under one in twenty of the
/// others. `reason, where status is failed: jam 41, ...`, then the same of
/// the lit name where its commonest value is another, or has a larger share.
pub(super) fn reasons(table: &Table, name: usize, value: &Column, lit: Option<&str>) -> Vec<String> {
    let Some((of, matched_value)) = yes_no_of(table, value) else {
        return Vec::new();
    };
    let matched: Vec<usize> = (0..table.row_count)
        .filter(|&r| matches!(value.values[r], Value::Num(v) if v > 0.0))
        .collect();
    let others: Vec<usize> = (0..table.row_count)
        .filter(|&r| matches!(value.values[r], Value::Num(v) if v == 0.0))
        .collect();
    let text = |c: &Column, r: usize| match &c.values[r] {
        Value::Text(s) if !s.trim().is_empty() => Some(s.trim().replace(char::is_control, " ")),
        _ => None,
    };
    // Commonest first, equal ones as they came.
    let commonest = |c: &Column, rows: &[usize]| {
        let mut counts: Vec<(String, usize)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for value in rows.iter().filter_map(|&r| text(c, r)) {
            let i = *at.entry(value.clone()).or_insert_with(|| {
                counts.push((value, 0));
                counts.len() - 1
            });
            counts[i].1 += 1;
        }
        counts.sort_by_key(|c| std::cmp::Reverse(c.1));
        counts
    };
    let said = |v: &str| truncate(v, REASON_CELLS);
    table
        .columns
        .iter()
        .enumerate()
        .filter(|&(i, c)| {
            i != name && c.kind == Kind::Text && c.name != of && id_name(&c.name).is_none()
        })
        .filter_map(|(_, c)| {
            let held = matched.iter().filter(|&&r| text(c, r).is_some()).count();
            let elsewhere = others.iter().filter(|&&r| text(c, r).is_some()).count();
            if held == 0 || held * 2 < matched.len() || elsewhere * 20 >= others.len().max(1) {
                return None;
            }
            // Values that never come twice are ids, or remarks of their own.
            let all = commonest(c, &matched);
            let top: Vec<&(String, usize)> = all.iter().take(TOLD).filter(|v| v.1 > 1).collect();
            let first = top.first()?;
            let mut note = format!(
                "{}, where {} is {matched_value}: {}",
                words::spaced(&c.name, None),
                words::spaced(of, None),
                top.iter()
                    .map(|v| format!("{} {}", said(&v.0), group_thousands(&v.1.to_string())))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if held < matched.len() {
                let none = group_thousands(&(matched.len() - held).to_string());
                note.push_str(&format!("; {none} give none"));
            }
            let mut notes = vec![note];
            if let Some(lit) = lit {
                let own: Vec<usize> = matched
                    .iter()
                    .copied()
                    .filter(|&r| name_of(&table.columns[name], r) == lit)
                    .collect();
                if let Some((value, k)) = commonest(c, &own).into_iter().next() {
                    let overall = all.iter().find(|v| v.0 == value).map_or(0, |v| v.1);
                    let another = value != first.0;
                    let larger = k * 100 >= own.len() * (overall * 100 / matched.len() + APART);
                    if k > 1 && own.len() < matched.len() && (another || larger) {
                        notes.push(format!(
                            "{}: {} {} of {}",
                            lit.replace(char::is_control, " "),
                            said(&value),
                            group_thousands(&k.to_string()),
                            group_thousands(&own.len().to_string())
                        ));
                    }
                }
            }
            Some(notes)
        })
        .take(REASON_COLUMNS)
        .flatten()
        .collect()
}

/// The note on names whose rate rests on few.
fn few_note(names: &[(String, f64)], counts: &HashMap<String, (u64, u64)>, what: &str) -> Option<String> {
    let few: Vec<(&str, u64)> = names
        .iter()
        .filter_map(|b| Some((b.0.as_str(), counts.get(&b.0)?.1)))
        .filter(|f| f.1 < FEW)
        .collect();
    let generic = matches!(what, "total" | "n" | "count");
    let what = if generic { "rows" } else { what };
    match few[..] {
        [] => None,
        _ if few.len() <= 3 => {
            let each: Vec<String> = few
                .iter()
                .map(|&(name, k)| {
                    let what = match k {
                        1 => what.strip_suffix('s').unwrap_or(what),
                        _ => what,
                    };
                    match generic {
                        true => format!("{name}'s rate rests on only {k}"),
                        false => format!("{name} has only {k} {what}"),
                    }
                })
                .collect();
            Some(each.join(", "))
        }
        _ => Some(match generic {
            true => format!("{} rates rest on under {FEW}", few.len()),
            false => format!("{} names have under {FEW} {what}", few.len()),
        }),
    }
}

fn draw(
    table: &Table,
    ask: &BarAsk,
    opts: &Options,
    told: Option<&Told>,
) -> Result<(Frame, BarMeta)> {
    let width = opts.width;
    let spec = BarSpec {
        name: ask.name,
        value: ask.value,
        sort: false,
    };
    let mut data = gather(table, &spec, usize::MAX, opts)?;
    if data.mean && ask.share {
        return Err(Error::new("--share does not apply to means")
            .hint("add --sum for totals, or drop --share"));
    }
    // Spending written as negative amounts is ranked by its size, the sign
    // kept in every number.
    let money = match &opts.unit {
        Some(u) => matches!(Unit::from_symbol(u), Some(Unit::Prefix(_))),
        None => ask.value.is_some_and(|c| matches!(table.columns[c].unit, Some(Unit::Prefix(_)))),
    };
    // Amounts that add up are sizes with or without a unit; levels are not.
    let amounts = money
        || ask.value.is_some_and(|c| !data.mean && fold::adds_up(&table.columns[c].name, None));
    let by_size = amounts
        && ask.value.is_some()
        && told.is_none()
        && ask.target.is_none()
        && !opts.asked()
        && data.bars.iter().all(|b| b.1 <= 0.0)
        && data.bars.iter().any(|b| b.1 < 0.0);
    if by_size {
        for bar in &mut data.bars {
            bar.1 = -bar.1 + 0.0;
        }
    }
    // A ratio of tiny values per something is said per thousand or million of
    // it: `74.3 km per $1,000`.
    let per_many = ask
        .value
        .filter(|&v| told.is_none() && ask.target.is_none() && ratio_of(table, v).is_some())
        .and_then(|_| {
            let most = data.bars.iter().fold(0.0f64, |m, b| m.max(b.1.abs()));
            scaled_per(opts.unit.as_deref()?, most)
        });
    if let Some(per) = &per_many {
        for bar in &mut data.bars {
            bar.1 = derived(bar.1 * per.times);
        }
    }
    let times = times(&table.columns[ask.name], &opts.zone);
    // A file whose values only rise is kept so, where every bar fits.
    let fits = opts
        .top
        .unwrap_or(DEFAULT_TOP)
        .min(opts.height.map_or(usize::MAX, |h| h.saturating_sub(7)));
    let lead = opts.leading();
    // A long list is not kept in the file's order for rising values: its
    // leading end is what is drawn.
    let natural = times.is_some() || {
        let names: Vec<String> = data.bars.iter().map(|b| b.0.clone()).collect();
        order::natural(&names).is_some()
    };
    let long =
        !natural && opts.order.is_empty() && ask.order != Order::Given && opts.top.is_none() && data.bars.len() > LONG;
    let (sorted, ordered) = match &times {
        Some(times) => arrange_times(&mut data.bars, ask.order, times, lead),
        None => {
            let names: Vec<String> = data.bars.iter().map(|b| b.0.clone()).collect();
            let kept = ask.order == Order::Auto
                && !opts.asked()
                && !long
                && data.bars.len() <= fits
                && climbs(&data.bars)
                && order::natural(&names).is_none();
            if kept {
                (false, true)
            } else {
                arrange(&mut data.bars, ask.order, lead)
            }
        }
    };
    order::listed(&mut data.bars, &opts.order, |b| &b.0);
    let (sorted, ordered) = if opts.order.is_empty() { (sorted, ordered) } else { (false, true) };
    if !opts.intervals.is_empty() && (!data.mean || data.ratio.is_some()) {
        return Err(Error::new("--ci is the interval of a mean, and these bars are none").hint("add --mean"));
    }
    let spread: Vec<Option<Interval>> = data.bars.iter().map(|b| opts.intervals.get(&b.0).copied()).collect();
    let held: Vec<usize> = data.bars.iter().map(|b| data.held[&b.0]).collect();
    let told_rates = told.and_then(|t| t.values.as_ref()).and_then(|v| v.rates.as_ref());
    let rates = match told_rates {
        Some(told) => Some(told.rates.clone()),
        None => ask
            .value
            .filter(|_| told.is_none())
            .and_then(|value| rate_counts(table, ask.name, value, data.ratio.is_some())),
    };
    if let Some(times) = &times {
        for bar in &mut data.bars {
            if let Some(name) = times.names.get(&bar.0) {
                bar.0.clone_from(name);
            }
        }
    }

    // The name of the bar whose period is not over.
    let open = open_row(&table.columns[ask.name], &opts.zone).map(|row| {
        let name = name_of(&table.columns[ask.name], row);
        times.as_ref().and_then(|t| t.names.get(&name).cloned()).unwrap_or(name)
    });

    let column = ask.value.map(|c| &table.columns[c]);
    let (unit, unit_word) = match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, symbol.is_none().then(|| u.clone()))
        }
        None => (column.and_then(|c| c.unit), None),
    };
    let unit_word = unit_word.filter(|u| !u.is_empty());
    let unit_word = per_many.as_ref().map(|p| p.unit.clone()).or(unit_word);
    let computed = told.is_none() && ask.value.is_some_and(|v| ratio_of(table, v).is_some());
    // The labels of values: of a scaled ratio with shared decimals. Sizes
    // are written as money is, unit or none: whole where they are large.
    let written = |values: &[f64], targets: &[f64], under: f64| match &per_many {
        Some(per) => values
            .iter()
            .map(|&v| per.label(v))
            .collect(),
        None if by_size && unit.is_none() => {
            bar_labels(values, Unit::from_symbol("$"), targets, under)
                .into_iter()
                .map(|label| label.replacen('$', "", 1))
                .collect()
        }
        None if rates.is_some() && unit == Some(Unit::Percent) => {
            rate_labels(values, bar_labels(values, unit, targets, under))
        }
        None if computed && unit != Some(Unit::Percent) => {
            three_figures(values, targets, bar_labels(values, unit, targets, under), unit)
        }
        None => bar_labels(values, unit, targets, under),
    };
    let total: f64 = data.bars.iter().map(|b| b.1).sum();
    let whole = total > 0.0 && total.is_finite() && data.bars.iter().all(|b| b.1 >= 0.0);
    if ask.share && !whole {
        let why = if total == 0.0 {
            "every value is zero, so there is no total to take shares of"
        } else {
            "some values are negative, so shares of the total do not hold"
        };
        return Err(Error::new(format!("--share does not apply: {why}"))
            .hint("drop --share to draw the bars without shares"));
    }
    let share = whole && data.bars.len() > 1 && (ask.share || ask.value.is_none());
    // Whether the values come to a total worth saying.
    let adds = !data.mean
        && column.is_none_or(|c| {
            totals(c, unit, data.mean) && (data.shared_rows > 0 || fold::adds_up(&c.name, unit))
        });
    let stepped = ask.value.and_then(|_| {
        let spec = ColumnSpec {
            name: ask.name,
            value: ask.value,
        };
        column::is_steps(table, &spec, opts)
    });
    let value_told = told.and_then(|t| t.values.as_ref());
    // Whole numbers only where they leave the names and the bars their room.
    let under = {
        let under = WHOLE;
        let values: Vec<f64> = data.bars.iter().map(|b| b.1).collect();
        let name = data.bars.iter().map(|b| str_width(&b.0)).max().unwrap_or(0);
        let label = written(&values, ask.target.as_slice(), under);
        let label = label.iter().map(|l| str_width(l)).max().unwrap_or(0);
        let share = if share { 6 } else { 0 };
        if name + label + share + MIN_BAR_CELLS + 4 <= width { under } else { 0.0 }
    };
    // What the values are, where nothing else says it.
    let measured = column
        .filter(|_| told.is_none() && opts.unit.is_none())
        .map(|c| words::spaced(&c.name, None));
    // What sums of one unit come to, said in the sentence.
    let summed = (told.is_none()
        && !by_size
        && ask.value.is_some()
        && times.is_none()
        && per_many.is_none()
        && !computed
        && adds
        && whole
        && data.bars.len() > 1)
        .then(|| amount(total, unit, unit_word.as_deref()));
    // The word for money paid out, where the file has one.
    let paid = paid_word(table, ask.value, unit);
    // The sentence speaks of every bar; its numbers are written on the scale
    // of the bars shown.
    let sentence = |shown: &[f64]| {
        if data.too_large > 0 {
            return String::new();
        }
        let rows: Vec<(&str, f64)> = data.bars.iter().map(|b| (b.0.as_str(), b.1)).collect();
        let bare = |v: f64| {
            // The target keeps its own text; a value is written as its bar is.
            let text = if ask.target == Some(v) {
                written(&[v], &[v], under).pop()
            } else {
                let mut all = shown.to_vec();
                all.push(v);
                written(&all, ask.target.as_slice(), under).pop()
            };
            text.unwrap_or_default()
        };
        let show = |v: f64| match &unit_word {
            Some(word) => format!("{} {word}", bare(v)),
            None => bare(v),
        };
        if let Some(told) = told {
            return told.summary.to_string();
        }
        // A period that has a bar, and so is among the rows.
        let open = open.as_deref().filter(|name| rows.iter().any(|r| r.0 == *name));
        if by_size {
            let held = (long && adds && whole && shown.len() < data.bars.len())
                .then(|| (shown.len(), shown.iter().sum::<f64>() / total * 100.0));
            return sizes_said(&rows, ask.share && share, held, &show);
        }
        let said = match ask.target {
            Some(limit) => {
                let what = match opts.better {
                    Some(Better::Higher) => "target",
                    _ => "limit",
                };
                words::limit(&rows, limit, what, &show)
            }
            None => match stepped {
                Some(doses) if !sorted && !opts.asked() => {
                    summary::column_ends(&rows, open, &show)
                        .unwrap_or_else(|| words::columns(&rows, doses, &show))
                }
                _ => {
                    let of = |name: &str| rates.as_ref().and_then(|r| r.0.get(name).copied());
                    let rank = words::Rank {
                        ordered: ordered && !sorted,
                        open,
                        counted: ask.value.is_none().then(|| unit_word.as_deref().unwrap_or("rows")),
                        share: ask.share && share,
                        top3: long && adds && whole,
                        counts: Some(&of),
                        // How much the bars of a long list hold.
                        held: (long && adds && whole && shown.len() < data.bars.len())
                            .then(|| (shown.len(), shown.iter().sum::<f64>() / total * 100.0)),
                        ..words::Rank::of(lead, opts.better)
                    };
                    words::ranking(&rows, &rank, &show, &bare)
                }
            },
        };
        let said = match &summed {
            Some(sum) if said.contains(" of the total") => {
                let of = match paid {
                    Some(word) => format!(" of the {sum} {word}"),
                    None if unit_word.is_some() => format!(" of the {sum}"),
                    None => format!(" of the {sum} in all"),
                };
                said.replacen(" of the total", &of, 1)
            }
            // Where bars are left out, their note says it.
            Some(sum) if !said.is_empty() && shown.len() == data.bars.len() => match paid {
                Some(word) => format!("{said}; {sum} {word} in all"),
                None => format!("{said}; {sum} in all"),
            },
            _ => said,
        };
        summary::not_over(said, open)
    };
    // How many bars fit depends on the lines the sentence takes, and the
    // scale of its numbers on the bars that fit: settle both.
    let cap_for = |summary: usize| {
        // Title, subtitle, blank, and room for a blank and a note.
        let fits = opts.height.map(|h| h.saturating_sub(5 + summary).max(1));
        let most = match long {
            // The row for the rest takes a line.
            true => LONG_SHOWN.min(fits.map_or(usize::MAX, |f| f.saturating_sub(1))),
            false => opts.top.unwrap_or(DEFAULT_TOP).min(fits.unwrap_or(usize::MAX)),
        };
        most.max(1)
    };
    let shown = |cap: usize| data.bars.iter().take(cap).map(|b| b.1).collect::<Vec<f64>>();
    // A change between two periods and both extremes need a third line.
    let lines = if told.is_some() || (long && adds && whole) { 3 } else { 2 };
    let mut summary = opts.summary_within(lines, || sentence(&shown(cap_for(0))));
    let cap = cap_for(summary.len());
    summary = opts.summary_within(lines, || sentence(&shown(cap)));
    let cut = data.bars.split_off(cap.min(data.bars.len()));
    let values: Vec<f64> = data.bars.iter().map(|b| b.1).collect();
    let mut labels = written(&values, ask.target.as_slice(), under);
    for label in &mut labels {
        *label = with_sign(std::mem::take(label), by_size);
    }
    let spread = &spread[..values.len()];
    for (label, interval) in labels.iter_mut().zip(spread) {
        if let Some(interval) = interval {
            *label = interval::beside(label, interval.half, opts.ascii);
        }
    }
    // Where the whiskers end: the scale has to hold them.
    let reach = || spread.iter().flatten().flat_map(|i| [i.low(), i.high()]);
    let mut shares: Vec<String> = if share {
        values.iter().map(|v| words::percent(v / total * 100.0)).collect()
    } else {
        Vec::new()
    };
    for (i, bar) in data.bars.iter().enumerate() {
        if told.is_some_and(|t| t.empty.contains(&bar.0)) {
            labels[i] = "–".to_string();
            if let Some(share) = shares.get_mut(i) {
                share.clear();
            }
        }
    }
    // In full: the stats lines do not truncate.
    let names: Vec<String> = data.bars.iter().map(|b| b.0.clone()).collect();
    // The rest of a long list: its name, what its values come to or run
    // from and to, and its share.
    let rest = (long && !cut.is_empty()).then(|| {
        let show = |v: f64| {
            with_sign(written(&[v], &[], under).pop().unwrap_or_default(), by_size)
        };
        let sum: f64 = cut.iter().map(|b| b.1).sum();
        let low = cut.iter().fold(f64::INFINITY, |m, b| m.min(b.1));
        let high = cut.iter().fold(f64::NEG_INFINITY, |m, b| m.max(b.1));
        let figure = if adds && sum.is_finite() {
            show(tidy(sum))
        } else if low == high {
            format!("each {}", show(low))
        } else {
            format!("{} to {}", show(low), show(high))
        };
        let part = (share && adds).then(|| words::percent(sum / total * 100.0));
        (format!("the other {}", group_thousands(&cut.len().to_string())), figure, part)
    });
    // A period with no value has no bar and says so.
    for (i, name) in names.iter().enumerate() {
        if let Some((_, label)) = value_told.and_then(|t| t.labels.iter().find(|l| l.0 == *name)) {
            labels[i].clone_from(label);
        }
        if value_told.is_some_and(|t| t.gaps.contains(name)) {
            labels[i] = "–".to_string();
            if let Some(s) = shares.get_mut(i) {
                s.clear();
            }
        }
    }

    // Values close together far from zero are dots on an axis of their own:
    // bars from zero would all look alike. Not for counts, shares, targets,
    // or two bars.
    // A percent of rows is a share.
    let zoom = (!opts.bars
        && column.is_none_or(|c| yes_no_of(table, c).is_none())
        && told.is_none()
        && ask.value.is_some()
        && ask.target.is_none()
        && !ask.share
        && !by_size
        && values.len() > 2
        && data.too_large == 0)
        .then(|| {
            let low = values.iter().fold(f64::INFINITY, |m, &v| m.min(v));
            let high = values.iter().fold(f64::NEG_INFINITY, |m, &v| m.max(v));
            (low > 0.0 && low >= CLOSE * high && high - low > high * 1e-9)
                .then(|| zoomed(reach().fold(low, f64::min), reach().fold(high, f64::max)))
        })
        .flatten();
    if zoom.is_some() {
        shares.clear();
    }

    // A rate has its counts in that column: `19 of 94`.
    let counts = rates.as_ref().map(|r| &r.0).filter(|_| shares.is_empty());
    if let Some(counts) = counts {
        let of = |name: &String| {
            counts.get(name).map_or_else(String::new, |&(a, b)| {
                format!("{} of {}", group_thousands(&a.to_string()), group_thousands(&b.to_string()))
            })
        };
        shares = names.iter().map(of).collect();
    }
    // Means of unlike numbers of rows say how many each one is of, where the
    // bars keep their room.
    let shown = &held[..values.len()];
    if data.mean && data.shared_rows > 0 && data.ratio.is_none() && shares.is_empty() && told.is_none()
        && rates.is_none() && shown.iter().any(|&n| n != shown[0])
    {
        let each: Vec<String> = shown.iter().map(|n| format!("n={}", group_thousands(&n.to_string()))).collect();
        let longest = |said: &[String]| said.iter().map(|s| str_width(s)).max().unwrap_or(0);
        let taken = longest(&names).min(width / 3) + 2 + longest(&labels) + 1 + longest(&each) + 2;
        if width >= taken + MIN_BAR_CELLS {
            shares = each;
        }
    }
    let counted_head = rates
        .as_ref()
        .filter(|_| counts.is_some())
        .and_then(|_| match told_rates {
            Some(told) => told.head.clone(),
            None => column.and_then(|c| counts_head(table, c)),
        });

    // A ratio with one row to a name carries both its parts at the right edge,
    // dropped from the right where the bars would be left too short.
    let parts = ask
        .value
        .filter(|_| {
            computed && rates.is_none() && shares.is_empty() && times.is_none() && data.shared_rows == 0
        })
        .and_then(|value| ratio_parts(table, ask.name, value));
    let mut parts_head = None;
    let mut parts_left = Vec::new();
    if let Some((heads, held)) = &parts {
        let cells_of: Vec<usize> = (0..2)
            .map(|i| {
                let values = names.iter().filter_map(|n| held.get(n)).map(|v| str_width(&v[i]));
                values.fold(str_width(&heads[i]), usize::max)
            })
            .collect();
        let name = names.iter().map(|n| str_width(n)).max().unwrap_or(0).min(width / 3);
        let label = labels.iter().map(|l| str_width(l) + 1).max().unwrap_or(0);
        let taken = |k: usize| cells_of[..k].iter().map(|c| c + 2).sum::<usize>();
        let kept = (1..=2)
            .rev()
            .find(|&k| width.saturating_sub(name + 2 + label + taken(k)) >= PARTS_LEAST)
            .unwrap_or(0);
        parts_left = heads[kept..].to_vec();
        if kept > 0 {
            let joined = |said: &[String; 2]| {
                let each: Vec<String> =
                    (0..kept).map(|i| format!("{:>w$}", said[i], w = cells_of[i])).collect();
                each.join("  ")
            };
            shares = names.iter().map(|n| held.get(n).map_or_else(String::new, joined)).collect();
            parts_head = Some(joined(heads));
        }
    }

    // Shares line up under each other past the longest value.
    let share_cells = shares.iter().map(|s| str_width(s) + 2).max().unwrap_or(0);
    let widest = |negative: bool| {
        values
            .iter()
            .zip(&labels)
            .filter(|(v, _)| (**v < 0.0) == negative)
            .map(|(_, l)| str_width(l) + 1)
            .max()
            .unwrap_or(0)
    };
    let pushed = 2 * usize::from(ask.target.is_some());
    let (left, right) = (widest(true), widest(false) + pushed + share_cells);
    let least = MIN_BAR_CELLS.max(width / 5);
    let wrap = opts.height.is_none();
    // The names, and the cells left for bars beside `taken` others.
    let listed: Vec<String> =
        names.iter().cloned().chain(rest.iter().map(|r| r.0.clone())).collect();
    let fit = |taken: usize| {
        let column = rows::names(&listed, width, 2 + taken + least, wrap);
        let cells = width.saturating_sub(column.cells + 2 + taken).max(2);
        (column, cells)
    };
    let (mut column_of_names, mut cells) = fit(left + right);
    let gap = ask.target.filter(|&t| alike(&values, t, cells));
    // What the bars measure: the values, or how far each is from the target.
    let lengths: Vec<f64> = match gap {
        Some(t) => values
            .iter()
            .map(|&v| if tidy(v) == tidy(t) { 0.0 } else { v - t })
            .collect(),
        None => values.clone(),
    };
    // A value and its sign stand at the outer end of its bar.
    let widest_on = |negative: bool| {
        lengths
            .iter()
            .zip(&labels)
            .filter(|(v, _)| (**v < 0.0) == negative)
            .map(|(_, l)| str_width(l) + 1)
            .max()
            .unwrap_or(0)
    };
    let (left, right) = match gap {
        Some(_) => (widest_on(true), widest_on(false) + share_cells),
        None => (left, right),
    };
    // The target's line has a column of its own between the two sides.
    let own = usize::from(gap.is_some());
    if gap.is_some() {
        (column_of_names, cells) = fit(left + right + own);
    }
    let name_cells = column_of_names.cells;

    let negative = lengths.iter().copied().chain(reach()).fold(0.0f64, |m, v| m.max(-v));
    // The scale reaches the target even when no bar does.
    let positive = lengths.iter().copied().chain(reach()).fold(
        ask.target.filter(|_| gap.is_none()).unwrap_or(0.0),
        f64::max,
    );
    let (value, value_cells, before) = scale(negative, positive, cells);
    let per = (value, value_cells);
    let zero = name_cells + 2 + left + before + own;

    let name_column = &table.columns[ask.name].name;
    let title = opts.title.clone().unwrap_or_else(|| {
        let told = column.and_then(|c| called(table, c));
        let value = told.as_deref().unwrap_or_else(|| column.map_or("count", |c| c.name.as_str()));
        format!("{value} by {name_column}")
    });
    let mut parts: Vec<String> = times
        .and_then(|t| t.shared)
        .or_else(|| told.and_then(|t| t.shared.clone()))
        .into_iter()
        .collect();
    parts.extend(value_told.iter().flat_map(|t| t.head.iter().cloned()));
    // The percent of rows is said in full: a word for its unit adds nothing.
    let a_rate = told_rates.is_some() || column.is_some_and(|c| yes_no_of(table, c).is_some());
    parts.extend(unit_word.clone().filter(|_| !a_rate));
    // A ratio turned into percent says so under a title that does not.
    let turned = column.filter(|c| opts.title.is_some() && c.name.ends_with(IN_PERCENT));
    // Means are said to be means, whatever else names the value.
    let means = column.filter(|_| data.mean).map(|c| words::spaced(&c.name, None));
    parts.extend(turned.filter(|_| means.is_none()).map(|c| c.name.clone()));
    let yes_no = column.and_then(|c| yes_no_of(table, c));
    if let Some((of, value)) = yes_no {
        let of = words::spaced(of, None);
        parts.push(format!("percent of rows where {of} is {value}"));
    } else if let Some(name) = means {
        parts.push(match data.ratio {
            Some(_) => name,
            None => format!("mean {name}"),
        });
    } else if let Some(name) = measured {
        parts.push(match share {
            true => format!("{name} and share of the total"),
            false if data.shared_rows > 0 => format!("total {name}"),
            false => name,
        });
    }
    if by_size {
        parts.push("every amount is negative: bars show their size".to_string());
    }
    if sorted {
        parts.push(match lead {
            End::Highest => "largest first".to_string(),
            End::Lowest => "smallest first".to_string(),
        });
    }
    if let Some(limit) = ask.target {
        let text = written(&[limit], &[limit], under).pop().unwrap_or_default();
        parts.push(match gap {
            Some(_) => format!("bars show the distance from {text}"),
            None => format!("┃ at {text}"),
        });
    }
    if let Some((ticks, _)) = &zoom {
        // As on the axis, without the unit and the zeros after the point.
        let ends: Vec<String> = axis_labels(ticks, None)
            .into_iter()
            .map(|l| match l.find('.') {
                Some(at) => {
                    let end = l[at + 1..].find(|c: char| !c.is_ascii_digit()).map_or(l.len(), |i| at + 1 + i);
                    let number = l[..end].trim_end_matches('0').trim_end_matches('.');
                    format!("{number}{}", &l[end..])
                }
                None => l,
            })
            .collect();
        parts.push(format!("axis from {} to {}, not from zero", ends[0], ends[ends.len() - 1]));
    }
    if opts.live {
        parts.push("live".to_string());
    }
    let mark = if zoom.is_some() { "dot" } else { "bar" };

    let mut notes = Vec::new();
    if ask.value.is_none() {
        note_counted(&mut notes, table, &group_thousands(&table.row_count.to_string()));
    }
    if column.is_some() && data.shared_rows > 0 {
        let held = held[..values.len()].iter().copied();
        let note = match data.ratio {
            Some(ratio) => ratio.note(table, held),
            None => combined_note(data.mean, opts.combine == Combine::Sum || ask.share, held),
        };
        let note = with_sum(note, column, opts);
        let note = match column.and_then(|c| yes_no_of(table, c)) {
            Some(_) => note.replace("is the mean of", "covers"),
            None => note,
        };
        let note = note.replacen("each bar", &format!("each {mark}"), 1);
        notes.push(note.replace("longer bar", &format!("longer {mark}")));
    }
    if let Some((counts, what)) = &rates {
        let all: Vec<(String, f64)> = data.bars.iter().chain(&cut).cloned().collect();
        notes.extend(few_note(&all, counts, what));
    }
    if !parts_left.is_empty() {
        notes.push(format!("a wider chart also prints {}", parts_left.join(", ")));
    }
    if data.missing > 0 {
        let what = plural(data.missing, "missing value", "missing values");
        notes.push(format!("{what} skipped"));
    }
    if data.too_large > 0 {
        let what = plural(data.too_large, "value", "values");
        notes.push(format!("{what} beyond 1e300 not shown"));
    }
    if values.len() < data.total && rest.is_none() {
        let all: Vec<&str> = data.bars.iter().chain(&cut).map(|b| b.0.as_str()).collect();
        let mut left = fold::rows(&all, values.len(), &format!("{mark}s"), &notes, opts);
        let adds = match value_told {
            Some(told) => told.sum,
            None => {
                let adds = |c: &Column| totals(c, unit, data.mean) && fold::adds_up(&c.name, unit);
                ask.value.is_none() || column.is_some_and(adds)
            }
        };
        let show = |v: f64| match value_told {
            Some(_) => period_labels(&[v], unit).pop().unwrap_or_default(),
            None => with_sign(value_labels(&[v], unit).pop().unwrap_or_default(), by_size),
        };
        let size = fold::size(cut.iter().map(|b| b.1), adds, &show);
        // A sum or a count also says how much of it is on the chart.
        let gone: f64 = cut.iter().map(|b| b.1).sum();
        let part = (value_told.is_none()
            && per_many.is_none()
            && !computed
            && whole
            && (ask.value.is_none() || adds_to_total(column, unit, data.mean, data.shared_rows))
            && !summary.iter().any(|line| line.contains("shown hold")))
        .then(|| {
            let all = match (ask.value, unit_word.as_deref()) {
                (None, None) => format!("{} rows", amount(total, None, None)),
                (_, word) => amount(total, unit, word),
            };
            let part = words::percent((total - gone) / total * 100.0);
            format!("the {} shown are {part} of {all}", values.len())
        });
        let head = match &part {
            Some(_) => format!("the other {}", cut.len()),
            None => "the rest".to_string(),
        };
        match (left.get_mut(1), size, opts.height) {
            (Some(names), Some(size), None) => names.push_str(&format!(" ({size})")),
            // Too many to name: what they come to is still said.
            (None, Some(size), None) => left.push(format!("{head}: {size}")),
            _ => {}
        }
        if let (Some(part), Some(first)) = (part, left.first_mut()) {
            *first = part;
            // What the others come to belongs to the same thought.
            if let Some(rest) = left.get(1).filter(|r| r.starts_with("the other ")).cloned() {
                left[0] = format!("{}; {rest}", left[0]);
                left.remove(1);
            }
        }
        notes.extend(left);
    }
    if let Some(value) = column.filter(|_| told.is_none()) {
        let every: Vec<(String, f64)> = data.bars.iter().chain(&cut).cloned().collect();
        let lit = leaders(&every, lead, &[]);
        let lit = match &lit[..] {
            [one] if ask.target.is_none() => Some(one.as_str()),
            _ => None,
        };
        notes.extend(reasons(table, ask.name, value, lit));
    }
    if (ask.share && share || data.shared_rows > 0) && summed.is_some() {
        if let Some(value) = ask.value {
            notes.extend(split_note(table, ask.name, value, total, unit, unit_word.as_deref()));
        }
    }
    notes.extend(plain_notes(table));

    let axis = usize::from(zoom.is_some());
    let height = (0..listed.len()).map(|i| column_of_names.rows(i)).sum::<usize>() + axis;
    // The counts' heading has a row over the bars, where it fits its column.
    let head = parts_head.or(counted_head).filter(|h| {
        let column = shares.iter().map(|s| str_width(s)).max().unwrap_or(0);
        str_width(h) <= column.max(width / 3) && opts.height.is_none()
    });
    let extra = usize::from(head.is_some());
    let rows::Page { mut canvas, top } =
        rows::page(&title, &parts, &summary, height + extra, &notes, width);
    if let Some(head) = &head {
        canvas.text(width.saturating_sub(str_width(head)), top, head, Role::Subtitle, None);
    }
    let top = top + extra;

    let every: Vec<(String, f64)> = data.bars.iter().chain(&cut).cloned().collect();
    let mut unranked: Vec<String> = Vec::new();
    if lead == End::Lowest {
        unranked.extend(open.clone());
        unranked.extend(told.iter().flat_map(|t| t.unranked.iter().cloned()));
    }
    unranked.extend(value_told.iter().flat_map(|t| t.gaps.iter().cloned()));
    let accent = match ask.target {
        None => told.and_then(|t| t.lit.clone()).unwrap_or_else(|| leaders(&every, lead, &unranked)),
        Some(_) => Vec::new(),
    };
    let line = ask.target.filter(|_| gap.is_none()).map(|t| {
        let cell = (t / per.0 * per.1).ceil().max(1.0) as usize - 1;
        // A bar over the line has the last cell to show it.
        (t, zero + cell.min(cells.saturating_sub(2)))
    });
    let any_lit = names.iter().zip(&values).any(|(n, &v)| {
        accent.contains(n) || ask.target.is_some_and(|t| v > t)
    });
    let mut drawn = Vec::with_capacity(values.len());
    let mut ruled = None;
    let mut row = top;
    if let Some((ticks, _)) = &zoom {
        let lit: Vec<bool> = names.iter().map(|n| accent.contains(n)).collect();
        drawn = dots(
            &mut canvas,
            (&values, &labels),
            (&column_of_names, &lit),
            (ticks, unit),
            (zero, cells),
            top,
            opts.surface,
        );
        let scale = XScale { min: ticks[0], max: ticks[ticks.len() - 1], cells };
        for (bar, interval) in drawn.iter().zip(spread) {
            if let Some(i) = interval {
                let at = |v: f64| zero + scale.dot(v) / 2;
                interval::whisker(&mut canvas, bar.row, (at(i.low()), at(i.high())), at(i.mean), opts.surface);
            }
        }
        for (i, share) in shares.iter().enumerate().take(values.len()) {
            let at = width.saturating_sub(str_width(share));
            canvas.text(at, row, share, Role::Subtitle, None);
            row += column_of_names.rows(i);
        }
        row = top + (0..values.len()).map(|i| column_of_names.rows(i)).sum::<usize>() + 1;
    }
    for (i, &v) in values.iter().enumerate().take(if zoom.is_some() { 0 } else { values.len() }) {
        if told.and_then(|t| t.rule.as_ref()).is_some_and(|r| r.0 == i) {
            ruled = Some(row);
        }
        column_of_names.draw(&mut canvas, i, 0, row);
        let length = lengths[i];
        // Under the target a bar starts left of the target's own column.
        let from = if length < 0.0 { zero - own } else { zero };
        let label = if spread[i].is_some() { "" } else { &labels[i] };
        paint(&mut canvas, row, length, label, per, from, line);
        let bright = accent.contains(&names[i]) || ask.target.is_some_and(|t| v > t);
        // Beside the distance from a target the two sides keep the two hues
        // of bars over and under zero: which side a bar is on is the answer.
        if opts.surface == Surface::Colour && gap.is_none() {
            tint(&mut canvas, row, zero, if bright { None } else { Some(v < 0.0) }, any_lit);
        }
        if let Some(interval) = spread[i] {
            // The whisker, and the value past its end.
            let at = |v: f64| {
                let cell = (zero as f64 + v / per.0 * per.1).floor().max(0.0) as usize;
                // The last cell of the bars, on either side of zero.
                cell.min(name_cells + 1 + left + cells)
            };
            let (low, high) = (at(interval.low()), at(interval.high()));
            interval::whisker(&mut canvas, row, (low, high), at(v), opts.surface);
            let start = match v < 0.0 {
                true => low.saturating_sub(1 + str_width(&labels[i])),
                false => high + 2,
            };
            canvas.text(start, row, &labels[i], TEXT, None);
        }
        let tick = line.map(|l| l.1).or(gap.map(|_| zero - 1));
        if let Some(at) = tick {
            for y in row..row + column_of_names.rows(i) {
                canvas.put(at, y, '┃', Role::Title, None);
            }
        }
        // One column of percents at the right edge, the values at their bars.
        if let Some(share) = shares.get(i) {
            let at = width.saturating_sub(str_width(share));
            canvas.text(at, row, share, Role::Subtitle, None);
        }
        drawn.push(BarRow {
            name: column_of_names.shown(i),
            value: if by_size { -v + 0.0 } else { v },
            row,
        });
        row += column_of_names.rows(i);
    }
    if let Some((name, figure, part)) = &rest {
        let at = column_of_names.cells.saturating_sub(str_width(name));
        canvas.text(at, row, name, Role::Subtitle, None);
        // Under the values, or as near as the width allows.
        let taken = str_width(figure) + part.as_ref().map_or(0, |p| str_width(p) + 2);
        let at = zero.min(width.saturating_sub(taken)).max(column_of_names.cells + 2);
        canvas.text(at, row, figure, Role::Subtitle, None);
        if let Some(part) = part {
            let at = (at + str_width(figure) + 2).max(width.saturating_sub(str_width(part)));
            canvas.text(at, row, part, Role::Subtitle, None);
        }
    }

    let stats = if let Some(told) = value_told {
        told.stats.clone()
    } else if opts.stats {
        let open = told.map_or(open.as_deref(), |t| t.open);
        let value = column.map_or("count", |c| c.name.as_str());
        let adds = column.is_none_or(|c| totals(c, unit, data.mean));
        // The rows of the bars shown, where all of them are.
        let rows = if values.len() == data.total { data.rows } else { values.len() };
        let signed: Vec<f64> = values.iter().map(|&v| if by_size { -v + 0.0 } else { v }).collect();
        let mut lines = stats(value, &names, &signed, open, (rows, adds));
        if let Some(per) = &per_many {
            let times = group_thousands(&format!("{:.0}", per.times));
            lines.push(format!("values are {}: the ratio × {times}", per.unit));
        }
        lines
    } else {
        Vec::new()
    };
    // The mark's rule has a row of its own, between the two periods.
    if let (Some(y), Some((_, text))) = (ruled, told.and_then(|t| t.rule.as_ref())) {
        canvas.insert_row(y);
        let text = truncate(&format!("── {text} "), width);
        canvas.text(0, y, &text, Role::MarkLabel, None);
        for x in str_width(&text)..width {
            canvas.put(x, y, '─', Role::MarkLine, None);
        }
    }
    let mut rows_of: Vec<Vec<String>> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        rows_of.extend(vec![vec![name.clone()]; column_of_names.rows(i)]);
        said.extend(vec![labels[i].clone(); column_of_names.rows(i)]);
    }
    // A date that is told in short names no rows.
    let column = &table.columns[spec.name];
    let told = |n: &String| (0..table.row_count).any(|r| column.label(r).as_ref() == Some(n));
    if column.kind != Kind::Time || names.iter().all(told) {
        let up = under::Axis::Names { column: spec.name, names: rows_of };
        let axes = Axes { across: None, up: Some(up), said };
        canvas.lies_under((0, top, width, axes.said.len()), axes);
    }
    let frame = rows::frame(canvas, notes, stats, opts);
    let meta = BarMeta {
        bars: drawn,
        zero,
        cells,
        cells_per_unit: value_cells / value,
        gap,
        axis: zoom.map(|(t, _)| (t[0], t[t.len() - 1])),
    };
    Ok((frame, meta))
}

/// Values this close to each other, as a part of the largest, make bars from
/// zero look the same.
const CLOSE: f64 = 0.9;

/// The round ticks of an axis around values that sit close together: from one
/// at or under `low` to one at or over `high`, with the step between them.
fn zoomed(low: f64, high: f64) -> (Vec<f64>, f64) {
    let mut step = 10f64.powi((high - low).log10().floor() as i32 - 1);
    let decade = step;
    for m in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0] {
        step = decade * m;
        if (high / step - 1e-9).ceil() - (low / step + 1e-9).floor() <= 5.0 {
            break;
        }
    }
    let first = (low / step + 1e-9).floor() as i64;
    let last = (high / step - 1e-9).ceil() as i64;
    ((first..=last).map(|k| tidy(k as f64 * step)).collect(), step)
}

/// The labels of an axis: written as the values are, or in full where that
/// would give two ticks one label.
fn axis_labels(values: &[f64], unit: Option<Unit>) -> Vec<String> {
    let short = value_labels(values, unit);
    if short.windows(2).all(|w| w[0] != w[1]) {
        return short;
    }
    let mut labels = period_labels(values, unit);
    if labels.windows(2).all(|w| w[0] != w[1]) {
        return labels;
    }
    // Still one label for two ticks: give every tick enough decimals to read
    // apart, up to twelve, without the zeros that carry no meaning.
    for d in 7..=12 {
        labels = values
            .iter()
            .map(|&v| {
                let raw = format!("{:.d$}", v.abs());
                let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
                let digits = group_thousands(trimmed);
                let text = unit.map_or(digits.clone(), |u| u.apply(&digits));
                if v < 0.0 && digits.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
                    format!("−{text}")
                } else {
                    text
                }
            })
            .collect();
        if labels.windows(2).all(|w| w[0] != w[1]) {
            break;
        }
    }
    labels
}

/// A dot for each name at its place on an axis that does not start at zero,
/// the lit ones in the accent, the value at the right and the axis under the
/// rows.
#[allow(clippy::too_many_arguments)]
fn dots(
    canvas: &mut Canvas,
    (values, labels): (&[f64], &[String]),
    (names, lit): (&Names, &[bool]),
    (ticks, unit): (&[f64], Option<Unit>),
    (x, cells): (usize, usize),
    top: usize,
    surface: Surface,
) -> Vec<BarRow> {
    let ends = (ticks[0], ticks[ticks.len() - 1]);
    let scale = XScale { min: ends.0, max: ends.1, cells };
    let paint = |tone: Tone| match surface {
        Surface::Colour => Role::Paint { fg: tone, bg: Tone::Ground },
        Surface::Plain => Role::Mark,
    };
    let faint = match surface {
        Surface::Colour => paint(Tone::Rule),
        Surface::Plain => Role::Rule,
    };
    let label_cells = labels.iter().map(|l| str_width(l)).max().unwrap_or(0);
    let mut drawn = Vec::with_capacity(values.len());
    let mut row = top;
    for (i, &v) in values.iter().enumerate() {
        names.draw(canvas, i, 0, row);
        let cell = scale.dot(v) / 2;
        for at in 0..cell {
            canvas.put(x + at, row, '·', faint, None);
        }
        let tone = if lit[i] { Tone::Series(0) } else { Tone::Area };
        canvas.put(x + cell, row, '●', paint(tone), Some(0));
        let at = x + cells + 1 + label_cells - str_width(&labels[i]);
        canvas.text(at, row, &labels[i], Role::Label, None);
        drawn.push(BarRow { name: names.shown(i), value: v, row });
        row += names.rows(i);
    }
    // Every round tick where they fit, else the two ends.
    let made = |values: &[f64]| -> Vec<XTick> {
        let labels = axis_labels(values, unit);
        values.iter().zip(labels).map(|(&v, l)| XTick::plain(v, l)).collect()
    };
    let limit = canvas.width.saturating_sub(x);
    let mut axis = made(ticks);
    if !ticks_fit(&axis, &scale, limit) {
        axis = made(&[ends.0, ends.1]);
        // Where even the two ends do not both fit, place what of the full set
        // does not collide.
        if place_ticks(&axis, &scale, limit).len() < 2 {
            axis = made(ticks);
        }
    }
    for t in place_ticks(&axis, &scale, limit) {
        canvas.put(x + t.cell, row, '│', Role::XTick, None);
        canvas.text(x + t.cell + 1, row, &t.label, Role::XTick, None);
    }
    drawn
}

/// On the card, the bar the sentence is about keeps the first hue and the
/// others step back. Where none is lit, all are in the calm tone of areas.
fn tint(canvas: &mut Canvas, row: usize, zero: usize, negative: Option<bool>, any_lit: bool) {
    let tone = match negative {
        None => return,
        Some(true) => return,
        Some(false) if any_lit => Tone::Rest,
        Some(false) => Tone::Area,
    };
    for x in zero..canvas.width {
        let cell = canvas.get(x, row);
        if cell.role == Role::Mark {
            let (ch, series) = (cell.ch, cell.series);
            let role = Role::Paint {
                fg: tone,
                bg: Tone::Ground,
            };
            canvas.put(x, row, ch, role, series);
        }
    }
}

/// One file of a `--vs` chart.
#[derive(Debug, Clone, Copy)]
pub struct VersusSide<'a> {
    pub table: &'a Table,
    pub spec: &'a BarSpec,
    /// The file as given.
    pub file: &'a str,
}

/// Every name of both files, before and now, as arrows on a board.
pub fn render_versus(
    now: VersusSide,
    before: VersusSide,
    opts: &Options,
) -> Result<(Frame, PairMeta)> {
    let [ours, theirs] = [now, before].map(|s| s.spec.value.map(|c| &s.table.columns[c]));
    let unit = match (ours, theirs) {
        (Some(a), Some(b)) => shared_unit(a, b)?,
        _ => None,
    };
    let first = gather(now.table, now.spec, usize::MAX, opts)?;
    let second = gather(before.table, before.spec, usize::MAX, opts)?;
    let name_column = &now.table.columns[now.spec.name].name;

    let mut notes = Vec::new();
    if now.spec.value.is_none() {
        let count = |t: &Table| group_thousands(&t.row_count.to_string());
        let rows = format!("{} and {}", count(now.table), count(before.table));
        note_counted(&mut notes, now.table, &rows);
    }
    let only = |a: &Data, b: &Data| {
        let have: HashSet<&str> = b.bars.iter().map(|r| r.0.as_str()).collect();
        a.bars.iter().filter(|r| !have.contains(r.0.as_str())).count()
    };
    let only: Vec<String> = [(only(&first, &second), now.file), (only(&second, &first), before.file)]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, file)| format!("{n} only in {file}"))
        .collect();
    if !only.is_empty() {
        notes.push(only.join(", "));
    }
    notes.extend(plain_notes(now.table));
    notes.extend(
        plain_notes(before.table)
            .iter()
            .map(|n| format!("{}: {n}", before.file)),
    );
    let value = ours.map_or("count", |c| c.name.as_str());
    let title = format!("{value} by {name_column}");
    let sides = [(NAMES[1], second), (NAMES[0], first)];
    pair::render_sides(sides, title, unit, notes, opts)
}
