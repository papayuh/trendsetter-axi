//! Several measures, each in its own unit: a panel apiece over one time axis,
//! each the chart its column would be by itself.

use super::line::{self, LineSpec};
use super::lost;
use super::{default_rows, draw_header, header_rows, wrap_notes, Options, Panel};
use crate::canvas::{Canvas, Role};
use crate::num::Unit;
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};
use crate::data::Table;

/// The most panels one chart holds.
const MOST: usize = 4;
/// Plot rows a panel has at least.
const LEAST_ROWS: usize = 5;
/// Medians this many times apart do not share a scale.
const APART: f64 = 4.0;

/// Whether a sentence begins with the name of its series, or with the name
/// without its last word, which says the unit.
fn named(sentence: &str, name: &str) -> bool {
    let short = name.rsplit_once(' ').map_or(name, |n| n.0);
    [name, short].iter().any(|n| sentence.strip_prefix(n).is_some_and(|rest| rest.starts_with(' ')))
}

/// Whether the `-y` columns of `spec` want panels: they were asked for, nothing
/// puts them on one scale, and their units or sizes differ.
pub(super) fn wanted(table: &Table, spec: &LineSpec, opts: &Options) -> Result<bool> {
    if opts.overlay {
        return Ok(false);
    }
    let one_scale = opts.index || opts.since.is_some() || opts.level.is_some() || opts.diagonal;
    let other = opts.log || opts.versus || opts.cumulative || opts.pooled || opts.rows.is_some() || opts.live;
    if spec.ys.len() < 2 || spec.by.is_some() || spec.auto_ys || one_scale || other {
        return Ok(false);
    }
    let mut units = Vec::new();
    let mut sizes = Vec::new();
    let mut columns: Vec<Vec<(f64, f64)>> = Vec::new();
    for &y in &spec.ys {
        let one = one_column(spec, y);
        units.push(line::units(table, &one, opts).0);
        let data = line::gather(table, &one, opts, 1)?;
        columns.push(data.series.iter().flat_map(|s| s.drawn()).collect());
        let mut values: Vec<f64> = columns[columns.len() - 1].iter().map(|p| p.1.abs()).collect();
        values.sort_by(f64::total_cmp);
        sizes.extend(values.get(values.len() / 2).copied().filter(|&v| v > 0.0));
    }
    let ends: Vec<Option<&str>> = spec.ys.iter().map(|&y| unit_word(&table.columns[y].name)).collect();
    let named = ends.iter().all(|e| e.is_some() && *e == ends[0]);
    let is_percent = |i: usize| {
        let lower = table.columns[spec.ys[i]].name.trim().to_lowercase();
        units[i] == Some(Unit::Percent)
            || lower.ends_with("_pct")
            || lower.ends_with("_percent")
            || lower.ends_with('%')
            || lower.ends_with("(%)")
    };
    let same_unit = units.iter().all(|u| u.is_some() && *u == units[0]);
    let (low, high) = crate::stats::range(sizes.iter().copied());
    // Names that say nothing of a measure (`a`, `China`) are taken for things
    // of one kind, however far apart their sizes.
    let bare = ends.iter().all(Option::is_none) && units.iter().all(Option::is_none);
    let names = spec.ys.iter().map(|&y| table.columns[y].name.as_str());
    let far = !bare && !one_measure(names) && sizes.len() > 1 && high > low * 8.0 && !total_among(&columns);
    let split_percent = (0..spec.ys.len()).any(is_percent) && !(0..spec.ys.len()).all(is_percent);
    let known_unit = |w: &str| {
        matches!(
            w.to_lowercase().as_str(),
            "c" | "f" | "k" | "w" | "kw" | "kwh" | "mw" | "v" | "a" | "ms" | "s" | "sec"
                | "secs" | "us" | "ns" | "b" | "kb" | "mb" | "gb" | "tb" | "pct" | "percent"
                | "usd" | "eur" | "gbp" | "kg" | "g" | "lb" | "km" | "mi" | "m" | "cm" | "mm"
                | "m2" | "m3" | "km2" | "hz" | "rpm" | "px" | "min" | "mins" | "hr" | "hrs"
                | "hours" | "days" | "bpm"
        )
    };
    let unit_suffixes: Vec<Option<String>> = ends
        .iter()
        .map(|e| e.filter(|w| known_unit(w)).map(|w| w.to_lowercase()))
        .collect();
    let split_suffix = (opts.unit.is_none() || opts.unit.as_deref().is_some_and(|u| u.contains('/')))
        && unit_suffixes
            .iter()
            .flatten()
            .any(|e| Some(e) != unit_suffixes.iter().flatten().next());
    let mixed = units.iter().flatten().any(|u| Some(*u) != units.iter().flatten().next().copied());
    let existing = opts.unit.is_none()
        && !named
        && !same_unit
        && !bare
        && (mixed || (sizes.len() > 1 && high > low * APART && !total_among(&columns)));
    if !(far || split_percent || split_suffix || existing) {
        return Ok(false);
    }
    if spec.ys.len() > MOST {
        // Too many for panels: size alone does not stop one plot.
        if !(split_percent || split_suffix || existing) {
            return Ok(false);
        }
        return Err(Error::new(format!(
            "{} columns that do not share a scale: a panel apiece would be too small",
            spec.ys.len()
        ))
        .hint(match opts.unit {
            Some(_) => format!("name at most {MOST} with -y"),
            None => format!("name at most {MOST} with -y, or give --unit where they share one"),
        }));
    }
    Ok(true)
}

