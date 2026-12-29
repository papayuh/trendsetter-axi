//! The line chart: one or many series over a time, number or text x.

use crate::chart::group::{self, GroupLabel};
use crate::under::{self, Axes};
use crate::time::Written;
use std::collections::HashMap;

use super::{
    annotate, fold,
    default_rows, draw_direct_labels, draw_header, draw_summary, draw_plot, draw_rules, draw_x_axis, header_rows, time_range,
    calm, race, trace, wrap_notes, y_gutter, DirectLabel, Options, Style,
};
use super::goal;
use super::{Better, End};
use super::indexed;
use super::smooth;
use super::subject;
use super::together;
use super::lost;
use super::{interval, reference};
use super::bar::stat;
use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::data::{Column, Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, MarkMeta, PlotMeta, SeriesMeta, Surface};
use crate::num::{format_value, full_grouped, group_thousands, power_text, tidy, Unit};
use crate::scale::{
    month_day, number_ticks, ordinal_ticks, place_ticks, time_ticks, PlacedTick, y_fitted, y_linear, y_log, y_ratio, Grain, XScale, XTick,
    YScale, YTick,
};
use crate::stats::Level;
use crate::summary::{self, Fmt, SeriesFacts};
use crate::theme::{Tone, SERIES_HUES};
use crate::time::{civil_from_days, DateTime, Zone, DAY_MS};
use crate::width::{str_width, truncate};

/// Which columns to draw.
#[derive(Debug, Clone)]
pub struct LineSpec {
    pub x: usize,
    pub ys: Vec<usize>,
    /// Split one y column into a series per value of this column.
    pub by: Option<usize>,
    /// The y columns were chosen for the caller.
    pub auto_ys: bool,
}

/// The name of a column of row numbers made for a table without an x.
pub(crate) const ROW_X: &str = "row";
/// The most series on one plot unasked.
const DEFAULT_TOP: usize = 8;
/// The rows whose `x` was a date that would not read, as the table's note
/// counts them.
fn bad_dates(table: &Table, x: usize) -> usize {
    let of = format!(" in {} left out", table.columns[x].name);
    table
        .notes
        .iter()
        .filter(|note| note.contains(&of))
        .find_map(|note| note.split_once(" bad date")?.0.parse().ok())
        .unwrap_or(0)
}

/// Series left out by name; more are counted.
const NAMED_LEFT: usize = 4;
/// `--stats` lines of steps for one series, and of crossings for the chart.
const MOST_STEPS: usize = 4;
const MOST_CROSSINGS: usize = 4;
/// Series compared for overlap; more would be slow and unreadable anyway.
const OVERLAP_SERIES: usize = 24;
const OVERLAP_ROWS: usize = 8;
const ORDINAL_CELLS: usize = 16;
const MAX_HEIGHT: usize = 500;
/// A plot shorter than this is given the rows of the notes on how it is drawn.
const SHORT: usize = 12;
/// Larger magnitudes would overflow the range arithmetic.
const HUGE: f64 = 1e300;

pub(super) struct Series {
    /// No gap is joined over, however short.
    pub(super) every_gap: bool,
    pub(super) name: String,
    /// Sorted by x; `None` breaks the line.
    pub(super) points: Vec<(f64, Option<f64>)>,
    /// Runs of missing values in the data with a value on both sides.
    pub(super) gaps: usize,
    /// The x on each side of every gap.
    pub(super) gap_spans: Vec<(f64, f64)>,
    /// Points the chart names, `(x, value)`: each is drawn at its own height,
    /// the first of two in one column.
    pub(super) keep: Vec<(f64, f64)>,
    /// Single values say little about their neighbours ([`flag_noisy`]). Such
    /// a series is drawn and told by its means: no single value, not the last
    /// either, stands for it.
    pub(super) noisy: bool,
    /// The most values of any series on its plot, where the plot has several:
    /// all of them are then drawn by one rule. 0 for a lone series.
    pub(super) crowd: usize,
    /// A line of period means: straight from one period's middle to the next,
    /// which box-drawing strokes show as steps.
    pub(super) curve: bool,
    /// A series that jumps, among several: it still ends on its last value, the
    /// one its end label gives.
    pub(super) ends_own: bool,
    /// Its stroke keeps to the rows of the plot, so that every piece joins.
    pub(super) joined: bool,
    /// Points that are no rows: totals a race carries to where a row is
    /// missing.
    pub(super) carried: usize,
}

impl Series {
    /// Whether its stroke on the rows goes through every value, not through one
    /// for each column.
    pub(super) fn through(&self) -> bool {
        self.joined || !self.noisy
    }

    pub(super) fn drawn(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.points.iter().filter_map(|&(x, y)| Some((x, y?)))
    }

}

/// Mark the series that are noisy ([`crate::stats::noisy`]) against the range
/// of all the values drawn with them.
pub(super) fn flag_noisy(series: &mut [Series], log: bool) {
    let range = crate::stats::range(series.iter().flat_map(|s| s.drawn()).map(|p| p.1));
    for one in series {
        let values: Vec<f64> = one.drawn().map(|p| p.1).collect();
        one.noisy = crate::stats::noisy_on(&values, [range.0, range.1].into_iter(), log);
    }
}

pub(super) enum Axis {
    Time { zone: Zone, grain: Grain, written: Written },
    Number,
    Text(Vec<String>),
}

impl Axis {
    /// Times a year apart, written as the year alone.
    pub(super) fn years(&self) -> bool {
        matches!(self, Axis::Time { grain: Grain::Year, .. })
    }
}

pub(super) struct Data {
    /// The x of each row of a lone series that has no value, in order.
    pub(super) lost: Vec<f64>,
    /// A row under the plot marks those ([`super::lost`]).
    pub(super) lost_row: bool,
    pub(super) axis: Axis,
    /// Names a numeric x in the subtitle.
    pub(super) x_name: String,
    pub(super) series: Vec<Series>,
    /// Series before the `--top` cut.
    pub(super) total_series: usize,
    /// The names of those cut: the ones with the lowest peaks.
    pub(super) left_out: Vec<String>,
    /// What their values come to, `sum $12,580`, where such values add up.
    pub(super) left_sum: Option<String>,
    pub(super) rows_without_x: usize,
    /// How many of the plotted rows have no group, in words.
    pub(super) ungrouped: Option<String>,
    pub(super) not_positive: usize,
    pub(super) too_large: usize,
    /// The names of the rows, for the steps that the chart tells.
    pub(super) ids: Option<annotate::Ids>,
    /// The series are drawn as means of whole periods.
    pub(super) means: Option<calm::Means>,
    /// How many odd days stand out of a line of weekly means.
    odd: usize,
    /// The values of a series that is drawn as period means ([`smooth`]): faint
    /// dots behind it, and within its scales.
    faint: Vec<(f64, f64)>,
    /// What the single values of a series drawn as means say of missing rows.
    unrowed: Option<Option<String>>,
    /// The y range of a line of means, which single values may lie outside.
    fit: Option<(f64, f64)>,
    /// The value the end label of each series gives, where it is not the last
    /// point's.
    ends_at: Option<Vec<f64>>,
    /// The last whole period of a line of means, as its end label names it.
    ended: Option<String>,
    /// How the single values of a line of means are called.
    single: &'static str,
    /// The even pace to a goal with a date.
    pace: Option<Pace>,
    /// The straight continuations to where a target is reached.
    ahead: Vec<Pace>,
    /// The present rate carried on to the date of the goal.
    forecast: Option<Pace>,
    /// The series are the values of a `--by` column, so their names are data.
    grouped: bool,
    /// Every y column holds whole numbers of zero or more: counts.
    counts: bool,
    /// Every series counts what happens in a period, so its values add up.
    flows: bool,
    /// Gathered for a log scale.
    log: bool,
}

impl Data {
    /// Whether the series are the values of a column, not columns.
    pub(super) fn is_grouped(&self) -> bool {
        self.grouped
    }

    /// The first and last x of the data, which period means stand inside of.
    pub(super) fn years(&self) -> bool {
        let named = self.x_name.to_lowercase().ends_with("year");
        self.axis.years() || named && matches!(self.axis, Axis::Number)
    }

    /// The first and last x of the data, which period means stand inside of.
    pub(super) fn ends(&self) -> (f64, f64) {
        self.means.as_ref().map_or_else(|| x_ends(&self.series), |m| m.ends)
    }
}

/// Draw the series of one plot by one rule: the mean of each cell, or every
/// value, for all of them. With `raw` a series that jumps does not make it the
/// means. Each still ends on its last value, so that every end label can give
/// it. A lone series is left as it is.
fn one_rule(series: &mut [Series], raw: bool) {
    if series.len() < 2 {
        return;
    }
    let noisy = !raw && series.iter().any(|s| s.noisy);
    let crowd = series.iter().map(|s| s.drawn().count()).max().unwrap_or(0);
    for one in series {
        (one.noisy, one.crowd, one.ends_own) = (noisy, crowd, noisy);
    }
}

/// Number and time x values; text x is filled in by `gather`.
fn x_values(column: &Column) -> Vec<Option<f64>> {
    column
        .values
        .iter()
        .map(|v| match v {
            Value::Num(n) if n.abs() <= HUGE => Some(*n),
            Value::Time { ms, .. } => Some(*ms as f64),
            _ => None,
        })
        .collect()
}

pub(super) fn gather(
    table: &Table,
    spec: &LineSpec,
    opts: &Options,
    by_top: usize,
) -> Result<Data> {
    let x_column = &table.columns[spec.x];
    let mut xs = x_values(x_column);
    let mut texts: Vec<String> = Vec::new();
    let y_of = |column: usize, row: usize| match table.columns[column].values[row] {
        Value::Num(v) => Some(v),
        _ => None,
    };
    let cap = opts.top.unwrap_or(by_top).max(1);

    // Which series each row belongs to, and the y column it reads.
    let mut names: Vec<(String, usize)> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if let Some(by) = spec.by {
        let by = &table.columns[by];
        let mut index: HashMap<GroupLabel, usize> = HashMap::new();
        for row in 0..table.row_count {
            let key = GroupLabel::of(by, row);
            let i = *index.entry(key.clone()).or_insert_with(|| {
                names.push((key.caption(by), spec.ys[0]));
                groups.push(Vec::new());
                names.len() - 1
            });
            groups[i].push(row);
        }
    } else {
        for &y in &spec.ys {
            names.push((table.columns[y].name.clone(), y));
            groups.push((0..table.row_count).collect());
        }
    }
    let total_series = names.len();
    // Past the cap the series with the highest peaks stay, in their own order:
    // where a column or a row happens to stand says nothing.
    let mut left_out = Vec::new();
    let mut left_sum = None;
    if total_series > cap {
        let peak = |column: usize, rows: &[usize]| {
            rows.iter()
                .filter(|&&row| xs[row].is_some() || x_column.kind == Kind::Text)
                .filter_map(|&row| y_of(column, row))
                .filter(|&v| v.abs() <= HUGE && !(opts.log && v <= 0.0))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let peaks: Vec<f64> = names
            .iter()
            .zip(&groups)
            .map(|((_, column), rows)| peak(*column, rows))
            .collect();
        let mut order: Vec<usize> = (0..total_series).collect();
        order.sort_by(|&a, &b| peaks[b].total_cmp(&peaks[a]));
        let mut kept = vec![false; total_series];
        order.iter().take(cap).for_each(|&i| kept[i] = true);
        left_out = (0..total_series)
            .filter(|&i| !kept[i])
            .map(|i| names[i].0.clone())
            .collect();
        let unit = units(table, spec, opts).0;
        let adds = |c: &Column| fold::adds_up(&c.name, unit) && c.unit == table.columns[spec.ys[0]].unit;
        left_sum = spec
            .ys
            .iter()
            .all(|&y| adds(&table.columns[y]) && !opts.group_means)
            .then(|| {
                let left = (0..total_series).filter(|&i| !kept[i]);
                left.flat_map(|i| groups[i].iter().map(move |&row| (i, row)))
                    .filter(|&(_, row)| xs[row].is_some() || x_column.kind == Kind::Text)
                    .filter_map(|(i, row)| y_of(names[i].1, row))
                    .filter(|v| v.abs() <= HUGE)
                    .sum::<f64>()
            })
            .filter(|sum| sum.is_finite())
            .map(|sum| format!("sum {}", value_text(sum, unit)));
        let mut keep = kept.iter();
        names.retain(|_| *keep.next().unwrap_or(&false));
        let mut keep = kept.iter();
        groups.retain(|_| *keep.next().unwrap_or(&false));
    }

    let ungrouped = spec.by.and_then(|by| {
        let caption = group::missing(&table.columns[by]);
        let kept = names.iter().any(|n| n.0 == caption);
        let plotted: Vec<usize> = (0..table.row_count)
            .filter(|&row| {
                let x = xs[row].is_some() || x_column.kind == Kind::Text;
                let y = y_of(spec.ys[0], row).filter(|&v| v.abs() <= HUGE && !(opts.log && v <= 0.0));
                kept && x && y.is_some()
            })
            .collect();
        group::missing_note(table, by, &plotted)
    });
    // Means stand for more rows than are counted here.
    let ungrouped = ungrouped.filter(|_| !opts.group_means);

    // Text x: points are evenly spaced in row order, shared by --by series.
    if x_column.kind == Kind::Text {
        let mut index: HashMap<&str, usize> = HashMap::new();
        for (row, v) in x_column.values.iter().enumerate() {
            let Value::Text(s) = v else {
                continue;
            };
            let next = texts.len();
            let i = if spec.by.is_some() {
                *index.entry(s).or_insert(next)
            } else {
                next
            };
            if i == next {
                texts.push(s.clone());
            }
            xs[row] = Some(i as f64);
        }
    }

    let (mut rows_without_x, mut not_positive, mut too_large) = (0, 0, 0);
    let mut series = Vec::new();
    let mut lost = Vec::new();
    let lone = spec.by.is_none() && spec.ys.len() == 1;
    for ((name, column), rows) in names.into_iter().zip(groups) {
        let mut points = Vec::with_capacity(rows.len());
        for row in rows {
            let mut y = y_of(column, row);
            let present = y.is_some();
            let Some(x) = xs[row] else {
                rows_without_x += usize::from(y.is_some());
                continue;
            };
            if y.is_some_and(|v| v.abs() > HUGE) {
                too_large += 1;
                y = None;
            }
            if opts.log && y.is_some_and(|v| v <= 0.0) {
                not_positive += 1;
                y = None;
            }
            points.push((x, y, present));
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Only where every row has an x: "of N rows" counts them all.
        if lone && points.len() == table.row_count {
            lost = points.iter().filter(|p| !p.2).map(|p| p.0).collect();
        }
        let gaps = count_gaps(points.iter().map(|p| p.2));
        let gap_spans = crate::stats::gap_spans(&points);
        let points = points.into_iter().map(|p| (p.0, p.1)).collect();
        series.push(Series {
            every_gap: opts.every_gap,
            name,
            points,
            gaps,
            gap_spans,
            keep: Vec::new(),
            noisy: false,
            crowd: 0,
            curve: false,
            ends_own: false,
            joined: joined(opts),
            carried: 0,
        });
    }

    let axis = match x_column.kind {
        Kind::Text => Axis::Text(texts),
        Kind::Number => Axis::Number,
        Kind::Time => {
            // Naive times are shown as written; zoned ones in --tz.
            let naive = x_column
                .values
                .iter()
                .all(|v| !matches!(v, Value::Time { naive: false, .. }));
            let zone = if naive { Zone::Utc } else { opts.zone.clone() };
            let times = series.iter().flat_map(|s| s.drawn()).map(|p| p.0 as i64);
            let grain = Grain::of(times, &zone);
            Axis::Time { zone, grain, written: x_column.written() }
        }
    };

    if series.iter().all(|s| s.drawn().next().is_none()) {
        let named: Vec<&str> = spec
            .ys
            .iter()
            .map(|&y| table.columns[y].name.as_str())
            .collect();
        let named = named.join("', '");
        return Err(if opts.log && not_positive > 0 {
            Error::new(format!(
                "--log needs positive values, column '{named}' has none"
            ))
            .hint("drop --log to draw zero and negative values")
        } else {
            Error::new(format!("column '{named}' has no values to plot"))
                .hint("pick another column with -y, and check that x has values")
        });
    }
    flag_noisy(&mut series, opts.log);
    let ids = annotate::Ids::find(table, spec.x, spec.by, &xs);
    Ok(Data {
        lost,
        lost_row: false,
        means: None,
        odd: 0,
        grouped: spec.by.is_some(),
        counts: spec.ys.iter().all(|&y| {
            table.columns[y].values.iter().all(|v| match v {
                Value::Num(n) => *n >= 0.0 && n.fract() == 0.0,
                _ => true,
            })
        }),
        flows: !(opts.period_means || opts.group_means)
            && (opts.tallied || spec.ys.iter().all(|&y| flow(&table.columns[y].name))),
        ids,
        log: opts.log,
        faint: Vec::new(),
        unrowed: None,
        pace: None,
        ahead: Vec::new(),
        forecast: None,
        fit: None,
        ends_at: None,
        ended: None,
        single: "values",
        axis,
        x_name: x_column.name.clone(),
        series,
        total_series,
        left_out,
        left_sum,
        // Rows left out for a date that would not read are already told of.
        rows_without_x: rows_without_x.saturating_sub(bad_dates(table, spec.x)),
        ungrouped,
        not_positive,
        too_large,
    })
}

/// Whether a column's name says that it counts what happened in a period, so
/// that its values add up: never a level, such as what is open or in stock.
pub(super) fn flow(name: &str) -> bool {
    const HAPPENED: [&str; 27] = [
        "opened", "closed", "added", "removed", "created", "resolved", "merged", "sold", "signups",
        "arrivals", "departures", "hired", "births", "deaths", "issued", "completed", "shipped",
        "received", "sent", "reported", "fixed", "cancelled", "produced", "consumed", "generated",
        "spent", "earned",
    ];
    let name = name.to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric());
    !fold::never_adds(&name, None)
        && (fold::adds_up(&name, None) || words.any(|w| HAPPENED.contains(&w)))
}

/// Runs of missing values with a value on both sides. Values left out for
/// other reasons (a log scale) have their own note.
pub(super) fn count_gaps(present: impl Iterator<Item = bool>) -> usize {
    let (mut gaps, mut seen, mut open) = (0, false, false);
    for present in present {
        if present {
            gaps += usize::from(open);
            seen = true;
            open = false;
        } else {
            open = seen;
        }
    }
    gaps
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What `--stats` suggests about which series are drawn. `by` is the `--by`
/// column when the series share a plot.
pub(super) fn hints(data: &Data, by: Option<&str>) -> Vec<String> {
    let mut hints = Vec::new();
    if !data.left_out.is_empty() {
        hints.push(format!("hint: --top {} shows the rest", data.total_series));
    }
    if let Some(by) = by.filter(|_| data.total_series > SERIES_HUES) {
        hints.push(format!("hint: --facet {by} draws one panel each"));
    }
    hints
}

/// `counts[i]` gaps of `series[i]`, counted in time: `1 gap, in both series`
/// where every series has the same ones, else their total with how many
/// series it is over. The flag is for the former, which ends in a phrase of
/// its own.
fn gap_words(series: &[Series], counts: &[usize]) -> (String, bool) {
    let total: usize = counts.iter().sum();
    if series.len() == 1 {
        return (plural(total, "gap", "gaps"), false);
    }
    let same = counts.iter().all(|&n| n == counts[0])
        && series.iter().all(|s| s.gap_spans == series[0].gap_spans);
    if same {
        let of = match series.len() {
            2 => "both series".to_string(),
            n => format!("each of {n} series"),
        };
        return (format!("{}, in {of}", plural(counts[0], "gap", "gaps")), true);
    }
    let over = counts.iter().filter(|&&n| n > 0).count();
    (format!("{} in {over} series", plural(total, "gap", "gaps")), false)
}

/// Say of lines of dots how many gaps were joined over, in place of the count
/// of gaps: only holes break such a line.
pub(super) fn joined_notes(list: &mut Vec<String>, series: &[Series], x: &XScale) {
    if series.iter().all(|s| s.gaps == 0) {
        return;
    }
    let counted = gap_words(series, &series.iter().map(|s| s.gaps).collect::<Vec<_>>()).0;
    let Some(at) = list.iter().position(|n| *n == counted) else {
        return;
    };
    list.remove(at);
    let broken: Vec<usize> = series.iter().map(|one| trace::holes(one, x).len()).collect();
    let joined: Vec<usize> =
        series.iter().zip(&broken).map(|(one, &holes)| one.gaps.saturating_sub(holes)).collect();
    let mut said = Vec::new();
    let any = joined.iter().any(|&n| n > 0);
    if any {
        let (words, shared) = gap_words(series, &joined);
        let comma = if shared { "," } else { "" };
        said.push(format!("{words}{comma} drawn straight across"));
    }
    if broken.iter().any(|&n| n > 0) {
        let (words, shared) = gap_words(series, &broken);
        let comma = if shared { "," } else { "" };
        let open = if any { format!("{comma} left open") } else { String::new() };
        said.push(format!("{words}{open}"));
    }
    list.splice(at..at, said);
}

/// The note on lines of dots through every value, `said` being how many points
/// they have, where those are more than the cells across or a dot column holds
/// several; `series` are the lines, of one plot or a panel each, `x.cells` wide.
pub(super) fn exact_note(series: &[Series], x: &XScale, said: &str) -> Option<String> {
    let lone = series.len() == 1;
    let crowded = |s: &Series| trace::shares_dot_columns(s, x) || s.drawn().count() > x.cells;
    if series.iter().any(crowded) {
        let line = if lone { "the line" } else { "its line" };
        Some(format!("{said}, every one on {line}"))
    } else {
        None
    }
}

/// A value a mark names is a dot of its own, off the line of means.
const NAMED_APART: &str = ", but a value the chart names is a dot at its own height";

/// The notes of a chart with a [`trace::dense`] line, ahead of the others and
/// in place of the one on columns: what the line is and, where any show
/// (`faint`), what the faint dots are; `several` series have none, and are told
/// when one of them has a value `named` by a mark, which stands off its line.
/// The series `others`, if any, are drawn through every value: then each kind
/// is named, and `near` says how near their values are.
pub(super) fn dense_notes(
    list: &mut Vec<String>,
    points: &str,
    (averaged, others): (&[&Series], &[&Series]),
    near: Option<String>,
    several: bool,
    named: bool,
    faint: bool,
) {
    let names = |which: &[&Series]| {
        if which.len() > NAMED_LEFT {
            let other = if which.first().map(|s| &s.name) == others.first().map(|s| &s.name) {
                "other "
            } else {
                ""
            };
            format!("{} {other}series", which.len())
        } else {
            let names: Vec<String> =
                which.iter().map(|s| s.name.replace(char::is_control, " ")).collect();
            names.join(", ")
        }
    };
    let each = if several && averaged.len() > 1 { "each line" } else { "the line" };
    let who = if others.is_empty() {
        String::new()
    } else {
        format!("{}: ", names(averaged))
    };
    let mut own = String::new();
    if averaged.iter().any(|s| s.ends_own) {
        own += if averaged.len() > 1 {
            " and ends on its last value"
        } else {
            " and ends on the last value"
        };
    }
    if several && named {
        own += NAMED_APART;
    }
    let mut said = vec![points.to_string()];
    said.push(format!("{who}{each} averages the points that fall in one column{own}"));
    if faint {
        said.push("faint dots are the single values".to_string());
    }
    if !others.is_empty() {
        let line = if others.len() > 1 { "each line" } else { "the line" };
        let near = near.map_or(String::new(), |near| format!(", {near}"));
        said.push(format!("{}: {line} passes through every value{near}", names(others)));
    }
    list.splice(0..0, said);
}

/// How many points the series of one plot hold, as a note says it: all of
/// them, `260 points`, `323 points each` where every series has as many, or
/// `162 to 170 points a series`.
pub(super) fn points_said(series: &[Series]) -> String {
    let counts: Vec<usize> = series.iter().map(|s| s.drawn().count() - s.carried).collect();
    let count = |n: usize| group_thousands(&n.to_string());
    match counts.as_slice() {
        [first, rest @ ..] if !rest.is_empty() && rest.iter().all(|c| c == first) => {
            format!("{} points each", count(*first))
        }
        [_, _, ..] => {
            let (least, most) = (counts.iter().min(), counts.iter().max());
            let (least, most) = (least.copied().unwrap_or(0), most.copied().unwrap_or(0));
            format!("{} to {} points a series", count(least), count(most))
        }
        _ => format!("{} points", count(counts.iter().sum())),
    }
}

/// [`points_said`] where each series has a panel of its own: `120 points a
/// panel`, or `up to 164 points a panel` where they differ.
pub(super) fn most_said(series: &[Series]) -> String {
    let counts: Vec<usize> = series.iter().map(|s| s.drawn().count()).collect();
    let most = counts.iter().copied().max().unwrap_or(0);
    let count = group_thousands(&most.to_string());
    match counts.as_slice() {
        [] | [_] => format!("{count} points"),
        all if all.iter().all(|&c| c == most) => format!("{count} points a panel"),
        _ => format!("up to {count} points a panel"),
    }
}

/// What was done to the data: the notes say that and no more. Advice is in
/// [`hints`]. `panels` when each series has its own panel.
pub(super) fn notes(
    table: &Table,
    data: &Data,
    columns: usize,
    panels: bool,
    how: &str,
) -> Vec<String> {
    let mut notes = Vec::new();
    let most = data
        .series
        .iter()
        .map(|s| s.drawn().count())
        .max()
        .unwrap_or(0);
    if most > columns {
        let said = if panels { most_said(&data.series) } else { points_said(&data.series) };
        notes.push(format!("{said} in {columns} columns: {how}"));
    }
    let gaps: Vec<usize> = data.series.iter().map(|s| s.gaps).collect();
    if gaps.iter().any(|&n| n > 0) {
        notes.push(gap_words(&data.series, &gaps).0);
    }
    if data.not_positive > 0 {
        notes.push(format!(
            "{} ≤ 0 not shown",
            plural(data.not_positive, "value", "values")
        ));
    }
    if data.too_large > 0 {
        notes.push(format!(
            "{} beyond 1e300 not shown",
            plural(data.too_large, "value", "values")
        ));
    }
    if data.rows_without_x > 0 {
        notes.push(format!(
            "{} with no x value not shown",
            plural(data.rows_without_x, "row", "rows")
        ));
    }
    notes.extend(data.ungrouped.clone());
    if !data.left_out.is_empty() {
        let clean = |n: &String| n.replace(char::is_control, " ");
        let names: Vec<String> = data.left_out.iter().take(NAMED_LEFT).map(clean).collect();
        let names = names.join(", ");
        let sum = data.left_sum.as_deref();
        let rest = data.left_out.len().saturating_sub(NAMED_LEFT);
        notes.push(if rest == 0 {
            let peaks = if data.left_out.len() == 1 { "lowest peak" } else { "lowest peaks" };
            let why: Vec<&str> = std::iter::once(peaks).chain(sum).collect();
            format!("not shown: {names} ({})", why.join(", "))
        } else {
            let sum = sum.map_or(String::new(), |s| format!(" ({s})"));
            format!(
                "showing {} of {} {} (highest peaks), not {names} and {rest} more{sum}",
                data.series.len(),
                data.total_series,
                if panels { "panels" } else { "series" }
            )
        });
    }
    // With period means, a note of their own counts the periods short of rows.
    // Lines the log reader left out are no rows: said first, so that they are
    // not read as more of the rows that are missing.
    let unread = |n: &&String| n.contains(" of the log hold");
    notes.extend(table.notes.iter().filter(unread).cloned());
    notes.extend(match &data.unrowed {
        Some(lost) => lost.clone(),
        None => data.means.is_none().then(|| missing_rows(data)).flatten(),
    });
    notes.extend(table.notes.iter().filter(|n| !unread(n)).cloned());
    notes
}

/// Steps of a regular series that are named one by one; more are counted.
const NAMED_STEPS: usize = 5;
const HOUR_MS: i64 = 3_600_000;
/// The least steps that show a series to be regular, and the most of a
/// hundred that may be longer than the usual one, where one always may: a file
/// that leaves out every eighth day has days off, and no rows missing.
const REGULAR: usize = 8;
const LONGER: usize = 10;

/// Where a series stands on its x axis, counted in the steps such an axis has:
/// months where every time is the first of a month, days where every time is
/// midnight, else milliseconds. `None` for text and for numbers that are not
/// whole.
pub(super) fn step_index(axis: &Axis, x: f64) -> Option<i64> {
    match axis {
        Axis::Time { zone, grain, .. } => {
            let wall = zone.wall_ms(x as i64);
            Some(match grain {
                Grain::Month | Grain::Year => {
                    let at = DateTime::from_ms(wall);
                    at.year * 12 + i64::from(at.month) - 1
                }
                Grain::Day => wall.div_euclid(DAY_MS),
                _ => x as i64,
            })
        }
        Axis::Number => (x.fract() == 0.0 && x.abs() < 9e15).then_some(x as i64),
        Axis::Text(_) => None,
    }
}

/// The x of a step index, the other way round.
pub(super) fn step_x(axis: &Axis, index: i64) -> f64 {
    let Axis::Time { zone, grain, .. } = axis else {
        return index as f64;
    };
    let wall = match grain {
        Grain::Month | Grain::Year => {
            DateTime::date(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1).to_ms()
        }
        Grain::Day => index * DAY_MS,
        _ => return index as f64,
    };
    zone.utc_of_wall(wall).unwrap_or_else(|past| past) as f64
}

/// The steps a series of regular steps has no row for, as step indices. A
/// series is regular when all but a few of its steps are of one length and the
/// rest are whole multiples of it: a month that is not in a file of months.
/// Blank cells are rows, and are gaps.
fn missing_steps(axis: &Axis, series: &Series) -> Vec<i64> {
    let at: Option<Vec<i64>> = series.points.iter().map(|p| step_index(axis, p.0)).collect();
    let Some(mut at) = at else {
        return Vec::new();
    };
    at.dedup();
    let steps: Vec<i64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    if steps.len() < REGULAR {
        return Vec::new();
    }
    let mut sorted = steps.clone();
    sorted.sort_unstable();
    // The middle step is the usual one when most steps are it.
    let usual = sorted[sorted.len() / 2];
    let alike = steps.iter().filter(|&&s| s == usual).count();
    let whole = usual > 0 && steps.iter().all(|s| s % usual == 0 && *s >= usual);
    if !whole || steps.len() - alike > (steps.len() * LONGER / 100).max(1) {
        return Vec::new();
    }
    let mut missing = Vec::new();
    for (from, step) in at.iter().zip(&steps) {
        missing.extend((1..step / usual).map(|k| from + k * usual));
    }
    missing
}

/// The note on rows a regular series does not have: the line runs straight
/// across them, as across any two neighbours, and a reader cannot see that
/// from the chart.
fn missing_rows(data: &Data) -> Option<String> {
    let each: Vec<Vec<i64>> = data.series.iter().map(|s| missing_steps(&data.axis, s)).collect();
    let most = each.iter().max_by_key(|m| m.len()).filter(|m| !m.is_empty())?;
    let with: Vec<&Series> =
        data.series.iter().zip(&each).filter(|(_, m)| !m.is_empty()).map(|(s, _)| s).collect();
    // The same rows are missing from every series, or the note says from which.
    let shared = each.iter().all(|m| m == most);
    let range = data.ends();
    let label = |index: i64| short_x(&data.axis, range, step_x(&data.axis, index));
    let of = match (shared, with.as_slice()) {
        (true, _) => String::new(),
        (false, [one]) => format!("{}: ", one.name.replace(char::is_control, " ")),
        (false, _) => {
            let rows: usize = each.iter().map(Vec::len).sum();
            return Some(format!(
                "{} missing in {} series, drawn straight across",
                plural(rows, "row", "rows"),
                with.len()
            ));
        }
    };
    // What one missing step is: a day where every day has its row.
    let usual = {
        let mut steps: Vec<i64> = with.first()?.points.iter().filter_map(|p| step_index(&data.axis, p.0)).collect();
        steps.dedup();
        let mut steps: Vec<i64> = steps.windows(2).map(|w| w[1] - w[0]).collect();
        steps.sort_unstable();
        *steps.get(steps.len() / 2)?
    };
    let (one, several) = match &data.axis {
        Axis::Time { written: Written::Quarter, .. } if usual == 3 => ("quarter".into(), "quarters".into()),
        Axis::Time { written: Written::Week, .. } if usual == 7 => ("week".into(), "weeks".into()),
        Axis::Time { grain: Grain::Day, .. } if usual == 1 => ("day".into(), "days".into()),
        Axis::Time { grain: Grain::Month, .. } if usual == 1 => ("month".into(), "months".into()),
        Axis::Time { grain: Grain::Year, .. } if usual == 12 => ("year".into(), "years".into()),
        Axis::Time { grain: Grain::Hour | Grain::Minute | Grain::Fine, .. } if usual == HOUR_MS => {
            ("hour".into(), "hours".into())
        }
        Axis::Time { grain: Grain::Hour | Grain::Minute | Grain::Fine, .. } => ("time".into(), "times".into()),
        Axis::Time { .. } => ("date".into(), "dates".into()),
        _ => (format!("value of {}", data.x_name), format!("values of {}", data.x_name)),
    };
    let n = most.len();
    let named: Vec<String> = most.iter().take(NAMED_STEPS).map(|&i| label(i)).collect();
    let more = n.saturating_sub(NAMED_STEPS);
    let rest = if more == 0 {
        String::new()
    } else {
        format!(" and {} more", group_thousands(&more.to_string()))
    };
    let (what, are): (&String, &str) = if n == 1 { (&one, "is") } else { (&several, "are") };
    Some(format!(
        "{of}{} {what} {are} missing, drawn straight across: {}{rest}",
        group_thousands(&n.to_string()),
        named.join(", "),
    ))
}

/// The unit that goes on labels, or else the word for the subtitle.
pub(super) fn units(table: &Table, spec: &LineSpec, opts: &Options) -> (Option<Unit>, Option<String>) {
    if let Some(u) = &opts.unit {
        let symbol = Unit::from_symbol(u);
        return (symbol, symbol.is_none().then(|| u.clone()));
    }
    let first = table.columns[spec.ys[0]].unit;
    let shared = first.filter(|_| spec.ys.iter().all(|&y| table.columns[y].unit == first));
    (shared, None)
}

fn headings(
    table: &Table,
    spec: &LineSpec,
    opts: &Options,
    data: &Data,
    unit: Option<String>,
) -> (String, String) {
    let y_names: Vec<&str> = data.series.iter().map(|s| s.name.as_str()).collect();
    let names = match spec.by {
        Some(by) => format!(
            "{} by {}",
            super::words::for_people(&table.columns[spec.ys[0]].name, opts.unit.as_deref()),
            super::words::for_people(&table.columns[by].name, None)
        ),
        None => {
            let said: Vec<String> = y_names.iter().map(|n| super::words::for_people(n, opts.unit.as_deref())).collect();
            said.join(", ")
        }
    };
    let title = opts.title.clone().unwrap_or(names);
    let mut parts = vec![x_range(data)];
    parts.extend(unit.filter(|u| !u.is_empty()));
    parts.extend(data.means.as_ref().map(|m| format!("mean of each {}", m.each)));
    if opts.log {
        parts.push("log scale".to_string());
    }
    // A column of row numbers that the file does not have.
    if table.log_x == Some(spec.x) && table.columns[spec.x].name == ROW_X {
        parts.push("x is the row number".to_string());
    }
    (title, parts.join(" · "))
}

/// One x value, written as the chart writes x.
fn x_label(axis: &Axis, x: f64) -> String {
    match axis {
        Axis::Time { zone, grain, written } => match written.period(zone.wall_ms(x as i64)) {
            Some((name, year)) => format!("{name} {year}"),
            None => time_range(x as i64, x as i64, *grain, zone),
        },
        Axis::Number => x.to_string(),
        Axis::Text(labels) => labels[x as usize].clone(),
    }
}

/// An x as a sentence writes it, in the shortest form that cannot be mistaken
/// on a chart whose x runs over `range`: the time of day when all of it is one
/// day, the month and day when all of it is one year.
pub(super) fn short_x(axis: &Axis, range: (f64, f64), x: f64) -> String {
    let Axis::Time { zone, grain, written: Written::Date } = axis else {
        return x_label(axis, x);
    };
    let at = |ms: f64| DateTime::from_ms(zone.wall_ms(ms as i64));
    let (first, last, here) = (at(range.0), at(range.1), at(x));
    let clock = || {
        if *grain == Grain::Fine {
            format!("{:02}:{:02}:{:02}", here.hour, here.minute, here.second)
        } else {
            format!("{:02}:{:02}", here.hour, here.minute)
        }
    };
    let one_year = first.year == last.year;
    let one_day = one_year && (first.month, first.day) == (last.month, last.day);
    match grain {
        Grain::Year | Grain::Month => x_label(axis, x),
        Grain::Day if one_year => month_day(&here),
        Grain::Day => x_label(axis, x),
        _ if one_day => clock(),
        // Over several days a time of day needs its date too.
        _ if one_year => format!("{}, {}", month_day(&here), clock()),
        _ => x_label(axis, x),
    }
}

/// A value as the direct labels write it.
pub(super) fn value_text(v: f64, unit: Option<Unit>) -> String {
    // Money under a thousand keeps its cents where it has any.
    let cents = matches!(unit, Some(Unit::Prefix(_))) && v.abs() < 1000.0 && v.fract() != 0.0;
    let s = match cents {
        true => format!("{v:.2}"),
        false => format_value(v),
    };
    unit.map_or(s.clone(), |u| u.apply(&s))
}

/// The data a sentence or a named point speaks of, when the plot leaves some
/// of it out: series past `--top`, values a log scale cannot show.
pub(super) fn whole(table: &Table, spec: &LineSpec, opts: &Options, data: &Data) -> Option<Data> {
    let cut = data.series.len() < data.total_series || data.not_positive > 0;
    let all = Options {
        log: false,
        top: Some(usize::MAX),
        ..opts.clone()
    };
    cut.then(|| gather(table, spec, &all, DEFAULT_TOP).ok())
        .flatten()
}

/// The series' names as the sentence, the marks and the end labels write them:
/// column names [for people](super::words::for_people), values of a column as they
/// are.
fn said_names(data: &Data, opts: &Options) -> Vec<String> {
    let written = |s: &Series| match data.grouped {
        true => s.name.replace(char::is_control, " "),
        false => {
            let short = super::words::for_people(without_unit(&s.name, opts.unit.as_deref()), opts.unit.as_deref());
            // Never the x column's name: `frame` beside x `frame`.
            let x = super::words::for_people(&data.x_name, None);
            if short.to_lowercase() == x.to_lowercase() {
                super::words::spaced(&s.name, None)
            } else {
                short
            }
        }
    };
    data.series.iter().map(written).collect()
}

/// A name without the unit in brackets at its end, `Consumed (kWh)`: where
/// `--unit` says the unit, or the bracket holds one.
fn without_unit<'a>(name: &'a str, unit: Option<&str>) -> &'a str {
    const UNITS: [&str; 26] = [
        "%", "$", "€", "£", "°c", "°f", "c", "f", "w", "kw", "kwh", "mwh", "ms", "s", "min", "h",
        "mb", "gb", "tb", "usd", "eur", "kg", "lb", "km", "mi", "m",
    ];
    let found = name.strip_suffix(')').and_then(|n| n.rsplit_once(" ("));
    match found {
        Some((bare, held)) if unit.is_some() || UNITS.contains(&held.to_lowercase().as_str()) => bare,
        _ => name,
    }
}

