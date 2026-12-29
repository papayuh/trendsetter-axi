//! A histogram per group, one under the other on the same bins, so that a
//! shape is compared by looking down.

use std::collections::HashMap;

use super::hist::{
    Columns,
    choose_bins, edge_labels, edge_text, humps, numbers, percentile, scaled, Bins, Span, HUGE,
    shaping, worked, LEVELS, MAX_CELLS_PER_BIN,
};
use super::shape::{Cuts, Rows};
use super::{fold, order, paint_panel, rows, words, Options};
use crate::canvas::Role;
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{format_value, group_thousands, Unit};
use crate::width::{str_width, truncate};

/// What the groups are.
#[derive(Debug, Clone)]
pub enum Groups {
    /// One column of values, split by another.
    By { value: usize, by: usize },
    /// A column of values each.
    Columns(Vec<usize>),
}

#[derive(Debug, Clone)]
pub struct SplitSpec {
    pub groups: Groups,
    pub bins: Option<usize>,
    /// A height scale for each group, however alike they are (`--free`).
    pub free: bool,
}

/// One group as drawn.
#[derive(Debug, Clone)]
pub struct Panel {
    pub name: String,
    pub edges: Vec<f64>,
    pub counts: Vec<usize>,
    pub cells_per_bin: usize,
    /// The columns: rows `y..y + h` from column `x` on.
    pub x: usize,
    pub y: usize,
    pub h: usize,
    /// The count that fills all rows.
    pub full: usize,
}

#[derive(Debug, Clone)]
pub struct SplitMeta {
    pub panels: Vec<Panel>,
}

/// More groups than this are too many to compare.
const MOST: usize = 8;
/// Rows of doubling bins for groups stop at this many lines.
const MOST_LINES: usize = 80;
/// Fullest bins further apart than this get a height scale each.
const UNLIKE: usize = 3;

struct Group {
    name: String,
    /// Sorted.
    values: Vec<f64>,
}

struct Data {
    groups: Vec<Group>,
    missing: usize,
    too_large: usize,
}

fn gather(table: &Table, groups: &Groups) -> Data {
    let mut data = Data {
        groups: Vec::new(),
        missing: 0,
        too_large: 0,
    };
    let mut add = |i: usize, v: &Value, groups: &mut Vec<Group>| match *v {
        Value::Num(v) if v.abs() <= HUGE => groups[i].values.push(v),
        Value::Num(_) => data.too_large += 1,
        _ => data.missing += 1,
    };
    let mut list: Vec<Group> = Vec::new();
    let group = |name: String| Group {
        name: name.replace(char::is_control, " "),
        values: Vec::new(),
    };
    match groups {
        Groups::By { value, by } => {
            let mut at: HashMap<String, usize> = HashMap::new();
            for row in 0..table.row_count {
                let key = table.columns[*by].label(row).unwrap_or_else(|| "(none)".to_string());
                let i = *at.entry(key.clone()).or_insert_with(|| {
                    list.push(group(key));
                    list.len() - 1
                });
                add(i, &table.columns[*value].values[row], &mut list);
            }
        }
        Groups::Columns(columns) => {
            for (i, &c) in columns.iter().enumerate() {
                list.push(group(table.columns[c].name.clone()));
                for v in &table.columns[c].values {
                    add(i, v, &mut list);
                }
            }
        }
    }
    list.retain(|g| !g.values.is_empty());
    for g in &mut list {
        g.values.sort_by(f64::total_cmp);
    }
    data.groups = list;
    data
}

/// Whether two columns have too little in common for one axis: one would be a
/// sliver of it.
fn apart(groups: &[Group]) -> bool {
    let ends: Vec<(f64, f64)> = groups.iter().map(|g| Span::new(&g.values).ends()).collect();
    let low = ends.iter().map(|e| e.0).fold(f64::INFINITY, f64::min);
    let high = ends.iter().map(|e| e.1).fold(f64::NEG_INFINITY, f64::max);
    ends.iter().any(|e| (e.1 - e.0) * 4.0 < high - low)
}

pub fn render(table: &Table, spec: &SplitSpec, opts: &Options) -> Result<(Frame, SplitMeta)> {
    if opts.limit.is_some() {
        return Err(Error::new("--target works with one histogram only")
            .hint("drop --target, or drop --by"));
    }
    let inner = opts.content();
    let (mut frame, mut meta) = draw(table, spec, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        (frame, meta) = draw(table, spec, &inner.without_summary())?;
    }
    let by = opts.card(&mut frame);
    for panel in &mut meta.panels {
        panel.x += by;
        panel.y += by;
    }
    Ok((frame, meta))
}