/// Whether the names differ only in which figure of one measure they are:
/// `p50_ms` and `p99_ms`, `min_load` and `max_load`.
fn one_measure<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let rest = |name: &str| {
        let words: Vec<String> = name.to_lowercase().split(['_', ' ']).map(str::to_string).collect();
        let figure = |w: &String| {
            matches!(w.as_str(), "min" | "max" | "mean" | "avg" | "median")
                || w.strip_prefix('p').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        };
        let others: Vec<String> = words.iter().filter(|w| !figure(w)).cloned().collect();
        (others.len() < words.len()).then_some(others)
    };
    let all: Vec<_> = names.map(rest).collect();
    all.iter().all(|r| r.is_some() && *r == all[0])
}

/// Whether one column is the others added up, row by row: parts and their
/// total are read on one scale.
fn total_among(columns: &[Vec<(f64, f64)>]) -> bool {
    columns.len() > 2
        && (0..columns.len()).any(|total| {
            let held = |x: f64, column: &[(f64, f64)]| {
                column.binary_search_by(|p| p.0.total_cmp(&x)).ok().map(|i| column[i].1)
            };
            let rows = &columns[total];
            let adds = rows.iter().filter(|&&(x, v)| {
                let others = columns.iter().enumerate().filter(|c| c.0 != total);
                let sum: Option<f64> = others.map(|c| held(x, c.1)).sum();
                sum.is_some_and(|sum| (sum - v).abs() <= v.abs() * 0.005)
            });
            adds.count() * 10 >= rows.len() * 9 && !rows.is_empty()
        })
}

/// The unit a header names at its end: `latency_ms`, `weight (kg)`.
fn unit_word(name: &str) -> Option<&str> {
    let bracket = name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map(|p| p.1);
    bracket.or_else(|| name.rsplit_once('_').map(|p| p.1))
}

fn one_column(spec: &LineSpec, y: usize) -> LineSpec {
    LineSpec { x: spec.x, ys: vec![y], by: None, auto_ys: false }
}

/// What a panel says of itself: its name, how its line is made and what
/// happened to it.
struct Said {
    name: String,
    how: String,
    sentence: String,
}