/// The name a sentence about a jumpy series starts with: none for a ratio,
/// whose name is an expression.
fn led_name(data: &Data, opts: &Options) -> String {
    let name = spoken_names(data, opts).remove(0);
    let ratio = data.series[0].name.contains(" / ");
    if ratio { String::new() } else { name }
}

/// [`said_names`] as a sentence writes them: no column name with an underscore.
fn spoken_names(data: &Data, opts: &Options) -> Vec<String> {
    let names = said_names(data, opts).into_iter();
    match data.grouped {
        true => names.collect(),
        false => names.map(|n| super::words::spaced(&n, None)).collect(),
    }
}

/// Where a lone series stands against `--target`, how fast it has been going
/// there, and when it would arrive at that rate.
fn towards(data: &Data, target: f64, unit: Option<Unit>, opts: &Options) -> Option<String> {
    let [one] = &data.series[..] else {
        return None;
    };
    let points: Vec<(f64, f64)> = one.drawn().collect();
    let &(at, last) = points.last()?;
    if opts.cumulative {
        if let Some(said) = total_towards(data, &points, target, unit, opts) {
            return Some(said);
        }
    }
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    let value = |v: f64| value_text(v, unit);
    if !climbing(&points, target) {
        return limit(data, &points, target, unit, unit_name(opts).filter(|_| unit.is_none()));
    }
    let share = match target > 0.0 && last >= 0.0 {
        true => format!(" ({})", super::words::percent(last / target * 100.0)),
        false => String::new(),
    };
    let mut said = format!("at {} of {}{word}{share}", value(last), value(target));
    let k = goal::rate_rows(points.len());
    let recent = &points[points.len() - k..];
    let Some(per_x) = goal::slope(recent) else {
        return Some(said);
    };
    // The step of the x the rate is told by.
    let drawn: Vec<(f64, Option<f64>)> = recent.iter().map(|p| (p.0, Some(p.1))).collect();
    let even = evenly_spaced(&data.axis, &drawn);
    let (step, one_step, steps) = match &data.axis {
        Axis::Time { .. } => {
            let (size, unit) = match even {
                true => step_unit(&data.axis, recent[0].0, recent[1].0),
                false => (0, "rows"),
            };
            let gap = recent[1].0 - recent[0].0;
            match (size, unit) {
                (1, "rows") | (0, _) => (DAY_MS as f64, "day".to_string(), "rows".to_string()),
                // Months and years are not of one length: the mean one.
                _ => {
                    let span = (recent[k - 1].0 - recent[0].0) / (k - 1) as f64;
                    let step = if even { span } else { gap };
                    let single = unit.trim_end_matches('s').to_string();
                    match size {
                        1 => (step, single, unit.to_string()),
                        _ => (step / size as f64, single, "rows".to_string()),
                    }
                }
            }
        }
        _ if data.x_name.to_lowercase().ends_with("year") => (1.0, "year".to_string(), "rows".to_string()),
        _ => (if even { recent[1].0 - recent[0].0 } else { 1.0 }, "row".to_string(), "rows".to_string()),
    };
    if !even && !matches!(data.axis, Axis::Time { .. }) && one_step == "row" {
        return Some(said);
    }
    let rate = per_x * step;
    let amount = value(rate.abs());
    if amount == value(0.0) {
        return Some(said);
    }
    let verb = if rate > 0.0 { "grew" } else { "fell" };
    said.push_str(&format!("; {verb} {amount}{word} a {one_step} over the last {k} {steps}"));
    if per_x > 0.0 && last < target {
        let reach = at + (target - last) / per_x;
        let when = match &data.axis {
            Axis::Time { zone, grain, .. } if reach - at < 100.0 * 366.0 * DAY_MS as f64 => {
                goal::date_ahead(reach, zone, matches!(grain, Grain::Month | Grain::Year))
            }
            Axis::Number if one_step == "year" && reach - at < 1000.0 => Some(format!("{:.0}", reach.ceil())),
            _ => None,
        };
        if let Some(when) = when {
            // When it is reached is what is asked of a goal.
            let (stands, rate) = said.split_once("; ").unwrap_or((&said, ""));
            said = format!("{stands}, reached around {when} at this rate; {rate}");
        }
    }
    Some(said)
}

/// The share of the distance to a goal that a series has to have come, each
/// third of the way, for it to be climbing towards it.
const COME: f64 = 0.2;

/// Whether a series has risen or fallen steadily towards `target`: the level
/// now lies between its start and the target, the thirds follow one another
/// that way, and so does the last of them.
fn climbing(points: &[(f64, f64)], target: f64) -> bool {
    let n = points.len();
    let (first, last) = (points[0].1, points[n - 1].1);
    let way = (target - first).signum();
    if first == target || (last - first) * way <= 0.0 || (target - last) * way < 0.0 {
        return false;
    }
    if n < 6 {
        return true;
    }
    let third = |k: usize| {
        let part = &points[k * n / 3..(k + 1) * n / 3];
        part.iter().map(|p| p.1).sum::<f64>() / part.len() as f64
    };
    let (a, b, c) = (third(0), third(1), third(2));
    let still = goal::slope(&points[2 * n / 3..]).is_some_and(|s| s * way > 0.0);
    (b - a) * way > 0.0 && (c - b) * way > 0.0 && (c - a) * way > COME * (target - first).abs() && still
}

/// A length of time in its two largest units: `6 h 40 min`, `3 days`.
fn duration(ms: f64) -> String {
    let minutes = (ms / 60_000.0).round() as i64;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match () {
        _ if days > 0 && hours > 0 => format!("{} {hours} h", plural(days as usize, "day", "days")),
        _ if days > 0 => plural(days as usize, "day", "days"),
        _ if hours > 0 && mins > 0 => format!("{hours} h {mins} min"),
        _ if hours > 0 => format!("{hours} h"),
        _ => format!("{mins} min"),
    }
}

/// The most stretches beyond a target that still make it a limit.
const KEEPS_TO: usize = 10;

/// A target that the series is not on its way to is a limit: how long it was on
/// the side of it where fewer values lie, or how near it came.
fn limit(
    data: &Data,
    points: &[(f64, f64)],
    target: f64,
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<String> {
    let word = word.map_or(String::new(), |w| format!(" {w}"));
    let value = |v: f64| value_text(v, unit);
    let range = data.ends();
    let at = |x: f64| short_x(&data.axis, range, x);
    let over = points.iter().filter(|p| p.1 > target).count();
    let under = points.iter().filter(|p| p.1 < target).count();
    // The side on which the furthest value lies; a side never reached where all
    // values are on one.
    let furthest_off = |way: f64| points.iter().map(|p| (p.1 - target) * way).fold(0.0, f64::max);
    let above = match over == 0 || under == 0 {
        true => under > 0,
        false => furthest_off(1.0) >= furthest_off(-1.0),
    };
    let (side, furthest) = if above { ("above", "highest") } else { ("below", "lowest") };
    let limit = format!("{}{word}", value(target));
    let beyond = |v: f64| if above { v > target } else { v < target };
    let extreme = points
        .iter()
        .copied()
        .reduce(|a, b| if (b.1 > a.1) == above && b.1 != a.1 { b } else { a })
        .unwrap_or(points[0]);
    let when = |x: f64| {
        let x = at(x);
        format!("{} {x}", summary::on_day(&x))
    };
    if !points.iter().any(|p| beyond(p.1)) {
        return Some(format!("never {side} {limit}; closest {} {}", value(extreme.1), when(extreme.0)));
    }
    // Stretches of rows on the far side, as (first, last) places.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        if beyond(p.1) {
            match runs.last_mut() {
                Some(run) if run.1 + 1 == i => run.1 = i,
                _ => runs.push((i, i)),
            }
        }
    }
    // A level crossed time and again is one the series keeps to, not a limit.
    if runs.len() > KEEPS_TO {
        return None;
    }
    let other = points
        .iter()
        .copied()
        .reduce(|a, b| if (b.1 > a.1) != above && b.1 != a.1 { b } else { a })
        .unwrap_or(points[0]);
    let opposite = if above { "lowest" } else { "highest" };
    let top = format!(
        "; {furthest} {} {}; {opposite} {} {}",
        value(extreme.1),
        when(extreme.0),
        value(other.1),
        when(other.0)
    );
    if !matches!(data.axis, Axis::Time { .. }) {
        let rows: usize = runs.iter().map(|r| r.1 - r.0 + 1).sum();
        let runs = plural(runs.len(), "stretch", "stretches");
        return Some(format!("{side} {limit} in {rows} of {} rows ({runs}){top}", points.len()));
    }
    // A row stands for the time to the next one, and no longer than rows usually
    // lie apart: a hole in the file is not counted.
    let mut steps: Vec<f64> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    steps.sort_by(f64::total_cmp);
    let usual = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
    let held = |i: usize| points.get(i + 1).map_or(usual, |next| (next.0 - points[i].0).min(usual));
    let length = |run: &(usize, usize)| (run.0..=run.1).map(held).sum::<f64>();
    let all: f64 = runs.iter().map(length).sum();
    let longest = runs.iter().copied().reduce(|a, b| if length(&b) > length(&a) { b } else { a });
    let longest = longest?;
    // Rows of days are told in days.
    let time = |ms: f64| match usual >= DAY_MS as f64 {
        true => plural((ms / DAY_MS as f64).round() as usize, "day", "days"),
        false => duration(ms),
    };
    let end = points.get(longest.1 + 1).map_or(points[longest.1].0 + usual, |p| p.0);
    let span = summary::from_to(&at(points[longest.0].0), &at(end));
    let span = match runs.len() {
        1 => span,
        _ => format!("the longest {span}"),
    };
    let counted = match runs.len() {
        1 => String::new(),
        k => format!(" in all ({k} stretches)"),
    };
    Some(format!("{side} {limit} for {}{counted}, {span}{top}", time(all)))
}

/// `--stats` of a running total: what each calendar month added.
fn month_totals(data: &Data, unit: Option<Unit>) -> Vec<String> {
    let Axis::Time { zone, .. } = &data.axis else {
        return Vec::new();
    };
    let month = |x: f64| {
        let (year, month, _) = civil_from_days(zone.wall_ms(x as i64).div_euclid(DAY_MS));
        (year, month)
    };
    const NAMES: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    data.series
        .iter()
        .flat_map(|one| {
            let mut ends: Vec<((i64, u32), f64)> = Vec::new();
            for (x, total) in one.drawn() {
                match ends.last_mut() {
                    Some(held) if held.0 == month(x) => held.1 = total,
                    _ => ends.push((month(x), total)),
                }
            }
            let name = one.name.replace(char::is_control, " ");
            let mut before = 0.0;
            ends.into_iter().map(move |((year, month), total)| {
                let added = tidy(total - before);
                before = total;
                format!("total {name} {} {year}: {}", NAMES[(month as usize - 1) % 12], value_text(added, unit))
            })
        })
        .collect()
}

/// The even pace from the first row, or nothing on Jan 1, to a goal.
#[derive(Clone, Copy)]
struct Pace {
    from: f64,
    to: f64,
    start: f64,
    target: f64,
}

/// The pace from the first row of one series over time to `target` at `due`.
fn due_pace(data: &Data, due: f64, target: f64) -> Option<Pace> {
    let [one] = &data.series[..] else {
        return None;
    };
    let (from, start) = one.drawn().next()?;
    let time = matches!(data.axis, Axis::Time { .. });
    (time && due > from).then_some(Pace { from, to: due, start, target })
}

/// The rows of the last [`RATE_DAYS`] that give a rate, and the rows it is
/// taken over where those days hold fewer.
const RATE_ROWS: (usize, usize) = (4, 8);

/// A step this many times the usual one, away from a target, is a refill (or
/// a clear-out): what stands after it is a new stretch.
const JUMP: f64 = 5.0;
/// The rows a stretch needs to give a rate.
const STRETCH: usize = 10;
/// How much of a stretch's course its straight line has to tell.
const STRAIGHT: f64 = 0.8;
/// How far apart the two rates are before both dates are given.
const RATES_DIFFER: f64 = 0.2;

/// Where a series that has been refilled reaches `target`, at the rate since
/// the last refill (and at that of the last 30 days where they differ): the
/// sentence, and the straight continuations to draw.
fn landing(data: &Data, target: f64, unit: Option<Unit>, opts: &Options) -> Option<Landing> {
    let ([one], Axis::Time { zone, .. }) = (&data.series[..], &data.axis) else {
        return None;
    };
    let points: Vec<(f64, f64)> = one.drawn().collect();
    let &(at, last) = points.last()?;
    let way = (target - last).signum();
    // A series on its way there as a whole is told by its recent rate.
    if last == target || points.len() < STRETCH || climbing(&points, target) {
        return None;
    }
    let mut steps: Vec<f64> = points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    steps.sort_by(f64::total_cmp);
    let usual = steps[steps.len() / 2];
    let jumped = |w: &[(f64, f64)]| (w[1].1 - w[0].1) * way < -JUMP * usual;
    let since = points.windows(2).rposition(jumped)? + 1;
    let stretch = &points[since..];
    if usual <= 0.0 || stretch.len() < STRETCH || stretch.iter().any(|p| (target - p.1) * way <= 0.0) {
        return None;
    }
    // The rate towards the target a day, and how straight the stretch is.
    let rate = goal::slope(stretch)? * way * DAY_MS as f64;
    let mean = stretch.iter().map(|p| p.1).sum::<f64>() / stretch.len() as f64;
    let mid = stretch.iter().map(|p| p.0).sum::<f64>() / stretch.len() as f64;
    let line = |p: &(f64, f64)| mean + rate * way * (p.0 - mid) / DAY_MS as f64;
    let off: f64 = stretch.iter().map(|p| (p.1 - line(p)).powi(2)).sum();
    let all: f64 = stretch.iter().map(|p| (p.1 - mean).powi(2)).sum();
    if rate <= 0.0 || off > (1.0 - STRAIGHT) * all {
        return None;
    }
    let month = (at - RATE_DAYS * DAY_MS as f64).max(stretch[0].0);
    let lately: Vec<(f64, f64)> = stretch.iter().copied().filter(|p| p.0 >= month).collect();
    let recent = (month > stretch[0].0 && lately.len() >= RATE_ROWS.0)
        .then(|| goal::slope(&lately).map(|s| s * way * DAY_MS as f64))
        .flatten()
        .filter(|&r| r > 0.0 && (r - rate).abs() > RATES_DIFFER * rate);
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    let value = |v: f64| format!("{}{word}", value_text(v, unit));
    // A rate is no more exact than a tenth, or three figures.
    let a_day = |v: f64| {
        let size = 10f64.powf(v.log10().floor() - 2.0).max(if v < 1.0 { 0.01 } else { 0.1 });
        format!("{} a day", value((v / size).round() * size))
    };
    let days = |r: f64| (target - last).abs() / r;
    let reach = |r: f64| at + days(r) * DAY_MS as f64;
    // Further off than this is no date to plan by.
    if days(rate) > 10.0 * 366.0 {
        return None;
    }
    let date = |r: f64| goal::date_ahead(reach(r), zone, false);
    let count = |r: f64| crate::num::group_thousands(&format!("{:.0}", days(r).floor()));
    let jump = short_x(&data.axis, data.ends(), stretch[0].0);
    let what = if way < 0.0 { "refill" } else { "drop" };
    let since = format!("{} since the {what} {} {jump}", a_day(rate), summary::on_day(&jump));
    let goal = value(target);
    let said = match recent {
        None => {
            let lands = format!("it reaches {goal} about {}, in {} days", date(rate)?, count(rate));
            let full = format!("at {since}, {lands}");
            match full.chars().count() <= super::HEADLINE {
                true => full,
                false => lands,
            }
        }
        Some(lately) => format!(
            "it reaches {goal} between {} and {}, at {} or {}",
            date(rate.max(lately))?,
            date(rate.min(lately))?,
            a_day(rate.max(lately)),
            a_day(rate.min(lately)),
        ),
    };
    // Drawn where the chart stays at least half data.
    let span = at - points[0].0;
    let ahead = [Some(rate), recent]
        .into_iter()
        .flatten()
        .filter(|&r| reach(r) - points[0].0 <= 2.0 * span)
        .map(|r| Pace { from: at, to: reach(r), start: last, target })
        .collect();
    // The level before the step: a lone reading below nothing among others is
    // not it.
    let first = points.len() - stretch.len();
    let mut before = points[first - 1].1;
    if before < 0.0 && first > 1 && points[first - 2].1 >= 0.0 {
        before = points[first - 2].1;
    }
    let step = stretch[0].1 - before;
    // 83% to 60% is 23 points, not 23% less.
    let size = match unit {
        Some(Unit::Percent) => format!("{} points", value_text(step.abs(), None)),
        _ => value_text(step.abs(), unit),
    };
    let sign = if step < 0.0 { "-" } else { "+" };
    let around = (points[first.saturating_sub(2)].0, points[(first + 1).min(points.len() - 1)].0);
    Some(Landing { said, ahead, jump: (stretch[0].0, format!("{sign}{size}{word}, {jump}")), around })
}

/// The sentence of a [`landing`] with how far from the date asked about that is.
fn beside_due(said: String, data: &Data, (target, unit): (f64, Option<Unit>), due: Option<f64>) -> String {
    let (Some(due), Axis::Time { zone, .. }) = (due, &data.axis) else {
        return said;
    };
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let Some(since) = last_step_back(&points, target > points[points.len() - 1].1) else {
        return said;
    };
    let (Some(rate), Some(&(at, last))) = (goal::slope(&points[since..]), points.last()) else {
        return said;
    };
    // Counted between the two dates that are said.
    let day = |x: f64| smooth::key("day", zone, x);
    let days = day(due) - day(at + (target - last) / rate);
    let (Some(date), Some((lead, _))) = (goal::date_ahead(due, zone, false), said.rsplit_once(", in ")) else {
        return said;
    };
    let date = date.split(',').next().unwrap_or(&date);
    let count = |d: i64| if d == 1 { "1 day".to_string() } else { format!("{d} days") };
    let said = match days {
        0 => format!("{lead}, the day asked about"),
        d if d > 0 => format!("{lead}, {} before {date}", count(d)),
        d => format!("{lead}, {} after {date}", count(-d)),
    };
    // The date is the answer: where its rate does not fit beside it, the level
    // now stands in for it, or nothing does.
    match (said.chars().count() > super::HEADLINE, said.find("it reaches ")) {
        (true, Some(lands)) => {
            let now = format!("at {} on {}, {}", value_text(last, unit), short_x(&data.axis, data.ends(), at), &said[lands..]);
            if now.chars().count() <= super::HEADLINE { now } else { said[lands..].to_string() }
        }
        _ => said,
    }
}

/// Where a run since a step will come to: the sentence, the continuations, and
/// the step itself for its one label.
struct Landing {
    said: String,
    ahead: Vec<Pace>,
    jump: (f64, String),
    around: (f64, f64),
}

/// The place of the first value after the last sudden step away from a goal
/// that lies `up` or down: a disk cleared out, a tank refilled.
fn last_step_back(points: &[(f64, f64)], up: bool) -> Option<usize> {
    let mut steps: Vec<f64> = points.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    if steps.len() < STRETCH {
        return None;
    }
    steps.sort_by(f64::total_cmp);
    let usual = steps[steps.len() / 2];
    let way = if up { 1.0 } else { -1.0 };
    let back = |w: &[(f64, f64)]| usual > 0.0 && (w[1].1 - w[0].1) * way < -JUMP * usual;
    points.windows(2).rposition(back).map(|k| k + 1)
}

/// The row the present rate is counted from, and what that stretch is called.
/// Across a sudden step back there is no rate: it is counted from after it.
fn rate_from(points: &[(f64, f64)], up: bool) -> ((f64, f64), String) {
    let n = points.len();
    let (from, over) = rate_window(points);
    match last_step_back(points, up).filter(|&k| points[k].0 > from.0 && n - k >= RATE_ROWS.0) {
        Some(k) => {
            let days = ((points[n - 1].0 - points[k].0) / DAY_MS as f64).round();
            let what = if up { "drop" } else { "refill" };
            (points[k], format!("the {days} days since the {what}"))
        }
        None => (from, over),
    }
}

/// [`rate_from`] by time and rows alone.
fn rate_window(points: &[(f64, f64)]) -> ((f64, f64), String) {
    let n = points.len();
    let at = points[n - 1].0;
    let window = RATE_DAYS * DAY_MS as f64;
    let recent = points.iter().filter(|p| p.0 > at - window).count();
    let held = points.iter().rposition(|p| p.0 <= at - window);
    match held.filter(|_| recent >= RATE_ROWS.0) {
        Some(k) => (points[k], format!("the last {RATE_DAYS} days")),
        None => {
            let k = n.saturating_sub(RATE_ROWS.1 + 1);
            let rows = n - 1 - k;
            let step = (at - points[k].0) / rows.max(1) as f64 / DAY_MS as f64;
            let each = if (6.5..7.5).contains(&step) { "weeks" } else { "rows" };
            (points[k], format!("the last {rows} {each}"))
        }
    }
}

/// The series carried on at the present rate to the date of its goal, where it
/// moves towards it.
fn forecast(data: &Data, pace: Pace) -> Option<Pace> {
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let &(at, last) = points.last()?;
    let up = pace.target >= pace.start;
    let there = if up { last >= pace.target } else { last <= pace.target };
    let (first, _) = rate_from(&points, up);
    let per_day = (last - first.1) / ((at - first.0) / DAY_MS as f64);
    let towards = per_day.is_finite() && per_day != 0.0 && (per_day > 0.0) == up;
    (towards && !there && at < pace.to).then(|| Pace {
        from: at,
        to: pace.to,
        start: last,
        target: last + per_day * (pace.to - at) / DAY_MS as f64,
    })
}

/// Where the present rate lands against a goal with a date.
fn due_said(data: &Data, pace: Pace, unit: Option<Unit>, opts: &Options) -> String {
    let Pace { to, start, target, .. } = pace;
    let Axis::Time { zone, .. } = &data.axis else {
        return String::new();
    };
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let n = points.len();
    let (at, last) = points[n - 1];
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    let value = |v: f64| value_text(v, unit);
    // A projection is no more exact than this.
    let round = |v: f64| {
        let size = 10f64.powf(v.abs().max(1.0).log10().floor() - 2.0).max(0.01);
        (v / size).round() * size
    };
    let when = short_x(&data.axis, data.ends(), at);
    let due = goal::date_ahead(to, zone, false).unwrap_or_default();
    // The way the goal lies, and whether the last value is there.
    let up = target >= start;
    let there = |v: f64| if up { v >= target } else { v <= target };
    let said = format!("at {} of {}{word} {} {when}", value(last), value(target), summary::on_day(&when));
    if there(last) {
        return format!("{said}: reached");
    }
    if at >= to {
        let short = value(((target - last).abs() * 100.0).round() / 100.0);
        return format!("{said}: {due} has passed, {short}{word} short");
    }
    let (first, over) = rate_from(&points, up);
    let days = (at - first.0) / DAY_MS as f64;
    if days <= 0.0 {
        return said;
    }
    let per_day = (last - first.1) / days;
    if per_day == 0.0 || (per_day > 0.0) != up {
        // What stood there before is a fact; that it "did not move" is not.
        let then = short_x(&data.axis, data.ends(), first.0);
        return format!("{said}, no closer than {} {then} ({})", summary::on_day(&then), value(first.1));
    }
    // A rate to two figures, and a shortfall to a whole number: they are
    // carried on from a few rows.
    let week = value(smooth::figures(per_day.abs() * 7.0, 2, 2));
    let amount = |v: f64| value(if v >= 5.0 { smooth::figures(v.round(), 3, 0) } else { smooth::figures(v, 2, 1) });
    let lands = last + per_day * (to - at) / DAY_MS as f64;
    // The rate since the first row is as honest: where the two land well apart,
    // both are said.
    let (from, begun) = points[0];
    let overall = (last - begun) / ((at - from) / DAY_MS as f64);
    let lands_overall = last + overall * (to - at) / DAY_MS as f64;
    let steady = last_step_back(&points, up).is_none();
    let apart = steady && (lands - lands_overall).abs() > (target - last).abs() * RATES_APART;
    if apart && overall != 0.0 && (overall > 0.0) == up {
        let since = short_x(&data.axis, data.ends(), from);
        let short = |v: f64| amount(round((target - v).abs()));
        let (of_late, of_all) = (short(lands), short(lands_overall));
        return match (there(lands), there(lands_overall)) {
            (true, true) => format!("{said}: on track either way for {due}"),
            (true, false) => format!("{said}: on track at the recent rate, not at that since {since}"),
            (false, true) => format!("{said}: on track at the pace since {since}, not at the recent one"),
            (false, false) if of_late == of_all => format!("{said}: heading for {of_all}{word} short by {due}"),
            (false, false) => {
                let (less, more) = if short_of(lands, target) < short_of(lands_overall, target) {
                    (of_late, of_all)
                } else {
                    (of_all, of_late)
                };
                format!("{said}: heading for {less} to {more}{word} short by {due}")
            }
        };
    }
    let rate = [format!(" at the rate of {over} ({week}{word} a week)"), format!(" at {week}{word} a week"), String::new()];
    let told = |rate: &String| match there(lands) {
        true => {
            let reach = at + (target - last) / per_day * DAY_MS as f64;
            let found = goal::date_ahead(reach, zone, false).unwrap_or_default();
            format!("{said}: on track{rate}, reached around {found}")
        }
        false => format!("{said}: {}{word} short by {due}{rate}", amount((target - lands).abs())),
    };
    let fits = |s: &String| s.chars().count() <= super::HEADLINE;
    rate.iter().map(told).find(fits).unwrap_or(said.clone())
}

fn short_of(v: f64, target: f64) -> f64 {
    (target - v).abs()
}

/// What a running total came to, how much a period added and which the most.
fn added_up(data: &Data, unit: Option<Unit>, opts: &Options) -> Option<String> {
    let Axis::Time { zone, .. } = &data.axis else {
        return None;
    };
    let [one] = &data.series[..] else {
        return None;
    };
    let mut before = 0.0;
    let adds: Vec<(f64, f64)> = one
        .drawn()
        .map(|(x, total)| {
            let added = total - before;
            before = total;
            (x, added)
        })
        .collect();
    let (&(first, _), &(last, _)) = (adds.first()?, adds.last()?);
    let value = |v: f64| {
        let scaled = v * 100.0;
        if v.abs() >= 1.0 && scaled.is_finite() {
            value_text(scaled.round() / 100.0, unit)
        } else {
            value_text(tidy(v), unit)
        }
    };
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    let when = smooth::day_of(&data.axis, data.ends(), last);
    let mut said = format!("{}{word} in all by {when}", value(before));
    let day = |x: f64| zone.wall_ms(x as i64).div_euclid(DAY_MS);
    let days = day(last) - day(first) + 1;
    // The longest period that gives a few of them.
    let period = smooth::longest(zone, &adds, &["day", "week", "month", "quarter", "year"]).map(|p| p.0);
    let Some(period) = period else {
        return Some(said);
    };
    let mut sums: Vec<(f64, f64)> = Vec::new();
    for &(x, v) in &adds {
        match sums.last_mut() {
            Some(held) if smooth::key(period, zone, held.0) == smooth::key(period, zone, x) => held.1 += v,
            _ => sums.push((x, v)),
        }
    }
    let spanned = smooth::key(period, zone, last) - smooth::key(period, zone, first) + 1;
    let each = match period {
        "day" => before / days as f64,
        _ => before / spanned as f64,
    };
    let most = sums.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a })?;
    let at = match period {
        "day" => format!("on {}", smooth::day_of(&data.axis, data.ends(), most.0)),
        "week" => format!("in the week of {}", smooth::period_name("week", zone, most.0).replace("wk ", "")),
        _ => format!("in {}", smooth::period_name(period, zone, most.0)),
    };
    let round = if each.abs() >= 100.0 { each.round() } else if each.abs() >= 1.0 { (each * 10.0).round() / 10.0 } else { tidy(each) };
    said += &format!("; about {} a {period}, most {at} ({})", value(round), value(most.1));
    Some(said)
}

/// The days of a year within which its first row lies for a goal to be that of
/// the year.
const YEAR_STARTS: i64 = 14;

/// The first and last day of the year a day stands in.
fn year_of(day: i64) -> (i64, i64) {
    let year = civil_from_days(day).0;
    let (mut first, mut last) = (day, day);
    while civil_from_days(first - 1).0 == year {
        first -= 1;
    }
    while civil_from_days(last + 1).0 == year {
        last += 1;
    }
    (first, last)
}

/// The even pace from nothing on Jan 1 to `target` on Dec 31, for a running
/// total whose rows start early in that year and end in it.
fn year_pace(data: &Data, target: f64) -> Option<Pace> {
    let Axis::Time { zone, .. } = &data.axis else {
        return None;
    };
    let [one] = &data.series[..] else {
        return None;
    };
    let (start, at) = (one.drawn().next()?.0, one.drawn().last()?.0);
    let day = |x: f64| zone.wall_ms(x as i64).div_euclid(DAY_MS);
    let (first, last) = year_of(day(start));
    let held = day(start) - first < YEAR_STARTS && day(at) <= last && target > 0.0;
    // The x of a day is as far from the data's as the days are.
    let x = |d: i64| start + (d - day(start)) as f64 * DAY_MS as f64;
    held.then(|| Pace { from: x(first), to: x(last), start: 0.0, target })
}

/// The pace as one dashed line of dots from its start to its goal, under the
/// data: in the cells no data line has, and its last one over the rule of the
/// goal, so that it is seen to arrive. `height` is where a value stands, in
/// rows; `tone` the colour of a line that is the series carried on.
fn draw_pace(
    canvas: &mut Canvas,
    pace: Pace,
    layout: &Layout,
    top: usize,
    height: &dyn Fn(f64) -> f64,
    tone: Tone,
) {
    let Pace { from, to, start, target } = pace;
    let end = rule_row(height(target), &layout.y);
    let dots = trace::sloped_dashes((from, height(start)), (to, height(target)), end, &layout.x, &layout.y);
    let last = layout.x.dot(to) / 2;
    let plain = match tone {
        Tone::Text => Role::MarkLine,
        fg => Role::Paint { fg, bg: Tone::Ground },
    };
    for row in 0..layout.y.rows() {
        for column in 0..layout.x.cells {
            let Some(ch) = dots.glyph(column, row) else {
                continue;
            };
            let (at, down) = (layout.left + column, top + row);
            let cell = canvas.get(at, down);
            let arrives = column == last && row == end && cell.ch == '╌';
            match cell.role {
                Role::Paint { bg, .. } if matches!(cell.ch, ' ' | '─') || arrives => {
                    let series = cell.series;
                    canvas.put(at, down, ch, Role::Paint { fg: tone, bg }, series);
                }
                Role::Empty | Role::Rule | Role::ZeroRule => canvas.put(at, down, ch, plain, None),
                _ if arrives => canvas.put(at, down, ch, plain, None),
                _ => {}
            }
        }
    }
}