/// The bins of a panel and how it is placed in them.
struct Shape {
    bins: Bins,
    cells: usize,
    counts: Vec<usize>,
    /// Values left out on either side: a long tail.
    below: usize,
    above: usize,
}

fn shape(values: &[f64], bins: Bins, cells: usize) -> Shape {
    let below = values.partition_point(|&v| v < bins.edge(0));
    let above = values.len() - values.partition_point(|&v| bins.reaches(v));
    let mut counts = vec![0usize; bins.count];
    for &v in &values[below..values.len() - above] {
        counts[bins.of(v)] += 1;
    }
    Shape {
        bins,
        cells,
        counts,
        below,
        above,
    }
}

/// The column a panel shows the values of, and the group it keeps to.
fn value_of(table: &Table, spec: &SplitSpec, name: &str) -> Option<(usize, Option<(usize, String)>)> {
    match &spec.groups {
        Groups::By { value, by } => Some((*value, Some((*by, name.to_string())))),
        Groups::Columns(all) => all.iter().find(|&&c| table.columns[c].name == name).map(|&c| (c, None)),
    }
}

fn draw(table: &Table, spec: &SplitSpec, opts: &Options) -> Result<(Frame, SplitMeta)> {
    let width = opts.width;
    let mut data = gather(table, &spec.groups);
    let names_of = |c: usize| table.columns[c].name.clone();
    let (title, first) = match &spec.groups {
        Groups::By { value, by } => (format!("{} by {}", names_of(*value), names_of(*by)), *value),
        Groups::Columns(all) => {
            let names: Vec<String> = all.iter().map(|&c| names_of(c)).collect();
            (names.join(", "), all[0])
        }
    };
    if data.groups.is_empty() {
        return Err(Error::new(format!("column '{}' has no numeric values to plot", names_of(first)))
            .hint("pick another column with -y"));
    }
    let title = opts.title.clone().unwrap_or(title);

    // The groups with the most values, in an order of their own or by median.
    // Those that were asked for are kept whatever their size.
    let size = |g: &Group| if opts.order.contains(&g.name) { f64::MAX } else { g.values.len() as f64 };
    let sizes: Vec<f64> = data.groups.iter().map(size).collect();
    let kept = fold::keep(&sizes, opts.top.unwrap_or(MOST).max(1));
    let mut all: Vec<Option<Group>> = data.groups.drain(..).map(Some).collect();
    let mut groups: Vec<Group> = kept.iter().filter_map(|&i| all[i].take()).collect();
    let left: Vec<Group> = all.into_iter().flatten().collect();
    if matches!(spec.groups, Groups::By { .. }) {
        let names: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        if opts.as_is {
            // As they come in the file.
        } else if let Some(places) = order::natural(&names) {
            let mut all: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
            groups = places.iter().filter_map(|&i| all[i].take()).collect();
        } else {
            let median = |g: &Group| percentile(&g.values, 0.5);
            groups.sort_by(|a, b| median(a).total_cmp(&median(b)));
        }
    }
    order::listed(&mut groups, &opts.order, |g| &g.name);

    let (unit, word) = match &opts.unit {
        Some(u) => {
            let symbol = Unit::from_symbol(u);
            (symbol, symbol.is_none().then(|| u.clone()).filter(|u| !u.is_empty()))
        }
        None => {
            let units: Vec<Option<Unit>> = match &spec.groups {
                Groups::By { value, .. } => vec![table.columns[*value].unit],
                Groups::Columns(all) => all.iter().map(|&c| table.columns[c].unit).collect(),
            };
            (units[0].filter(|u| units.iter().all(|v| *v == Some(*u))), None)
        }
    };
    let show = |v: f64| {
        let s = format_value(v);
        let s = unit.map_or(s.clone(), |u| u.apply(&s));
        word.as_ref().map_or(s.clone(), |w| format!("{s} {w}"))
    };

    let cells = width.saturating_sub(1).max(2);
    let own = matches!(spec.groups, Groups::Columns(_)) && apart(&groups);
    // A long tail: the same doubling bins for every group, as rows.
    let cuts = if own && !opts.log {
        None
    } else {
        let mut every: Vec<f64> = groups.iter().flat_map(|g| g.values.iter().copied()).collect();
        every.sort_by(f64::total_cmp);
        shaping(&every, spec.bins, false, opts)?.cuts
    };
    let bins_for = |span: &Span| {
        let bins = choose_bins(span, cells, spec.bins.map(|b| b.max(1)));
        let per = (cells / bins.count).clamp(1, MAX_CELLS_PER_BIN);
        (bins, per)
    };
    let shapes: Vec<Shape> = if own {
        groups
            .iter()
            .map(|g| {
                let (bins, cells) = bins_for(&Span::new(&g.values));
                shape(&g.values, bins, cells)
            })
            .collect()
    } else {
        let mut every: Vec<f64> = groups.iter().flat_map(|g| g.values.iter().copied()).collect();
        every.sort_by(f64::total_cmp);
        // A small group far out is no tail of the others: where most of a
        // group would be cut off, it is kept as if it stood alone.
        let mut span = Span::new(&every);
        let (mut low, mut high) = span.ends();
        for g in &groups {
            let ends = Span::new(&g.values).ends();
            if percentile(&g.values, 0.05) < low {
                low = low.min(ends.0);
            }
            if percentile(&g.values, 0.95) > high {
                high = high.max(ends.1);
            }
        }
        span.low_tail = (low > span.min).then_some(low);
        span.high_tail = (high < span.max).then_some(high);
        let (bins, cells) = bins_for(&span);
        groups.iter().map(|g| shape(&g.values, bins.clone(), cells)).collect()
    };
    let peaks: Vec<usize> = shapes
        .iter()
        .map(|s| s.counts.iter().copied().max().unwrap_or(0).max(1))
        .collect();
    let (least, most) = (
        peaks.iter().copied().min().unwrap_or(1),
        peaks.iter().copied().max().unwrap_or(1),
    );
    let shared = !spec.free && most <= least * UNLIKE;

    // Rows where all of them fit the lines asked for, and are not too many to
    // look down.
    let lines = cuts.as_ref().map_or(0, |c| groups.len() * (c.count() + 2));
    let fits = lines <= MOST_LINES && opts.height.is_none_or(|h| h >= lines + 6);
    if let Some(cuts) = cuts.filter(|_| fits) {
        return Ok(rows_of(table, spec, opts, &data, &groups, &left, cuts, &title, (unit, word.as_deref())));
    }

    // A few groups share the plot, a colour each, unless panels are asked for.
    let over = opts.as_asked
        && opts.surface == Surface::Colour
        && !(opts.apart || own || spec.free)
        && matches!(spec.groups, Groups::By { .. })
        && (2..=super::over::MOST).contains(&groups.len());

    let total: usize = groups.iter().map(|g| g.values.len()).sum();
    let mut parts = Vec::new();
    if matches!(spec.groups, Groups::By { .. }) {
        parts.push(format!("{} values", group_thousands(&total.to_string())));
    }
    if !own {
        let bins = &shapes[0].bins;
        parts.push(format!("bins of {}", show(scaled(bins.units, bins.exp))));
    }
    if over {
        parts.push("in each bin the smaller count stands in front".to_string());
    } else if groups.len() > 1 {
        let what = if shared { "one height scale" } else { "each at its own height" };
        parts.push(what.to_string());
    }
    if opts.live {
        parts.push("live".to_string());
    }

    let mut notes = Vec::new();
    let names: Vec<&str> = left.iter().map(|g| g.name.as_str()).collect();
    let values: usize = left.iter().map(|g| g.values.len()).sum();
    let values = format!("{} values", group_thousands(&values.to_string()));
    notes.extend(fold::note(&names, Some(&values), width));
    let cut = |of: fn(&Shape) -> usize| shapes.iter().map(of).sum::<usize>();
    let (below, above) = (cut(|s| s.below), cut(|s| s.above));
    let plural = |n: usize| if n == 1 { "value" } else { "values" };
    if own {
        if below + above > 0 {
            notes.push(format!("{} {} far out not drawn", below + above, plural(below + above)));
        }
    } else {
        let bins = &shapes[0].bins;
        let far = |f: fn(f64, f64) -> f64, of: fn(&[f64]) -> f64| {
            groups.iter().map(|g| of(&g.values)).reduce(f).unwrap_or(0.0)
        };
        if below > 0 {
            let min = show(far(f64::min, |v| v[0]));
            let edge = show(bins.edge(0));
            notes.push(format!("{below} {} below {edge} not shown (min {min})", plural(below)));
        }
        if above > 0 {
            let max = show(far(f64::max, |v| v[v.len() - 1]));
            let edge = show(bins.edge(bins.count));
            notes.push(format!("{above} {} above {edge} not shown (max {max})", plural(above)));
        }
    }
    match own {
        false => notes.extend(shapes[0].bins.closed_note()),
        true if shapes.iter().any(|s| s.bins.closed) => {
            notes.push("a largest value on the last edge is counted in the last bin".to_string());
        }
        true => {}
    }
    if data.missing > 0 {
        notes.push(format!("{} missing {} skipped", data.missing, plural(data.missing)));
    }
    if data.too_large > 0 {
        notes.push(format!("{} {} beyond 1e300 not shown", data.too_large, plural(data.too_large)));
    }
    notes.extend(table.notes.iter().cloned());

    let summary = opts.summary_lines(|| {
        if data.too_large > 0 || own {
            return String::new();
        }
        let all: Vec<(&str, &[f64])> =
            groups.iter().chain(&left).map(|g| (g.name.as_str(), g.values.as_slice())).collect();
        words::groups(&all, &show)
    });

    let labels = panel_labels(&groups, opts, &mut notes);
    // A line of numbers and the columns for each group, and the axis.
    let n = groups.len();
    let axes = if own { n } else { 1 };
    let tall = match opts.height {
        Some(h) => {
            let above = 2 + rows::lines(&parts, width) + summary.len();
            let after = rows::lines(&notes, width);
            let after = after + usize::from(after > 0);
            (h.saturating_sub(above + after + axes + n) / if over { 1 } else { n }).clamp(2, 40)
        }
        None if over => 12,
        None => match n {
            1 | 2 => 6,
            3 => 5,
            4 | 5 => 4,
            _ => 3,
        },
    };
    let body = if over { n + tall + axes } else { n * (1 + tall) + axes };
    let rows::Page { mut canvas, top } = rows::page(&title, &parts, &summary, body, &notes, width);

    let mut panels = Vec::with_capacity(n);
    let mut row = top;
    if over {
        for (i, (group, shape)) in groups.iter().zip(&shapes).enumerate() {
            head(&mut canvas, row + i, &format!("  {}", labels[i]), group, shape, &show);
            canvas.put(0, row + i, '■', Role::Mark, Some(i));
        }
        row += n;
        let counts: Vec<&[usize]> = shapes.iter().map(|s| s.counts.as_slice()).collect();
        super::over::paint(&mut canvas, (row, tall), &counts, shapes[0].cells, most);
    }
    for (i, (group, shape)) in groups.iter().zip(&shapes).enumerate() {
        if !over {
            head(&mut canvas, row, &labels[i], group, shape, &show);
            row += 1;
        }
        let full = if shared || over { most } else { peaks[i] };
        for (bin, &count) in shape.counts.iter().enumerate().filter(|_| !over) {
            let exact = count as f64 / full as f64 * (tall * 8) as f64;
            let eighths = (exact.round() as usize).max(usize::from(count > 0));
            for up in 0..eighths.div_ceil(8) {
                let fill = (eighths - up * 8).min(8);
                for k in 0..shape.cells {
                    let at = bin * shape.cells + k;
                    canvas.put(at, row + tall - 1 - up, LEVELS[fill - 1], Role::Mark, Some(0));
                }
            }
        }
        if opts.surface == Surface::Colour && !over {
            let w = shape.bins.count * shape.cells;
            paint_panel(&mut canvas, (0, row), w, tall, true);
        }
        if let Some((column, of)) = value_of(table, spec, &group.name) {
            let edges = (0..=shape.bins.count).map(|e| shape.bins.edge(e)).collect();
            let bins = Columns { column, edges, right: shape.bins.right, cells: shape.cells };
            let place = (0, row, shape.bins.count * shape.cells, tall);
            if !over {
                canvas.lies_under(place, crate::under::Panel { of, under: bins });
            } else if i == 0 {
                let groups = groups.iter().zip(&shapes).map(|(g, s)| (g.name.clone(), s.counts.clone())).collect();
                canvas.lies_under(place, super::over::Bins { under: bins, groups });
            }
        }
        panels.push(Panel {
            name: group.name.clone(),
            edges: (0..=shape.bins.count).map(|e| shape.bins.edge(e)).collect(),
            counts: shape.counts.clone(),
            cells_per_bin: shape.cells,
            x: 0,
            y: row,
            h: tall,
            full,
        });
        if !over || i + 1 == n {
            row += tall;
        }
        if own || i + 1 == n {
            for (edge, label) in edge_labels(&shape.bins, shape.cells, width) {
                let at = edge * shape.cells;
                canvas.put(at, row, '▏', Role::XTick, None);
                canvas.text(at + 1, row, &label, Role::XTick, None);
            }
            row += 1;
        }
    }

    let stats = if opts.stats {
        groups
            .iter()
            .zip(&shapes)
            .flat_map(|(g, s)| {
                let mut lines = numbers(&g.name, &g.values);
                lines.extend(humps(&s.bins, &s.counts, &g.values).map(|h| format!("{} {}", g.name, h.stat())));
                lines.push(format!("{} bins: {}", g.name, listed(&s.bins, &s.counts)));
                lines
            })
            .chain(left.iter().flat_map(|g| numbers(&g.name, &g.values)))
            .collect()
    } else {
        Vec::new()
    };
    Ok((rows::frame(canvas, notes, stats, opts), SplitMeta { panels }))
}