pub(super) fn draw(table: &Table, spec: &LineSpec, opts: &Options) -> Result<Frame> {
    let count = spec.ys.len();
    let rows = match opts.height {
        // Heads, gaps and the axis come out of the height first.
        Some(h) => h.saturating_sub(6 + 3 * count) / count,
        None => default_rows(opts.width) / count + 2,
    };
    let rows = rows.max(LEAST_ROWS);
    let drawn = |panel: Panel, y: usize| {
        let own = Options { panel: Some(panel), height: None, title: None, ..opts.clone() };
        line::draw_panel(table, &one_column(spec, y), &own)
    };
    // Once freely, to learn what room each needs; then all alike.
    let free = Panel { rows, left: 0, cells: 0, x: (0.0, 0.0), y: None };
    let mut common = Panel { rows, left: 0, cells: usize::MAX, x: (f64::INFINITY, f64::NEG_INFINITY), y: None };
    let mut end = usize::MAX;
    for &y in &spec.ys {
        let frame = drawn(free, y)?;
        let plot = &frame.meta.plots[0];
        common.left = common.left.max(plot.x);
        end = end.min(plot.x + plot.w);
        common.x = (common.x.0.min(plot.x_scale.min), common.x.1.max(plot.x_scale.max));
    }
    common.cells = end.saturating_sub(common.left).max(8);
    let mut frames = Vec::new();
    let mut said = Vec::new();
    let mut range = String::new();
    for &y in &spec.ys {
        let frame = drawn(common, y)?;
        let name = table.columns[y].name.replace(['_'], " ");
        let name = name.replace(char::is_control, " ");
        let (subtitle, sentence) = match &frame.meta.notes[..] {
            [subtitle, sentence, ..] => (subtitle.clone(), sentence.clone()),
            _ => (String::new(), String::new()),
        };
        let mut parts = subtitle.split(" · ");
        range = parts.next().unwrap_or_default().to_string();
        let how: Vec<&str> = parts.filter(|p| !p.starts_with("dots")).collect();
        said.push(Said { name, how: how.join(" · "), sentence });
        frames.push(frame);
    }
    // The clear changes first.
    let still = |s: &Said| s.sentence.is_empty() || s.sentence.starts_with("no clear change");
    let mut order: Vec<&Said> = said.iter().collect();
    order.sort_by_key(|s| still(s));
    let sentences: Vec<String> = order
        .iter()
        .filter(|s| opts.summary && !s.sentence.is_empty())
        .map(|s| match () {
            _ if still(s) => format!("{}: no clear change", s.name),
            _ if named(&s.sentence, &s.name) => s.sentence.clone(),
            _ => format!("{}: {}", s.name, s.sentence),
        })
        // With the name before it a path may be too long to say where it ends.
        .map(|s| match s.split_once(", ends at ") {
            Some((path, _)) if s.chars().count() > super::HEADLINE => path.to_string(),
            _ => s,
        })
        .filter(|s| s.chars().count() <= super::HEADLINE)
        .collect();
    let lines: Vec<String> =
        sentences.iter().flat_map(|s| wrap_notes(std::slice::from_ref(s), opts.width)).collect();
    let title = opts.title.clone().unwrap_or_else(|| {
        said.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
    });
    let shared = said.windows(2).all(|w| w[0].how == w[1].how);
    let subtitle = match said.first() {
        Some(first) if shared && !first.how.is_empty() => format!("{range} · {}", first.how),
        _ => range,
    };
    // Each panel: a gap, its name, then its rows; the last one with the axis.
    let head = header_rows(&subtitle) + lines.len();
    let heights: Vec<usize> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| match i + 1 == count {
            true => f.canvas.height,
            false => f.meta.plots[0].axis_row,
        })
        .collect();
    // A sign for rows without a value is said once, under them all.
    let lost = frames.iter().any(|f| {
        (0..f.canvas.height).any(|y| f.canvas.row(y).iter().any(|c| c.ch == lost::SIGN))
    });
    let mut foot_notes = vec!["each panel on its own scale".to_string()];
    if lost {
        foot_notes.push(format!("{} under a panel: rows with no value", lost::SIGN));
    }
    let foot = wrap_notes(&foot_notes, opts.width);
    let height = head + heights.iter().map(|h| h + 2).sum::<usize>() - 1;
    let height = height + if foot.is_empty() { 0 } else { foot.len() + 1 };
    let mut canvas = Canvas::new(opts.width, height);
    draw_header(&mut canvas, &title, &subtitle);
    for (i, line) in lines.iter().enumerate() {
        canvas.text(0, header_rows(&subtitle) - 1 + i, line, Role::Summary, None);
    }
    let mut meta = Meta::default();
    let mut at = head;
    for (i, mut frame) in frames.into_iter().enumerate() {
        let one = &said[i];
        let name = match shared || one.how.is_empty() {
            true => one.name.clone(),
            false => format!("{} · {}", one.name, one.how),
        };
        canvas.text(0, at, &name, Role::Subtitle, None);
        at += 1;
        canvas.paste(&frame.canvas, heights[i], at);
        for mut plot in frame.meta.plots.drain(..) {
            plot.y += at;
            plot.axis_row += at;
            meta.plots.push(plot);
        }
        if i == 0 {
            meta.marks = std::mem::take(&mut frame.meta.marks);
        }
        meta.stats.extend(frame.meta.stats.drain(..).map(|s| format!("{}: {s}", one.name)));
        meta.merged_cells += frame.meta.merged_cells;
        at += heights[i] + 1;
    }
    for (i, line) in foot.iter().enumerate() {
        canvas.text(0, at + i, line, Role::Note, None);
    }
    meta.notes = foot;
    Ok(Frame { canvas, theme: opts.theme, surface: Surface::Plain, meta })
}