/// Where a total stands against the even pace of its year.
fn year_said(
    data: &Data,
    points: &[(f64, f64)],
    pace: Pace,
    unit: Option<Unit>,
    word: &str,
) -> String {
    let Pace { from, to, target, .. } = pace;
    let value = |v: f64| value_text(v, unit);
    // Tenths are enough for what is left and for a rate.
    let tenth = |v: f64| smooth::tenth(v, &value);
    let range = data.ends();
    let date = |x: f64| short_x(&data.axis, range, x);
    let (at, last) = points[points.len() - 1];
    let when = date(at);
    let left = ((to - at) / DAY_MS as f64).round() as usize;
    let mut said = format!("at {} of {}{word} {} {when}", value(last), value(target), summary::on_day(&when));
    said += &match points.iter().find(|p| p.1 >= target) {
        Some(reached) => {
            let x = date(reached.0);
            format!(": reached {} {x}", summary::on_day(&x))
        }
        None => format!(
            ": {}{word} short with {} of the year left",
            tenth(target - last),
            plural(left, "day", "days")
        ),
    };
    let window = RATE_DAYS * DAY_MS as f64;
    if let Some(&(_, then)) = points.iter().rev().find(|p| p.0 <= at - window) {
        let per_day = (last - then) / RATE_DAYS;
        if per_day > 0.0 {
            said += &format!("; {}{word} a week over the last {RATE_DAYS} days", tenth(per_day * 7.0));
            let reach = at + (target - last) / per_day * DAY_MS as f64;
            let zone = match &data.axis {
                Axis::Time { zone, .. } => Some(zone),
                _ => None,
            };
            let ahead = zone.filter(|_| last < target && reach - at < 100.0 * 366.0 * DAY_MS as f64);
            if let Some(found) = ahead.and_then(|zone| goal::date_ahead(reach, zone, false)) {
                said += &format!(", at which rate {} is reached around {found}", value(target));
            }
        }
    }
    // The pace at the end of the day `d` days after Jan 1.
    let days = ((to - from) / DAY_MS as f64).round();
    let pace_on = |d: f64| target * d / days;
    let day_of = |x: f64| ((x - from) / DAY_MS as f64).round();
    if points.iter().all(|p| p.1 >= target) {
        return said;
    }
    if last < pace_on(day_of(at)) {
        // The total stands still between rows while the pace rises.
        let held = points.iter().rposition(|p| p.1 >= pace_on(day_of(p.0)));
        said += &match held {
            None => "; behind the even pace all year".to_string(),
            Some(k) => {
                let next = points.get(k + 1).map_or(at, |p| p.0);
                let crossed = (points[k].1 * days / target).floor() + 1.0;
                let x = date((from + crossed * DAY_MS as f64).clamp(points[k].0, next));
                format!("; behind the even pace since {x}")
            }
        };
    } else {
        said += "; ahead of the even pace";
    }
    said
}

/// The part of the gap left by which two rates must land apart to be told both.
const RATES_APART: f64 = 0.1;

/// The days whose total a running total's rate is told by.
const RATE_DAYS: f64 = 30.0;

/// Where a running total over time stands against its goal: the share of the
/// goal and of the year gone, how fast it grew of late, and when it would
/// arrive at that rate.
fn total_towards(
    data: &Data,
    points: &[(f64, f64)],
    target: f64,
    unit: Option<Unit>,
    opts: &Options,
) -> Option<String> {
    let Axis::Time { zone, grain, .. } = &data.axis else {
        return None;
    };
    let &(at, last) = points.last()?;
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    if let Some(pace) = data.pace {
        return Some(year_said(data, points, pace, unit, &word));
    }
    let value = |v: f64| value_text(v, unit);
    let when = short_x(&data.axis, data.ends(), at);
    let share = match target > 0.0 && last >= 0.0 {
        true => format!(" ({})", super::words::percent(last / target * 100.0)),
        false => String::new(),
    };
    let mut said = format!(
        "at {} of {}{word} {} {when}{share}",
        value(last),
        value(target),
        summary::on_day(&when)
    );
    let window = RATE_DAYS * DAY_MS as f64;
    let before = points.iter().rev().find(|p| p.0 <= at - window);
    if let Some(&(_, then)) = before {
        let per_day = (last - then) / RATE_DAYS;
        if per_day > 0.0 {
            // Tenths are enough for a rate.
            let week = (per_day * 70.0).round() / 10.0;
            said.push_str(&format!(
                "; grew {}{word} a week over the last {RATE_DAYS} days",
                value(week)
            ));
            let reach = at + (target - last) / per_day * DAY_MS as f64;
            if last < target && reach - at < 100.0 * 366.0 * DAY_MS as f64 {
                let month = matches!(grain, Grain::Month | Grain::Year);
                if let Some(date) = goal::date_ahead(reach, zone, month) {
                    // When it is reached is what is asked of a goal.
                    let (stands, rate) = said.split_once("; ").unwrap_or((&said, ""));
                    said = format!("{stands}, reached around {date} at this rate; {rate}");
                }
            }
        }
    }
    Some(said)
}

/// `said` with `rose 21% from 380 to 460`, told from the first row and the
/// last, replaced by the change from the first whole period to the last.
fn by_periods(said: String, data: &Data, points: &[(f64, f64)], unit: Option<Unit>, opts: &Options) -> String {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return said;
    };
    let value = |v: f64| value_text(v, unit);
    let ends = format!(" from {} to {}", value(first.1), value(last.1)).replace('-', "−");
    let Some(to) = said.find(&ends) else {
        return said;
    };
    let Some(from) = ["rose", "fell"].iter().filter_map(|verb| said[..to].rfind(verb)).max() else {
        return said;
    };
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}"));
    let percent = unit == Some(Unit::Percent)
        || summary::in_points(&data.series[0].name, points.iter().map(|p| p.1), false);
    let words = smooth::Words {
        name: String::new(),
        value: &value,
        x: &|x| short_x(&data.axis, data.ends(), x),
        unit: word.unwrap_or_default(),
        percent,
        better: opts.better.map(|b| b == Better::Higher),
        counted: data.x_name.clone(),
        means: opts.as_asked,
    };
    match smooth::between_periods(&data.axis, points, &words) {
        Some(change) => format!("{}{change}{}", &said[..from], &said[to + ends.len()..]),
        None => said,
    }
}

/// With `--better`, whether a short series of values that jump got better.
fn judged_better(data: &Data, higher: bool, unit: Option<Unit>, opts: &Options) -> Option<String> {
    let [one] = &data.series[..] else {
        return None;
    };
    let points: Vec<(f64, f64)> = one.drawn().collect();
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    let noisy = crate::stats::noisy_on(&values, values.iter().copied(), opts.log);
    // A change of level is told as what it is.
    let stepped = smooth::step(&data.axis, &points, opts.log).is_some();
    if !noisy || values.len() < 10 || stepped || data.total_series != 1 {
        return None;
    }
    let value = |v: f64| value_text(v, unit);
    let at = |x: f64| short_x(&data.axis, data.ends(), x);
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}"));
    let words = smooth::Words {
        name: led_name(data, opts),
        value: &value,
        x: &at,
        unit: word.unwrap_or_default(),
        percent: unit == Some(Unit::Percent),
        better: Some(higher),
        counted: data.x_name.clone(),
        means: opts.as_asked,
    };
    Some(smooth::trend(&data.axis, &points, None, &words))
}

/// Whether the falls of an index are told first: asked for by `--lead`, or, by
/// the title and the changes themselves, what the question is about.
fn falls_first(indexed: &indexed::Indexed, opts: &Options) -> bool {
    if opts.lead.is_some() || opts.better.is_none() {
        return opts.leading() == End::Lowest;
    }
    let title = opts.title.as_deref();
    match subject::end(title, opts.better.unwrap_or(Better::Higher)) {
        Some(end) => end == End::Lowest,
        None => {
            let ends: Vec<f64> = indexed.series.iter().map(|s| s.end).collect();
            subject::mover(title, opts.better, &ends).is_some_and(|i| ends[i] < 0.0)
        }
    }
}

/// The series `--better` is about: the one the title names, the one at the end
/// it asks for, else the one that moved most ([`subject`]).
fn subject_of(data: &Data, opts: &Options) -> Option<usize> {
    let title = opts.title.as_deref();
    let names: Vec<&str> = data.series.iter().map(|s| s.name.as_str()).collect();
    subject::named(title, &names).or_else(|| {
        if subject::end(title, opts.better?).is_some() {
            return None;
        }
        let moved: Vec<f64> = data
            .series
            .iter()
            .map(|s| subject::moved(&s.drawn().map(|p| p.1).collect::<Vec<_>>(), s.noisy, opts.log))
            .collect();
        subject::mover(title, opts.better, &moved)
    })
}

/// The series the question is about, moved first, so that it takes the first
/// colour: with `--lead` the one that ends highest, or lowest, with `--better`
/// alone [`subject_of`]. Of changes, the series the sentence names, in its
/// order. Returns how many keep a colour of their own.
fn lead(data: &mut Data, indexed: Option<&mut indexed::Indexed>, opts: &Options) -> Option<usize> {
    if let Some(first) = &opts.again.first {
        let i = data.series.iter().position(|s| s.name == *first)?;
        data.series[..=i].rotate_right(1);
        return Some(1);
    }
    // Nothing to pick among one series; a run and the one before keep their order.
    if !opts.asked() || data.total_series < 2 || opts.versus {
        return None;
    }
    let highest = opts.leading() == End::Highest;
    if let Some(indexed) = indexed {
        let peaks = opts.lead == Some(End::Highest);
        let named = indexed::named(indexed, falls_first(indexed, opts), peaks);
        if named.iter().any(|&i| i >= data.series.len()) || data.series.len() != indexed.series.len() {
            return None;
        }
        // Each goes to its place in turn; `held` is where each one is now.
        let mut held: Vec<usize> = (0..data.series.len()).collect();
        for (place, &i) in named.iter().enumerate() {
            let at = held.iter().position(|&h| h == i)?;
            data.series[place..=at].rotate_right(1);
            indexed.series[place..=at].rotate_right(1);
            held[place..=at].rotate_right(1);
        }
        return (!named.is_empty()).then_some(named.len());
    }
    let end = |s: &Series| s.drawn().last().map(|p| p.1);
    let ends = data.series.iter().enumerate().filter_map(|(i, s)| Some((i, end(s)?)));
    let found = || match highest {
        true => ends.max_by(|a, b| a.1.total_cmp(&b.1)),
        false => ends.min_by(|a, b| a.1.total_cmp(&b.1)),
    };
    let subject = match opts.lead {
        None => subject_of(data, opts),
        Some(_) => None,
    };
    let i = subject.or_else(|| Some(found()?.0))?;
    data.series[..=i].rotate_right(1);
    Some(1)
}

/// The sentence of a chart with a leader: it, then who stands at the other end.
fn led(
    data: &Data,
    leader: usize,
    value: &dyn Fn(f64) -> String,
    opts: &Options,
) -> Option<String> {
    let names = spoken_names(data, opts);
    let ends: Vec<f64> = data.series.iter().filter_map(|s| Some(s.drawn().last()?.1)).collect();
    // Noisy series end on one value of many: their means are what is compared.
    if ends.len() != data.series.len() || data.means.is_some() || data.series.iter().any(|s| s.noisy) {
        return None;
    }
    // A line the title names is the one asked about.
    let asked_by_name = subject::named(opts.title.as_deref(), &data.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()).is_some();
    // Without --lead nobody asked for the end: it is told only where it is the
    // story.
    if opts.lead.is_none() && !asked_by_name {
        let points: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
        let long = |v: f64| value(v).replace('-', "−");
        let x = |x: f64| short_x(&data.axis, data.ends(), x);
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        let told = summary::apart_told(&facts(data, &points), &|i| names[i].clone(), &fmt);
        if told.is_some() {
            return told;
        }
    }
    if opts.lead.is_none() && subject_of(data, opts).is_some() {
        return led_by_change(data, leader, &names, value, opts);
    }
    let highest = opts.leading() == End::Highest;
    let other = match highest {
        true => (0..ends.len()).min_by(|&a, &b| ends[a].total_cmp(&ends[b])),
        false => (0..ends.len()).max_by(|&a, &b| ends[a].total_cmp(&ends[b])),
    };
    let (first, second) = if highest { ("highest", "lowest") } else { ("lowest", "highest") };
    let mut said = format!("{} ends {first} at {}", names[leader], value(ends[leader]));
    if let Some(other) = other.filter(|&o| ends[o] != ends[leader]) {
        said.push_str(&format!(", {} {second} at {}", names[other], value(ends[other])));
    }
    Some(said)
}

/// The sentence of the line the question is about: from where to where it went
/// and whether that is good; of two lines the other one after it.
fn led_by_change(
    data: &Data,
    leader: usize,
    names: &[String],
    value: &dyn Fn(f64) -> String,
    opts: &Options,
) -> Option<String> {
    let ends = |i: usize| Some((data.series[i].drawn().next()?.1, data.series[i].drawn().last()?.1));
    let (from, to) = ends(leader)?;
    let shown = |v: f64| value(v).replace('-', "−");
    let name = &names[leader];
    let others: Vec<(usize, f64, f64)> =
        (0..data.series.len()).filter(|&i| i != leader).filter_map(|i| ends(i).map(|e| (i, e.0, e.1))).collect();
    if shown(from) == shown(to) {
        return Some(format!("{name} ends where it started, at {}", shown(to)));
    }
    let up = to > from;
    // Said only where it is so as an amount and as a share.
    let factor = |a: f64, b: f64| if a > 0.0 && b > 0.0 { (b / a).ln().abs() } else { f64::INFINITY };
    let most = others.iter().all(|&(_, a, b)| {
        (b - a).abs() < (to - from).abs() && (factor(a, b) < factor(from, to) || factor(from, to).is_infinite())
    });
    let most = if most && others.len() > 1 { " most" } else { "" };
    let judged = opts.better.map_or("", |b| if up == (b == Better::Higher) { ": better" } else { ": worse" });
    let verb = |up: bool| if up { "rose" } else { "fell" };
    let mut said = format!("{name} {}{most} from {} to {}", verb(up), shown(from), shown(to));
    if let [(other, a, b)] = others[..] {
        let beside = match shown(a) == shown(b) {
            true => format!("{} stayed at {}", names[other], shown(b)),
            false => format!("{} {} from {} to {}", names[other], verb(b > a), shown(a), shown(b)),
        };
        if said.chars().count() + judged.len() + beside.chars().count() + 7 <= super::HEADLINE {
            return Some(format!("{said}{judged}, while {beside}"));
        }
    }
    said.push_str(judged);
    Some(said)
}

/// The end labels of changes: the real last value and its change.
/// The sentence of an index says changes, not sizes: where the largest series
/// by its last value is not in it, it is named with that value.
fn with_largest(said: String, indexed: &indexed::Indexed, names: &[String], end: &str) -> String {
    let all = &indexed.series;
    let mut order: Vec<usize> = (0..all.len().min(names.len())).collect();
    order.sort_by(|&a, &b| all[b].last.total_cmp(&all[a].last));
    let [top, next, ..] = order[..] else {
        return said;
    };
    let name = &names[top];
    let tied = all[top].last <= all[next].last;
    if said.is_empty() || said.contains(name.as_str()) || tied {
        return said;
    }
    if all[top].last < 2.0 * all[next].last.max(0.0) {
        return said;
    }
    let last = crate::num::full_grouped(all[top].last);
    format!("{said}; {name} is by far the largest ({last} {} {end})", summary::on_day(end))
}

/// Whether the values are counts of things, whose size says something: not
/// money, a price, a rate or a number without a unit.
fn counting(table: &Table, spec: &LineSpec, unit: Option<Unit>, opts: &Options) -> bool {
    if unit.is_some() {
        return false;
    }
    let names: Vec<&str> = spec.ys.iter().map(|&y| table.columns[y].name.as_str()).collect();
    let word = unit_name(opts);
    let other = |text: &str| {
        let text = text.to_lowercase();
        let held = |w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|p| p == w);
        ["price", "close", "rate", "per", "usd", "gbp", "eur", "pct", "percent"].iter().any(|&w| held(w))
            || text.contains('/')
    };
    if word.is_some_and(other) || names.iter().any(|n| other(n)) {
        return false;
    }
    word.is_some() || names.iter().all(|n| fold::adds_up(n, None))
}

/// The label of the mark that begins an event, without that it begins.
fn event_of(label: &str) -> Option<&str> {
    [" start", " starts", " begins", " begin", " opens"].iter().find_map(|end| label.strip_suffix(end))
}

/// What one row of a regular time series covers.
fn step_word(axis: &Axis, series: &[Series]) -> &'static str {
    let Some(one) = series.first() else {
        return "";
    };
    let xs: Vec<f64> = one.drawn().map(|p| p.0).collect();
    let mut steps: Vec<f64> = xs.windows(2).map(|w| (w[1] - w[0]) / DAY_MS as f64).collect();
    steps.sort_by(f64::total_cmp);
    match (axis, steps.get(steps.len() / 2)) {
        (Axis::Time { .. }, Some(&s)) if (0.9..1.1).contains(&s) => "day",
        (Axis::Time { .. }, Some(&s)) if (6.9..7.1).contains(&s) => "week",
        (Axis::Time { .. }, Some(&s)) if (27.0..32.0).contains(&s) => "month",
        _ => "",
    }
}

/// The sentence of an event with a beginning (`--since`) and an end (a later
/// mark): how far each fell in it and where it is now.
fn recovered(
    indexed: &indexed::Indexed,
    names: &[String],
    full: &Data,
    marks: &[annotate::Mark],
    unit: Option<Unit>,
    opts: &Options,
) -> Option<String> {
    let at = indexed.before?;
    let end = marks.iter().filter(|m| m.named && m.x > at).map(|m| m.x).fold(f64::INFINITY, f64::min);
    if !end.is_finite() {
        return None;
    }
    let x = |x: f64| short_x(&full.axis, full.ends(), x);
    let started = opts.annotations.iter().find_map(|a| {
        let label = a.split_once('=')?.1;
        event_of(label)
    });
    let event = match started {
        Some(name) => format!("during the {name}"),
        None => format!("until {}", x(end)),
    };
    let value = |v: f64| value_text(v, unit);
    let per = step_word(&full.axis, &full.series);
    indexed::recovery(indexed, names, &value, (&x(at), end), (&event, per), 2 * opts.width.saturating_sub(8))
}

/// One change this many times the others' and the axis goes by ratios.
const FAR_OUT: f64 = 4.0;
/// The percent some series has to rise by for that.
const RISE_FAR: f64 = 300.0;

/// Whether one change dwarfs the others, so that on equal steps for equal
/// differences they would lie on one another at nothing.
fn by_ratio(indexed: &indexed::Indexed) -> bool {
    let all = &indexed.series;
    if all.len() < 3 || all.iter().any(|one| one.low.1 <= -100.0) {
        return false;
    }
    let mut changes: Vec<f64> = all.iter().map(|one| one.end.abs()).collect();
    changes.sort_by(f64::total_cmp);
    // Falls alone stand well on equal steps, and are read more easily so.
    if all.iter().all(|one| one.high.1 <= RISE_FAR) {
        return false;
    }
    let most = changes.pop().unwrap_or_default();
    let half = changes.len() / 2;
    let median = (changes[half] + changes[(changes.len() - 1) / 2]) / 2.0;
    most > FAR_OUT * median
}

fn change_labels(
    indexed: &indexed::Indexed,
    unit: Option<Unit>,
    room: usize,
    samples: Option<fn(usize) -> char>,
    names: &[String],
) -> Vec<String> {
    let room = room.saturating_sub(if samples.is_some() { 2 } else { 0 });
    let tails: Vec<String> = indexed
        .series
        .iter()
        // The value the change is of: where the end is a mean, the mean.
        .map(|one| format!("{} {}", value_text(one.now, unit), indexed::signed(one.end)))
        .collect();
    // Every label carries the value and the change, a long name cut to make
    // room for them; where that leaves no name, the names stand alone.
    let longest = tails.iter().map(|t| str_width(t)).max().unwrap_or(0);
    let name_room = room.saturating_sub(longest + 1);
    let all_fit = name_room >= 8 || names.iter().all(|n| str_width(n) <= name_room);
    tails
        .iter()
        .zip(names)
        .enumerate()
        .map(|(i, (tail, name))| {
            let label = match all_fit {
                true => format!("{} {tail}", truncate(name, name_room)),
                false => truncate(name, room.max(4)),
            };
            match samples {
                Some(sample) => format!("{} {label}", sample(i)),
                None => label,
            }
        })
        .collect()
}

/// The `--mark`s on the data: named points from all of the first series drawn, the
/// x range from what is drawn.
fn find_marks(
    opts: &Options,
    data: &Data,
    full: &Data,
    unit: Option<Unit>,
) -> Result<Vec<annotate::Mark>> {
    let value = |v: f64| value_text(v, unit);
    let x = |x: f64| x_label(&data.axis, x);
    let axis = annotate::Axis {
        points: &full
            .series
            .iter()
            .find(|s| data.series.first().is_some_and(|d| d.name == s.name))
            .unwrap_or(&full.series[0])
            .points,
        zone: match &data.axis {
            Axis::Time { zone, .. } => Some(zone),
            _ => None,
        },
        names: match &data.axis {
            Axis::Text(names) => Some(names),
            _ => None,
        },
        range: data.ends(),
        range_text: x_range(data),
        value: &value,
        x: &x,
    };
    // A lone series is not named, and its column's own name tells what it
    // measures.
    let names = said_names(full, opts);
    let series: Vec<annotate::Named> = full
        .series
        .iter()
        .zip(&names)
        .map(|(s, said)| annotate::Named {
            name: if full.series.len() > 1 { said } else { &s.name },
            points: &s.points,
        })
        .collect();
    let short = |x: f64| short_x(&data.axis, axis.range, x);
    let day = |x: f64| day_x(&data.axis, axis.range, x);
    let id = |x: f64| data.ids.as_ref().and_then(|ids| ids.of(x)).map(str::to_string);
    let scene = annotate::Scene {
        year: data.years(),
        series: &series,
        word: unit_name(opts),
        value: &value,
        x: &short,
        day: &day,
        id: &id,
        log: opts.log,
        percent: unit == Some(Unit::Percent),
    };
    // `--mark none` and `--no-summary` leave a chart without a note of its own.
    if opts.annotations.iter().any(|a| a == "none") {
        return Ok(Vec::new());
    }
    if opts.annotations.is_empty() {
        // A mark of its own would date a mean to one row.
        let quiet = opts.versus || opts.live || !opts.summary || full.too_large > 0;
        let quiet = quiet || data.means.is_some();
        return Ok(match turning(full, unit, opts) {
            _ if quiet => Vec::new(),
            Some((turned, _)) => turn_marks(full, &turned, unit),
            None => annotate::telling(&scene),
        });
    }
    annotate::resolve_scene(&opts.annotations, &axis, &scene)
}

/// A `--unit` that is a word, such as `KB`; symbols are written with values.
fn unit_name(opts: &Options) -> Option<&str> {
    opts.unit
        .as_deref()
        .filter(|u| !u.is_empty() && Unit::from_symbol(u).is_none())
}

/// [`short_x`] without a time of day, when x runs over several days.
fn day_x(axis: &Axis, range: (f64, f64), x: f64) -> String {
    let Axis::Time { zone, grain, .. } = axis else {
        return x_label(axis, x);
    };
    let day = |ms: f64| {
        let d = DateTime::from_ms(zone.wall_ms(ms as i64));
        (d.year, d.month, d.day)
    };
    if *grain >= Grain::Day || day(range.0) == day(range.1) {
        return short_x(axis, range, x);
    }
    let by_day = Axis::Time {
        zone: zone.clone(),
        grain: Grain::Day, written: Written::Date };
    short_x(&by_day, range, x)
}

/// The cycle of a lone series with a value at every step of its x, and the
/// size of one step in the unit it is told in.
fn cycle(data: &Data) -> Option<(summary::Period, i64, &'static str)> {
    let [one] = &data.series[..] else {
        return None;
    };
    let whole = data.total_series == 1 && data.not_positive == 0 && data.too_large == 0;
    if !whole || !evenly_spaced(&data.axis, &one.points) {
        return None;
    }
    let values: Vec<f64> = one.points.iter().map(|p| p.1).collect::<Option<_>>()?;
    let found = summary::period(&values)?;
    let (size, unit) = step_unit(&data.axis, one.points[0].0, one.points[1].0);
    Some((found, size, unit))
}

/// The step from `a` to `b` of an evenly spaced axis, as a number of a unit of
/// time: the largest the step is made of. Rows where x is not a time.
fn step_unit(axis: &Axis, a: f64, b: f64) -> (i64, &'static str) {
    let Axis::Time { grain, .. } = axis else {
        return (1, "rows");
    };
    let place = |x: f64| step_index(axis, x).unwrap_or(x as i64);
    let step = place(b) - place(a);
    let of = |sizes: &[(i64, &'static str)]| {
        let found = sizes.iter().find(|s| step % s.0 == 0);
        found.map_or((1, "rows"), |&(size, unit)| (step / size, unit))
    };
    match grain {
        Grain::Month | Grain::Year => of(&[(12, "years"), (1, "months")]),
        Grain::Day => of(&[(7, "weeks"), (1, "days")]),
        _ => of(&[(DAY_MS, "days"), (3_600_000, "hours"), (60_000, "minutes"), (1000, "seconds")]),
    }
}

/// The phases, the zone and the values a cycle's peak is found in.
type Peaked<'a> = (goal::Phase, &'a Zone, Vec<(f64, f64)>);

/// What the peak of a cycle of a week, a day or a year is found in.
fn peak_phase<'a>(data: &'a Data, length: i64, unit: &str) -> Option<Peaked<'a>> {
    let Axis::Time { zone, .. } = &data.axis else {
        return None;
    };
    let phase = goal::Phase::of_cycle(length, unit)?;
    Some((phase, zone, data.series.first()?.drawn().collect()))
}

/// `name cycle: repeats about every 10 years (autocorrelation 0.62 at 10
/// years, −0.58 at 5)`, for a series with a [`cycle`].
fn cycle_line(data: &Data) -> Option<String> {
    let (found, size, unit) = cycle(data)?;
    let of = |lag: usize| group_thousands(&(lag as i64 * size).to_string());
    let one = if found.trough_lag as i64 * size == 1 { unit.trim_end_matches('s') } else { unit };
    let trough = format!("{:.2}", found.trough).replace('-', "−");
    Some(format!(
        "{} cycle: repeats about every {} {unit} (autocorrelation{} {:.2} at {} {unit}, {trough} at {}{})",
        data.series[0].name.replace(char::is_control, " "),
        of(found.lag),
        if found.logs { " of the logs" } else { "" },
        found.at,
        of(found.lag),
        of(found.trough_lag),
        if one == unit { String::new() } else { format!(" {one}") },
    ))
}

/// The summary sentence, from every value of the data: before and after when
/// there is one series and one named mark. None when values too large to draw
/// were dropped: it could not be true of them.
pub(super) fn sentence(
    data: &Data,
    marks: &[annotate::Mark],
    stated: &[summary::Stated],
    unit: Option<Unit>,
    opts: &Options,
    alike: bool,
) -> String {
    let said = said_of(data, marks, stated, unit, opts, alike);
    // The first x takes the column's name; the others stand bare.
    match said.contains(X_HERE) {
        true => {
            let name = super::words::for_people(&data.x_name, None);
            said.replacen(X_HERE, &format!("{name} "), 1).replace(X_HERE, "")
        }
        false => said,
    }
}

/// Where the x column's name may go: before each x of a lone series on an axis
/// of numbers.
const X_HERE: &str = "\u{1}";

/// Whether an x of these data is to be told with its column's name: a number
/// that the name says something about, as `frame 941`. Not a year, and no name
/// of one letter.
fn counts_named(data: &Data) -> bool {
    let name = data.x_name.to_lowercase();
    matches!(data.axis, Axis::Number)
        && data.series.len() == 1
        && name.chars().count() > 1
        && !name.ends_with("year")
}

/// Whether a mark points at the highest or lowest value of a series, or at one
/// of its ends: there is no before and after to compare there.
fn at_extreme(points: &[(f64, f64)], mark: &annotate::Mark) -> bool {
    let Some(at) = points.iter().find(|p| p.0 == mark.x) else {
        return false;
    };
    let says = annotate::claims_extreme(&mark.label).is_some();
    // `deploy` on the highest day is still a deploy; `131` or no name is not.
    let event = mark.named && !says && !mark.label.is_empty() && !mark.label.contains(|c: char| c.is_ascii_digit());
    let others = || points.iter().filter(|p| p.0 != mark.x);
    let lone = others().all(|p| p.1 < at.1) || others().all(|p| p.1 > at.1);
    let tied = others().all(|p| p.1 <= at.1) || others().all(|p| p.1 >= at.1);
    // A `first peak` is a height too, and no event.
    let height = |w: &str| ["peak", "trough", "highest", "lowest", "maximum", "minimum"].contains(&w);
    let named_so = mark.label.to_lowercase().split(|c: char| !c.is_alphabetic()).any(height);
    named_so || points.first().is_some_and(|p| p.0 == mark.x) || points.len() > 2 && (lone && !event || says && tied)
}

fn said_of(
    data: &Data,
    marks: &[annotate::Mark],
    stated: &[summary::Stated],
    unit: Option<Unit>,
    opts: &Options,
    alike: bool,
) -> String {
    if data.too_large > 0 {
        return String::new();
    }
    let points: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let facts = facts(data, &points);
    let value = |v: f64| value_text(v, unit);
    let range = data.ends();
    let here = if counts_named(data) { X_HERE } else { "" };
    let x = |x: f64| format!("{here}{}", short_x(&data.axis, range, x));
    if let Some(means) = &data.means {
        let names = spoken_names(data, opts);
        let said = means.sentence(&names, &value, &x, alike, unit_name(opts));
        if data.series.len() != 2 || data.total_series != 2 {
            return said;
        }
        let one_unit = alike || unit.is_some() || unit_name(opts).is_some();
        let raw = means.raw_points();
        let same = raw[0].len() == raw[1].len() && raw[0].iter().zip(&raw[1]).all(|(a, b)| a.0 == b.0);
        let points: Vec<(f64, Option<f64>)> = raw[0].iter().map(|p| (p.0, Some(p.1))).collect();
        let stepped = one_unit
            .then(|| level_change(data, raw, &names, &value, &x, "", opts))
            .flatten()
            .map(|told| told.2);
        // Beside a lasting step the single highest value says nothing of how
        // the two stand.
        let mut said = match stepped {
            Some(step) => {
                let kept: Vec<&str> =
                    said.split("; ").filter(|c| !c.starts_with("highest single ") && !c.starts_with("lowest single ")).collect();
                format!("{step}; {}", kept.join("; "))
            }
            None => said,
        };
        if one_unit && data.flows && same && !data.grouped && evenly_spaced(&data.axis, &points) {
            let sums: Vec<f64> = raw.iter().map(|s| s.iter().map(|p| p.1).sum()).collect();
            said += &format!("; {}", totals(&sums, &names, unit, unit_name(opts), ""));
        }
        return said;
    }
    let fmt = Fmt {
        value: &value,
        x: &x,
        year: data.years(),
    };
    let named: Vec<&annotate::Mark> = marks.iter().filter(|m| m.named).collect();
    let names = spoken_names(data, opts);
    // A sentence writes its minus signs long.
    let long = |v: f64| value(v).replace('-', "−");
    let at_another = || {
        let span = stretched(data, unit, opts)?;
        let one = facts.first()?;
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        Some(summary::stretched(one, &names[0], span, &fmt, stated))
    };
    let swung = || {
        let one = match &facts[..] {
            [one] if data.total_series == 1 && cycle(data).is_none() => one,
            _ => return None,
        };
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        summary::swung(one, &names[0], &fmt, opts.log)
    };
    let pathed = || {
        let found = turning(data, unit, opts)?;
        let x = |x: f64| turn_x(&data.axis, range, x);
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        Some(fitted_path(&points[0], found, &fmt, unit_name(opts), opts.width))
    };
    // What a reader asks of a line first: how far it went.
    let went = || {
        let one = match &facts[..] {
            [one] if opts.as_asked && data.total_series == 1 && !data.series[0].noisy && cycle(data).is_none() => one,
            _ => return None,
        };
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        summary::went(one, &names[0], &fmt)
    };
    let closed = || {
        let one_unit = alike || unit.is_some() || unit_name(opts).is_some();
        let fmt = Fmt { value: &long, x: &x, year: data.years() };
        let whole = one_unit && data.total_series == 2;
        whole.then(|| summary::lead_closed(&facts, &|i| names[i].clone(), &fmt)).flatten()
    };
    let said = match (&facts[..], &named[..]) {
        ([now, before], _) if opts.versus => summary::versus(now, before, &fmt),
        // At its own high or low the two sides say nothing: its path does.
        ([one], [mark]) if !at_extreme(one.points, mark) => summary::split_in(one, mark.x, &mark.label, &fmt, unit_name(opts).filter(|_| unit.is_none())),
        _ => closed().or_else(|| stepped(data, &value, range, unit, opts)).or_else(at_another).or_else(went).or_else(pathed).or_else(swung).unwrap_or_else(|| {
            let fmt = Fmt { value: &long, x: &x, year: data.years() };
            if opts.as_asked && !opts.versus && points.len() > 1 && points.iter().all(|p| !p.is_empty()) {
                // A break or a turn is what the reader came for. The lines of
                // unlike columns are never ranked against each other.
                let units: Vec<_> = data.series.iter().map(|s| summary::unit_of(&s.name)).collect();
                let one_word = units[0].is_some() && units.iter().all(|u| *u == units[0]);
                // Two lines whose values never meet say nothing by who is above.
                let spans: Vec<_> = points.iter().map(|p| crate::stats::range(p.iter().map(|p| p.1))).collect();
                let meet = spans[0].0 <= spans[1].1 && spans[1].0 <= spans[0].1;
                let paired = data.flows || points.len() == 2 && data.counts && left_and_arrived(&names).is_some();
                let apart = if points.len() == 2 { !meet && !paired } else { !data.counts };
                let unlike = !(alike || unit.is_some() || one_word) && apart;
                let led = crate::breaks::broke(&points, &names, &fmt).or_else(|| {
                    // `at step 2,800`: a bare number says nothing of what it counts.
                    let named = |v: f64| match &data.axis {
                        Axis::Number => format!("{} {}", data.x_name.replace(char::is_control, " "), value(v)),
                        _ => x(v),
                    };
                    crate::breaks::turned(&points, &names, &Fmt { value: &long, x: &named, year: data.years() })
                });
                match (led, unlike) {
                    (Some(led), _) => return led,
                    (None, true) => return crate::breaks::each(&points, &names, &fmt),
                    _ => {}
                }
            }
            // One value far above everything, among lines that jump, is the
            // story; between calm lines it is the widest gap of their relation.
            let told: Vec<usize> = (0..facts.len()).filter(|&i| !facts[i].points.is_empty()).collect();
            let event = data.series.iter().all(|s| s.noisy)
                && summary::event(&facts, &told, &|i| names[i].clone(), &fmt, stated).is_some();
            if let Some(said) = related(data, &fmt, opts, alike, unit).filter(|_| !event) {
                return said;
            }
            // A lone series with a word for its unit: the title names it, and
            // the unit follows the value.
            let lone = data.series.len() == 1 && data.total_series == 1;
            let word = unit_name(opts).filter(|_| lone);
            let unnamed = vec![String::new(); names.len()];
            let names = if word.is_some() { &unnamed } else { &names };
            let mut said = summary::line_judged(&facts, names, &fmt, stated, alike, opts.log);
            if let (Some(word), Some(last)) = (word, points[0].last()) {
                let end = format!("ends at {}", long(last.1));
                said = said.replace(&end, &format!("{end} {word}"));
            }
            said
        }),
    };
    // A log scale leaves values out that `data` may hold: no cycle then, as in
    // `--stats`.
    let left_out = opts.log && points.iter().flatten().any(|p| p.1 <= 0.0);
    match opts.versus || left_out {
        true => said,
        false => cycled(data, said),
    }
}