/// A histogram per group as rows of doubling bins, the same for all groups.
#[allow(clippy::too_many_arguments)]
fn rows_of(
    table: &Table,
    spec: &SplitSpec,
    opts: &Options,
    data: &Data,
    groups: &[Group],
    left: &[Group],
    cuts: Cuts,
    title: &str,
    (unit, word): (Option<Unit>, Option<&str>),
) -> (Frame, SplitMeta) {
    let width = opts.width;
    let all: Vec<Rows> = groups.iter().map(|g| Rows::new(&cuts, &g.values, unit)).collect();
    let label = all.first().map_or(0, Rows::label_width);
    let room = all
        .iter()
        .map(|r| r.room(label, width).unwrap_or((label + 1, 1)))
        .min_by_key(|r| r.1)
        .unwrap_or((label + 1, 1));
    let show = |v: f64| {
        let s = format_value(v);
        let s = unit.map_or(s.clone(), |u| u.apply(&s));
        word.map_or(s.clone(), |w| format!("{s} {w}"))
    };
    let peaks: Vec<usize> = all
        .iter()
        .map(|r| r.counts.iter().copied().max().unwrap_or(1).max(1))
        .collect();
    let most = peaks.iter().copied().max().unwrap_or(1);
    let shared = !spec.free && most <= peaks.iter().copied().min().unwrap_or(1) * UNLIKE;

    let total: usize = groups.iter().map(|g| g.values.len()).sum();
    let mut parts = Vec::new();
    if matches!(spec.groups, Groups::By { .. }) {
        parts.push(format!("{} values", group_thousands(&total.to_string())));
    }
    parts.push(cuts.said());
    if groups.len() > 1 {
        let what = if shared { "one bar scale" } else { "each on its own scale" };
        parts.push(what.to_string());
    }
    if opts.live {
        parts.push("live".to_string());
    }

    let plural = |n: usize| if n == 1 { "value" } else { "values" };
    let mut notes: Vec<String> = cuts.edge_note().map(str::to_string).into_iter().collect();
    notes.extend(cuts.least_note());
    let names: Vec<&str> = left.iter().map(|g| g.name.as_str()).collect();
    let values: usize = left.iter().map(|g| g.values.len()).sum();
    let values = format!("{} values", group_thousands(&values.to_string()));
    notes.extend(fold::note(&names, Some(&values), width));
    if data.missing > 0 {
        notes.push(format!("{} missing {} skipped", data.missing, plural(data.missing)));
    }
    if data.too_large > 0 {
        notes.push(format!("{} {} beyond 1e300 not shown", data.too_large, plural(data.too_large)));
    }
    notes.extend(table.notes.iter().cloned());

    let summary = opts.summary_lines(|| {
        if data.too_large > 0 {
            return String::new();
        }
        let all: Vec<(&str, &[f64])> =
            groups.iter().chain(left).map(|g| (g.name.as_str(), g.values.as_slice())).collect();
        words::groups(&all, &show)
    });

    let labels = panel_labels(groups, opts, &mut notes);
    let tall = cuts.count();
    let n = groups.len();
    let body = n * (1 + tall) + (n - 1);
    let rows::Page { mut canvas, top } = rows::page(title, &parts, &summary, body, &notes, width);
    let mut panels = Vec::with_capacity(n);
    let mut row = top;
    for (i, (group, bars)) in groups.iter().zip(&all).enumerate() {
        let median = percentile(&group.values, 0.5);
        let name = &labels[i];
        let numbers = format!(
            "{} {} · median {}",
            group_thousands(&group.values.len().to_string()),
            plural(group.values.len()),
            match unit {
                Some(u @ Unit::Prefix(_)) => {
                    let said = u.apply(&super::hist::money(median));
                    word.map_or(said.clone(), |w| format!("{said} {w}"))
                }
                _ => show(worked(&group.values, median).replace(',', "").parse().unwrap_or(median)),
            },
        );
        canvas.text(0, row, name, Role::Empty, None);
        canvas.text(str_width(name) + 2, row, &numbers, Role::Subtitle, None);
        row += 1;
        let full = if shared { most } else { peaks[i] };
        let lit: Vec<bool> = (0..tall).map(|b| b == cuts.of(median)).collect();
        bars.draw(&mut canvas, row, room, full, &lit, opts.surface);
        panels.push(Panel {
            name: group.name.clone(),
            edges: cuts.edges(),
            counts: bars.counts.clone(),
            cells_per_bin: 0,
            x: room.0,
            y: row,
            h: tall,
            full,
        });
        row += tall + 1;
    }

    let stats = if opts.stats {
        groups
            .iter()
            .zip(&all)
            .flat_map(|(g, bars)| {
                let mut lines = numbers(&g.name, &g.values);
                let held: Vec<String> = bars
                    .labels
                    .iter()
                    .zip(&bars.counts)
                    .filter(|(_, &c)| c > 0)
                    .map(|(l, c)| format!("{l}: {c}"))
                    .collect();
                lines.push(format!("{} bins: {}", g.name, held.join(", ")));
                lines
            })
            .chain(left.iter().flat_map(|g| numbers(&g.name, &g.values)))
            .collect()
    } else {
        Vec::new()
    };
    (rows::frame(canvas, notes, stats, opts), SplitMeta { panels })
}

