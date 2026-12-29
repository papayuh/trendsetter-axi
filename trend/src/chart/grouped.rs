//! `bar -x CATEGORY --by GROUP`: under each category a bar for each group, all
//! on one scale. A pair with no rows says so and is not a zero.

use super::bar::{self, BarSpec};
use super::{order, rows, words, End, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::theme::Tone;
use crate::width::{str_width, truncate};
use std::collections::HashMap;

/// The most bars, and the most groups under one category.
const MOST_BARS: usize = 60;
const MOST_GROUPS: usize = 12;
const NAME_CELLS: usize = 28;

/// The distinct names of a column in the order of the rows, and each row's.
fn named(table: &Table, column: usize) -> (Vec<String>, Vec<usize>) {
    let mut names = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let of = (0..table.row_count)
        .map(|row| {
            let name = bar::name_of(&table.columns[column], row);
            *at.entry(name).or_insert_with_key(|name| {
                names.push(name.clone());
                names.len() - 1
            })
        })
        .collect();
    (names, of)
}

/// Draw a bar for each pair of `x` and `by`: the rows counted, or `value` added
/// up or averaged as for bars of one column. `given` keeps the file's order.
pub fn render(
    table: &Table,
    (x, by): (usize, usize),
    value: Option<usize>,
    given: bool,
    opts: &Options,
) -> Result<Frame> {
    let (categories, category) = named(table, x);
    let (groups, group) = named(table, by);
    if groups.len() > MOST_GROUPS || categories.len() * groups.len() > MOST_BARS {
        return Err(Error::new(format!(
            "too many bars: {} names of {} by {} of {}",
            categories.len(),
            table.columns[x].name,
            groups.len(),
            table.columns[by].name
        ))
        .hint("keep fewer rows with --where, or use trend heat"));
    }

    // Each pair is one name to the bars of one column, which add up, average or
    // pool a ratio as they always do.
    let mut paired = table.clone();
    paired.columns[x].kind = Kind::Text;
    for row in 0..table.row_count {
        paired.columns[x].values[row] = Value::Text(format!("{}:{}", category[row], group[row]));
    }
    let data = bar::gather(&paired, &BarSpec { name: x, value, sort: false }, usize::MAX, opts)?;
    let held: HashMap<&str, f64> = data.bars.iter().map(|b| (b.0.as_str(), b.1)).collect();
    let cell = |c: usize, g: usize| held.get(format!("{c}:{g}").as_str()).copied();

    let as_listed = |names: &[String]| (0..names.len()).collect::<Vec<_>>();
    let mut group_order = match order::natural(&groups).filter(|_| !given) {
        Some(places) => places,
        None => as_listed(&groups),
    };
    let lead = opts.leading();
    let mut category_order = if given {
        as_listed(&categories)
    } else if table.columns[x].kind == Kind::Time {
        let mut at = as_listed(&categories);
        at.sort_by_key(|&c| {
            (0..table.row_count)
                .filter(|&row| category[row] == c)
                .find_map(|row| match table.columns[x].values[row] {
                    Value::Time { ms, .. } => Some(ms),
                    _ => None,
                })
                .unwrap_or(i64::MAX)
        });
        at
    } else {
        order::natural(&categories).unwrap_or_else(|| {
            let best = |c: usize| {
                let held = (0..groups.len()).filter_map(|g| cell(c, g));
                match lead {
                    End::Highest => held.fold(f64::NEG_INFINITY, f64::max),
                    End::Lowest => -held.fold(f64::INFINITY, f64::min),
                }
            };
            let mut at = as_listed(&categories);
            at.sort_by(|&a, &b| best(b).total_cmp(&best(a)));
            at
        })
    };

    order::places_listed(&mut group_order, &opts.order, &groups);
    order::places_listed(&mut category_order, &opts.order, &categories);
    let pairs: Vec<(usize, usize)> = category_order
        .iter()
        .flat_map(|&c| group_order.iter().map(move |&g| (c, g)))
        .collect();
    let values: Vec<f64> = pairs.iter().filter_map(|&(c, g)| cell(c, g)).collect();
    let column = value.map(|v| &table.columns[v]);
    let unit = match &opts.unit {
        Some(u) => crate::num::Unit::from_symbol(u),
        None => column.and_then(|c| c.unit),
    };
    let mut written = bar::value_labels(&values, unit).into_iter();
    let labels: Vec<String> = pairs
        .iter()
        .map(|&(c, g)| match cell(c, g) {
            Some(_) => written.next().unwrap_or_default(),
            None => "no rows".to_string(),
        })
        .collect();

    let spaced = |c: usize| words::spaced(&table.columns[c].name, None);
    let what = match value {
        None => "rows".to_string(),
        Some(v) => format!("{}{}", if data.mean { "mean " } else if data.shared_rows > 0 { "total " } else { "" }, spaced(v)),
    };
    let title = opts
        .title
        .clone()
        .unwrap_or_else(|| format!("{what} by {} and {}", spaced(x), spaced(by)));
    let summary = opts.summary_lines(|| {
        let top = pairs
            .iter()
            .zip(&labels)
            .filter_map(|(&(c, g), label)| Some((cell(c, g)?, c, g, label)))
            .reduce(|a, b| {
                let better = match lead {
                    End::Highest => b.0 > a.0,
                    End::Lowest => b.0 < a.0,
                };
                if better { b } else { a }
            });
        top.map_or_else(String::new, |(_, c, g, label)| {
            let end = match lead {
                End::Highest => "highest",
                End::Lowest => "lowest",
            };
            let best = cell(c, g);
            let others = values.iter().filter(|&&v| Some(v) == best).count() - 1;
            let tied = match others {
                0 => String::new(),
                n => format!(" (and {n} more)"),
            };
            format!("{end}: {}, {} at {label}{tied}", categories[c], groups[g])
        })
    });

    let mut notes = bar::plain_notes(table);
    if data.shared_rows > 0 && data.ratio.is_none() {
        let held = pairs.iter().filter_map(|(c, g)| data.held.get(&format!("{c}:{g}")).copied());
        let note = bar::combined_note(data.mean, opts.combine != super::Combine::Auto, held);
        notes.push(bar::with_sum(note, column, opts));
    }
    for (n, why) in [(data.missing, "without a value"), (data.too_large, "beyond 1e300")] {
        if n > 0 {
            let s = if n == 1 { "" } else { "s" };
            notes.push(format!("{n} row{s} {why} skipped"));
        }
    }

    // A name for each category, then its groups, indented.
    let width = opts.width;
    let longest = groups.iter().map(|g| str_width(g)).max().unwrap_or(0);
    let names = (longest + 2).min(NAME_CELLS).min(width / 3);
    let mut shown = |values: &[String], cells, kind| {
        if opts.surface == Surface::Plain {
            let mut key = Vec::new();
            let labels = rows::panel_labels(values, cells, opts, &mut key);
            notes.extend(key.into_iter().map(|note| format!("{kind} {note}")));
            labels
        } else {
            values.iter().map(|name| truncate(name, cells)).collect()
        }
    };
    let category_labels = shown(&categories, width, "Category");
    let group_labels = shown(&groups, names.saturating_sub(2), "Group");
    // `[1]` may be wider than the name it stands for.
    let names = group_labels.iter().map(|l| str_width(l) + 2).max().unwrap_or(0).max(names);
    let said = labels.iter().map(|l| str_width(l)).max().unwrap_or(0);
    let cells = width.saturating_sub(names + said + 2).max(1);
    let below = values.iter().fold(0.0f64, |m, &v| m.max(-v));
    let above = values.iter().fold(0.0f64, |m, &v| m.max(v));
    let (most, room, zero) = bar::scale(below, above, cells);
    let lines = categories.len() * (groups.len() + 1);
    let mut page = rows::page(&title, &[], &summary, lines, &notes, width);
    let mut row = page.top;
    for (i, (&(c, g), label)) in pairs.iter().zip(&labels).enumerate() {
        if i % groups.len() == 0 {
            page.canvas.text(0, row, &category_labels[c], Role::Title, None);
            row += 1;
        }
        page.canvas.text(2, row, &group_labels[g], Role::Empty, None);
        let from = names + 1;
        if let Some(v) = cell(c, g) {
            // Eighths of a cell to the right of zero, whole cells to the left.
            let eighths = match v == 0.0 {
                true => 0,
                false => ((v.abs() / most * room * 8.0).round() as usize).max(1),
            };
            let paint = Role::Paint { fg: Tone::Series(g), bg: Tone::Ground };
            if v < 0.0 {
                let length = eighths.div_ceil(8).min(zero);
                for k in 0..length {
                    page.canvas.put(from + zero - 1 - k, row, '█', paint, Some(g));
                }
            } else {
                for k in 0..eighths.div_ceil(8).min(cells - zero) {
                    let part = (eighths - 8 * k).min(8);
                    let ink = ['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'][part - 1];
                    page.canvas.put(from + zero + k, row, ink, paint, Some(g));
                }
            }
        }
        page.canvas.text(width.saturating_sub(str_width(label)), row, label, Role::Empty, None);
        row += 1;
    }
    // What `--stats` says of the other bars: each one, in the order drawn.
    let stats = if opts.stats {
        pairs
            .iter()
            .zip(&labels)
            .map(|(&(c, g), label)| format!("{}, {}: {label}", categories[c], groups[g]))
            .collect()
    } else {
        Vec::new()
    };
    Ok(rows::frame(page.canvas, notes, stats, opts))
}

/// [`render`] as a card, like the other bars.
pub fn chart(
    table: &Table,
    columns: (usize, usize),
    value: Option<usize>,
    given: bool,
    opts: &Options,
) -> Result<Frame> {
    let mut frame = render(table, columns, value, given, &opts.content())?;
    opts.card(&mut frame);
    Ok(frame)
}