/// The sentence with what a repeating series says of itself.
fn cycled(data: &Data, said: String) -> String {
    match cycle(data) {
        Some((found, size, unit)) => {
            let every = group_thousands(&(found.lag as i64 * size).to_string());
            let said = summary::repeats(said, &format!("{every} {unit}"));
            match peak_phase(data, found.lag as i64 * size, unit) {
                Some((phase, zone, points)) if !said.is_empty() => match phase.peak(&points, zone) {
                    Some(when) => format!("{said}, {when}"),
                    None => said,
                },
                _ => said,
            }
        }
        None => said,
    }
}

/// What is said of the rows without a value that the `×` row marks.
fn lost_clause(data: &Data, log: bool) -> Option<String> {
    let [one] = &data.series[..] else {
        return None;
    };
    let range = data.ends();
    let x = |x| short_x(&data.axis, range, x);
    data.lost_row
        .then(|| {
            let of = (one.points.len(), if log { "line" } else { "row" });
            lost::clause(&data.lost, of, range, &x)
        })
}

/// The stretch of a lone series on a linear scale that stands at another level
/// than the rest, as places among its values ([`crate::stats::stretch`]): where
/// no step, drift or cycle is told of it. None of categories, which have no
/// stretch of time or number.
fn stretched(data: &Data, unit: Option<Unit>, opts: &Options) -> Option<(usize, usize)> {
    let [one] = &data.series[..] else {
        return None;
    };
    if data.total_series != 1 || opts.log || opts.versus || matches!(data.axis, Axis::Text(_)) {
        return None;
    }
    let values: Vec<f64> = one.drawn().map(|p| p.1).collect();
    let level = one.noisy && crate::stats::level(&values, false).is_some();
    let value = |v: f64| value_text(v, unit);
    if level || cycle(data).is_some() || stepped(data, &value, data.ends(), unit, opts).is_some() {
        return None;
    }
    crate::stats::stretch(&values)
}

/// `stretch: mean 188.79 from X to Y (158 rows), 23.78 over the other 1,938`.
fn stretch_line(data: &Data, unit: Option<Unit>, opts: &Options) -> Option<String> {
    let (a, b) = stretched(data, unit, opts)?;
    let points: Vec<(f64, f64)> = data.series.first()?.drawn().collect();
    let sum = |part: &[(f64, f64)]| part.iter().map(|p| p.1).sum::<f64>();
    let (held, rest) = (b - a, points.len() - (b - a));
    let inside = sum(&points[a..b]);
    let count = |n: usize| group_thousands(&n.to_string());
    let at = |x| x_text(Some(&data.axis), x);
    Some(format!(
        "stretch: mean {} from {} to {} ({} rows), {} over the other {}: {} before, {} after",
        short_mean(inside / held as f64, &points),
        at(points[a].0),
        at(points[b - 1].0),
        count(held),
        short_mean((sum(&points) - inside) / rest as f64, &points),
        count(rest),
        short_mean(sum(&points[..a]) / a as f64, &points),
        short_mean(sum(&points[b..]) / (points.len() - b) as f64, &points),
    ))
}

/// The sentence of a lone series with a few lasting steps: it leads with them.
fn stepped(
    data: &Data,
    value: &dyn Fn(f64) -> String,
    range: (f64, f64),
    unit: Option<Unit>,
    opts: &Options,
) -> Option<String> {
    let [one] = &data.series[..] else {
        return None;
    };
    if opts.versus {
        return None;
    }
    let series = [annotate::Named {
        name: &one.name,
        points: &one.points,
    }];
    let x = |x: f64| short_x(&data.axis, range, x);
    let day = |x: f64| day_x(&data.axis, range, x);
    let id = |_| None;
    let scene = annotate::Scene {
        year: data.years(),
        series: &series,
        word: unit_name(opts),
        value,
        x: &x,
        day: &day,
        id: &id,
        log: opts.log,
        percent: unit == Some(Unit::Percent),
    };
    let steps: Vec<summary::Told> = annotate::told(&scene)?.into_iter().map(|s| s.1).collect();
    let last = value(one.drawn().last()?.1);
    let last = match scene.word {
        Some(word) => format!("{last} {word}"),
        None => last,
    };
    Some(summary::stepped(&spoken_names(data, opts)[0], &steps, &last))
}

/// The major turns of a lone calm series that the sentence tells as its path,
/// and the chart marks: where no step, raised stretch or cycle is told of it.
/// `None` where there is no turn: one rise or one fall is told as such.
fn turning(data: &Data, unit: Option<Unit>, opts: &Options) -> Option<(Vec<usize>, bool)> {
    let [one] = &data.series[..] else {
        return None;
    };
    let whole = data.total_series == 1 && data.too_large == 0 && data.means.is_none();
    let points: Vec<(f64, f64)> = one.drawn().collect();
    let jumps = smooth::jumpy(&data.axis, &points, one.noisy);
    if !whole || jumps || opts.versus || opts.pooled || matches!(data.axis, Axis::Text(_)) {
        return None;
    }
    let values: Vec<f64> = one.drawn().map(|p| p.1).collect();
    let found = summary::turns(&values);
    let value = |v: f64| value_text(v, unit);
    let other = || {
        cycle(data).is_some()
            || annotate::has_event(&one.drawn().collect::<Vec<_>>())
            || stepped(data, &value, data.ends(), unit, opts).is_some()
            || stretched(data, unit, opts).is_some()
    };
    (!found.0.is_empty() && !other()).then_some(found)
}

/// The turns of [`turning`] as marks, each with its value.
/// The lines the sentence of a path may take.
const PATH_LINES: usize = 3;

/// Whether a sentence is a path, which may take [`PATH_LINES`].
fn is_path(said: &str) -> bool {
    said.contains(" and ended at ")
}

/// Whether a sentence tells how a series stood to a limit ([`limit`]).
fn is_limit(said: &str) -> bool {
    ["above ", "below ", "never "].iter().any(|w| said.starts_with(w))
}

/// A short event of a long calm series on its own: its span with as much on
/// each side, on the same y axis.
struct Inset {
    series: Series,
    x: XScale,
    y: YScale,
    ticks: Vec<PlacedTick>,
    title: String,
    /// The first and last x of the event.
    span: (f64, f64),
}

impl Inset {
    fn of(data: &Data, (a, b): (usize, usize), layout: &Layout, opts: &Options) -> Self {
        let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
        let (from, to) = (points[a].0, points[b].0);
        let side = (to - from).max(10.0 * usual_step(&points));
        let near: Vec<(f64, Option<f64>)> = points
            .iter()
            .filter(|p| p.0 >= from - side && p.0 <= to + side)
            .map(|p| (p.0, Some(p.1)))
            .collect();
        let ends = (near[0].0, near[near.len() - 1].0);
        let x = XScale { min: ends.0, max: ends.1, cells: layout.x.cells };
        // The same axis, at half the rows between two of its ticks.
        let mut y = layout.y.clone();
        let between = y.ticks.len().saturating_sub(1).max(1);
        let per = (y.body_rows / between).max(1);
        let less = (per / 2).max(2).min(per);
        if per * between == y.body_rows {
            y.body_rows = less * between;
            for tick in &mut y.ticks {
                tick.row = tick.row / per * less;
            }
        }
        let limit = opts.width.saturating_sub(layout.left);
        let ticks = match &data.axis {
            Axis::Time { zone, grain, .. } => time_ticks(&x, *grain, zone, limit),
            _ => number_ticks(&x, limit),
        };
        let at = |v: f64| short_x(&data.axis, data.ends(), v);
        let series = Series {
            every_gap: false,
            name: data.series[0].name.clone(),
            points: near,
            gaps: 0,
            gap_spans: Vec::new(),
            keep: Vec::new(),
            noisy: false,
            crowd: 0,
            curve: false,
            ends_own: false,
            joined: false,
            carried: 0,
        };
        Inset {
            series,
            ticks: place_ticks(&ticks, &x, limit),
            x,
            y,
            title: match at(from) == at(to) {
                true => format!("the event, {}", at(from)),
                false => format!("the event, {}", summary::from_to(&at(from), &at(to)).replacen("from ", "", 1)),
            },
            span: (from, to),
        }
    }

    /// A blank row, the title, the plot and its x axis.
    fn rows(&self) -> usize {
        2 + self.y.rows() + 1 + usize::from(self.ticks.iter().any(|t| t.group.is_some()))
    }

    /// The span, under the main plot's marks.
    fn span(&self, canvas: &mut Canvas, main: &XScale, left: usize, row: usize) {
        let column = |x: f64| main.dot(x) / 2;
        let (a, b) = (column(self.span.0), column(self.span.1));
        for c in a..=b {
            let ch = match c {
                _ if a == b => '╵',
                _ if c == a => '└',
                _ if c == b => '┘',
                _ => '─',
            };
            canvas.put(left + c, row, ch, Role::MarkLabel, None);
        }
    }

    fn draw(&self, canvas: &mut Canvas, opts: &Options, left: usize, row: usize) {
        canvas.text(left, row + 1, &self.title, Role::Note, None);
        let top = row + 2;
        let series = std::slice::from_ref(&self.series);
        let dots = fine(opts).then(|| {
            let mut dots = Pixels::new(self.x.cells, self.y.rows());
            draw_series(&mut dots, &self.series, &self.x, &self.y, 0);
            dots
        });
        draw_plot(canvas, &self.y, &Pixels::new(0, self.y.rows()), left, top);
        draw_marks(canvas, series, dots.as_ref(), (&self.x, &self.y), (left, top), opts);
        draw_x_axis(canvas, &self.ticks, left, top + self.y.rows());
    }
}

/// The usual time, or step of x, between one row and the next.
fn usual_step(points: &[(f64, f64)]) -> f64 {
    let mut steps: Vec<f64> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    steps.sort_by(f64::total_cmp);
    steps.get(steps.len() / 2).copied().unwrap_or(0.0)
}

/// Whether the lowest value is what was asked for.
fn low_asked(opts: &Options) -> bool {
    opts.lead == Some(End::Lowest)
}

/// The sentence of an event in a long calm series: how far, from when to when,
/// and the level around it.
fn event_said(data: &Data, (a, b): (usize, usize), name: &str, value: &dyn Fn(f64) -> String) -> String {
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let level = |part: &[(f64, f64)]| {
        let m = part.iter().map(|p| p.1).sum::<f64>() / part.len() as f64;
        smooth::tenth(m, value)
    };
    let before = level(&points[..a]);
    let after = level(&points[b + 1..]);
    let up = points[a..=b].iter().any(|p| p.1 > points[0].1.max(points[points.len() - 1].1));
    let top = points[a..=b]
        .iter()
        .copied()
        .reduce(|x, y| if (y.1 > x.1) == up && y.1 != x.1 { y } else { x })
        .unwrap_or(points[a]);
    let at = |x: f64| short_x(&data.axis, data.ends(), x);
    let peak = at(top.0);
    let around = match before == after {
        true => format!("about {before} before and after"),
        false => format!("about {before} before, {after} after"),
    };
    // From when to when, unless both are the time of the peak itself: one day
    // far off is a peak, not a rise.
    let (from, to) = (at(points[a].0), at(points[b].0));
    let (verb, span) = match (from == peak && to == peak, up) {
        (true, true) => ("peaked at", String::new()),
        (true, false) => ("dropped to", String::new()),
        (false, true) => ("rose to", format!(", {}", summary::from_to(&from, &to))),
        (false, false) => ("fell to", format!(", {}", summary::from_to(&from, &to))),
    };
    format!("{name} {verb} {} {} {peak}{span}; {around}", value(top.1), summary::on_day(&peak))
}

/// The sentence of a spike in a series that goes up and down: how far and when,
/// then what all the other values lie within.
fn spike_said(data: &Data, (a, b): (usize, usize), name: &str, value: &dyn Fn(f64) -> String, word: &str) -> String {
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let rest = [&points[..a], &points[b + 1..]].concat();
    let (low, high) = crate::stats::range(rest.iter().map(|p| p.1));
    let up = points[a..=b].iter().any(|p| p.1 > high);
    let top = points[a..=b].iter().copied().reduce(|x, y| if (y.1 > x.1) == up && y.1 != x.1 { y } else { x });
    let (x, v) = top.unwrap_or(points[a]);
    let when = short_x(&data.axis, data.ends(), x);
    let verb = if up { "peaked at" } else { "dropped to" };
    let still = if smooth::trendless(&data.axis, &rest) { ", no clear trend" } else { "" };
    let on = summary::on_day(&when);
    format!("{name} {verb} {}{word} {on} {when}; otherwise {} to {}{still}", value(v), value(low), value(high))
}

/// The most turns a path is told with: more than a rise, a fall and an end are
/// a list of numbers, which the marks on the line show better.
const PATH_TURNS: usize = 2;

/// Whether each turn is the furthest the series went since the one before it:
/// `up to 1,480` is false of a fall from 1,660.
fn legs_hold(points: &[(f64, f64)], turned: &[usize]) -> bool {
    let mut from = 0;
    turned.iter().all(|&k| {
        let up = points[k].1 > points[from].1;
        let leg = &points[std::mem::replace(&mut from, k)..=k];
        leg.iter().all(|p| if up { p.1 <= points[k].1 } else { p.1 >= points[k].1 })
    })
}

/// The turns less the ones that say least: the last one, or two neighbours,
/// where what is left still holds. The one furthest from the start stays to the
/// end.
fn fewer_turns(points: &[(f64, f64)], turned: &[usize]) -> Vec<usize> {
    let y = |k: usize| points[k].1;
    let (first, end) = (y(0), y(points.len() - 1));
    let far = turned.iter().copied().max_by(|&a, &b| (y(a) - first).abs().total_cmp(&(y(b) - first).abs()));
    let mut ways: Vec<(f64, Vec<usize>)> = Vec::new();
    for i in 0..turned.len() {
        let (gone, size) = match turned.get(i + 1) {
            Some(&next) => (2, (y(next) - y(turned[i])).abs()),
            None => (1, (end - y(turned[i])).abs()),
        };
        let left: Vec<usize> = [&turned[..i], &turned[i + gone..]].concat();
        if far.is_none_or(|k| left.contains(&k)) && legs_hold(points, &left) {
            ways.push((size, left));
        }
    }
    let least = ways.into_iter().reduce(|a, b| if b.0 < a.0 { b } else { a });
    least.map_or_else(
        || match turned {
            [_] => Vec::new(),
            _ => far.into_iter().filter(|&k| legs_hold(points, &[k])).collect(),
        },
        |found| found.1,
    )
}

/// The path, without its smallest middle turns where all do not fit: its end
/// is never cut.
fn fitted_path(
    points: &[(f64, f64)],
    (mut turned, _): (Vec<usize>, bool),
    fmt: &Fmt,
    word: Option<&str>,
    width: usize,
) -> String {
    loop {
        let said = summary::path(points, &turned, fmt, word);
        let lines = wrap_notes(std::slice::from_ref(&said), width).len();
        let fits = lines <= PATH_LINES && said.chars().count() <= super::HEADLINE;
        if fits && turned.len() <= PATH_TURNS && legs_hold(points, &turned) || turned.is_empty() {
            return said;
        }
        turned = fewer_turns(points, &turned);
    }
}

fn turn_marks(data: &Data, turned: &[usize], unit: Option<Unit>) -> Vec<annotate::Mark> {
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let mut from = points[0].1;
    turned
        .iter()
        .map(|&k| {
            let (x, v) = points[k];
            let low = v < from;
            from = v;
            annotate::Mark {
                x,
                label: value_text(v, unit),
                short: None,
                named: false,
                top: !low,
                point: Some((v, low)),
                step: false,
                levels: None,
                edge: false,
            }
        })
        .collect()
}

/// A time as the path writes it: the month and year where the days of several
/// years are told.
fn turn_x(axis: &Axis, range: (f64, f64), x: f64) -> String {
    const THREE_YEARS: f64 = 3.0 * 365.0 * DAY_MS as f64;
    match axis {
        Axis::Time { zone, grain: Grain::Day, written: Written::Date } if range.1 - range.0 >= THREE_YEARS => {
            let months = Axis::Time { zone: zone.clone(), grain: Grain::Month, written: Written::Date };
            short_x(&months, range, x)
        }
        _ => short_x(axis, range, x),
    }
}

/// The word for the steps between the rows of two series: `weeks`, `days`; `times`
/// where they are not even.
fn periods_word(data: &Data, shared: &[(f64, f64, f64)]) -> &'static str {
    let points: Vec<(f64, Option<f64>)> = shared.iter().map(|s| (s.0, Some(s.1))).collect();
    if !matches!(data.axis, Axis::Time { .. }) || !evenly_spaced(&data.axis, &points) {
        return "rows";
    }
    let (size, unit) = step_unit(&data.axis, shared[0].0, shared[1].0);
    if size == 1 {
        unit
    } else {
        "rows"
    }
}

/// The fewest x with a value of both for two series to be told together.
const PAIRED: usize = 4;
/// The most that half the gaps between two series may be, as a part of the range
/// of both, for two that never cross to run close.
const CLOSE: f64 = 0.15;
/// The same for two that do cross.
const CROSSING_CLOSE: f64 = 0.25;
const CLOSE_TO_SIZE: f64 = 0.5;

/// Two lines in one unit that cross or run close are told by their relation:
/// how often one was above, when by the most, who ends above and, of counts per
/// even period, what each comes to.
fn related(data: &Data, fmt: &Fmt, opts: &Options, alike: bool, unit: Option<Unit>) -> Option<String> {
    let [a, b] = &data.series[..] else {
        return None;
    };
    if data.total_series != 2 || data.means.is_some() || opts.versus || opts.pooled {
        return None;
    }
    let names = spoken_names(data, opts);
    let unit_words: Vec<Option<String>> =
        [a, b].iter().map(|s| summary::unit_of(&s.name)).collect();
    let one_unit = alike
        || unit.is_some()
        || (unit_words[0].is_some() && unit_words[0] == unit_words[1])
        || (data.counts && unit_words.iter().all(Option::is_none));
    if !one_unit {
        return None;
    }
    let other: HashMap<u64, f64> = b.drawn().map(|p| (p.0.to_bits(), p.1)).collect();
    let shared: Vec<(f64, f64, f64)> = a
        .drawn()
        .filter_map(|p| Some((p.0, p.1, *other.get(&p.0.to_bits())?)))
        .collect();
    let n = shared.len();
    // Of several rows at one x none is the other's.
    let several = |s: &Series| s.drawn().zip(s.drawn().skip(1)).any(|(p, q)| p.0 == q.0);
    if n < PAIRED || several(a) || several(b) {
        return None;
    }
    let points: Vec<(f64, Option<f64>)> = shared.iter().map(|s| (s.0, Some(s.1))).collect();
    let whole = a.drawn().count() == n && b.drawn().count() == n;
    let word = periods_word(data, &shared);
    let paired = data.flows || data.counts && left_and_arrived(&names).is_some();
    if paired && whole && (!data.grouped || opts.tallied) && word != "rows" && evenly_spaced(&data.axis, &points) {
        return Some(balance(data, &shared, &names, fmt, unit, unit_name(opts), word));
    }
    let at_values = format!("values of {}", data.x_name.replace(char::is_control, " "));
    let word = if opts.group_means && word == "rows" { &at_values } else { word };
    let above = shared.iter().filter(|s| s.1 > s.2).count();
    let below = shared.iter().filter(|s| s.1 < s.2).count();
    let range = crate::stats::range(shared.iter().flat_map(|s| [s.1, s.2]));
    let mut gaps: Vec<f64> = shared.iter().map(|s| (s.1 - s.2).abs()).collect();
    gaps.sort_by(f64::total_cmp);
    let crossed = above > 0 && below > 0;
    let close = if crossed { CROSSING_CLOSE } else { CLOSE };
    // Where one is always above, "close" is also by the size of the values: a
    // few spikes stretch the range and make any two lines look close.
    let mut sizes: Vec<f64> = shared.iter().map(|s| s.1.abs().min(s.2.abs())).collect();
    sizes.sort_by(f64::total_cmp);
    let apart = !crossed && gaps[n / 2] > CLOSE_TO_SIZE * sizes[n / 2];
    if above + below == 0 || apart || gaps[n / 2] > close * (range.1 - range.0) {
        return None;
    }
    // The first series leads unless it was never above.
    let (i, j) = if above > 0 { (0, 1) } else { (1, 0) };
    let of = |s: &(f64, f64, f64)| if i == 0 { (s.1, s.2) } else { (s.2, s.1) };
    let gap = |s: &(f64, f64, f64)| crate::stats::difference(of(s).1, of(s).0);
    let most = shared.iter().map(gap).fold(f64::NEG_INFINITY, f64::max);
    let widest = *shared.iter().find(|s| gap(s) == most)?;
    let tied = shared.iter().filter(|s| gap(s) == most).count() > 1;
    let value = fmt.value;
    let x = (fmt.x)(widest.0);
    let when = if fmt.year { "in" } else { summary::on_day(&x) };
    let count = |k: usize| group_thousands(&k.to_string());
    let held = if i == 0 { above } else { below };
    let often = if held == n {
        format!("all {} {word}", count(n))
    } else {
        format!("{} of {} {word}", count(held), count(n))
    };
    let (high, low) = of(&widest);
    let mut out = format!("{} was above {} in {often}", names[i], names[j]);
    // A widest gap reached more than once has no one date.
    if !tied {
        out += &format!(", most {when} {x} ({} against {})", value(high), value(low));
    }
    let &(_, end_a, end_b) = shared.last()?;
    out += &match end_a.total_cmp(&end_b) {
        std::cmp::Ordering::Equal => format!("; both end at {}", value(end_a)),
        order => {
            let (top, under, high, low) = if order.is_gt() {
                (0, 1, end_a, end_b)
            } else {
                (1, 0, end_b, end_a)
            };
            format!("; {} ends above {}, {} against {}", names[top], names[under], value(high), value(low))
        }
    };
    Some(out)
}

/// Which of two names says what left (or ended) and which what arrived (or
/// began), where they plainly do: the places of the leaving and the arriving.
fn left_and_arrived(names: &[String]) -> Option<(usize, usize)> {
    const ARRIVE: [&str; 9] = [
        "opened", "added", "created", "received", "intake", "intakes", "arrivals", "hired", "reported",
    ];
    let is = |name: &str, list: &[&str]| {
        name.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| list.contains(&w))
    };
    let leaves = |name: &str| is(name, &ENDS) || is(name, &["adoption", "adoptions", "adopted", "exits"]);
    (0..2).find_map(|k| (leaves(&names[k]) && is(&names[1 - k], &ARRIVE)).then_some((k, 1 - k)))
}

/// `Adoption was 91% of Intake over the 23 months: 1,191 against 1,311`: what
/// two flows add up to, the leaving one as a share of the arriving one where
/// the names say which is which, else the smaller of the larger.
fn totals(sums: &[f64], names: &[String], unit: Option<Unit>, word: Option<&str>, over: &str) -> String {
    let total = |k: usize| match unit {
        Some(u) => value_text(sums[k], Some(u)),
        None => full_grouped(sums[k].round()),
    };
    let word = word
        .filter(|_| unit.is_none())
        .map(|w| format!(" {}", smooth::rate_free(w).0))
        .unwrap_or_default();
    let (a, b) = left_and_arrived(names).unwrap_or(match sums[0] <= sums[1] {
        true => (0, 1),
        false => (1, 0),
    });
    let both = format!("{}{word} against {}", total(a), total(b));
    match sums[a] >= 0.0 && sums[b] > 0.0 {
        true => format!(
            "{} was {} of {}{over}: {both}",
            names[a],
            super::words::percent(sums[a] / sums[b] * 100.0),
            names[b]
        ),
        false => format!("{} and {}{over}: {both}", names[a], names[b]),
    }
}

/// The share in the last quarter of the periods has to differ by this many
/// points to be told beside that of all.
const LATELY_APART: f64 = 10.0;

/// Two flows per period told by their balance: what one came to of the other,
/// the same of late where that differs, and the widest gap.
fn balance(
    data: &Data,
    shared: &[(f64, f64, f64)],
    names: &[String],
    fmt: &Fmt,
    unit: Option<Unit>,
    word: Option<&str>,
    periods: &str,
) -> String {
    let n = shared.len();
    let sums = |part: &[(f64, f64, f64)]| -> [f64; 2] {
        [part.iter().map(|s| s.1).sum(), part.iter().map(|s| s.2).sum()]
    };
    let all = sums(shared);
    let over = format!(" over the {} {periods}", group_thousands(&n.to_string()));
    let mut said = totals(&all, names, unit, word, &over);
    let (a, b) = left_and_arrived(names).unwrap_or(match all[0] <= all[1] {
        true => (0, 1),
        false => (1, 0),
    });
    // The last quarter of the periods.
    let k = (n + 2) / 4;
    let late = sums(&shared[n - k..]);
    if n >= 8 && all[b] > 0.0 && late[b] > 0.0 && late[a] >= 0.0 {
        let (was, is) = (all[a] / all[b] * 100.0, late[a] / late[b] * 100.0);
        if (is.round() - was.round()).abs() >= LATELY_APART {
            said += &format!("; in the last {k} {periods} {}", super::words::percent(is));
        }
    }
    let gap = |s: &(f64, f64, f64)| (s.1 - s.2).abs();
    let most = shared.iter().map(gap).fold(0.0, f64::max);
    if let Some(widest) = shared.iter().find(|s| gap(s) == most).filter(|_| most > 0.0) {
        let tied = shared.iter().filter(|s| gap(s) == most).count() > 1;
        let x = (fmt.x)(widest.0);
        let when = if data.years() { "in" } else { summary::on_day(&x) };
        let of = [widest.1, widest.2];
        let (hi, lo) = if of[0] >= of[1] { (0, 1) } else { (1, 0) };
        let first = if tied { "first " } else { "" };
        said += &format!(
            "; widest gap {first}{when} {x}: {} {} against {} {}",
            names[hi],
            (fmt.value)(of[hi]),
            names[lo],
            (fmt.value)(of[lo])
        );
    }
    said
}

/// The largest lasting change of level in one of two series drawn as means.
fn level_change(
    data: &Data,
    raw: &[Vec<(f64, f64)>],
    names: &[String],
    value: &dyn Fn(f64) -> String,
    at: &dyn Fn(f64) -> String,
    per: &str,
    opts: &Options,
) -> Option<(usize, f64, String)> {
    let found = raw.iter().enumerate().filter_map(|(i, points)| {
        let k = smooth::step(&data.axis, points, opts.log)?;
        let mean = |part: &[(f64, f64)]| part.iter().map(|p| p.1).sum::<f64>() / part.len() as f64;
        let (before, after) = (mean(&points[..k]), mean(&points[k..]));
        (before > 0.0).then(|| (i, points[k].0, before, after, (after - before).abs() / before))
    });
    let (i, x, before, after, _) = found.reduce(|a, b| if b.4 > a.4 { b } else { a })?;
    let about = |v: f64| value(if v.abs() >= 20.0 { v.round() } else { (v * 10.0).round() / 10.0 });
    let verb = if after > before { "rose" } else { "dropped" };
    let day = at(x);
    let said = format!(
        "{} {verb} from about {} to about {}{per} {} {day}",
        names[i],
        about(before),
        about(after),
        summary::on_day(&day)
    );
    Some((i, x, said))
}

/// The years two flows are told by; past these, the ends and the years the
/// larger one changed.
const FLOW_YEARS: usize = 5;

/// The most periods each of two flows is drawn with.
const FLOW_DRAWN: usize = 30;

/// Two flows of one unit over two calendar years or more: what one covered of
/// the other each year, and the lines as the means of longer periods.
struct Flows {
    said: String,
    /// Told as a whole: under two years, and drawn as it would be.
    whole: bool,
    drawn: Option<smooth::PeriodMeans>,
}

fn yearly_flows(data: &Data, one_unit: bool, unit: Option<Unit>, opts: &Options) -> Option<Flows> {
    let Axis::Time { zone, .. } = &data.axis else {
        return None;
    };
    let two = data.series.len() == 2 && data.total_series == 2;
    // Two groups of a long table are flows by their own names.
    let flows = match data.grouped {
        true => data.series.iter().all(|s| flow(&s.name)),
        false => data.flows,
    };
    // Rows counted by period are told by their balance over all of them.
    if !two || !flows || !(one_unit || data.grouped) || opts.tallied || opts.index || opts.versus || opts.pooled {
        return None;
    }
    let raw: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let same = raw[0].len() == raw[1].len() && raw[0].iter().zip(&raw[1]).all(|(a, b)| a.0 == b.0);
    let points: Vec<(f64, Option<f64>)> = raw[0].iter().map(|p| (p.0, Some(p.1))).collect();
    if !same || points.len() < 8 || !evenly_spaced(&data.axis, &points) {
        return None;
    }
    let year = |x: f64| civil_from_days(zone.wall_ms(x as i64).div_euclid(DAY_MS)).0;
    let mut years: Vec<(i64, f64, f64)> = Vec::new();
    for (a, b) in raw[0].iter().zip(&raw[1]) {
        match years.last_mut() {
            Some(held) if held.0 == year(a.0) => (held.1, held.2) = (held.1 + a.1, held.2 + b.1),
            _ => years.push((year(a.0), a.1, b.1)),
        }
    }
    if years.iter().any(|y| y.1 < 0.0 || y.2 < 0.0) {
        return None;
    }
    // A year that holds under half the periods of a whole one is not told as
    // a year.
    let step = (raw[0][1].0 - raw[0][0].0) / DAY_MS as f64;
    let (full, one, many) = match step {
        s if (0.9..1.1).contains(&s) => (365, "day", "days"),
        s if (6.9..7.1).contains(&s) => (52, "week", "weeks"),
        s if (27.0..32.0).contains(&s) => (12, "month", "months"),
        _ => (0, "row", "rows"),
    };
    let held = |y: i64| raw[0].iter().filter(|p| year(p.0) == y).count();
    let (years, short): (Vec<_>, Vec<_>) = years.into_iter().partition(|y| held(y.0) * 2 >= full);
    let yearly = years.len() >= 2 && years.iter().all(|y| y.2 > 0.0);
    if !yearly && !data.grouped {
        return None;
    }
    let share: Vec<f64> = years.iter().map(|y| y.1 / y.2 * 100.0).collect();
    let told: Vec<usize> = match years.len() <= FLOW_YEARS {
        true => (0..years.len()).collect(),
        false => {
            let changed = (1..years.len()).filter(|&i| (share[i] >= 100.0) != (share[i - 1] >= 100.0));
            let mut told: Vec<usize> = std::iter::once(0)
                .chain(changed.take(FLOW_YEARS - 2))
                .chain([years.len() - 1])
                .collect();
            told.dedup();
            told
        }
    };
    let mut names = spoken_names(data, opts);
    let value = |v: f64| value_text(v, unit);
    let x = |x: f64| short_x(&data.axis, data.ends(), x);
    // What ends a thing is told as a share of what began it.
    let turned = data.grouped && ENDS.contains(&data.series[1].name.to_lowercase().as_str());
    let (a, b) = if turned { (1, 0) } else { (0, 1) };
    if turned {
        names.swap(0, 1);
    }
    let mut said = String::new();
    // The series whose step is told, and where.
    let mut stepped = None;
    if yearly {
        for (k, &i) in told.iter().enumerate() {
            let percent = format!("{}%", (if turned { years[i].2 / years[i].1 } else { share[i] / 100.0 } * 100.0).round());
            said += &match k {
                0 => format!("{} was {percent} of {} in {}", names[0], names[1], years[i].0),
                _ => format!(", {percent} in {}", years[i].0),
            };
        }
        for (year, _, _) in &short {
            let n = held(*year);
            said += &format!(" and {n} {} of {year}", if n == 1 { one } else { many });
        }
        let per = if full > 0 { format!(" a {one}") } else { String::new() };
        if let Some((i, at, step)) = level_change(data, &raw, &spoken_names(data, opts), &value, &x, &per, opts) {
            said += &format!("; {step}");
            stepped = Some((i, at));
        }
    } else {
        let sum = |i: usize| raw[i].iter().map(|p| p.1).sum::<f64>();
        let (top, under) = (sum(a), sum(b));
        if under <= 0.0 {
            return None;
        }
        said = format!(
            "{} was {} of {}: {} against {}",
            names[0],
            super::words::percent(top / under * 100.0),
            names[1],
            value(top),
            value(under)
        );
        said += &lead_since(zone, &raw, (a, b), &names, &x).unwrap_or_default();
    }
    let drawn = smooth::flow_means(zone, &raw)
        .filter(|_| yearly && !opts.raw && raw[0].len() > 2 * FLOW_DRAWN)
        .map(|(period, mut means)| {
            // A told step is a jump at its date, never a ramp.
            if let Some((i, at)) = stepped {
                means[i] = smooth::flow_broken(zone, period, &raw[i], at);
            }
            (period, means)
        });
    Some(Flows { said, whole: !yearly, drawn })
}

/// The names of what ends a thing that another began.
const ENDS: [&str; 10] = [
    "closed", "resolved", "completed", "fixed", "merged", "removed", "cancelled", "shipped",
    "departures", "sent",
];

/// From which month the flow that ends on top has been the larger in every
/// month. `(a, b)` are the places of the two names.
fn lead_since(
    zone: &Zone,
    raw: &[Vec<(f64, f64)>],
    (a, b): (usize, usize),
    names: &[String],
    x: &dyn Fn(f64) -> String,
) -> Option<String> {
    let month = |x: f64| {
        let (year, month, _) = civil_from_days(zone.wall_ms(x as i64).div_euclid(DAY_MS));
        (year, month)
    };
    // The first row of each month, and the two sums.
    let mut months: Vec<(f64, f64, f64)> = Vec::new();
    for (p, q) in raw[a].iter().zip(&raw[b]) {
        match months.last_mut() {
            Some(held) if month(held.0) == month(p.0) => (held.1, held.2) = (held.1 + p.1, held.2 + q.1),
            _ => months.push((p.0, p.1, q.1)),
        }
    }
    let last = months.last()?;
    let (over, under) = if last.1 > last.2 { (0, 1) } else { (1, 0) };
    let above = |m: &(f64, f64, f64)| if over == 0 { m.1 > m.2 } else { m.2 > m.1 };
    let from = months.iter().rposition(|m| !above(m)).map_or(0, |k| k + 1);
    // One month says nothing of what lasts.
    if months.len() - from < 2 {
        return None;
    }
    Some(match from {
        0 => format!("; {} is above {} in every month", names[over], names[under]),
        _ => format!("; {} is above {} from {} on", names[over], names[under], x(months[from].0)),
    })
}

/// The series that is the others added up on every row, where there is one.
fn sum_of_others(data: &Data) -> Option<usize> {
    if data.series.len() < 3 || data.total_series != data.series.len() || data.grouped {
        return None;
    }
    let all: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let rows = all[0].len();
    if rows < 2 || all.iter().any(|s| s.len() != rows) {
        return None;
    }
    if all.iter().flatten().any(|p| p.1 < 0.0) {
        return None;
    }
    (0..all.len()).find(|&total| {
        (0..rows).all(|r| {
            let parts: f64 = (0..all.len()).filter(|&i| i != total).map(|i| all[i][r].1).sum();
            let whole = all[total][r].1;
            all.iter().all(|s| s[r].0 == all[total][r].0)
                && (whole - parts).abs() <= whole * 0.001
                && parts > 0.0
        })
    })
}