/// `25–50: 2202, 50–75: 610`: the bins that hold anything.
fn listed(bins: &Bins, counts: &[usize]) -> String {
    let all: Vec<String> = counts
        .iter()
        .enumerate()
        .filter(|(_, &c)| c > 0)
        .map(|(i, c)| format!("{}–{}: {c}", edge_text(bins, i), edge_text(bins, i + 1)))
        .collect();
    all.join(", ")
}

fn panel_labels(groups: &[Group], opts: &Options, notes: &mut Vec<String>) -> Vec<String> {
    let cells = opts.width / 3;
    if opts.surface == Surface::Plain {
        let names: Vec<_> = groups.iter().map(|g| g.name.clone()).collect();
        rows::panel_labels(&names, cells, opts, notes)
    } else {
        groups.iter().map(|g| truncate(&g.name, cells)).collect()
    }
}

/// The name of a group and its numbers, as many as fit.
fn head(
    canvas: &mut crate::canvas::Canvas,
    row: usize,
    name: &str,
    group: &Group,
    shape: &Shape,
    show: &dyn Fn(f64) -> String,
) {
    let width = canvas.width;
    let n = group_thousands(&group.values.len().to_string());
    let most = shape.counts.iter().copied().max().unwrap_or(0);
    let mut at_most = shape.counts.iter().enumerate().filter(|(_, &c)| c == most);
    let fullest = at_most.next().filter(|_| at_most.next().is_none()).map(|(i, _)| {
        let (from, to) = (edge_text(&shape.bins, i), edge_text(&shape.bins, i + 1));
        format!("fullest bin {from}–{to} with {}", group_thousands(&most.to_string()))
    });
    let mut numbers = vec![
        format!("{n} {}", if group.values.len() == 1 { "value" } else { "values" }),
        format!("median {}", show(percentile(&group.values, 0.5))),
    ];
    numbers.extend(fullest);
    let room = width - str_width(name) - 2;
    while numbers.len() > 1 && str_width(&numbers.join(" · ")) > room {
        numbers.pop();
    }
    canvas.text(0, row, name, Role::Empty, None);
    canvas.text(str_width(name) + 2, row, &numbers.join(" · "), Role::Subtitle, None);
}