/// A total told as one series is: its fall into its low from the value before,
/// where it stands now, and where its parts end.
fn total_said(data: &Data, fmt: &Fmt, opts: &Options, dip: Option<usize>) -> String {
    let names = spoken_names(data, opts);
    let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
    let n = points.len();
    let value = fmt.value;
    let in_x = |x: f64| {
        let x = (fmt.x)(x);
        // A period that has a name of its own, `2020/21`, is one to be in.
        let before = if fmt.year || matches!(data.axis, Axis::Text(_)) { "in" } else { summary::on_day(&x) };
        format!("{before} {x}")
    };
    let percent = |from: f64, to: f64| super::words::percent((to - from).abs() / from.abs() * 100.0);
    let (first, last) = (points[0].1, points[n - 1].1);
    let lowest = (0..n).reduce(|a, b| if points[b].1 < points[a].1 { b } else { a }).unwrap_or(0);
    let low = dip.unwrap_or(lowest);
    let high = (0..n).reduce(|a, b| if points[b].1 > points[a].1 { b } else { a }).unwrap_or(0);
    let mut said = match low > 0 && low + 1 < n && points[low - 1].1 > 0.0 {
        true => {
            let (before, bottom) = (points[low - 1].1, points[low].1);
            // Nine tenths of the way up is back.
            let back = if last >= before - (before - bottom) * 0.1 { "is back at" } else { "is at" };
            let top = match points[high].1 > last && high + 1 != low {
                true => format!(" (high {} {})", value(points[high].1), in_x(points[high].0)),
                false => String::new(),
            };
            format!(
                "{} fell {} {}, from {} to {}, and {back} {} {}{top}",
                names[0],
                percent(before, bottom),
                in_x(points[low].0),
                value(before),
                value(bottom),
                value(last),
                in_x(points[n - 1].0),
            )
        }
        false => {
            let verb = if last > first { "rose" } else { "fell" };
            format!("{} {verb} from {} to {} {}", names[0], value(first), value(last), in_x(points[n - 1].0))
        }
    };
    for (i, one) in data.series.iter().enumerate().skip(1) {
        if let Some((_, end)) = one.drawn().last() {
            let join = if i == 1 { "; " } else { ", " };
            let ends = if i == 1 { " ends" } else { "" };
            said += &format!("{join}{}{ends} at {}", names[i], value(end));
        }
    }
    said
}

/// The series as the sentence reads them, `points` being those each draws.
fn facts<'a>(data: &'a Data, points: &'a [Vec<(f64, f64)>]) -> Vec<SeriesFacts<'a>> {
    data.series
        .iter()
        .zip(points)
        .map(|(s, points)| SeriesFacts {
            name: &s.name,
            points,
        })
        .collect()
}

/// The series whose peak or low the [`sentence`] tells as the one event of the
/// chart. None when the sentence says something else.
fn event_series(
    data: &Data,
    stated: &[summary::Stated],
    unit: Option<Unit>,
    alike: bool,
    opts: &Options,
) -> Option<usize> {
    if data.too_large > 0 || data.series.len() < 2 || data.means.is_some() {
        return None;
    }
    let points: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let facts = facts(data, &points);
    // A sentence writes its minus signs long.
    let value = |v: f64| value_text(v, unit).replace('-', "−");
    let range = x_ends(&data.series);
    let x = |x: f64| short_x(&data.axis, range, x);
    let fmt = Fmt {
        value: &value,
        x: &x,
        year: data.years(),
    };
    let told: Vec<usize> = (0..facts.len()).filter(|&i| !facts[i].points.is_empty()).collect();
    let names = spoken_names(data, opts);
    let name = |i: usize| match &names[i] {
        n if n.is_empty() => format!("series {}", i + 1),
        n => n.clone(),
    };
    let (series, said) = summary::event(&facts, &told, &name, &fmt, stated)?;
    (summary::line_judged(&facts, &names, &fmt, stated, alike, opts.log) == said).then_some(series)
}

/// The subtitle's x range.
pub(super) fn x_range(data: &Data) -> String {
    let (min, max) = data.ends();
    let pair = |a: String, b: String| {
        if a == b {
            a
        } else {
            format!("{a} – {b}")
        }
    };
    match &data.axis {
        Axis::Time { zone, grain, written } => {
            let name = |x: f64| written.period(zone.wall_ms(x as i64)).map(|(name, year)| format!("{name} {year}"));
            match (name(min), name(max)) {
                (Some(a), Some(b)) if a == b => a,
                (Some(a), Some(b)) => format!("{a} – {b}"),
                _ => time_range(min as i64, max as i64, *grain, zone),
            }
        }
        Axis::Number => format!("{} {}", data.x_name, pair(min.to_string(), max.to_string())),
        Axis::Text(labels) => pair(
            truncate(&labels[min as usize], 24),
            truncate(&labels[max as usize], 24),
        ),
    }
}

struct Layout {
    y: YScale,
    x: XScale,
    left: usize,
    labels: Vec<String>,
}

/// Whether lines are braille dots (`--fine`).
pub(super) fn fine(opts: &Options) -> bool {
    opts.marks == Resolution::Braille
}

/// The marks of the lines of one plot where their strokes cannot tell them
/// apart. All are ASCII, and none is a piece of a line.
const LINE_MARKS: [char; 24] = [
    'o', 'x', '#', '@', '%', '&', '=', '$', '*', '^', '~', 'a', 'b', 'c', 'd', 'e', 'h', 'k', 'm', 'n', 's', 'u', 'w', 'z',
];
/// The plain strokes there are.
const PLAIN_STROKES: usize = 4;

fn line_mark(i: usize) -> char {
    LINE_MARKS[i % LINE_MARKS.len()]
}

/// Whether the lines of a plot of `series` carry a mark each: in plain text,
/// where braille dots or `--ascii` make them look alike, or where there are
/// more of them than strokes.
fn marked(opts: &Options, series: usize) -> bool {
    opts.surface == Surface::Plain && series > 1 && (fine(opts) || opts.ascii || series > PLAIN_STROKES)
}

/// What a label of each series starts with, where it starts with anything.
fn sample_of(opts: &Options, series: usize) -> Option<fn(usize) -> char> {
    if opts.surface != Surface::Plain || series < 2 {
        None
    } else if marked(opts, series) {
        Some(line_mark)
    } else {
        (!fine(opts)).then_some(trace::sample as fn(usize) -> char)
    }
}

/// Stamp each line with its mark every few columns, the lines in turn, so that
/// lines which run together still show each mark.
fn stamp_marks(
    canvas: &mut Canvas,
    series: &[Series],
    spans: &trace::Spans,
    (x, y): (&XScale, &YScale),
    (left, top): (usize, usize),
    opts: &Options,
) {
    let gap = (series.len() + 2).max(8);
    let mut taken = std::collections::HashSet::new();
    for (i, one) in series.iter().enumerate() {
        // The cells this line alone would ink, column by column.
        let inked: Vec<Vec<usize>> = if fine(opts) {
            let mut dots = Pixels::new(x.cells, y.rows());
            draw_series(&mut dots, one, x, y, 0);
            let mut alone = Canvas::new(x.cells, y.rows() + 1);
            draw_rules(&mut alone, y, &dots, 0, 0);
            let dot = |c, r| ('\u{2801}'..='\u{28ff}').contains(&alone.get(c, r).ch);
            (0..x.cells).map(|c| (0..y.rows()).filter(|&r| dot(c, r)).collect()).collect()
        } else {
            let rows = |s: &Option<(usize, usize)>| s.map_or_else(Vec::new, |(a, b)| (a..=b).collect());
            spans.get(i).map_or_else(Vec::new, |held| held.iter().map(rows).collect())
        };
        let mut due = 1 + i * gap / series.len();
        let mut shown = false;
        for (c, rows) in inked.iter().enumerate() {
            if c < due {
                continue;
            }
            let Some(&row) = rows.get(rows.len() / 2) else { continue };
            if taken.insert((c, row)) {
                canvas.put(left + c, top + row, line_mark(i), Role::Mark, Some(i));
                shown = true;
                due = c + gap;
            }
        }
        // A short line, between two stamps, still has one.
        if !shown {
            let mut free = inked.iter().enumerate().flat_map(|(c, rows)| rows.iter().map(move |&r| (c, r)));
            if let Some((c, row)) = free.find(|&at| !taken.contains(&at)) {
                taken.insert((c, row));
                canvas.put(left + c, top + row, line_mark(i), Role::Mark, Some(i));
            }
        }
    }
}

/// What the lines of one plot are drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drawn {
    /// Braille dots (`--fine`).
    Dots,
    /// A lone series in colour: its top edge over a soft fill.
    Area,
    /// Several series as painted blocks (`--style block`).
    Blocks,
    Strokes,
    /// Connected lines of braille dots, for lines that swing in colour.
    Line,
}

/// Whether the lines are the plain joined stroke nobody asked to be otherwise.
fn joined(opts: &Options) -> bool {
    opts.as_asked && opts.style == Style::Auto && !fine(opts)
}

/// [`drawn_as`] for the series of one plot `x.cells` wide. Strokes in colour,
/// where no style was asked for, are lines of braille dots: every column joined
/// to the next, so a line reads as one line. The box-drawing pieces of
/// `--style stroke` sit at a few fixed heights in a cell and leave gaps where
/// they meet. Plain text keeps them, as it has no colour to tell lines of dots
/// apart. Nor is a series an area, unasked, where a column would hold several
/// of its values: it is the line of dots through every one.
pub(super) fn mark_of(opts: &Options, series: &[Series], x: &XScale, y: &YScale) -> Drawn {
    let drawn = drawn_as(opts, series.len(), y);
    // One mark for a line, in colour and in plain text.
    if joined(opts) && !to_a_date(opts) {
        return Drawn::Strokes;
    }
    // A running total goes through every row's total in straight segments,
    // beside a goal and wherever a column of a plain stroke would hold several.
    let total = opts.cumulative && series.len() == 1 && opts.style == Style::Auto && !fine(opts);
    let plain = || opts.surface == Surface::Plain && series.iter().any(|s| trace::crowded(s, x));
    if total && (opts.level.is_some() || plain()) {
        return Drawn::Line;
    }
    let curve = series.iter().any(|s| s.curve) && opts.style == Style::Auto && !fine(opts);
    let curve = curve || to_a_date(opts) && !opts.cumulative && !fine(opts);
    if curve && opts.surface == Surface::Colour {
        return Drawn::Line;
    }
    if opts.surface != Surface::Colour || opts.style != Style::Auto {
        return drawn;
    }
    match drawn {
        Drawn::Strokes => Drawn::Line,
        // Beside a goal or a limit an area from zero is an amount, however many
        // its points.
        Drawn::Area if opts.level.is_none() && series.iter().any(|s| trace::crowded(s, x)) => Drawn::Line,
        _ => drawn,
    }
}

/// The mark for a plot with `series` series on it and the y scale `y`. An area
/// reads as an amount, so unasked it stands on zero only.
pub(super) fn drawn_as(opts: &Options, series: usize, y: &YScale) -> Drawn {
    if fine(opts) {
        Drawn::Dots
    } else if opts.surface == Surface::Plain || opts.style == Style::Stroke {
        Drawn::Strokes
    } else if series > 1 {
        if opts.style == Style::Block {
            Drawn::Blocks
        } else {
            Drawn::Strokes
        }
    } else if opts.style != Style::Auto || (!y.log && y.lo == 0.0) {
        Drawn::Area
    } else {
        Drawn::Strokes
    }
}

/// The role of the text that names a series or gives its value.
pub(super) fn label_role(drawn: Drawn) -> Role {
    if drawn == Drawn::Area {
        Role::AreaLabel
    } else {
        Role::Label
    }
}

/// The colour of the mark of series `i`.
pub(super) fn series_color(opts: &Options, drawn: Drawn, i: usize) -> u8 {
    if drawn == Drawn::Area {
        opts.theme.tone(Tone::Area)
    } else {
        opts.theme.series(i)
    }
}

const FLAT_NOTE: &str = "log scale, because ";

/// The `--stats` line on how near the values the marks are: `of` names the
/// series it speaks of, where not of all. The chart's notes do not say it: read
/// there it was taken for jargon.
pub(super) fn within_line(distance: &str, of: &str) -> String {
    let of = if of.is_empty() { String::new() } else { format!("{of}: ") };
    format!("drawn: {of}each value within {distance} of the line")
}

/// How far a stroke may be from its value: `scales` are those of the stroke
/// plots. No number on a log scale, or when they differ.
pub(super) fn row_note(scales: &[&YScale], unit: Option<Unit>, word: Option<&str>) -> String {
    let lead = "half a row";
    let step = |y: &YScale| (!y.log).then(|| (y.hi - y.lo) / y.body_rows as f64 / 2.0);
    let Some(one) = scales.first().and_then(|y| step(y)) else {
        return lead.to_string();
    };
    if scales.iter().any(|y| step(y) != Some(one)) {
        return lead.to_string();
    }
    let text = format_value(one);
    let text = match (unit, word.filter(|w| !w.is_empty())) {
        // Between two percents a distance is in points.
        (Some(unit), _) if unit.apply(&text).ends_with('%') => {
            format!("{text} point{}", if text == "1" { "" } else { "s" })
        }
        (Some(unit), _) => unit.apply(&text),
        (None, Some(word)) => format!("{text} {word}"),
        (None, None) => text,
    };
    format!("{lead} ({text})")
}

/// How far strokes are from their values at most, `rows` of the scale `y`, in
/// the units of the data. On a log scale, where a row has no one worth, in rows.
/// `None` when every value is met exactly.
pub(super) fn near_note(y: &YScale, rows: f64, unit: Option<Unit>, word: Option<&str>) -> Option<String> {
    if rows == 0.5 {
        return Some(row_note(&[y], unit, word));
    }
    if y.log {
        return match rows {
            r if r <= 0.0 => None,
            r if r <= 1.0 / 7.0 + 1e-9 => Some("a seventh of a row".to_string()),
            r => Some(rows_text(r)),
        };
    }
    amount((y.hi - y.lo) / y.body_rows as f64 * rows, unit, word)
}

/// How far the single values of the dense series lie from the means their
/// lines show, at most.
pub(super) fn far_text(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<String> {
    let far = series
        .iter()
        .filter(|s| trace::dense(s, x))
        .map(|s| trace::mean_spread(s, x, y))
        .fold(0.0, f64::max);
    // The mean of equal values differs from them by what a sum rounds off.
    if y.log {
        (far > 1e-9).then(|| rows_text(far))
    } else {
        (far > (y.hi - y.lo).abs() * 1e-9)
            .then(|| distance(far, rounded_down, unit, word))
            .flatten()
    }
}

/// Two digits, and never less than the true distance.
fn rounded_up(v: f64) -> String {
    let place = 10f64.powi(v.log10().floor() as i32 - 1);
    format_value((v / place - 1e-9).ceil() * place)
}

/// Three digits, and never more than the true distance: what a value is said
/// to lie from its column is one that some value does lie.
fn rounded_down(v: f64) -> String {
    let place = 10f64.powi(v.log10().floor() as i32 - 2);
    format_value((v / place + 1e-9).floor() * place)
}

/// A distance no value is farther than.
fn amount(worth: f64, unit: Option<Unit>, word: Option<&str>) -> Option<String> {
    distance(worth, rounded_up, unit, word)
}

fn distance(
    worth: f64,
    rounded: fn(f64) -> String,
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<String> {
    if worth.is_nan() || worth <= 0.0 || worth.is_infinite() {
        return None;
    }
    let text = rounded(worth);
    Some(match (unit, word.filter(|w| !w.is_empty())) {
        // A distance between two percents is in points: `1.6%` would read as a
        // share of the value.
        (Some(unit), _) if unit.apply(&text).ends_with('%') => {
            format!("{text} point{}", if text == "1" { "" } else { "s" })
        }
        (Some(unit), _) => unit.apply(&text),
        (None, Some(word)) => format!("{text} {word}"),
        (None, None) => text,
    })
}

fn rows_text(rows: f64) -> String {
    format!("{} rows", rounded_up(rows))
}

/// What a plot's note on its marks is made from.
pub(super) struct Near {
    /// The farthest a mark is from a value, in rows.
    pub(super) rows: f64,
    /// A column holds several values.
    pub(super) dense: bool,
}

/// The [`Near`] of a plot drawn as strokes or as an area; `None` for the marks
/// that say what they span.
pub(super) fn near(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    opts: &Options,
    drawn: Drawn,
) -> Option<Near> {
    let colour = opts.surface == Surface::Colour;
    let stands = match drawn {
        Drawn::Area => trace::Stands::Area,
        Drawn::Strokes if trace::fine_strokes(series, x, y, colour) => trace::Stands::Fine,
        Drawn::Strokes => trace::Stands::Rows,
        Drawn::Line => {
            let (rows, dense) = trace::line_farthest(series, x, y, trace::thick(series.len()));
            return Some(Near { rows, dense });
        }
        Drawn::Dots | Drawn::Blocks => return None,
    };
    let (mut rows, dense) = trace::farthest(series, x, y, stands);
    if stands == trace::Stands::Rows && rows <= 0.5 + 1e-9 {
        rows = 0.5;
    }
    Some(Near { rows, dense })
}

/// The `--stats` line of a chart whose columns show the `level` of several
/// values: how `far` a single value lies from what is drawn, at most. The
/// chart's notes do not say it: read there it sounds like an error.
pub(super) fn far_line(level: &str, but: &str, far: &str) -> String {
    format!(
        "columns: each shows the {level} of the values in it{but}; a single value lies up to \
         {far} from what its column shows"
    )
}

/// The farthest a value lies from the mean or median its column is drawn at,
/// in the units of the data on a linear scale.
pub(super) fn spread_of(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    opts: &Options,
    drawn: Drawn,
) -> f64 {
    let rule = match drawn {
        Drawn::Area => trace::Rule::EveryMean,
        Drawn::Strokes if trace::fine_strokes(series, x, y, opts.surface == Surface::Colour) => {
            trace::Rule::Mean
        }
        _ => trace::Rule::Median,
    };
    trace::column_spread(series, x, y, rule) * (y.hi - y.lo)
        / (y.body_rows * y.marks.rows()) as f64
}

/// The note that takes the place of a promise of nearness, what each column of
/// several values is drawn at; and the [`far_line`] that goes with it.
pub(super) fn spread_note(
    points: &str,
    columns: usize,
    shape: Shape,
    y: &YScale,
    (rows, worth): (f64, f64),
    unit: Option<Unit>,
    word: Option<&str>,
) -> Option<(String, String)> {
    let far = if y.log {
        rows_text(rows)
    } else {
        distance(worth, rounded_down, unit, word)?
    };
    let level = if shape.mean { "mean" } else { "median" };
    let but = shape.apart();
    let note = format!("{points} in {columns} columns: each column shows the {level} of its values{but}");
    Some((note, far_line(level, &but, &far)))
}

/// What the columns of strokes and areas show.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Shape {
    pub(super) mean: bool,
    /// Every value is on the line.
    pub(super) through: bool,
    /// One series on the plot.
    pub(super) lone: bool,
    /// What columns of several values show in place of that.
    pub(super) own: [bool; 4],
    pub(super) marked: usize,
}

impl Shape {
    /// The columns of strokes that do not stand at their level, as a clause:
    /// `, but the last and the highest value, and 2 marked values, stand at
    /// their own height`, or nothing where no value stands apart.
    fn apart(&self) -> String {
        let names = ["first", "last", "highest", "lowest"];
        let own: Vec<&str> = names.into_iter().zip(self.own).filter(|n| n.1).map(|n| n.0).collect();
        let mut said = Vec::new();
        if let Some((last, rest)) = own.split_last() {
            // One series: a value each word. Several: each has these values.
            let (of, each, value) = match (self.lone, rest.is_empty()) {
                (true, _) => ("", "the ", "value"),
                (false, true) => ("each series' ", "", "value"),
                (false, false) => ("each series' ", "", "values"),
            };
            let rest: Vec<String> = rest.iter().map(|n| format!("{each}{n}")).collect();
            let and = if rest.is_empty() {
                String::new()
            } else {
                format!("{} and ", rest.join(", "))
            };
            said.push(format!("{of}{and}{each}{last} {value}"));
        }
        if self.marked > 0 {
            said.push(plural(self.marked, "marked value", "marked values"));
        }
        let one = own.len() + self.marked == 1;
        let stand = if one { "stands at its own height" } else { "stand at their own height" };
        match &said[..] {
            [] => String::new(),
            [only] => format!(", but {only} {stand}"),
            // A list of its own is closed before the next.
            [values, marked] if own.len() > 1 => format!(", but {values}, and {marked}, {stand}"),
            [values, marked, ..] => format!(", but {values} and {marked} {stand}"),
        }
    }
}

/// How the columns of strokes and areas come by their values.
fn column_rule(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    opts: &Options,
    drawn: Drawn,
) -> trace::Rule {
    let colour = opts.surface == Surface::Colour;
    match drawn {
        Drawn::Area => trace::Rule::EveryMean,
        Drawn::Strokes if trace::fine_strokes(series, x, y, colour) => trace::Rule::Mean,
        _ => trace::Rule::Median,
    }
}

pub(super) fn shape(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    opts: &Options,
    drawn: Drawn,
) -> Shape {
    let rule = column_rule(series, x, y, opts, drawn);
    // A line of dots has no columns of its own.
    let shown = if drawn == Drawn::Line {
        trace::Shown::default()
    } else {
        trace::shown(series, x, y, rule)
    };
    Shape {
        mean: shown.mean,
        through: shown.through,
        lone: series.len() == 1,
        own: shown.own,
        marked: shown.marked,
    }
}

/// What a column shows when a series has more points than columns: a clause
/// for the note.
pub(super) fn column_words(drawn: Drawn, shape: Shape) -> &'static str {
    match drawn {
        Drawn::Dots => "each column spans its min to max",
        Drawn::Blocks => "the top edge is each column's largest value",
        Drawn::Line => "the line passes through every value",
        Drawn::Area => "each column shows the mean of its values",
        Drawn::Strokes if shape.through => "every one on the line",
        Drawn::Strokes if shape.mean => "column means",
        Drawn::Strokes => "column medians",
    }
}

/// The first and last x drawn.
pub(super) fn x_ends(series: &[Series]) -> (f64, f64) {
    series.iter().flat_map(|s| s.drawn()).fold((f64::INFINITY, f64::NEG_INFINITY), |ends, p| {
        (ends.0.min(p.0), ends.1.max(p.0))
    })
}

/// Name to the series the points the marks and the sentence speak of: a series'
/// highest, lowest and last, so that none is lost in its column's level.
pub(super) fn keep_named(
    series: &mut [Series],
    marks: &[f64],
    sentence: &[String],
    value: &dyn Fn(f64) -> String,
    at: &dyn Fn(f64) -> String,
) {
    // A sentence writes its minus signs long.
    let said = sentence.join(" ").replace('−', "-");
    for one in series {
        let points: Vec<(f64, f64)> = one.drawn().collect();
        let Some(&last) = points.last() else {
            continue;
        };
        let high = points.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a });
        let low = points.iter().copied().reduce(|a, b| if b.1 < a.1 { b } else { a });
        let marked = |p: &(f64, f64)| marks.contains(&p.0);
        let extremes = [high, low].into_iter().flatten();
        // The sentence gives a high or a low with when it was.
        let told = |p: &(f64, f64)| said.contains(&value(p.1)) && said.contains(&at(p.0));
        // Marked points first: one column shows one of two.
        one.keep = extremes.clone().filter(marked).collect();
        one.keep.extend(Some(last).filter(marked));
        // A noisy series is not bent to a value the sentence only tells of.
        let noisy = one.noisy;
        one.keep.extend(extremes.filter(|p| !noisy && !marked(p) && told(p)));
    }
}

/// The columns a line has to place points in: two to a cell for braille, one
/// for ribbons and strokes.
pub(super) fn line_columns(opts: &Options, drawn: Drawn, cells: usize) -> usize {
    cells * if fine(opts) || drawn == Drawn::Line { 2 } else { 1 }
}

/// A goal with a date, or the line y = x, in no style asked for: the way there
/// is drawn beside the series, which a body would hide.
fn to_a_date(opts: &Options) -> bool {
    (opts.diagonal || !opts.bands.is_empty() || opts.level.is_some() && opts.due.is_some()) && opts.style == Style::Auto
}

/// Whether the axis of a lone series starts at zero although no value is near
/// it: when its values still use a good part of the plot. The series is then an
/// area whose height is its amount.
///
/// Of more values than the plot has columns no area is drawn, and a line has
/// no need of zero: its axis starts there only where the values come near.
fn from_zero(opts: &Options, lo: f64, hi: f64, values: usize) -> bool {
    // A line starts near its values, or at a zero that is all but one of them.
    if joined(opts) && !opts.cumulative && opts.level.is_none() {
        return !opts.log && lo > 0.0 && lo <= ZERO_NEAR * (hi - lo);
    }
    let asked = opts.style == Style::Stroke || to_a_date(opts) && !opts.cumulative;
    let line = values > opts.width && opts.style == Style::Auto && opts.level.is_none() && !opts.cumulative;
    let share = if line { LINE_ZERO_SHARE } else { ZERO_SHARE };
    !opts.log && !asked && lo > 0.0 && hi - lo >= share * hi
}

/// The least part of an axis from zero that the values must use: those of an
/// area, and those of a line through many values.
const ZERO_SHARE: f64 = 0.4;
const LINE_ZERO_SHARE: f64 = 0.6;
/// A lowest value this near zero, in parts of the range, has zero in view.
const ZERO_NEAR: f64 = 0.15;

/// A y scale for lines: ticks chosen as for the dot marks, values placed on
/// those or else on eighths of a row.
pub(super) fn line_scale(opts: &Options, lo: f64, hi: f64, rows: usize) -> YScale {
    let y = if opts.log {
        y_log(lo, hi, rows, opts.marks)
    } else {
        y_linear(lo, hi, rows, false)
    };
    y.with_marks(if fine(opts) {
        Resolution::Braille
    } else {
        Resolution::Eighth
    })
}

/// Each series' `name value` when all of them fit in `room` cells. Otherwise
/// every label is the name alone, and a name too long is cut short, though
/// never below three letters. With `samples`, a label starts with a cell of
/// its series' stroke. Of several series all labels carry a value or none
/// does: none where `bare`.
fn target_label(target: f64, unit: Option<Unit>, word: Option<&str>) -> String {
    let value = value_text(target, unit);
    match word.filter(|_| unit.is_none()) {
        Some(word) => format!("{value} {word}"),
        None => value,
    }
}

/// The points of each series on each side of y = x, of as many as fit.
fn sides_said(sides: &[(String, reference::Sides)]) -> Option<String> {
    if let [(_, one)] = sides {
        return Some(one.said("point", "y = x"));
    }
    let said = |n: usize| {
        let each = sides[..n].iter().map(|(name, s)| format!("{name} {} and {}", s.above, s.below));
        format!("points above and below y = x: {}", each.collect::<Vec<_>>().join(", "))
    };
    (1..=sides.len()).rev().map(said).find(|s| str_width(s) <= super::HEADLINE)
}

/// A projection is no more exact than three figures.
fn projected(v: f64) -> f64 {
    let size = 10f64.powf(v.abs().max(1.0).log10().floor() - 2.0).max(0.01);
    (v / size).round() * size
}

/// The row that holds a height in rows: on a boundary, the one above.
fn rule_row(height: f64, scale: &YScale) -> usize {
    ((height - 1e-9).ceil() - 1.0).clamp(0.0, (scale.rows() - 1) as f64) as usize
}

/// The rule of `--target` across the plot and its value beside it. `height` is
/// where the plot's marks put the value, in rows from the plot's top row: the
/// rule takes the row that position lies in, on a boundary the one above. It
/// runs through every cell but those of a data line, the body of an area
/// included.
pub(super) fn draw_target(
    canvas: &mut Canvas,
    height: f64,
    label: &str,
    scale: &YScale,
    (left, top, cells): (usize, usize, usize),
) {
    let row = top + rule_row(height, scale);
    for column in left..left + cells {
        let cell = canvas.get(column, row);
        // The eighths of the cell an area fills.
        let filled = ('\u{2581}'..='\u{2588}').position(|c| c == cell.ch);
        // The faint dots of single values are behind the rule.
        let behind = cell.series.is_none() && ('\u{2801}'..='\u{28ff}').contains(&cell.ch);
        match cell.role {
            Role::Empty | Role::Rule | Role::ZeroRule => {
                canvas.put(column, row, '╌', Role::MarkLine, None);
            }
            Role::Mark if filled.is_some() || behind => canvas.put(column, row, '╌', Role::MarkLine, None),
            Role::Paint { fg, bg } if matches!(cell.ch, ' ' | '─') || filled.is_some() || behind => {
                // Dark dashes where the area fills half the cell or more.
                let role = match filled {
                    Some(eighths) if eighths >= 3 && fg != Tone::Panel => Role::Paint { fg: Tone::Ground, bg: fg },
                    _ => Role::Paint { fg: Tone::Text, bg },
                };
                let series = cell.series;
                canvas.put(column, row, '╌', role, series);
            }
            _ => {}
        }
    }
    let at = left + cells + 2;
    // Beside the rule, else a row off it where an end label stands.
    let free = |canvas: &Canvas, r: usize| (at..at + str_width(label)).all(|c| c < canvas.width && canvas.get(c, r).role == Role::Empty);
    let rows = [Some(row), row.checked_sub(1), Some(row + 1)];
    let rows = rows.into_iter().flatten().filter(|&r| r >= top && r < top + scale.rows());
    if let Some(r) = rows.into_iter().find(|&r| free(canvas, r)) {
        canvas.text(at, r, label, Role::MarkLabel, None);
    }
}

fn plain_mark(x: f64, label: String) -> annotate::Mark {
    annotate::Mark {
        x,
        label,
        short: None,
        named: false,
        top: false,
        point: None,
        step: false,
        levels: None,
        edge: false,
    }
}

/// The names of a column whose text is told on the chart, without case, spaces
/// and underscores.
const NOTE_COLUMNS: [&str; 9] =
    ["note", "notes", "comment", "comments", "event", "events", "remark", "annotation", "whathappened"];
/// The most series that each keep a hue of their own.
const OWN_HUES: usize = 6;

/// Whether the lines beside the one that stands out keep hues of their own. On
/// a light card there are no hues that are quieter than another and can be read:
/// they are told from a leader, which is near black, and from no other hue.
fn own_hues(data: &Data, opts: &Options, leader: bool) -> bool {
    data.total_series <= OWN_HUES && (leader || !opts.theme.light())
}

/// Whether the x of `data` is a time, as the rows behind a line of means are.
fn marks_rows(data: &Data) -> bool {
    matches!(data.axis, Axis::Time { .. })
}

/// The last days that are said by themselves where they differ from the level
/// since a mark by more than this part of the step there.
const LATELY_DAYS: f64 = 14.0;
const LATELY: f64 = 0.25;

/// What the rows behind a line of means say: the level before and since what
/// was marked, else how the first period and the last compare; with a target,
/// the share of rows past it.
fn rows_said(data: &Data, marks: &[annotate::Mark], unit: Option<Unit>, opts: &Options) -> String {
    let (Some(rows), Axis::Time { .. }) = (&opts.rows, &data.axis) else {
        return String::new();
    };
    let held = &rows.held;
    let values: Vec<f64> = held.iter().map(|p| p.1).collect();
    let mean = |part: &[f64]| part.iter().map(|v| v / part.len() as f64).sum::<f64>();
    let percent = unit == Some(Unit::Percent);
    let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
    let value = |v: f64| value_text(v, unit);
    let shown = |v: f64| smooth::tenth(v, &value);
    let range = (held[0].0, held[held.len() - 1].0);
    let day = |x: f64| smooth::day_of(&data.axis, range, x);
    // A unit says what is measured: else the column does.
    let name = match word.is_empty() && unit.is_none() {
        true => format!("{} ", spoken_names(data, opts)[0]),
        false => String::new(),
    };
    let mark = marks
        .iter()
        .find(|m| m.named && m.levels.is_none())
        .map(|m| (m, held.partition_point(|p| p.0 < m.x)))
        .filter(|&(_, cut)| cut > 0 && cut < held.len());
    let mut said = match mark {
        Some((m, cut)) => {
            let (before, after) = (mean(&values[..cut]), mean(&values[cut..]));
            let x = day(m.x);
            let what = match m.label.as_str() {
                label if label.is_empty() || label == x => x,
                label if label.starts_with(char::is_lowercase) => format!("the {label} ({x})"),
                label => format!("{label} ({x})"),
            };
            let way = if after > before { "higher" } else { "lower" };
            let apart = match () {
                _ if percent => format!("{} points {way}", shown((after - before).abs()).trim_end_matches('%')),
                _ if before > 0.0 && after >= 0.0 => {
                    format!("{} {way}", super::words::percent((after - before).abs() / before * 100.0))
                }
                _ => way.to_string(),
            };
            let judged = opts.better.map_or("", |b| {
                if (after > before) == (b == Better::Higher) { ": better" } else { ": worse" }
            });
            let mut said = format!(
                "{name}averaged {}{word} before {what} and {} since, {apart}{judged}",
                shown(before),
                shown(after)
            );
            if !smooth::apart(&values[..cut], &values[cut..]) {
                let led = if name.is_empty() { String::new() } else { format!("{}: ", name.trim_end()) };
                said = format!("{led}no clear change at {what}: averaged {}{word} before, {} since", shown(before), shown(after));
            }
            let from = range.1 - LATELY_DAYS * DAY_MS as f64;
            let lately = held.partition_point(|p| p.0 <= from);
            if lately > cut {
                let now = mean(&values[lately..]);
                if (now - after).abs() > (after - before).abs() * LATELY {
                    said += &format!("; {}{word} in the last two weeks", shown(now));
                }
            }
            said
        }
        None => {
            let words = smooth::Words {
                name: name.trim_end().to_string(),
                value: &value,
                x: &day,
                unit: word.clone(),
                percent,
                better: opts.better.map(|b| b == Better::Higher),
                counted: data.x_name.clone(),
                means: opts.as_asked,
            };
            smooth::trend(&data.axis, held, None, &words)
        }
    };
    if let Some(target) = opts.level {
        let cut = mark.map(|m| m.1);
        // The side that is past it: the worse one, else where it began.
        let over = match opts.better {
            Some(better) => better == Better::Lower,
            None => mean(&values[..cut.unwrap_or(values.len())]) > target,
        };
        let share = |part: &[f64]| {
            let past = part.iter().filter(|&&v| if over { v > target } else { v < target }).count();
            super::words::percent(past as f64 / part.len() as f64 * 100.0)
        };
        let side = if over { "over" } else { "under" };
        said += &match cut {
            Some(cut) => format!(
                "; {} of readings were {side} {}{word} before, {} since",
                share(&values[..cut]),
                value(target),
                share(&values[cut..])
            ),
            None => format!("; {} of readings were {side} {}{word}", share(&values), value(target)),
        };
    }
    said
}

/// The part under both neighbours that makes a value a deep low, and the
/// longest series that is told by one.
const DEEP: f64 = 0.3;
const SHORT_ENOUGH: usize = 30;

/// The place of the one value of a short series that lies far under both of its
/// neighbours.
fn deep_low(points: &[(f64, f64)]) -> Option<usize> {
    if points.len() >= SHORT_ENOUGH {
        return None;
    }
    let under = |i: usize, k: usize| points[k].1 > 0.0 && points[i].1 <= points[k].1 * (1.0 - DEEP);
    let mut found = (1..points.len().saturating_sub(1)).filter(|&i| under(i, i - 1) && under(i, i + 1));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The times a note comes before it is a tag.
const TAGGED: usize = 3;
/// How near the level before a low a series has to end for the low to be its
/// story, as a part of that level.
const BACK_NEAR: f64 = 0.25;
/// The most of its rows such a column fills, the least length of its middle
/// note, the most notes drawn and the longest one.
const NOTE_SHARE: usize = 5;
const NOTE_LEAST: usize = 6;
const NOTES: usize = 3;
const NOTE_WIDTH: usize = 32;

/// A mark for each note of a column of notes: [`NOTES`] at most, those nearest
/// a change already marked, else the first. What the note under the plot says
/// of the column, when any was added.
fn add_notes(marks: &mut Vec<annotate::Mark>, table: &Table, spec: &LineSpec, data: &Data) -> Option<String> {
    if matches!(data.axis, Axis::Text(_)) {
        return None;
    }
    let rows = table.row_count;
    let note = |c: &Column, r: usize| match &c.values[r] {
        Value::Text(s) if !s.trim().is_empty() => Some(s.trim().replace(char::is_control, " ")),
        _ => None,
    };
    let column = table.columns.iter().enumerate().find(|&(i, c)| {
        let name: String =
            c.name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
        if i == spec.x || Some(i) == spec.by || !NOTE_COLUMNS.contains(&name.as_str()) {
            return false;
        }
        let mut lengths: Vec<usize> =
            (0..rows).filter_map(|r| Some(note(c, r)?.chars().count())).collect();
        lengths.sort_unstable();
        lengths.get(lengths.len() / 2).is_some_and(|&l| l >= NOTE_LEAST)
            && lengths.len() * NOTE_SHARE <= rows
    });
    let (_, column) = column?;
    let xs = x_values(&table.columns[spec.x]);
    let (from, to) = data.ends();
    let mut found: Vec<(f64, String)> = (0..rows)
        .filter_map(|r| Some((xs[r]?, note(column, r)?)))
        .filter(|&(x, _)| x >= from && x <= to)
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Several series have one row each at an x: a note is told once.
    found.dedup();
    // A value that comes again and again is a tag of its rows and no event.
    let mut often: HashMap<String, usize> = HashMap::new();
    for row in 0..rows {
        if let Some(text) = note(column, row) {
            *often.entry(text).or_default() += 1;
        }
    }
    if spec.by.is_none() {
        found.retain(|f| often[&f.1] < TAGGED);
    }
    if found.is_empty() {
        return None;
    }
    let anchors: Vec<f64> = marks.iter().map(|m| m.x).collect();
    let off = |x: f64| anchors.iter().map(|a| (a - x).abs()).fold(f64::INFINITY, f64::min);
    let left = found.len().saturating_sub(NOTES);
    found.sort_by(|a, b| off(a.0).total_cmp(&off(b.0)).then(a.0.total_cmp(&b.0)));
    found.truncate(NOTES);
    for (x, text) in found {
        let text = truncate(&text, NOTE_WIDTH);
        match marks.iter_mut().find(|m| m.x == x) {
            Some(mark) if mark.label.contains(&text) => {}
            Some(mark) => {
                mark.short = Some(mark.label.clone());
                mark.label = format!("{} · {text}", mark.label);
            }
            None => marks.push(plain_mark(x, text)),
        }
    }
    let name = column.name.replace(char::is_control, " ");
    Some(match left {
        0 => format!("marks: the {name} column"),
        k => format!("{k} more in the {name} column"),
    })
}

/// The y range of a line of means: the means, widened to hold the middle 80%
/// of the single values and any value that was asked to be marked.
fn means_fit(line: &Series, single: &[(f64, f64)], marks: &[annotate::Mark]) -> Option<(f64, f64)> {
    let mut sorted: Vec<f64> = single.iter().map(|p| p.1).collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len().checked_sub(1)?;
    let (mut lo, mut hi) = (sorted[n / 10], sorted[n - n / 10]);
    let asked = marks.iter().filter(|m| m.named && m.levels.is_none());
    let asked = asked.filter_map(|m| single.iter().find(|p| p.0 == m.x)).map(|p| p.1);
    for v in line.drawn().map(|p| p.1).chain(asked) {
        (lo, hi) = (lo.min(v), hi.max(v));
    }
    // Every reading is on the axis where that costs the line little: no more
    // than a third of its span; those further out are counted in the note.
    // The nearest first, while the whole stretch stays within that.
    let spare = (hi - lo) / 3.0;
    let (from, to) = (lo, hi);
    let off = |v: f64| (from - v).max(v - to);
    let mut out: Vec<f64> = sorted.iter().copied().filter(|&v| off(v) > 0.0).collect();
    out.sort_by(|a, b| off(*a).total_cmp(&off(*b)));
    for v in out {
        if (hi.max(v) - lo.min(v)) - (to - from) <= spare {
            (lo, hi) = (lo.min(v), hi.max(v));
        }
    }
    Some((lo, hi))
}

/// `23 single days lie outside the axis (lowest 4.95, highest 8.92)`, or
/// `above`/`below` when all off-axis points lie on one side.
fn outside(data: &Data, lo: f64, hi: f64, unit: Option<Unit>) -> Option<String> {
    data.fit?;
    let below: Vec<f64> = data.faint.iter().map(|p| p.1).filter(|&v| v < lo).collect();
    let above: Vec<f64> = data.faint.iter().map(|p| p.1).filter(|&v| v > hi).collect();
    let total = below.len() + above.len();
    if total == 0 {
        return None;
    }
    let least = below.iter().copied().reduce(f64::min);
    let most = above.iter().copied().reduce(f64::max);
    let value = |v: f64| value_text((v * 100.0).round() / 100.0, unit);
    let sing = data.single.strip_suffix('s').unwrap_or(data.single);
    let plur = data.single;
    let count = group_thousands(&total.to_string());
    Some(match (below.is_empty(), above.is_empty()) {
        (true, false) if above.len() == 1 => {
            format!("1 single {sing} lies above the axis ({})", value(above[0]))
        }
        (true, false) => format!(
            "{count} single {plur} lie above the axis (up to {})",
            value(most?)
        ),
        (false, true) if below.len() == 1 => {
            format!("1 single {sing} lies below the axis ({})", value(below[0]))
        }
        (false, true) => format!(
            "{count} single {plur} lie below the axis (down to {})",
            value(least?)
        ),
        _ => format!(
            "{count} single {plur} lie outside the axis (lowest {}, highest {})",
            value(least?),
            value(most?)
        ),
    })
}

/// The single values behind a line of means: a braille dot each, in the cells
/// that neither the line nor a mark has.
fn draw_faint(
    canvas: &mut Canvas,
    values: &[(f64, f64)],
    layout: &Layout,
    top: usize,
    height: &dyn Fn(f64) -> f64,
) {
    const BITS: [[u32; 4]; 2] = [[0x1, 0x2, 0x4, 0x40], [0x8, 0x10, 0x20, 0x80]];
    let mut cells: std::collections::BTreeMap<(usize, usize), u32> = Default::default();
    for &(x, v) in values {
        if v < layout.y.lo || v > layout.y.hi {
            continue;
        }
        let across = layout.x.pos(x).max(0.0) as usize;
        let down = (height(v).max(0.0) * 4.0) as usize;
        let (column, row) = ((across / 2).min(layout.x.cells - 1), (down / 4).min(layout.y.rows() - 1));
        *cells.entry((column, row)).or_default() |= BITS[across % 2][down % 4];
    }
    for ((column, row), bits) in cells {
        let (at, row) = (layout.left + column, top + row);
        let Some(ch) = char::from_u32(0x2800 + bits) else {
            continue;
        };
        let cell = canvas.get(at, row);
        match cell.role {
            Role::Empty | Role::Rule | Role::ZeroRule => canvas.put(at, row, ch, Role::Mark, None),
            Role::Paint { bg, .. } if cell.series.is_none() && matches!(cell.ch, ' ' | '─') => {
                canvas.put(at, row, ch, Role::Paint { fg: Tone::Faint(0), bg }, None);
            }
            _ => {}
        }
    }
}

fn label_text(
    data: &Data,
    unit: Option<Unit>,
    room: usize,
    samples: Option<fn(usize) -> char>,
    bare: bool,
    names: &[String],
) -> Vec<String> {
    let room = room.saturating_sub(if samples.is_some() { 2 } else { 0 });
    let parts: Vec<Option<(String, String)>> = data
        .series
        .iter()
        .zip(names)
        .enumerate()
        .map(|(i, (s, said))| {
            let (_, last) = s.drawn().last()?;
            let last = data.ends_at.as_ref().map_or(last, |ends| ends[i]);
            let last = data.forecast.map_or(last, |pace| projected(pace.target));
            let mut value = value_text(last, unit);
            if let Some(period) = &data.ended {
                value = format!("{value} {period}");
            }
            // The last value of a noisy series is one of many, and its line
            // may not end on it.
            // Where the x axis runs on past the data, the right edge is not where
            // the line ends.
            if bare || !data.ahead.is_empty() || s.noisy && data.series.len() == 1 {
                value.clear();
            }
            Some((said.clone(), value))
        })
        .collect();
    let all_fit = parts
        .iter()
        .flatten()
        .all(|(name, value)| !value.is_empty() && str_width(name) + 1 + str_width(value) <= room);
    parts
        .into_iter()
        .map(|part| match part {
            None => String::new(),
            Some((_, value)) if data.total_series == 1 => value,
            Some((name, value)) if all_fit => format!("{name} {value}"),
            Some((name, _)) => truncate(&name, room.max(4)),
        })
        .enumerate()
        .map(|(i, label)| {
            match samples.filter(|_| !label.is_empty()) {
                Some(sample) => format!("{} {label}", sample(i)),
                None => label,
            }
        })
        .collect()
}

fn layout(
    data: &Data,
    opts: &Options,
    unit: Option<Unit>,
    rows: usize,
    race: Option<&race::Race>,
    changes: Option<(&indexed::Indexed, Option<Unit>)>,
) -> Layout {
    let ys = || data.series.iter().flat_map(|s| s.drawn()).chain(data.faint.iter().copied());
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for (x, y) in ys() {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    for (_, interval) in opts.bands.iter().flat_map(|b| &b.points) {
        // On a log axis an end at zero or below is cut at the edge.
        let low = Some(interval.low()).filter(|&v| !opts.log || v > 0.0);
        (y0, y1) = (y0.min(low.unwrap_or(y0)), y1.max(interval.high()));
    }
    if let Some(means) = &data.means {
        (x0, x1) = means.ends;
    }
    if let Some(fit) = data.fit {
        (y0, y1) = fit;
    }
    // The date asked about is on the chart, though the goal is reached before.
    if let Some(due) = opts.due.filter(|_| !data.ahead.is_empty()) {
        x1 = x1.max(due);
    }
    // The pace to a goal runs to the end of its year, and a continuation to
    // where it lands.
    for pace in data.pace.iter().chain(&data.ahead) {
        (x0, x1) = (x0.min(pace.from), x1.max(pace.to));
    }
    if let Some(pace) = data.forecast {
        (y0, y1) = (y0.min(pace.target), y1.max(pace.target));
    }
    if let Some(target) = opts.level.filter(|&t| !opts.log || t > 0.0) {
        (y0, y1) = (y0.min(target), y1.max(target));
    }
    if data.series.len() == 1 && !fine(opts) && from_zero(opts, y0, y1, data.series[0].drawn().count()) {
        y0 = 0.0;
    }
    if let Some((low, high)) = opts.panel.and_then(|p| p.y) {
        (y0, y1) = (y0.min(low), y1.max(high));
    }
    let mut y = line_scale(opts, y0, y1, rows);
    let ratio = changes.is_some_and(|(indexed, _)| by_ratio(indexed));
    if ratio {
        y = y_ratio(y0, y1, rows, y.marks);
    } else if opts.height.is_some() && !opts.log {
        let wide = line_scale(opts, y0, y1, default_rows(opts.width));
        y = y_fitted(y, &wide, (y0, y1), rows);
    }
    // No value lies more than 100% below the one it is measured from.
    if opts.index && !ratio && y.lo < -100.0 {
        let row = (y.hi - y.lo) / y.body_rows as f64;
        let body = ((y.hi - y0) / row).ceil() as usize;
        if body >= 1 && body < y.body_rows {
            y.lo = y.hi - body as f64 * row;
            y.body_rows = body;
            y.ticks.retain(|t| t.value >= -100.0 && t.row <= body);
        }
    }
    // A target is a tick of its own: its row comes with the marks, and is
    // set when they are known.
    if let Some(target) = opts.level.filter(|&t| y.power.is_none() && (!opts.log || t > 0.0)) {
        if !y.ticks.iter().any(|t| t.value == target) {
            // With the decimals of the ticks beside it, where it has fewer.
            let places = |label: &str| label.split_once('.').map_or(0, |(_, d)| d.len());
            let beside = y.ticks.iter().map(|t| places(&t.label)).max().unwrap_or(0);
            let mut label = crate::num::full_grouped(target);
            let widest = y.ticks.iter().map(|t| str_width(&t.label)).max().unwrap_or(0);
            if str_width(&label) > widest + 2 {
                // As short as the value beside the rule.
                label = value_text(target, None);
            } else if places(&label) == 0
                && beside > 0
                && target.fract() == 0.0
                // `12,000` beside `10.0k`: the decimals are of thousands.
                && !y.ticks.iter().any(|t| t.label.ends_with(['k', 'M', 'B', 'T']))
            {
                label = format!("{label}.{}", "0".repeat(beside));
            }
            y.ticks.push(YTick { value: target, row: y.nearest_row(target), label });
        }
    }
    // Its ticks are written with their sign already.
    if let Some(u) = unit.filter(|_| !ratio) {
        y.apply_unit(u);
    }
    // Panels share their columns and their x.
    let shared = opts.panel.filter(|p| p.left > 0);
    let left = shared.map_or_else(|| y_gutter(&y), |p| p.left);
    if let Some(p) = shared {
        (x0, x1) = p.x;
    }
    // Text x has a label on every point, so leave room for the last one.
    let tail = match &data.axis {
        Axis::Text(names) => names
            .last()
            .map_or(0, |n| str_width(n).min(ORDINAL_CELLS).min(opts.width / 4)),
        _ => 0,
    };
    // Labels and their two-cell gap may take 40% of the width.
    let samples = sample_of(opts, data.series.len());
    let room = (opts.width * 2 / 5).saturating_sub(2);
    let fitted = |bare: bool| {
        let names = said_names(data, opts);
        let mut labels = label_text(data, unit, room, samples, bare || opts.pooled, &names);
        if let Some((indexed, real)) = changes {
            // A change label may take up to 45% of the width.
            let wide = room.max(opts.width * 45 / 100);
            labels = change_labels(indexed, real, wide, samples, &names);
        }
        // The one in front has its total, the others their distance to it.
        if let (Some(race), Some(label)) = (race, labels.first_mut()) {
            let zero = value_text(0.0, unit);
            if let Some(name) = label.strip_suffix(&zero) {
                *label = format!("{name}{}", value_text(race.first.1, unit));
            }
        }
        let goal = opts.level.map(|t| str_width(&target_label(t, unit, unit_name(opts))));
        let gutter = labels.iter().map(|l| str_width(l)).chain(goal).max().unwrap_or(0) + 2;
        let cells = opts.width.saturating_sub(left + gutter.max(tail));
        let cells = cells.max(8.min(opts.width.saturating_sub(left)));
        // Without end labels the two cells kept for them are the plot's to take.
        let taken = if gutter > 2 { gutter } else { 0 };
        let room = opts.width.saturating_sub(left + taken.max(tail));
        let cells = match race {
            None => even_cells(data, opts, &y, (x0, x1), cells, room).unwrap_or(cells),
            Some(_) => cells,
        };
        let cells = shared.map_or(cells, |p| p.cells);
        (XScale { min: x0, max: x1, cells: cells.max(1) }, labels)
    };
    let (x, labels) = fitted(false);
    Layout {
        x,
        y,
        left,
        labels,
    }
}

/// The points each column of a plot `cells` wide holds, where every column but
/// the last holds as many and the last no more: of a lone series with a value
/// at every x.
fn per_column(data: &Data, x: &XScale) -> Option<usize> {
    let [one] = data.series.as_slice() else {
        return None;
    };
    let mut columns = vec![0usize; x.cells];
    for &(vx, vy) in &one.points {
        vy?;
        // The column the marks are drawn in: `trace`'s.
        columns[((x.pos(vx) / 2.0).max(0.0) as usize).min(x.cells - 1)] += 1;
    }
    let (&last, full) = columns.split_last()?;
    let k = *full.first().unwrap_or(&last);
    (full.iter().all(|&c| c == k) && (1..=k).contains(&last)).then_some(k)
}

/// Whether the x of a series go up by one same step, counted as the axis does:
/// in months or days where every time is one.
fn evenly_spaced(axis: &Axis, points: &[(f64, Option<f64>)]) -> bool {
    let place = |x: f64| step_index(axis, x).map_or(x, |i| i as f64);
    let mut steps = points.windows(2).map(|w| place(w[1].0) - place(w[0].0));
    let Some(first) = steps.next() else {
        return false;
    };
    first > 0.0 && steps.all(|s| (s - first).abs() <= first * 1e-9)
}

/// The least part of its width a plot keeps when it narrows to columns of
/// equal counts. Less than this and the chart stands small in an empty card;
/// the note then says that columns hold means, which stays true.
const NARROWED: f64 = 0.85;

/// The width of a plot of columns that hold the same number of points, where a
/// lone series has more points than the `cells` the plot would take: one column
/// a point when there is `room` for that, else `k` points a column when that
/// keeps [`NARROWED`] of the width or more, for strokes and for an area that
/// was asked for: unasked, no column of an area holds a mean. `None` leaves the
/// plot as it is, as where the x scale would not give every column its `k`.
fn even_cells(
    data: &Data,
    opts: &Options,
    y: &YScale,
    (min, max): (f64, f64),
    cells: usize,
    room: usize,
) -> Option<usize> {
    let [one] = data.series.as_slice() else {
        return None;
    };
    let n = one.points.len();
    let drawn = drawn_as(opts, 1, y);
    let auto = opts.style == Style::Auto;
    // Unasked, strokes in colour are a line of dots.
    let line = drawn == Drawn::Strokes && auto && opts.surface == Surface::Colour;
    let marks = matches!(drawn, Drawn::Area | Drawn::Strokes) && !line;
    if !marks || cells == 0 || n <= cells || !evenly_spaced(&data.axis, &one.points) {
        return None;
    }
    let k = if n <= room { 1 } else { n.div_ceil(cells) };
    if k > 1 && auto && drawn == Drawn::Area {
        return None;
    }
    let wide = n.div_ceil(k);
    let x = XScale { min, max, cells: wide };
    (wide as f64 >= NARROWED * cells as f64 && per_column(data, &x) == Some(k)).then_some(wide)
}

pub(super) fn x_ticks(data: &Data, x: &XScale, limit: usize) -> Vec<XTick> {
    match &data.axis {
        Axis::Time { zone, grain, .. } => time_ticks(x, *grain, zone, limit),
        Axis::Number => number_ticks(x, limit),
        Axis::Text(labels) => ordinal_ticks(labels, x, limit),
    }
}

/// What one series covers, a flag for each unit of the plot: ribbon slices,
/// stroke cells, or cells with dots.
fn covered(series: &Series, layout: &Layout, opts: &Options, drawn: Drawn) -> Vec<bool> {
    let (x, y) = (&layout.x, &layout.y);
    if fine(opts) || drawn == Drawn::Line {
        let dots = if fine(opts) {
            let mut dots = Pixels::new(x.cells, y.rows());
            draw_series(&mut dots, series, x, y, 0);
            dots
        } else {
            trace::line_dots(series, x, y, 0)
        };
        return (0..y.rows())
            .flat_map(|cy| (0..x.cells).map(move |cx| (cx, cy)))
            .map(|(cx, cy)| !dots.is_blank(cx, cy))
            .collect();
    }
    let mut covered = Vec::new();
    // Only several series are compared, so never an area.
    if drawn_as(opts, 2, y) == Drawn::Blocks {
        let floor = trace::slices(y);
        covered.resize(x.cells * floor, false);
        for (column, part) in trace::trace(series, x, y).iter().enumerate() {
            if let Some(part) = part {
                let (from, to) = trace::block_span(part, floor);
                covered[column * floor + from..column * floor + to].fill(true);
            }
        }
    } else {
        for row in trace::stroke_cells(std::slice::from_ref(series), x, y, false, false) {
            covered.extend(row.iter().map(Option::is_some));
        }
    }
    covered
}

/// The series, of those `among`, that are hidden under each other: the pair
/// where the largest part of what one of them covers is covered by the other
/// too, when that is at least a half, and every one that runs over others for
/// half its length or more. The pair comes first.
fn hidden(inked: &[Vec<bool>], among: &[usize]) -> (Option<[usize; 2]>, Vec<usize>) {
    let sizes: Vec<usize> = inked
        .iter()
        .map(|u| u.iter().filter(|&&on| on).count())
        .collect();
    // (shared, the smaller of the two, first, second)
    let mut worst: Option<(usize, usize, usize, usize)> = None;
    for (k, &i) in among.iter().enumerate() {
        for &j in &among[k + 1..] {
            let pairs = inked[i].iter().zip(&inked[j]);
            let shared = pairs.filter(|(a, b)| **a && **b).count();
            let least = sizes[i].min(sizes[j]);
            if shared > 0
                && shared * 2 >= least
                && worst.is_none_or(|w| shared * w.1 > w.0 * least)
            {
                worst = Some((shared, least, i, j));
            }
        }
    }
    // A line that runs over others for half its length or more, whichever
    // they are: it may be behind three in turn and seen nowhere.
    let over = |i: usize| {
        let others = |c: usize| among.iter().any(|&j| j != i && inked[j][c]);
        (0..inked[i].len()).filter(|&c| inked[i][c] && others(c)).count()
    };
    let mut lost: Vec<usize> = among
        .iter()
        .copied()
        .filter(|&i| sizes[i] > 0 && over(i) * 2 >= sizes[i])
        .collect();
    let pair = worst.map(|w| [w.2, w.3]);
    lost.extend(pair.into_iter().flatten());
    lost.sort_unstable();
    lost.dedup();
    (pair, lost)
}

/// The note on lines hidden under each other, and the series to keep its hue
/// while all the others are drawn in one quiet tone: the `event`'s, where the
/// others are two or more and, in colour, each of them is among the lines too
/// close to tell apart, with the event's line and without it.
fn overlap_note(
    data: &Data,
    layout: &Layout,
    opts: &Options,
    event: Option<usize>,
) -> (Option<String>, Option<usize>) {
    // On a short plot lines share cells because of its size, and a chart that
    // already leaves series out has a note about crowding.
    let cut = data.series.len() < data.total_series;
    if cut || data.series.len() < 2 || layout.y.body_rows < OVERLAP_ROWS {
        return (None, None);
    }
    let drawn = mark_of(opts, &data.series, &layout.x, &layout.y);
    let inked: Vec<Vec<bool>> = data
        .series
        .iter()
        .take(OVERLAP_SERIES)
        .map(|series| covered(series, layout, opts, drawn))
        .collect();
    let every: Vec<usize> = (0..inked.len()).collect();
    let (pair, lost) = hidden(&inked, &every);
    let said = said_names(data, opts);
    let name = |k: usize| truncate(&said[k], 24);
    let colour = opts.surface == Surface::Colour;
    let turns = colour
        && drawn == Drawn::Strokes
        && trace::fine_strokes(&data.series, &layout.x, &layout.y, colour);
    let how = match (turns, lost.len() > 2) {
        (true, _) => "their colours take turns where they meet",
        (false, false) => "the one in front hides the other",
        (false, true) => "the one in front hides the rest",
    };
    // Lines of dots hide nothing: a cell two of them pass through has the
    // dots of both and one colour.
    let close = "too close to tell apart in places";
    let line = drawn == Drawn::Line;
    // Names in a row, the first few by name and the rest counted.
    let listed = |which: &[usize]| {
        let mut names: Vec<String> = which.iter().take(NAMED_LEFT).map(|&k| name(k)).collect();
        if which.len() > NAMED_LEFT {
            names.push(format!("{} more", which.len() - NAMED_LEFT));
        }
        let (last, rest) = names.split_last()?;
        Some(format!("{} and {last}", rest.join(", ")))
    };
    let quiet = event.filter(|&s| {
        // A hue that is itself a grey near the quiet one would not stand out.
        let (hue, grey) = (opts.theme.series(s), opts.theme.tone(Tone::Quiet));
        let stands = hue < 232 || hue.abs_diff(grey) >= 6;
        let others: Vec<usize> = every.iter().copied().filter(|&i| i != s).collect();
        let among = hidden(&inked, &others).1;
        line && stands
            && others.len() >= 2
            && inked.len() == data.series.len()
            && others.iter().all(|i| lost.contains(i) && among.contains(i))
    });
    if let Some(s) = quiet {
        let others: Vec<usize> = every.iter().copied().filter(|&i| i != s).collect();
        let note = listed(&others)
            .map(|names| match own_hues(data, opts, false) {
                true => format!("{names} are drawn fainter: they lie too close to tell apart"),
                false => format!("{names} are in one tone: they lie too close to tell apart"),
            });
        return (note, quiet);
    }
    let note = match (pair, lost.as_slice()) {
        (_, []) => None,
        (Some([i, j]), [_, _]) if line => Some(format!("{} and {} lie {close}", name(i), name(j))),
        (Some([i, j]), [_, _]) => Some(format!("{} and {} overlap, {how}", name(i), name(j))),
        (_, [one]) if line => Some(format!("{} lies {close}, by other lines", name(*one))),
        (_, [one]) => Some(format!("{} runs over other lines, {how}", name(*one))),
        (_, many) => listed(many).map(|names| {
            if line {
                format!("{names} lie {close}")
            } else {
                format!("{names} run over other lines, {how}")
            }
        }),
    };
    (note, None)
}

/// The series with the smallest median, that median and the largest value of
/// all, when every value drawn is above zero.
fn extremes(data: &Data) -> Option<(usize, f64, f64)> {
    let (mut top, mut least) = (0.0f64, None::<(usize, f64)>);
    for (index, series) in data.series.iter().enumerate() {
        let mut values: Vec<f64> = series.drawn().map(|p| p.1).collect();
        if values.is_empty() {
            continue;
        }
        values.sort_by(f64::total_cmp);
        if values[0] <= 0.0 {
            return None;
        }
        let middle = values.len() / 2;
        let median = values[middle] / 2.0 + values[(values.len() - 1) / 2] / 2.0;
        if least.is_none_or(|l| median < l.1) {
            least = Some((index, median));
        }
        top = top.max(values[values.len() - 1]);
    }
    least.map(|(index, median)| (index, median, top))
}

/// All values are positive and the largest is over 20 times the median of the
/// smallest series, which a linear scale flattens.
fn dwarfed(data: &Data) -> bool {
    extremes(data).is_some_and(|(_, median, top)| top > 20.0 * median)
}

/// The series that makes a chart of several take a log scale unasked: its
/// median is less than a row above the floor of the linear axis `y`, the
/// largest value is 30 times that median or more, and the series itself varies,
/// its largest value 1.5 times its smallest or more.
pub(super) fn lies_flat(data: &Data, y: &YScale, opts: &Options) -> Option<String> {
    if opts.log || opts.linear || opts.versus || data.series.len() < 2 {
        return None;
    }
    let (index, median, top) = extremes(data)?;
    let low = (median - y.lo) * (y.body_rows as f64) < y.hi - y.lo;
    // A series that hardly moves is as flat on a log scale.
    let values = || data.series[index].drawn().map(|p| p.1);
    let varies =
        values().fold(0.0, f64::max) >= 1.5 * values().fold(f64::INFINITY, f64::min);
    (low && varies && top >= 30.0 * median)
        .then(|| truncate(&data.series[index].name.replace(char::is_control, " "), 24))
}

/// Draw the series in dots: later ones first, so the first is on top.
fn plot_dots(data: &Data, x: &XScale, y: &YScale) -> Pixels {
    let mut dots = Pixels::new(x.cells, y.rows());
    for (index, series) in data.series.iter().enumerate().rev() {
        draw_series(&mut dots, series, x, y, index);
    }
    dots
}

/// The marks of a plot whose top rule is on canvas row `top`, with their
/// rules. Returns the block cells that had to merge owners.
pub(super) fn draw_marks(
    canvas: &mut Canvas,
    series: &[Series],
    dots: Option<&Pixels>,
    (x, y): (&XScale, &YScale),
    (left, top): (usize, usize),
    opts: &Options,
) -> usize {
    let colour = opts.surface == Surface::Colour;
    let none = Pixels::new(x.cells, y.rows());
    let mut spans = trace::Spans::new();
    match (mark_of(opts, series, x, y), dots) {
        (Drawn::Area | Drawn::Blocks, _) => {
            return trace::ribbons(canvas, series, x, y, (left, top));
        }
        (Drawn::Dots, Some(dots)) if colour => trace::dot_panel(canvas, y, dots, left, top),
        (Drawn::Dots, dots) => draw_rules(canvas, y, dots.unwrap_or(&none), left, top),
        (Drawn::Line, _) if colour => trace::dot_lines(canvas, series, x, y, (left, top)),
        (Drawn::Line, _) => {
            draw_rules(canvas, y, &none, left, top);
            centre_rules(canvas, y, x.cells, left, top);
            trace::dot_marks(canvas, series, x, y, (left, top));
        }
        (Drawn::Strokes, _) => {
            if !colour {
                draw_rules(canvas, y, &none, left, top);
                centre_rules(canvas, y, x.cells, left, top);
            }
            spans = trace::strokes(canvas, series, x, y, (left, top), colour);
        }
    }
    if marked(opts, series.len()) {
        stamp_marks(canvas, series, &spans, (x, y), (left, top), opts);
    }
    0
}

/// A stroke's value is at the middle of its row, so its plain rules are dots
/// there and not lines along the row's floor.
fn centre_rules(canvas: &mut Canvas, y: &YScale, cells: usize, left: usize, top: usize) {
    for tick in &y.ticks {
        for column in 0..cells {
            let (at, row) = (left + column, top + tick.row);
            if at < canvas.width && row < canvas.height {
                let role = canvas.get(at, row).role;
                canvas.rule_of('·', at, row, column, role);
            }
        }
    }
}

/// One series' segments and lone points in dots, in the colour of `index`.
pub(super) fn draw_series(
    dots: &mut Pixels,
    series: &Series,
    x: &XScale,
    y: &YScale,
    index: usize,
) {
    let at = |i: usize| {
        let (vx, vy) = *series.points.get(i)?;
        Some((x.dot(vx), y.dot(vy?)))
    };
    // Drawn points per cell column: a lone point sharing its cell with another
    // is visible already, and a dash there could bridge a gap.
    let mut crowd = vec![0usize; x.cells];
    for (vx, _) in series.drawn() {
        crowd[x.dot(vx) / 2] += 1;
    }
    for i in 0..series.points.len() {
        let Some(here) = at(i) else {
            continue;
        };
        let before = i.checked_sub(1).and_then(at);
        match before {
            Some(from) => dots.line(from, here, index),
            // No neighbour on either side: one pixel would be lost.
            None if at(i + 1).is_none() && crowd[here.0 / 2] == 1 => {
                dots.dash(here.0, here.1, index);
            }
            None => dots.set(here.0, here.1, index),
        }
    }
}

/// A `rise:` or `fall:` line of the stats names two values. One that the chart
/// does not draw at its own height, because its column holds other values of
/// the series, is said to be so: an assistant that quotes it should know the
/// reader cannot find it in the picture. A value within an eighth of a row of
/// its column's mean is as good as shown.
fn unseen_ends(
    lines: &mut [String],
    series: &[Series],
    (x, y): (&XScale, &YScale),
    drawn: Drawn,
    rule: trace::Rule,
) {
    let near = if y.log { 0.0 } else { (y.hi - y.lo) / y.body_rows as f64 / 8.0 };
    for one in series {
        let points: Vec<(f64, f64)> = one.drawn().collect();
        // A line of dots through every value shows them all.
        if drawn == Drawn::Line && !trace::dense(one, x) {
            continue;
        }
        // Strokes of a calm series run through every value.
        if drawn == Drawn::Strokes && rule == trace::Rule::Median && !one.noisy {
            continue;
        }
        // Where the columns stand, for strokes and areas.
        let picks = matches!(drawn, Drawn::Strokes | Drawn::Area)
            .then(|| trace::picks(one, x, y, rule));
        let column = |vx: f64| x.dot(vx) / 2;
        let highest = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let lowest = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let unseen = |i: usize| {
            let (vx, vy) = points[i];
            let beside = || points.iter().filter(|p| column(p.0) == column(vx));
            let held = beside().count();
            let mean = beside().map(|p| p.1 / held as f64).sum::<f64>();
            // A line of means has only the values the chart names at their
            // own height.
            let off = match &picks {
                Some(picks) => {
                    let eighth = if y.log { 1e-9 } else { y.marks.rows() as f64 / 8.0 };
                    let c = column(vx).min(picks.len() - 1);
                    // A last column that gives its end has its named value in
                    // the one before.
                    let before = c > 0 && picks[c - 1] == Some(y.pos(vy));
                    !before && picks[c].is_some_and(|at| (at - y.pos(vy)).abs() > eighth)
                }
                None => {
                    let own = if drawn == Drawn::Line && trace::dense(one, x) {
                        one.keep.contains(&points[i]) || (one.ends_own && i + 1 == points.len())
                    } else {
                        !one.noisy
                            && (i == 0 || i + 1 == points.len() || vy == highest || vy == lowest)
                    };
                    !own && (vy - mean).abs() > near
                }
            };
            (held > 1 && off).then(|| {
                format!(
                    "the chart does not show {} apart: its column holds {held} values",
                    crate::num::full_grouped(vy)
                )
            })
        };
        let name = if series.len() > 1 {
            format!("{} ", one.name.replace(char::is_control, " "))
        } else {
            String::new()
        };
        for (word, sign) in [("rise", 1.0), ("fall", -1.0)] {
            let Some((i, j)) = crate::stats::swing(&points, sign) else {
                continue;
            };
            let start = format!("{name}{word}: ");
            let Some(line) = lines.iter_mut().find(|l| l.starts_with(&start)) else {
                continue;
            };
            for said in [unseen(i), unseen(j)].into_iter().flatten() {
                line.push_str("; ");
                line.push_str(&said);
            }
        }
    }
}

pub(super) fn stats(data: &Data, unit: Option<Unit>) -> Vec<String> {
    let at = |x| x_text(Some(&data.axis), x);
    let drawn: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let mut lines: Vec<String> = data
        .series
        .iter()
        .zip(&drawn)
        .flat_map(|(s, points)| {
            let line = stats_line(&s.name, points, Some(&data.axis), unit == Some(Unit::Percent));
            let gaps = crate::stats::gap_line(&s.name, &s.gap_spans, at);
            let name = if data.series.len() > 1 {
                format!("{} ", s.name.replace(char::is_control, " "))
            } else {
                String::new()
            };
            let swings = crate::stats::swing_lines(&name, points, at);
            let named = name.clone();
            let percent = unit == Some(Unit::Percent);
            let in_points = summary::in_points(&s.name, points.iter().map(|p| p.1), percent);
            let steps = annotate::steps(points, MOST_STEPS).into_iter().map(move |step| {
                let change = crate::stats::difference(step.from, step.to);
                let sign = if change < 0.0 { "−" } else { "+" };
                let size = full_grouped(tidy(change.abs()));
                let unit = match in_points {
                    true if change.abs() == 1.0 => " point",
                    true => " points",
                    false => "",
                };
                let row = data.ids.as_ref().and_then(|ids| {
                    Some(format!(" ({} {})", ids.column, ids.of(step.x)?))
                });
                // Levels only where the stretches are flat; one that stops
                // short of the next step says where.
                let levels = step.level.then(|| {
                    let since =
                        step.since.map_or("before".to_string(), |x| format!("since {}", at(x)));
                    let until =
                        step.until.map_or("after".to_string(), |x| format!("up to {}", at(x)));
                    let (before, after) = (stat(step.before), stat(step.after));
                    format!("; level about {before} {since}, about {after} {until}")
                });
                format!(
                    "{name}step: {} {sign}{size}{unit} from {} to {}{}{}",
                    at(step.x),
                    full_grouped(step.from),
                    full_grouped(step.to),
                    row.unwrap_or_default(),
                    levels.unwrap_or_default()
                )
            });
            let periods = match &data.axis {
                Axis::Time { zone, .. } => {
                    let mean = |inside: &[(f64, f64)]| {
                        let n = inside.len() as f64;
                        short_mean(inside.iter().map(|p| p.1 / n).sum(), points)
                    };
                    crate::stats::period_lines(&s.name, points, zone, mean)
                }
                _ => Vec::new(),
            };
            // For a noisy series first, last and change are single values
            // among many: the line says so, and where its level changed.
            let noise = s.noisy.then(|| {
                let values: Vec<f64> = points.iter().map(|p| p.1).collect();
                let mean = |part: &[f64]| {
                    short_mean(part.iter().map(|v| v / part.len() as f64).sum(), points)
                };
                // Where no change was found, nothing is said of levels: that
                // none was found does not show there is none.
                let percent = |before: f64, after: f64| {
                    (before > 0.0 && after > 0.0).then(|| {
                        let p = (after - before) / before * 100.0;
                        let sign = if p < 0.0 { "−" } else { "+" };
                        match format!("{:.1}", p.abs()).as_str() {
                            "0.0" => format!(" ({sign}less than 0.1%)"),
                            p => format!(" ({sign}{p}%)"),
                        }
                    })
                };
                let level = match crate::stats::level(&values, data.log) {
                    Some(Level::Step(k)) => {
                        let (before, after) = summary::level_means(&values, k);
                        format!(
                            "; mean {} before {}, {} from then on{}",
                            mean(&values[..k]),
                            at(points[k].0),
                            mean(&values[k..]),
                            percent(before, after).unwrap_or_default()
                        )
                    }
                    // No one change, but the two ends lie at different levels.
                    Some(Level::Drift(k)) => {
                        let n = values.len();
                        let (first, last) = (&values[..k], &values[n - k..]);
                        let of = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
                        format!(
                            "; mean {} up to {}, {} from {} on{}",
                            mean(first),
                            at(points[k - 1].0),
                            mean(last),
                            at(points[n - k].0),
                            percent(of(first), of(last)).unwrap_or_default()
                        )
                    }
                    None => String::new(),
                };
                format!(
                    "{named}noisy: single values swing, so compare means, not first, last or \
                     change{level}"
                )
            });
            // A noisy run of many years is read a decade at a time.
            let decades = match &data.axis {
                Axis::Time { zone, grain: Grain::Year, .. } if s.noisy => {
                    let years: Vec<(i64, f64)> = points
                        .iter()
                        .map(|p| (DateTime::from_ms(zone.wall_ms(p.0 as i64)).year, p.1))
                        .collect();
                    crate::stats::decade_line(&s.name, &years, |values| {
                        let n = values.len() as f64;
                        // Summed first, so that a mean of a half stays one.
                        let sum: f64 = values.iter().sum();
                        let mean = sum / n;
                        if mean.abs() >= 1000.0 {
                            full_grouped(mean.round())
                        } else {
                            short_mean(mean, points)
                        }
                    })
                }
                _ => None,
            };
            std::iter::once(line).chain(noise).chain(cycle_line(data)).chain(periods).chain(decades).chain(gaps).chain(swings).chain(steps)
        })
        .collect();

    lines.extend(crossed_lines(data, &drawn, &at));
    lines
}

/// The `--stats` lines of changes of places between the `drawn` points of the
/// series of `data`: a change is an order unlike the one at the last x where
/// the two were not level.
fn crossed_lines(data: &Data, drawn: &[Vec<(f64, f64)>], at: &dyn Fn(f64) -> String) -> Vec<String> {
    let mut lines = Vec::new();
    // The changes of places that lasted longest, then in x order.
    let mut crossed = Vec::new();
    let mut every = 0;
    for (i, a) in drawn.iter().enumerate() {
        for (j, b) in drawn.iter().enumerate().skip(i + 1) {
            every += annotate::changes(a, b);
            let found = annotate::crossings(a, b);
            let count = found.len();
            for (k, (x, held, up)) in found.into_iter().enumerate() {
                let (over, under) = if up { (i, j) } else { (j, i) };
                crossed.push((x, held, over, under, k + 1 == count));
            }
        }
    }
    // When there are too many, a pair's last change is kept before any
    // earlier one: what is listed last for a pair is how the pair ends.
    crossed.sort_by_key(|c| (std::cmp::Reverse(c.4), std::cmp::Reverse(c.1)));
    crossed.truncate(MOST_CROSSINGS);
    let more = every.saturating_sub(crossed.len());
    crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let name = |i: usize| data.series[i].name.replace(char::is_control, " ");
    lines.extend(crossed.into_iter().map(|(x, _, over, under, _)| {
        let until = match annotate::held_until(&drawn[over], &drawn[under], x) {
            None => format!("from {} on", at(x)),
            Some(end) if end == x => format!("at {} only", at(x)),
            Some(end) => format!("from {} to {}", at(x), at(end)),
        };
        format!("crosses: {} above {} {until}", name(over), name(under))
    }));
    // What is listed is not all of them: four lines must not read as four
    // changes of places and no more.
    if more > 0 {
        let changes = if more == 1 { "change of places is" } else { "changes of places are" };
        lines.push(format!("crosses: {more} more {changes} not listed"));
    }
    lines
}

/// An x value as the stats lines write it. Without an axis it is a row number.
/// A time is as fine as the data is dated and no finer: the year where every x
/// of the chart is January 1st at midnight, else the month, the date, or the
/// date and time, by the same rule.
fn x_text(axis: Option<&Axis>, x: f64) -> String {
    match axis {
        None => format!("row {x}"),
        Some(Axis::Number) => x.to_string(),
        Some(Axis::Text(labels)) => labels[x as usize].clone(),
        Some(Axis::Time { zone, grain, .. }) => {
            let ms = x as i64;
            let d = DateTime::from_ms(zone.wall_ms(ms));
            let mut s = match grain {
                Grain::Year => return format!("{:04}", d.year),
                Grain::Month => return format!("{:04}-{:02}", d.year, d.month),
                _ => format!("{:04}-{:02}-{:02}", d.year, d.month, d.day),
            };
            if *grain < Grain::Day {
                s.push_str(&format!("T{:02}:{:02}", d.hour, d.minute));
                if *grain == Grain::Fine {
                    s.push_str(&format!(":{:02}", d.second));
                    if d.milli != 0 {
                        s.push_str(&format!(".{:03}", d.milli));
                    }
                }
                let offset = zone.offset_secs_at(ms);
                if offset != 0 {
                    let sign = if offset < 0 { '-' } else { '+' };
                    let a = offset.unsigned_abs();
                    s.push_str(&format!("{sign}{:02}:{:02}", a / 3600, a / 60 % 60));
                }
            }
            s
        }
    }
}

/// `name: n=14 first=99 (x) min=85 (x) max=181 (x) mean=139.1 last=95 (x)
/// change=-4 (-4%)` for points in x order; `name: n=0` when there are none.
pub(super) fn stats_line(
    name: &str,
    points: &[(f64, f64)],
    axis: Option<&Axis>,
    percent: bool,
) -> String {
    let name = name.replace(char::is_control, " ");
    let min = points.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1));
    // The first of equal maxima, as for the minimum.
    let max = points
        .iter()
        .copied()
        .rev()
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let (Some(min), Some(max), Some(&first), Some(&last)) =
        (min, max, points.first(), points.last())
    else {
        return format!("{name}: n=0");
    };
    let n = points.len();
    let mean = points.iter().map(|p| p.1 / n as f64).sum::<f64>();
    let at = |x: f64| x_text(axis, x);
    // Which of the points that hold the lowest or highest value is named.
    let held = |v: f64| match summary::times_at(points, v) {
        1 => String::new(),
        k => format!(", first of {}", group_thousands(&k.to_string())),
    };
    format!(
        "{name}: n={n} first={} ({}) min={} ({}{}) max={} ({}{}) mean={} last={} ({}) change={}",
        crate::num::full(first.1),
        at(first.0),
        crate::num::full(min.1),
        at(min.0),
        held(min.1),
        crate::num::full(max.1),
        at(max.0),
        held(max.1),
        short_mean(mean, points),
        crate::num::full(last.1),
        at(last.0),
        crate::stats::change(
            first.1,
            last.1,
            summary::in_points(&name, points.iter().map(|p| p.1), percent),
        ),
    )
}

/// The mean to one decimal more than the data carries, at least 4 digits.
fn short_mean(mean: f64, points: &[(f64, f64)]) -> String {
    if mean == 0.0 {
        return "0".to_string();
    }
    if !(1e-9..1e21).contains(&mean.abs()) {
        return crate::num::full(crate::num::derived(mean));
    }
    let decimals = points
        .iter()
        .map(|p| {
            let s = p.1.to_string();
            s.find('.').map_or(0, |i| s.len() - i - 1)
        })
        .max()
        .unwrap_or(0);
    let for_digits = (3 - mean.abs().log10().floor() as i64).max(0) as usize;
    let places = (decimals + 1).max(for_digits).min(30);
    let rounded: f64 = format!("{mean:.places$}").parse().unwrap_or(mean);
    rounded.to_string()
}

pub fn render(table: &Table, spec: &LineSpec, opts: &Options) -> Result<Frame> {
    card(table, spec, opts, false)
}

/// The lines as distances behind the highest at each x: a close race.
pub fn render_gap(table: &Table, spec: &LineSpec, opts: &Options) -> Result<Frame> {
    card(table, spec, opts, true)
}

fn card(table: &Table, spec: &LineSpec, opts: &Options, gap: bool) -> Result<Frame> {
    let inner = opts.content();
    if !gap && super::panels::wanted(table, spec, &inner)? {
        let mut frame = super::panels::draw(table, spec, &inner)?;
        opts.card(&mut frame);
        return Ok(frame);
    }
    let gap = gap.then_some(Gap::Asked);
    let mut frame = draw(table, spec, &inner, None, gap)?;
    if inner.over_budget(frame.canvas.height) {
        frame = draw(table, spec, &inner.without_summary(), None, gap)?;
    }
    opts.card(&mut frame);
    Ok(frame)
}

/// One column as a panel: without header, notes or single dots, its subtitle
/// and sentence as the two notes of the frame.
pub(super) fn draw_panel(table: &Table, spec: &LineSpec, opts: &Options) -> Result<Frame> {
    draw(table, spec, opts, None, None)
}

/// Whether the lines will be means of whole periods, taken from every row.
pub(crate) fn in_periods(table: &Table, spec: &LineSpec, opts: &Options) -> bool {
    let Ok(mut data) = gather(table, spec, opts, DEFAULT_TOP) else {
        return false;
    };
    let events: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let noisy: Vec<bool> = data.series.iter().map(|s| s.noisy).collect();
    if opts.log || opts.level.is_some() || opts.index {
        return false;
    }
    if together::plan(&data.axis, &events, &noisy).is_some() {
        return true;
    }
    calm::draw_means(&mut data, None, opts);
    data.means.is_some()
}

/// Why the gap view is drawn: `--gap`, or a close race of running totals.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    Asked,
    Unasked,
}

/// The x each cell of the plot stands for. Of names further apart than a cell,
/// a cell stands for the nearest.
pub(super) fn across(axis: &Axis, scale: &XScale, column: usize) -> under::Axis {
    let steps = (2 * scale.cells).saturating_sub(1).max(1) as f64;
    let at = |cell: usize| {
        let pos = (2 * cell) as f64 - 0.5;
        scale.min + (pos / steps * (scale.max - scale.min)).clamp(0.0, scale.max - scale.min)
    };
    let edges: Vec<f64> = (0..=scale.cells).map(at).collect();
    let Axis::Text(names) = axis else {
        return under::Axis::Edges { column, edges };
    };
    let in_cell = |cell: usize| -> Vec<String> {
        let (from, to) = (edges[cell], edges[cell + 1]);
        let last = cell + 1 == scale.cells;
        let held = |i: usize| i as f64 >= from && ((i as f64) < to || last);
        let inside: Vec<String> =
            (from.max(0.0) as usize..names.len().min(to.max(0.0) as usize + 1))
                .filter(|&i| held(i))
                .map(|i| names[i].clone())
                .collect();
        let near = ((from + to) / 2.0).round().max(0.0) as usize;
        match inside.is_empty() {
            true => names.get(near).cloned().into_iter().collect(),
            false => inside,
        }
    };
    under::Axis::Names { column, names: (0..scale.cells).map(in_cell).collect() }
}

/// `flat` names the series a linear scale would have flattened, when the log
/// scale of `opts` was chosen for that.
fn draw(
    table: &Table,
    spec: &LineSpec,
    opts: &Options,
    flat: Option<&str>,
    gap: Option<Gap>,
) -> Result<Frame> {
    // A race chooses its lines by how it ends, so it needs them all.
    let mut data = if gap.is_some() {
        gather(table, spec, &Options { top: Some(usize::MAX), ..opts.clone() }, DEFAULT_TOP)?
    } else {
        gather(table, spec, opts, DEFAULT_TOP)?
    };
    let mut exact = if opts.stats {
        stats(&data, units(table, spec, opts).0)
    } else {
        Vec::new()
    };
    let indexed = match opts.index {
        true => {
            let flag = if opts.since.is_some() { "--since" } else { "--index" };
            if data.total_series < 2 {
                return Err(Error::new(format!("{flag} compares several series"))
                    .hint("pick them with -y a,b or --by COL"));
            }
            let mut indexed = indexed::apply(&mut data, opts.since, flag)?;
            if spec.by.is_some() {
                indexed.mark_small();
            }
            let value = |v: f64| value_text(v, units(table, spec, opts).0);
            let at = |x| x_text(Some(&data.axis), x);
            if opts.stats {
                exact.extend(indexed::stats(&indexed, &value, &at));
            }
            Some(indexed)
        }
        false => None,
    };
    let mut indexed = indexed;
    // From every value, before any are put together as means.
    let own_unit = units(table, spec, opts).0;
    if let Some(target) = opts.level {
        data.pace = match opts.due {
            Some(due) => due_pace(&data, due, target),
            None => year_pace(&data, target).filter(|_| opts.cumulative),
        };
        data.forecast = data.pace.filter(|_| opts.due.is_some()).and_then(|pace| forecast(&data, pace));
    }
    let mut landed = false;
    let mut stepped = None;
    if opts.diagonal && !matches!(data.axis, Axis::Number) {
        return Err(Error::new("--target x is the line y = x: it needs numbers on x too")
            .hint("pass a column of numbers with -x, or a level such as --target 500"));
    }
    let sides: Vec<(String, reference::Sides)> = match opts.diagonal {
        true => {
            let of = |s: &Series| Some((s.name.replace(char::is_control, " "), reference::Sides::of(s.drawn(), opts)?));
            data.series.iter().filter_map(of).collect()
        }
        false => Vec::new(),
    };
    if opts.stats {
        exact.extend(sides.iter().map(|(name, s)| format!("{name}: {}", s.stat("y = x"))));
    }
    let goal_facts = match (opts.level, opts.better) {
        _ if opts.diagonal => sides_said(&sides),
        (Some(target), _) if opts.due.is_some() && data.pace.is_some() => {
            // What fills up and is cleared out has no even pace: it runs at its
            // rate since the last time, and the date is what it is held against.
            match landing(&data, target, own_unit, opts).filter(|l| !opts.cumulative && !l.ahead.is_empty()) {
                Some(Landing { said, ahead, jump, around }) => {
                    let said = beside_due(said, &data, (target, own_unit), opts.due);
                    (data.pace, data.forecast) = (None, None);
                    data.ahead = ahead;
                    stepped = Some((jump, around));
                    landed = true;
                    Some(said)
                }
                None => data.pace.map(|pace| due_said(&data, pace, own_unit, opts)),
            }
        }
        (Some(target), _) => match landing(&data, target, own_unit, opts).filter(|_| !opts.cumulative) {
            Some(Landing { said, ahead, jump, around }) => {
                data.ahead = ahead;
                stepped = Some((jump, around));
                landed = true;
                Some(said)
            }
            None => towards(&data, target, own_unit, opts),
        },
        (None, Some(better)) => judged_better(&data, better == Better::Higher, own_unit, opts),
        _ => None,
    };
    // An asked --gap keeps the standings in their own order.
    let coloured = gap.map_or_else(|| lead(&mut data, indexed.as_mut(), opts), |_| None);
    // A total leads its parts, and is told as one series is.
    let summed = match gap.is_none() && indexed.is_none() && !opts.versus {
        true => sum_of_others(&data),
        false => None,
    };
    if let Some(total) = summed {
        data.series[..=total].rotate_right(1);
    }
    // What was put first is the first series now.
    let leader = coloured.map(|_| 0);
    let carried = gap.and_then(|_| race::carried(&data.series));
    let carried = carried.filter(|_| opts.stats).map(|drawn| {
        let at = |x| x_text(Some(&data.axis), x);
        crossed_lines(&data, &drawn, &at)
    });
    let race = gap.and_then(|_| race::behind(&mut data, opts.top));
    if let (Some(_), Some(lines)) = (&race, carried) {
        exact.retain(|line| !line.starts_with("crosses: "));
        exact.extend(lines);
    }
    if race.is_some() {
        // A standing is a total: its last value is where the runner stands,
        // not one value among many.
        for one in &mut data.series {
            one.noisy = false;
        }
    }
    if gap.is_some() && race.is_none() {
        return Err(Error::new("--gap needs two or more series with values at the same x")
            .hint("pick them with -y a,b or --by COL"));
    }
    if race.is_some() {
        data.total_series = data.series.len();
    }
    let (unit, unit_word) = units(table, spec, opts);
    // The axis of changes is in percent; the values named keep their unit.
    let axis_unit = if indexed.is_some() { Some(Unit::Percent) } else { unit };
    let (title, mut subtitle) = headings(table, spec, opts, &data, unit_word.clone());
    if let Some(indexed) = &indexed {
        let from = indexed.series.iter().filter(|s| !s.late).map(|s| s.first.0);
        let from = from.fold(f64::INFINITY, f64::min);
        // Every row is drawn: the change is from where `--since` says.
        let from = opts.since.filter(|_| from.is_finite()).unwrap_or(from);
        let x = |x: f64| short_x(&data.axis, data.ends(), x);
        let mut now_said = String::new();
        let from = match opts.since.is_some() {
            true => match (indexed.meaned, indexed.before) {
                (Some(means), Some(at)) => match step_word(&data.axis, &data.series) {
                    "day" if means.base == 7 && means.now == 7 => {
                        now_said = " to the last week".to_string();
                        format!("change from the week before {}", x(at))
                    }
                    per => {
                        now_said = format!(" to that of the last {}", means.now);
                        match per {
                            "" => format!("change from the mean of {} rows before {}", means.base, x(at)),
                            per => format!("change from the mean of the {} {per}s before {}", means.base, x(at)),
                        }
                    }
                },
                // A calm series: from the one row before.
                (None, Some(_)) => {
                    format!("change since {}", x(indexed.series.iter().map(|s| s.first.0).fold(from, f64::min)))
                }
                _ if from.is_finite() => format!("change since {}", x(from)),
                _ => "change since the first value".to_string(),
            },
            false => "change since the first value".to_string(),
        };
        // Where the sentence of an event does not say what the end is, this
        // does. The axis gives the range where there is no room for both.
        let ended = opts.annotations.iter().filter(|a| *a != "none").count() < 2;
        let from = match ended && str_width(&from) + str_width(&now_said) + 2 <= opts.width {
            true => from + &now_said,
            false => from,
        };
        // Shorter words before a cut subtitle.
        let from = match (indexed.meaned, str_width(&from) + 2 > opts.width) {
            (Some(_), true) => {
                let shorter = from.replace("the mean of the ", "the ").replace("the mean of ", "");
                match str_width(&shorter) + 2 > opts.width {
                    true => format!("change from before {}", x(indexed.before.unwrap_or_default())),
                    false => shorter,
                }
            }
            _ => from,
        };
        let both = format!("{subtitle} · {from}");
        subtitle = match opts.since.is_some() && str_width(&both) + 2 > opts.width {
            true => from,
            false => both,
        };
        if by_ratio(indexed) {
            // Room for it on a narrow chart.
            subtitle = subtitle.replace("change since the first value", "since the first value");
            subtitle.push_str(" · ratio scale");
        }
    }
    if race.is_some() {
        subtitle = format!("{subtitle} · behind the leader");
    }
    let width = opts.width;
    let mut whole = match race.is_some() || indexed.is_some() {
        true => None,
        false => whole(table, spec, opts, &data),
    };
    // One series of its own: what a jumpy one is judged and drawn by.
    let alone = data.series.len() == 1 && data.total_series == 1 && race.is_none();
    let alone = alone && indexed.is_none() && !opts.pooled && opts.rows.is_none() && !opts.versus;
    let single: Vec<(f64, f64)> = match alone {
        true => data.series[0].drawn().collect(),
        false => Vec::new(),
    };
    let jumpy = smooth::jumpy(&data.axis, &single, data.series[0].noisy) || smooth::restless(&data.axis, &single);
    let jumpy = alone && jumpy;
    let smoothed = match jumpy && !opts.raw && !opts.log && opts.level.is_none() && !opts.diagonal && opts.bands.is_empty() {
        true => smooth::plan(&data.axis, &single, data.series[0].noisy),
        false => None,
    };
    // Several series of single events: one period for all.
    let apiece = data.series.len() > 1 && race.is_none() && indexed.is_none() && !opts.pooled;
    let apiece = apiece && !opts.versus && !opts.raw && !opts.log && opts.level.is_none() && !opts.diagonal && opts.bands.is_empty() && !opts.cumulative;
    let events: Vec<Vec<(f64, f64)>> = match apiece {
        true => data.series.iter().map(|s| s.drawn().collect()).collect(),
        false => Vec::new(),
    };
    let noisy: Vec<bool> = data.series.iter().map(|s| s.noisy).collect();
    let periods = apiece.then(|| together::plan(&data.axis, &events, &noisy)).flatten();
    let one_unit = spec.by.is_some() || opts.unit.is_some() || unit.is_some();
    // Two names that end in one bracket are in one unit.
    let bracket = |s: &Series| s.name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map(|p| p.1.to_string());
    let one_unit = one_unit
        || matches!(&data.series[..], [a, b] if bracket(a).is_some() && bracket(a) == bracket(b));
    let flows = match race.is_none() && indexed.is_none() && opts.annotations.is_empty() {
        true => yearly_flows(&data, one_unit, units(table, spec, opts).0, opts),
        false => None,
    };
    if race.is_none() && flows.as_ref().is_none_or(|f| f.whole) && periods.is_none() {
        // Against a level before, every row is drawn, or means of each side.
        if !opts.raw && !opts.versus && opts.rows.is_none() && indexed.as_ref().is_none_or(|i| i.before.is_none())
        {
            calm::draw_means(&mut data, whole.as_mut(), opts);
        }
        one_rule(&mut data.series, opts.raw);
    }
    // A line of means is straight from one to the next.
    if let Some(rows) = &opts.rows {
        for one in &mut data.series {
            (one.noisy, one.ends_own, one.curve) = (false, false, true);
        }
        let whole = format!("{subtitle} · mean of each {}", rows.by);
        // On a narrow chart the unit, which the sentence says, makes room.
        subtitle = match str_width(&whole) > opts.width {
            true => format!("{} · mean of each {}", subtitle.split(" · ").next().unwrap_or_default(), rows.by),
            false => whole,
        };
    }
    // Pooled rows: no end or extreme stands apart, as one row's value would.
    if opts.pooled {
        for one in &mut data.series {
            (one.noisy, one.ends_own) = (true, false);
        }
    }
    if let Some(means) = &data.means {
        subtitle = headings(table, spec, opts, &data, unit_word.clone()).1;

        if opts.stats {
            // The changes of places that are drawn are those of the means.
            exact.retain(|line| !line.starts_with("crosses: "));
            let at = |x| x_text(Some(&data.axis), x);
            exact.extend(means.stats(&data, &at, short_mean));
            exact.push("hint: --raw draws every single value".to_string());
        }
    }
    // Rows without a value that the line does not show as open gaps.
    let lone = data.series.len() == 1 && data.total_series == 1 && race.is_none();
    if lone && !data.lost.is_empty() {
        let probe = layout(&data, opts, axis_unit, default_rows(width), None, None);
        let mut plot = Canvas::new(width, probe.y.rows());
        let dots = fine(opts).then(|| plot_dots(&data, &probe.x, &probe.y));
        let scales = (&probe.x, &probe.y);
        draw_marks(&mut plot, &data.series, dots.as_ref(), scales, (probe.left, 0), opts);
        let at = (probe.left, probe.y.rows());
        let spans = &data.series[0].gap_spans;
        data.lost_row = lost::columns(&data.lost, &probe.x).is_some()
            && lost::hidden(&plot, at, &probe.x, &data.lost, spans);
    }
    let full = whole.as_ref().unwrap_or(&data);
    if opts.stats {
        if let Some((found, size, per)) = cycle(full) {
            if let Some((phase, zone, points)) = peak_phase(full, found.lag as i64 * size, per) {
                exact.push(phase.line(&points, zone, &|v| value_text(v, unit)));
            }
        }
        exact.extend(stretch_line(full, unit, opts));
        if opts.cumulative {
            exact.extend(month_totals(full, unit));
        }
    }
    // A note of the chart's own would speak of the distances.
    let quiet = (race.is_some() || indexed.is_some()) && opts.annotations.is_empty();
    let marks = if quiet { Vec::new() } else { find_marks(opts, &data, full, unit)? };
    let mut marks = marks;
    // Where the values end and what is only expected begins.
    let expected = data.forecast.is_some() || !data.ahead.is_empty();
    if let Some((x, v)) = data.series[0].drawn().last().filter(|_| expected && opts.summary) {
        if !marks.iter().any(|m| m.x == x) && !opts.annotations.iter().any(|a| a == "none") {
            let mut end = plain_mark(x, format!("data ends {}", short_x(&data.axis, data.ends(), x)));
            end.point = Some((v, false));
            marks.push(end);
            marks.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
    }
    // Bare values at a step the tool found are one label: the size of the step.
    if let Some(((at, label), (from, to))) = stepped.take().filter(|_| opts.annotations.is_empty()) {
        let near = |m: &annotate::Mark| m.x >= from && m.x <= to;
        let bare = |m: &annotate::Mark| !m.label.chars().any(|c| c.is_alphabetic() && c != 'k' && c != 'M');
        if marks.iter().any(near) && marks.iter().filter(|m| near(m)).all(bare) {
            marks.retain(|m| !near(m));
            let mut one = plain_mark(at, label);
            one.named = true;
            marks.push(one);
            marks.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
    }
    let asked = !opts.annotations.is_empty();
    // What was usual before `--since` is told apart from what came after.
    if let Some(at) = opts.since.filter(|_| indexed.is_some()) {
        let (from, to) = data.ends();
        if at > from && at <= to && marks.iter().all(|m| m.x != at) {
            let mut rule = plain_mark(at, short_x(&data.axis, data.ends(), at));
            rule.named = true;
            marks.push(rule);
        }
    }
    // A short event far off a long calm series: told first, and shown again on
    // its own.
    let long_event = (alone && !opts.log).then(|| smooth::event(&single)).flatten();
    let none = opts.annotations.iter().any(|a| a == "none");
    let own_value = |v: f64| value_text(v, unit);
    let span = data.ends();
    let day = |x: f64| smooth::day_of(&data.axis, span, x);
    let words = jumpy.then(|| {
        let name = led_name(&data, opts);
        let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}"));
        let percent = unit == Some(Unit::Percent)
            || summary::in_points(&data.series[0].name, single.iter().map(|p| p.1), false);
        smooth::Words {
            name,
            value: &own_value,
            x: &day,
            unit: word.unwrap_or_default(),
            percent,
            better: opts.better.map(|b| b == Better::Higher),
            counted: data.x_name.clone(),
            means: opts.as_asked,
        }
    });
    // A series drawn as means has no single peak or low to point at.
    let slid = smoothed.is_some()
        && cycle(&data).is_none()
        && smooth::step(&data.axis, &single, opts.log).is_none()
        && {
            let value = |v: f64| value_text(v, own_unit);
            let x = |x: f64| short_x(&data.axis, data.ends(), x);
            let fmt = Fmt { value: &value, x: &x, year: data.years() };
            let one = SeriesFacts { name: &data.series[0].name, points: &single };
            summary::swung(&one, one.name, &fmt, opts.log)
                .is_some_and(|said| said.contains(", then "))
        };
    if let (Some(words), Some(_), false) = (&words, &smoothed, asked || slid) {
        let step = smooth::step_mark(&data.axis, &single, words, opts.log);
        marks = step.map(|(x, label)| plain_mark(x, label)).into_iter().collect();
    }
    // A daily wave and a lone spike each have one value to point at, the one the
    // sentence tells: never the turns of an ordinary day.
    let own = alone && !asked && !none && goal_facts.is_none() && !opts.cumulative && !opts.log && opts.level.is_none();
    let wave = match own && long_event.is_none() && smooth::step(&data.axis, &single, false).is_none() {
        true => smooth::wave_peak(&data.axis, &single, low_asked(opts)),
        false => None,
    };
    let spike = own.then(|| smooth::lone(&single)).flatten().map(|(a, b)| {
        let middle = single.iter().map(|p| p.1).sum::<f64>() / single.len() as f64;
        (a..=b).max_by(|&i, &j| (single[i].1 - middle).abs().total_cmp(&(single[j].1 - middle).abs())).unwrap_or(a)
    });
    // A peak found by itself already has its mark, and may stand beside a low.
    let marked = |k: &usize| marks.iter().any(|m| m.x == single[*k].0);
    if let Some(k) = spike.filter(|k| !marked(k)).or(wave) {
        let (x, v) = single[k];
        let low = single.iter().any(|p| p.1 > v) && single.iter().all(|p| p.1 >= v);
        let word = if low { "low" } else { "peak" };
        let mut one = plain_mark(x, format!("{word} {}, {}", value_text(v, own_unit), short_x(&data.axis, data.ends(), x)));
        one.short = Some(format!("{word} {}", value_text(v, own_unit)));
        one.point = Some((v, low));
        one.top = !low;
        marks.retain(|m| m.levels.is_some());
        marks.push(one);
        marks.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    // The odd days of a line of weekly means, each with its value and its date.
    for &(a, _, k) in smoothed.iter().filter(|_| !none).flat_map(|s| &s.odd) {
        let (x, v) = single[k];
        if marks.iter().any(|m| m.x == x) || asked && marks.iter().any(|m| m.named) {
            continue;
        }
        let low = v < single[a - 1].1;
        let word = match () {
            _ if single.iter().all(|p| p.1 <= v) => "peak ",
            _ if single.iter().all(|p| p.1 >= v) => "low ",
            _ => "",
        };
        let mut one = plain_mark(x, format!("{word}{}, {}", value_text(v, own_unit), short_x(&data.axis, data.ends(), x)));
        one.point = Some((v, low));
        one.top = !low;
        marks.push(one);
        marks.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    let marked_column = match none {
        true => None,
        false => add_notes(&mut marks, table, spec, &data),
    };
    // A change two series share is one event, and no single value of a period
    // line is marked.
    let shared = periods.as_ref().and_then(|p| together::change(&data.axis, &events, p, opts.log));
    let shared = shared.filter(|_| !asked);
    if periods.is_some() && !asked {
        let rule = shared.as_ref().map(|c| plain_mark(c.at, format!("{}, {}", c.head(), day(c.at))));
        marks = rule.into_iter().collect();
    }
    // No mark that nobody asked for: the sentence says the high and the low.
    if opts.as_asked && !opts.own_marks && !asked && opts.since.is_none() && opts.due.is_none() {
        marks.clear();
    }
    let (edges, mut marks): (Vec<_>, Vec<_>) = marks.into_iter().partition(|m| m.edge);
    // Two flows are told by their years: no single value of theirs is marked.
    if flows.is_some() {
        marks.retain(|m| m.named);
    }
    // Only marks sure of a label: the first rows are theirs, if they fit.
    let labelled = marks.iter().take(annotate::LABEL_ROWS);
    let mut stated: Vec<summary::Stated> = labelled
        .filter(|m| str_width(m.short.as_ref().unwrap_or(&m.label)) <= opts.width)
        .map(|m| (m.x, m.label.as_str()))
        .collect();
    // An entry that says nothing is one the sentence still owes.
    stated.extend(edges.iter().map(|m| (m.x, "")));
    let lost_clause = lost_clause(&data, table.log_x.is_some());
    // A stretch that the sentence already leads with keeps its own words.
    let untold = || {
        let values: Vec<f64> = single.iter().map(|p| p.1).collect();
        crate::stats::stretch(&values).is_none()
    };
    let event_first = long_event.filter(|_| !asked && goal_facts.is_none() && untold()).map(|event| {
        let name = spoken_names(&data, opts).remove(0);
        let value = |v: f64| value_text(v, own_unit).replace('-', "−");
        // A spike on a wave has no one level around it.
        match smooth::calm_event(&single) {
            Some(_) => event_said(&data, event, &name, &value),
            None => {
                let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}"));
                spike_said(&data, event, &name, &value, &word.unwrap_or_default())
            }
        }
    });
    let added = (opts.cumulative && opts.level.is_none() && !asked)
        .then(|| added_up(&data, units(table, spec, opts).0, opts))
        .flatten();
    // A short series with one deep low is told by it.
    let plain = alone && !asked && goal_facts.is_none() && smoothed.is_none() && !opts.cumulative;
    let low = plain.then(|| deep_low(&single)).flatten();
    // Told by the low only where it is a dip in a level: an end far from the
    // level before is a change, and the low comes after it.
    let level = |&k: &usize| {
        let before = single[k - 1].1;
        single.last().is_some_and(|end| (end.1 - before).abs() <= BACK_NEAR * before.abs())
    };
    let dip = low.filter(level);
    let low_after = low.filter(|k| !level(k));
    let text = (|| match &race {
        _ if opts.rows.is_some() && data.series.len() == 1 && marks_rows(&data) => {
            rows_said(&data, &marks, own_unit, opts)
        }
        _ if summed.is_some() => {
            let value = |v: f64| value_text(v, unit);
            let range = data.ends();
            let at = |x: f64| short_x(&data.axis, range, x);
            total_said(&data, &Fmt { value: &value, x: &at, year: data.years() }, opts, None)
        }
        _ if dip.is_some() => {
            let value = |v: f64| value_text(v, unit);
            let range = data.ends();
            let at = |x: f64| short_x(&data.axis, range, x);
            total_said(&data, &Fmt { value: &value, x: &at, year: data.years() }, opts, dip)
        }
        _ if shared.is_some() => shared.as_ref().map_or_else(String::new, |c| {
            let value = |v: f64| value_text(v, unit);
            let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}"));
            let better = opts.better.map(|b| b == Better::Higher);
            let names = spoken_names(&data, opts);
            c.sentence(&names, &value, &word.unwrap_or_default(), &day(c.at), better)
        }),
        _ if added.is_some() => added.clone().unwrap_or_default(),
        _ if flows.is_some() => flows.as_ref().map_or_else(String::new, |f| f.said.clone()),
        _ if event_first.is_some() => event_first.clone().unwrap_or_default(),
        Some(race) => race.sentence(&|v| value_text(v, unit)),
        None => {
            let value = |v: f64| value_text(v, unit);
            let range = full.ends();
            let at = |x: f64| short_x(&full.axis, range, x);
            if let Some(indexed) = &indexed {
                let names = spoken_names(full, opts);
                let down = falls_first(indexed, opts);
                let peaks = opts.lead == Some(End::Highest);
                if let Some(said) = recovered(indexed, &names, full, &marks, unit, opts) {
                    return said;
                }
                let said = indexed::sentence(indexed, &names, down, peaks, &value, &at);
                // Against a level before, sizes are not what was asked.
                if indexed.before.is_some() || !counting(table, spec, unit, opts) {
                    return said;
                }
                return with_largest(said, indexed, &names, &at(full.ends().1));
            }
            // `full` holds the series that --top cut, in the file's order.
            if let Some(said) = leader.and_then(|leader| led(&data, leader, &value, opts)) {
                return said;
            }
            // A daily wave is told by its extreme, never by its two ends.
            if let (Some(k), None) = (wave, cycle(full)) {
                let (x, v) = single[k];
                let name = spoken_names(&data, opts).remove(0);
                let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
                let end = if low_asked(opts) { "lowest" } else { "highest" };
                let x = short_x(&data.axis, data.ends(), x);
                return format!("{name} goes up and down each day: {end} {}{word} {} {x}", value(v), summary::on_day(&x));
            }
            if let Some(words) = &words {
                // The means before and after what was asked, in any jumpy series.
                if let Some(mark) = marks.iter().find(|m| m.named && asked && !m.label.is_empty() && !at_extreme(&single, m)) {
                    let said = smooth::split(&data.axis, &single, mark.x, &mark.label, words);
                    if let Some(said) = said {
                        return said;
                    }
                }
                if let Some(smoothed) = smoothed.as_ref().filter(|_| !asked && !slid) {
                    let said = smooth::sentence(&data.axis, &single, smoothed, words, opts.log);
                    return cycled(full, said);
                }
            }
            if let Some(said) = goal_facts.as_ref() {
                return said.clone();
            }
            let said = sentence(full, &marks, &stated, unit, opts, spec.by.is_some() || opts.unit.is_some() || unit.is_some());
            // Of many values drawn as means, no change is told from two single ones.
            let said = match alone && !opts.cumulative && !opts.as_asked {
                true => by_periods(said, &data, &single, unit, opts),
                false => said,
            };
            let said = match low_after.filter(|_| !said.is_empty()) {
                Some(k) => {
                    let x = short_x(&data.axis, data.ends(), single[k].0);
                    let when = match data.years() || matches!(data.axis, Axis::Text(_)) {
                        true => "in",
                        false => summary::on_day(&x),
                    };
                    match said.contains(&x) {
                        true => said,
                        false => format!("{said}; the lowest was {} {when} {x}", value_text(single[k].1, unit)),
                    }
                }
                None => said,
            };
            match &lost_clause {
                Some(clause) if !said.is_empty() => format!("{said}; {clause}"),
                _ => said,
            }
        }
    })();
    let most = match () {
        // Two levels and two shares take their lines on a narrow chart.
        _ if opts.rows.is_some() => PATH_LINES + 2,
        _ if long_event.is_some() || dip.is_some() || flows.is_some() || summed.is_some() || shared.is_some() => PATH_LINES,
        // Where the rate lands may take two rates to say.
        _ if opts.due.is_some() || landed => PATH_LINES,
        // A lasting step, how the two stand and their totals.
        _ if data.means.is_some() && text.contains(" in all, ") => 4,
        _ if is_path(&text) || is_limit(&text) || opts.cumulative => PATH_LINES,
        _ => 2,
    };
    let summary = opts.summary_within(most, || text);
    // Only in colour are lines told apart by hue, so only there can one be
    // made to stand out from the rest.
    let event = if opts.surface == Surface::Colour && race.is_none() && !opts.versus && periods.is_none() {
        let alike = spec.by.is_some() || opts.unit.is_some() || unit.is_some();
        event_series(full, &stated, unit, alike, opts)
    } else {
        None
    };
    // The series that keeps its hue while the others are quiet.
    let mut stands: Option<usize>;
    // A change of level names no one value.
    let named: Vec<f64> = marks.iter().filter(|m| m.levels.is_none()).map(|m| m.x).collect();
    let range = data.ends();
    let at = |x: f64| short_x(&data.axis, range, x);
    let flow_drawn = flows.as_ref().and_then(|f| f.drawn.as_ref());
    // A mean on an end label is no finer than one decimal past the values.
    let finest = {
        let values: Vec<f64> = data.series.iter().flat_map(|s| s.drawn().map(|p| p.1)).collect();
        1 + smooth::decimals(&values)
    };
    if let Some((period, means)) = flow_drawn {
        // A line broken at a step holds points that are no period of their own.
        let periods = means.iter().map(Vec::len).min().unwrap_or(0);
        for (one, means) in data.series.iter_mut().zip(means) {
            one.carried = means.len() - periods;
            one.points = means.iter().map(|p| (p.0, Some(p.1))).collect();
            (one.noisy, one.gaps) = (false, 0);
            one.gap_spans.clear();
            one.keep.clear();
        }
        data.ids = None;
        if let (Axis::Time { zone, .. }, Some(last)) = (&data.axis, data.series[0].drawn().last()) {
            data.ended = Some(smooth::period_name(period, zone, last.0));
        }
        subtitle = format!("{subtitle} · mean of each {period}");
    }
    if let Some(periods) = &periods {
        // A change the series share is a jump at its date, never a ramp.
        let broken = match (&shared, &data.axis) {
            (Some(change), Axis::Time { zone, .. }) => Some(periods.broken(zone, &events, change)),
            _ => None,
        };
        for (one, points) in data.series.iter_mut().zip(broken.as_ref().unwrap_or(&periods.points)) {
            one.points = points.iter().map(|p| (p.0, Some(p.1))).collect();
            (one.noisy, one.gaps, one.ends_own, one.crowd) = (false, 0, false, 0);
            one.gap_spans.clear();
            one.keep.clear();
        }
        data.ids = None;
        // Each end gives the level since the change, else its last period.
        data.ends_at = shared.as_ref().map(|c| {
            let last = |i: usize| periods.points[i].last().map_or(0.0, |p| p.1);
            let level = |i: usize| c.sides[i].map_or_else(|| last(i), |s| s.1);
            (0..periods.points.len()).map(|i| smooth::figures(level(i), 3, finest)).collect()
        });
        if let (None, Axis::Time { zone, .. }, Some(last)) = (&shared, &data.axis, data.series[0].drawn().last()) {
            data.ended = Some(smooth::period_name(periods.period, zone, last.0));
        }
        let what = if periods.median { "median" } else { "mean" };
        subtitle = format!("{subtitle} · {what} of each {}", periods.period);
    }
    match &smoothed {
        _ if flow_drawn.is_some() => {}
        // Everything has been told from the values; the means are drawn.
        Some(smoothed) => {
            // A dated change is a jump: the step told, and what was marked.
            let mut breaks: Vec<f64> =
                marks.iter().filter(|m| asked && m.named).map(|m| m.x).collect();
            breaks.extend(smooth::step(&data.axis, &single, opts.log).map(|k| single[k].0));
            let means = smoothed.broken_at(&data.axis, &single, &breaks);
            data.unrowed = Some(missing_rows(&data));
            let one = &mut data.series[0];
            one.points = means.into_iter().map(|p| (p.0, Some(p.1))).collect();
            (one.noisy, one.gaps, one.curve) = (false, 0, true);
            one.gap_spans.clear();
            one.keep = smoothed.odd.iter().map(|&(_, _, k)| single[k]).collect();
            data.odd = smoothed.odd.iter().map(|&(a, b, _)| b - a + 1).sum();
            data.faint = single.clone();
            data.ids = None;
            data.fit = means_fit(&data.series[0], &single, &marks);
            if let (Axis::Time { zone, .. }, Some(last)) = (&data.axis, data.series[0].drawn().last()) {
                data.ended = Some(smooth::period_name(smoothed.period, zone, last.0));
                data.single = smoothed.single;
            }
            let whole = format!(
                "{subtitle} · mean of each {} · dots are the single {}",
                smoothed.period, smoothed.single
            );
            subtitle = match str_width(&whole) + 2 > opts.width {
                true => format!("{subtitle} · mean of each {} · dots: single {}", smoothed.period, smoothed.single),
                false => whole,
            };
        }
        None => keep_named(&mut data.series, &named, &summary, &|v| value_text(v, unit), &at),
    }
    if data.ended.is_some() {
        let last = |s: &Series| s.drawn().last().map_or(0.0, |p| smooth::figures(p.1, 3, finest));
        data.ends_at = Some(data.series.iter().map(last).collect());
    }
    if let Some(at) = indexed.as_ref().and_then(|i| i.before).filter(|_| !opts.raw) {
        // Twice the columns of the plot, which is about half the chart.
        let room = 2 * (opts.width * 7 / 10).max(30);
        let most = data.series.iter().map(|s| s.drawn().count()).max().unwrap_or(0);
        if most > room {
            let size = most.div_ceil(room / 2);
            let cuts: Vec<f64> = marks.iter().filter(|m| m.named).map(|m| m.x).chain([at]).collect();
            for one in &mut data.series {
                let raw: Vec<(f64, f64)> = one.drawn().collect();
                one.points = indexed::by_sides(&raw, &cuts, size).into_iter().map(|p| (p.0, Some(p.1))).collect();
                (one.noisy, one.gaps) = (false, 0);
                one.gap_spans.clear();
                one.keep.clear();
            }
            data.ids = None;
            subtitle = format!("{subtitle} · mean of each {size} rows");
        }
    }
    if opts.panel.is_some() {
        // The line alone: the panels are to stay calm.
        data.faint.clear();
        data.fit = None;
    }
    let data = data;
    // Means over single values are always a line, never a body; and a body
    // would hide the pace to a goal.
    let restyled;
    let balance = data.pace.is_some() && !opts.cumulative && opts.surface == Surface::Plain;
    let means = smoothed.is_some() && opts.surface == Surface::Plain;
    let opts = match (means || balance) && opts.style == Style::Auto {
        true => {
            restyled = Options { style: Style::Stroke, ..opts.clone() };
            &restyled
        }
        false => opts,
    };
    // A change that is told is read on a linear scale, where the series that
    // changed lie within two decades of each other.
    let linear;
    let narrow = |c: &together::Change| {
        let told = c.sides.iter().flatten().filter(|s| (s.1 - s.0).abs() >= s.0.abs() * 0.1);
        let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
        for s in told {
            (lo, hi) = (lo.min(s.0.min(s.1)), hi.max(s.0.max(s.1)));
        }
        lo > 0.0 && hi <= lo * 100.0
    };
    let opts = match shared.as_ref().is_some_and(narrow) && !opts.log {
        true => {
            linear = Options { linear: true, ..opts.clone() };
            &linear
        }
        false => opts,
    };
    let summary_row = header_rows(&subtitle) - 1;
    let panel = opts.panel;
    let head = if panel.is_some() { 0 } else { header_rows(&subtitle) + summary.len() };
    let budget = opts.height.map(|h| h.min(MAX_HEIGHT));

    // With --height, shrink the plot until the whole chart is within budget.
    let mut rows = budget.map_or(default_rows(width), |h| h.saturating_sub(head + 2).max(3));
    rows = panel.map_or(rows, |p| p.rows);
    // Under a tight budget the plot comes before the notes that explain it.
    let mut tight = false;
    // The long note on columns of several values, and its short form.
    let mut spread: Option<(String, Option<String>)>;
    // What `--stats` says of the distance from single values.
    let mut apart: Option<String>;
    // And of the distance of the marks from their values.
    let mut within: Option<String>;
    let (mut layout, ticks, note_lines, note_list, axis_rows, (marks, placed), hints) = loop {
        let layout = layout(&data, opts, axis_unit, rows, race.as_ref(), indexed.as_ref().map(|i| (i, unit)));
        let limit = width.saturating_sub(layout.left);
        let ticks = place_ticks(&x_ticks(&data, &layout.x, limit), &layout.x, limit);
        let (fitted, mut placed) = annotate::fit(&marks, &layout.x, layout.left, width);
        if marked_column.is_some() {
            for place in &mut placed {
                place.label = place.label.filter(|l| l.0 < annotate::NOTE_ROWS);
            }
        }
        let mut hints = hints(&data, spec.by.map(|i| table.columns[i].name.as_str()));
        let note_list = {
            let (series, x, y) = (&data.series, &layout.x, &layout.y);
            let drawn = mark_of(opts, series, x, y);
            let columns = line_columns(opts, drawn, layout.x.cells);
            let shape = shape(series, x, y, opts, drawn);
            let words = column_words(drawn, shape);
            // A line of dots has no columns to speak of: it has notes of its
            // own.
            let averaged = drawn == Drawn::Line && series.iter().any(|s| trace::dense(s, x));
            let counted = if drawn == Drawn::Line { usize::MAX } else { columns };
            let mut list = notes(table, &data, counted, false, words);
            if drawn == Drawn::Line {
                joined_notes(&mut list, series, x);
            }
            spread = None;
            apart = None;
            within = None;
            let word = unit_word.as_deref();
            let most = series.iter().map(|s| s.drawn().count()).max().unwrap_or(0);
            let said = points_said(series);
            if averaged {
                let (means, others): (Vec<&Series>, Vec<&Series>) =
                    series.iter().partition(|s| trace::dense(s, x));
                let thick = trace::thick(series.len());
                let (rows, _) = trace::line_farthest(others.iter().copied(), x, y, thick);
                let near = (!others.is_empty()).then(|| near_note(y, rows, unit, word)).flatten();
                let several = series.len() > 1;
                let named = series.iter().any(|s| trace::dense(s, x) && !s.keep.is_empty());
                if several {
                    let but = if named { NAMED_APART } else { "" };
                    apart = far_text(series, x, y, unit, word).map(|far| far_line("mean", but, &far));
                }
                let faint = !several && trace::faint_shows(series, x, y);
                within = near.map(|near| {
                    let names: Vec<String> =
                        others.iter().map(|s| s.name.replace(char::is_control, " ")).collect();
                    within_line(&near, &names.join(", "))
                });
                dense_notes(&mut list, &said, (&means, &others), None, several, named, faint);
            } else if let Some(near) = near(series, x, y, opts, drawn) {
                let instead = (most > columns && near.dense && near.rows > 1.0)
                    .then(|| {
                        let far = spread_of(series, x, y, opts, drawn);
                        spread_note(&said, columns, shape, y, (near.rows, far), unit, word)
                    })
                    .flatten();
                if let Some((mut note, far)) = instead {
                    // Where every column holds as many, say how many.
                    let each = per_column(&data, x).filter(|&k| k > 1 && most.is_multiple_of(k));
                    if let Some(k) = each.filter(|_| shape.mean) {
                        note = note.replacen("mean of its values", &format!("mean of its {k} values"), 1);
                    }
                    apart = Some(far);
                    // It says what the note on the columns says, and more.
                    let start = format!("{said} in ");
                    let short = list.iter().position(|n| n.starts_with(&start));
                    let short = short.map(|i| list.remove(i));
                    spread = Some((note.clone(), short));
                    list.insert(0, note);
                } else if matches!(drawn, Drawn::Strokes | Drawn::Line) {
                    // Under period means the values of a line are means.
                    let what = if data.means.is_some() { "mean" } else { "value" };
                    let said = near_note(y, near.rows, unit, word);
                    within = said.map(|near| within_line(&near, "").replace("each value", &format!("each {what}")));
                } else if drawn == Drawn::Area && shape.mean {
                    // An area that was asked for: say that it is of means.
                    let words = column_words(drawn, shape);
                    let each = per_column(&data, x).filter(|&k| k > 1 && most.is_multiple_of(k));
                    let said = each.map(|k| words.replacen("its", &format!("its {k}"), 1));
                    let said = said.unwrap_or_else(|| words.to_string());
                    match list.iter_mut().find(|n| n.ends_with(words)) {
                        Some(note) => *note = note.replacen(words, &said, 1),
                        None => list.insert(0, said),
                    }
                }
            }
            if drawn == Drawn::Line && !averaged {
                if let Some(note) = exact_note(series, x, &said) {
                    list.insert(0, note);
                }
            }
            let bare = series.iter().zip(&layout.labels).any(|(s, label)| {
                s.drawn().last().is_some_and(|p| !label.ends_with(&value_text(p.1, unit)))
            });
            if let Some(indexed) = &indexed {
                let value = |v: f64| value_text(v, unit);
                let each = indexed.series.iter().zip(&layout.labels);
                let short: Vec<String> = each
                    .filter(|(one, label)| !label.ends_with(&indexed::signed(one.end)))
                    .map(|(one, _)| {
                        let name = one.name.replace(char::is_control, " ");
                        format!("{name} {} {}", value(one.last), indexed::signed(one.end))
                    })
                    .collect();
                if !short.is_empty() {
                    list.push(format!("last: {}", short.join(", ")));
                }
                for one in indexed.series.iter().filter(|s| s.late) {
                    let name = one.name.replace(char::is_control, " ");
                    let at = short_x(&data.axis, range, one.first.0);
                    list.push(format!("{name} starts at its first row, {at}"));
                }
            }
            let single = periods.is_none() && !opts.pooled && indexed.is_none();
            if series.len() > 1 && race.is_none() && bare && single {
                let value = |v: f64| value_text(v, unit);
                list.extend(calm::last_values(&data, &said_names(&data, opts), &value));
            }
            if let Some(means) = &data.means {
                list.insert(0, means.note(&|x| short_x(&data.axis, range, x)));
            }
            list.extend(outside(&data, layout.y.lo, layout.y.hi, unit));
            match data.odd {
                0 => {}
                1 => list.push("1 odd day is in no mean and drawn at its own value".to_string()),
                n => list.push(format!("{n} odd days are in no mean and drawn at their own values")),
            }
            if let Some(Pace { to, target, .. }) = data.pace {
                let ahead = match (&data.axis, opts.due) {
                    (Axis::Time { zone, .. }, Some(_)) => goal::date_ahead(to, zone, false),
                    _ => None,
                };
                let by = ahead.unwrap_or_else(|| short_x(&data.axis, (data.ends().0, to), to));
                let word = unit_name(opts).filter(|_| unit.is_none()).map(|w| format!(" {w}")).unwrap_or_default();
                list.insert(0, format!("⠤⠤ even pace to {}{word} by {by}", value_text(target, unit)));
            }
            if data.forecast.is_some() {
                let points: Vec<(f64, f64)> = data.series[0].drawn().collect();
                let end = data.forecast.map_or(0.0, |p| projected(p.target));
                let over = rate_from(&points, data.pace.is_some_and(|p| p.target >= p.start)).1;
                list.insert(0, format!("{} is expected at the pace of {over}", value_text(end, unit)));
            }
            match data.ahead.len() {
                0 => {}
                1 => list.insert(0, "⠤⠤ carried on at that rate".to_string()),
                _ => list.insert(0, "⠤⠤ carried on at both rates".to_string()),
            }
            if let Some(column) = &marked_column {
                list.push(column.clone());
            }
            if let Some(name) = flat {
                list.insert(0, format!("{FLAT_NOTE}{name} would lie flat on a linear one"));
                hints.push("hint: --linear keeps a linear scale".to_string());
            }
            let (note, stand) = overlap_note(&data, &layout, opts, event);
            // A leader asked for stands out; past three series the colours
            // stay unless it was named by `--lead`.
            let asked = opts.lead.is_some() || opts.again.first.is_some() || data.series.len() <= 3;
            stands = leader.filter(|_| asked).or(stand).or(summed.map(|_| 0));
            if let Some(note) = note {
                list.push(note);
                if !opts.log && dwarfed(&data) {
                    hints.push("hint: --log spreads the low series apart".to_string());
                }
            }
            if let Some(race) = &race {
                list.extend(race.notes());
            }
            if let Some(indexed) = &indexed {
                list.extend(indexed.small_note(&spoken_names(&data, opts)));
            }
            if let Some(race) = race.as_ref().filter(|r| !r.dropped.is_empty()) {
                list.push(format!(
                    "not shown, {} or more behind: {}",
                    value_text(race.beyond, unit),
                    race.dropped.join(", ")
                ));
                let all = data.series.len() + race.dropped.len();
                hints.push(format!("hint: --top {all} shows the rest"));
            }
            let row = (layout.y.hi - layout.y.lo) / layout.y.body_rows as f64;
            let close = || race::close(&data, row);
            if race.is_none() && !layout.y.log && !opts.versus && !opts.index && close() {
                hints.push("hint: --gap draws the distances behind the leader".to_string());
            }
            for mark in fitted.iter().filter(|m| m.levels.is_some()) {
                let at = short_x(&data.axis, range, mark.x);
                list.push(format!("rules: the mean before and from {at}"));
            }
            for (mark, place) in fitted.iter().zip(&placed) {
                if place.label.is_none() {
                    let x = x_label(&data.axis, mark.x);
                    let before = if data.years() { "in" } else { summary::on_day(&x) };
                    list.push(format!("{} {before} {x}", mark.label));
                }
            }
            // The row of `×` shows the gaps: what it means comes first.
            if data.lost_row {
                list.retain(|note| !lost::counts_gaps(note));
                let say = table.log_blank.as_deref();
                list.insert(0, lost::note(data.lost.len(), table.log_x.is_some(), say));
            }
            list
        };
        let mut note_list = note_list;
        if tight {
            note_list.retain(|n| !n.starts_with(FLAT_NOTE));
            // Under a tight budget the columns are named and no more.
            if let Some((long, short)) = &spread {
                let at = note_list.iter().position(|n| n == long);
                if let Some(at) = at {
                    note_list.remove(at);
                    note_list.splice(at..at, short.clone());
                }
            }
        }
        let note_lines = match panel {
            Some(_) => Vec::new(),
            None => wrap_notes(&note_list, width),
        };
        let axis_rows = 1 + usize::from(ticks.iter().any(|t| t.group.is_some()));
        let height = |lines: &[String]| {
            head + annotate::rows(&placed)
                + layout.y.rows()
                + usize::from(data.lost_row)
                + axis_rows
                + lines.len()
                + usize::from(!lines.is_empty())
        };
        let total = height(&note_lines);
        match budget {
            Some(h) if total > h && !tight && rows.saturating_sub(total - h) < SHORT => {
                tight = true;
            }
            Some(h) if total > h && rows > 3 => {
                rows = rows.min(layout.y.rows()).saturating_sub(total - h).max(3);
            }
            _ => break (layout, ticks, note_lines, note_list, axis_rows, (fitted, placed), hints),
        }
    };

    // Plain lines of a race whose first two keep within a row of each other
    // cannot be followed.
    let row = (layout.y.hi - layout.y.lo) / layout.y.body_rows as f64;
    let close = race.is_none() && data.means.is_none() && !layout.y.log && !opts.versus;
    let close = close && !opts.index && leader.is_none() && race::close(&data, row);

    if let Some(name) = lies_flat(&data, &layout.y, opts) {
        let log = Options {
            log: true,
            ..opts.clone()
        };
        return draw(table, spec, &log, Some(&name), gap);
    }

    // Marks name places on the plain lines.
    let unmarked = opts.annotations.iter().all(|a| a == "none");
    if close && !opts.no_gap && unmarked && race::running(&data) {
        return draw(table, spec, opts, flat, Some(Gap::Unasked));
    }

    if let Some(power) = layout.y.power {
        // Before "log scale", which never goes with a shared power.
        subtitle = format!("{subtitle} · {}", power_text(power));
    }
    let subtitle = opts.live_subtitle(&subtitle);
    if opts.stats {
        if race.is_none() && data.means.is_none() {
            let drawn = mark_of(opts, &data.series, &layout.x, &layout.y);
            let rule = column_rule(&data.series, &layout.x, &layout.y, opts, drawn);
            unseen_ends(&mut exact, &data.series, (&layout.x, &layout.y), drawn, rule);
        }
        exact.extend(within);
        exact.extend(hints);
        if gap == Some(Gap::Unasked) {
            exact.push("hint: --no-gap draws the plain lines".to_string());
        }
        exact.extend(apart);
    }

    // The mark labels sit between the header and the plot.
    let top = head + annotate::rows(&placed);
    // Odd days of a line of means stand on it already, each with its label.
    let inset = long_event
        .filter(|_| smoothed.is_none())
        .filter(|_| opts.height.is_none())
        .map(|event| Inset::of(&data, event, &layout, opts));
    let lost_at = top + layout.y.rows();
    let span_at = lost_at + usize::from(data.lost_row);
    let axis_row = span_at + usize::from(inset.is_some());
    let inset_at = axis_row + axis_rows;
    let inset_rows = inset.as_ref().map_or(0, Inset::rows);
    let notes_row = inset_at + inset_rows + 1;
    let height = if note_lines.is_empty() {
        inset_at + inset_rows
    } else {
        notes_row + note_lines.len()
    };
    let mut canvas = Canvas::new(width, height);
    if panel.is_none() {
        draw_header(&mut canvas, &title, &subtitle);
        draw_summary(&mut canvas, &summary, summary_row);
    }
    let dots = fine(opts).then(|| plot_dots(&data, &layout.x, &layout.y));
    // Where the marks put a value, in rows from the top rule's row.
    let mark = mark_of(opts, &data.series, &layout.x, &layout.y);
    let place = move |scale: &YScale, v: f64| match mark {
        Drawn::Area | Drawn::Blocks => scale.pos(v) / 8.0,
        Drawn::Strokes => scale.pos(v) / 8.0 - 1.0 + trace::STROKE_AT,
        Drawn::Line => scale.pos(v) / 8.0 - 1.0 + trace::LINE_AT,
        Drawn::Dots => {
            let dot = scale.dot(v);
            (dot / 4) as f64 + trace::dot_at(dot % 4)
        }
    };
    // The row of the target's rule is the target's on the axis too: no other
    // value is written on it or next to it.
    if let Some(target) = opts.level.filter(|&t| layout.y.power.is_none() && (!layout.y.log || t > 0.0)) {
        let row = rule_row(place(&layout.y, target), &layout.y);
        layout.y.ticks.retain_mut(|t| {
            let own = t.value == target;
            if own {
                t.row = row;
            }
            own || t.row.abs_diff(row) > 1
        });
        layout.y.ticks.sort_by_key(|t| t.row);
    }
    // Tick labels only: the marks come with their own rules.
    let none = Pixels::new(0, layout.y.rows());
    draw_plot(&mut canvas, &layout.y, &none, layout.left, top);
    let merged_cells = draw_marks(
        &mut canvas,
        &data.series,
        dots.as_ref(),
        (&layout.x, &layout.y),
        (layout.left, top),
        opts,
    );
    // The series a sentence of changes names keep their colours too.
    let named_too = coloured.unwrap_or(0);
    let quiet = |i: usize| stands.is_some_and(|s| s != i && i >= named_too);
    // Up to six series each keep a hue of their own, at lower strength beside
    // the named ones; from the seventh on they are one grey.
    let few = own_hues(&data, opts, leader.is_some());
    let lower = move |i: usize| if few { Tone::Dim(i) } else { Tone::Quiet };
    if stands.is_some() {
        for row in top..top + layout.y.rows() {
            for column in layout.left..layout.left + layout.x.cells {
                let cell = canvas.get(column, row);
                let Role::Paint { fg: Tone::Series(i), bg } = cell.role else {
                    continue;
                };
                if quiet(i) {
                    let (ch, owner) = (cell.ch, cell.series);
                    canvas.put(column, row, ch, Role::Paint { fg: lower(i), bg }, owner);
                }
            }
        }
    }

    // Direct labels, on the row each series' mark ends on. That of a series
    // carried on has the quiet tone of what is not measured.
    let surface_colour = opts.surface == Surface::Colour;
    let line_ends = trace::line_ends(&data.series, &layout.x, &layout.y);
    let fine_strokes = trace::fine_strokes(&data.series, &layout.x, &layout.y, opts.surface == Surface::Colour);
    let stroke_ends = trace::end_rows(&data.series, &layout.x, &layout.y, fine_strokes);
    let ends: Vec<DirectLabel> = data
        .series
        .iter()
        .enumerate()
        .filter(|(i, _)| !layout.labels[*i].is_empty())
        .filter_map(|(i, s)| {
            let value = s.drawn().last()?.1;
            let carried = data.forecast.map(|pace| rule_row(place(&layout.y, pace.target), &layout.y));
            Some(DirectLabel {
                value,
                row: match mark {
                    _ if carried.is_some() => carried.unwrap_or_default(),
                    Drawn::Area | Drawn::Blocks => {
                        trace::value_row(layout.y.pos(value), &layout.y)
                    }
                    Drawn::Strokes => stroke_ends[i]?,
                    Drawn::Line => line_ends[i]?,
                    Drawn::Dots => layout.y.dot(value) / layout.y.marks.rows(),
                },
                series: i,
                text: layout.labels[i].clone(),
                role: if carried.is_some() && surface_colour {
                    Role::Paint { fg: Tone::Rest, bg: Tone::Ground }
                } else if quiet(i) {
                    Role::Paint { fg: lower(i), bg: Tone::Ground }
                } else {
                    label_role(mark)
                },
            })
        })
        .collect();
    let label_x = layout.left + layout.x.cells + 2;
    draw_direct_labels(&mut canvas, ends, label_x, top, layout.y.rows());
    let surface = opts.surface;
    let area = mark == Drawn::Area;
    let scale = &layout.y;
    let height = |v: f64| place(scale, v);
    if let Some(target) = opts.level.filter(|&t| !scale.log || t > 0.0) {
        let label = target_label(target, unit, unit_name(opts));
        draw_target(&mut canvas, height(target), &label, scale, (layout.left, top, layout.x.cells));
    }
    let plot = annotate::Plot {
        x: &layout.x,
        ends: range,
        left: layout.left,
        top,
        rows: scale.rows(),
        height: &height,
    };
    annotate::draw_levels(&mut canvas, &marks, &plot, surface);
    annotate::draw(&mut canvas, &marks, &placed, &plot, (head, axis_row), surface, area);

    if data.lost_row {
        for column in lost::columns(&data.lost, &layout.x).unwrap_or_default() {
            canvas.put(layout.left + column, lost_at, lost::SIGN, Role::MarkLabel, None);
        }
    }
    for &pace in &data.ahead {
        draw_pace(&mut canvas, pace, &layout, top, &height, Tone::Text);
    }
    if let Some(mut pace) = data.pace {
        // Where the way of the data is measured against a date, the pace stops
        // with the data: past it only what is expected is drawn, or the two
        // would both look like a forecast.
        if let Some((at, _)) = data.series[0].drawn().last().filter(|p| opts.due.is_some() && !opts.cumulative && p.0 < pace.to) {
            pace.target = pace.start + (pace.target - pace.start) * (at - pace.from) / (pace.to - pace.from);
            pace.to = at;
        }
        draw_pace(&mut canvas, pace, &layout, top, &height, Tone::Text);
    }
    if let Some(pace) = data.forecast {
        draw_pace(&mut canvas, pace, &layout, top, &height, Tone::Rest);
    }
    if opts.diagonal {
        let x = &layout.x;
        let value = |c: usize| x.min + c as f64 / (2 * x.cells - 1).max(1) as f64 * (x.max - x.min);
        let dots = reference::diagonal((x.cells, layout.y.rows()), value, height);
        reference::under(&mut canvas, &dots, (layout.left, top));
    }
    for (i, s) in data.series.iter().enumerate() {
        let Some(band) = opts.bands.iter().find(|b| b.series == s.name) else { continue };
        let plot = (layout.left, top, layout.x.cells, layout.y.rows());
        interval::shade(&mut canvas, band, Tone::Faint(i), |x| layout.x.pos(x), height, plot);
    }
    draw_faint(&mut canvas, &data.faint, &layout, top, &height);
    draw_x_axis(&mut canvas, &ticks, layout.left, axis_row);
    if let Some(inset) = &inset {
        inset.span(&mut canvas, &layout.x, layout.left, span_at);
        inset.draw(&mut canvas, opts, layout.left, inset_at);
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, notes_row + i, line, Role::Note, None);
    }

    let series = data
        .series
        .iter()
        .enumerate()
        .map(|(i, s)| SeriesMeta {
            name: s.name.clone(),
            color: if quiet(i) {
                opts.theme.tone(lower(i))
            } else {
                series_color(opts, mark, i)
            },
        })
        .collect();
    let marks = marks
        .into_iter()
        .zip(placed)
        .map(|(mark, place)| MarkMeta {
            x: x_label(&data.axis, mark.x),
            column: place.column,
            label: mark.label,
        })
        .collect();
    canvas.lies_under(
        (layout.left, top, layout.x.cells, layout.y.rows()),
        Axes { across: Some(across(&data.axis, &layout.x, spec.x)), ..Axes::default() },
    );
    let meta = Meta {
        marks,
        plots: vec![PlotMeta {
            x: layout.left,
            y: top + 1,
            w: layout.x.cells,
            h: layout.y.body_rows,
            x_scale: layout.x,
            y_scale: layout.y,
            x_ticks: ticks,
            axis_row,
            series,
        }],
        notes: match panel {
            Some(_) => vec![subtitle, summary.join(" ")],
            None => note_list,
        },
        stats: exact,
        merged_cells,
    };
    Ok(Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta,
    })
}

#[cfg(test)]
mod apart_tests {
    use super::Shape;

    /// Every set of values that stand apart, for one series and for several,
    /// with none, one and two marked values.
    #[test]
    fn every_combination_reads_as_english() {
        // Which values, then the words for one series and for several.
        let owns = [
            ("", "", ""),
            ("f", "the first value", "each series' first value"),
            ("l", "the last value", "each series' last value"),
            ("h", "the highest value", "each series' highest value"),
            ("o", "the lowest value", "each series' lowest value"),
            ("fl", "the first and the last value", "each series' first and last values"),
            ("fh", "the first and the highest value", "each series' first and highest values"),
            ("fo", "the first and the lowest value", "each series' first and lowest values"),
            ("lh", "the last and the highest value", "each series' last and highest values"),
            ("lo", "the last and the lowest value", "each series' last and lowest values"),
            ("ho", "the highest and the lowest value", "each series' highest and lowest values"),
            ("flh", "the first, the last and the highest value", "each series' first, last and highest values"),
            ("flo", "the first, the last and the lowest value", "each series' first, last and lowest values"),
            ("fho", "the first, the highest and the lowest value", "each series' first, highest and lowest values"),
            ("lho", "the last, the highest and the lowest value", "each series' last, highest and lowest values"),
            ("flho", "the first, the last, the highest and the lowest value", "each series' first, last, highest and lowest values"),
        ];
        for (which, lone_words, each_words) in owns {
            for (lone, words) in [(true, lone_words), (false, each_words)] {
                for marked in 0..3 {
                    let own = ['f', 'l', 'h', 'o'].map(|c| which.contains(c));
                    let said = Shape { mean: false, through: false, lone, own, marked }.apart();
                    let counted = ["", "1 marked value", "2 marked values"][marked];
                    let one = which.len() + marked == 1;
                    let stand = if one { "stands at its" } else { "stand at their" };
                    let list = match (words, counted) {
                        ("", "") => String::new(),
                        (only, "") | ("", only) => only.to_string(),
                        (a, b) if which.len() > 1 => format!("{a}, and {b},"),
                        (a, b) => format!("{a} and {b}"),
                    };
                    let want = if list.is_empty() {
                        list
                    } else {
                        format!(", but {list} {stand} own height")
                    };
                    assert_eq!(said, want, "{which:?} lone={lone} marked={marked}");
                }
            }
        }
    }
}
