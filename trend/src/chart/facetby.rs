//! `--facet` with several lines in each panel: a line per value of `--by`, or
//! per `-y` column, the panels one under the other on the same scales.

use super::group::GroupLabel;
use super::line::{self, LineSpec};
use super::{default_rows, draw_header, header_rows, wrap_notes, Options, Panel};
use crate::canvas::{Canvas, Role};
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta, Surface};

/// The most panels one chart holds.
const MOST: usize = 4;
/// Plot rows a panel has at least.
const LEAST_ROWS: usize = 5;

/// The names in a column in the order they come, each with its rows.
fn split(table: &Table, column: usize, rows: &[usize]) -> Vec<(GroupLabel, Vec<usize>)> {
    let mut found: Vec<(GroupLabel, Vec<usize>)> = Vec::new();
    for &row in rows {
        let key = GroupLabel::of(&table.columns[column], row);
        match found.iter_mut().find(|f| f.0 == key) {
            Some(f) => f.1.push(row),
            None => found.push((key, vec![row])),
        }
    }
    found
}

fn only(table: &Table, rows: &[usize]) -> Table {
    let mut part = table.clone();
    for column in &mut part.columns {
        column.values = rows.iter().map(|&r| column.values[r].clone()).collect();
    }
    if part.lines.len() == table.row_count {
        part.lines = rows.iter().map(|&r| table.lines[r]).collect();
    }
    part.row_count = rows.len();
    part
}

/// The panels: a name and its rows, where every panel has its lines in the same
/// order, so that a line has one colour in all of them.
fn parts(table: &Table, spec: &LineSpec, facet: usize) -> Result<Vec<(String, Table)>> {
    let has_value = |row: &usize| spec.ys.iter().any(|&y| matches!(table.columns[y].values[*row], Value::Num(_)));
    let rows: Vec<usize> = (0..table.row_count).filter(has_value).collect();
    let panels = split(table, facet, &rows);
    let name = |key: &GroupLabel, column: usize| key.clone().caption(&table.columns[column]).replace(char::is_control, " ");
    if panels.len() > MOST {
        let column = &table.columns[facet].name;
        return Err(Error::new(format!("{} panels of several lines: at most {MOST} fit", panels.len()))
            .hint(format!("pick some with --where '{column}=VALUE', once for each, or drop --by")));
    }
    let lines = spec.by.map(|by| split(table, by, &rows)).unwrap_or_default();
    let mut out = Vec::new();
    for (key, rows) in &panels {
        let mut sorted = Vec::new();
        for (line, _) in &lines {
            let by = spec.by.unwrap_or(facet);
            let own = rows.iter().copied().filter(|&r| GroupLabel::of(&table.columns[by], r) == *line);
            let before = sorted.len();
            sorted.extend(own);
            if sorted.len() == before {
                return Err(Error::new(format!("{} has no rows of {}", name(key, facet), name(line, by)))
                    .hint("each panel needs every line: leave one out with --where, or drop --facet"));
            }
        }
        let rows = if lines.is_empty() { rows } else { &sorted };
        out.push((name(key, facet), only(table, rows)));
    }
    Ok(out)
}

/// Several rows of one line at one x become their mean, as on one plot. The
/// note says of how many.
fn means(parts: &mut [(String, Table)], spec: &LineSpec, x_name: &str) -> Option<String> {
    let by = spec.by?;
    let mut said: Vec<String> = Vec::new();
    for (_, part) in parts.iter_mut() {
        part.notes.clear();
        if super::groupmeans::apply(part, spec.x, by, spec.ys[0]) {
            said.extend(part.notes.first().cloned());
        }
    }
    let first = said.first()?.clone();
    let same = said.len() == parts.len() && said.iter().all(|s| *s == first);
    Some(if same { first } else { format!("mean of the rows at each {x_name}") })
}

/// `raw` keeps rows that share an x apart.
pub fn render(
    table: &Table,
    spec: &LineSpec,
    facet: usize,
    (free, raw): (bool, bool),
    opts: &Options,
) -> Result<Frame> {
    let mut parts = parts(table, spec, facet)?;
    let x_name = table.columns[spec.x].name.replace(char::is_control, " ");
    let note = if raw { None } else { means(&mut parts, spec, &x_name) };
    let opts = &Options { group_means: note.is_some(), ..opts.clone() };
    let notes: Vec<String> = note.into_iter().chain(table.notes.iter().cloned()).collect();
    let inner = opts.content();
    let words = {
        let word = |c: usize| super::words::for_people(&table.columns[c].name, None);
        let ys: Vec<String> = spec.ys.iter().map(|&y| word(y)).collect();
        format!("{} by {}", ys.join(", "), word(facet))
    };
    let mut frame = draw(&parts, spec, (&words, &notes), free, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        frame = draw(&parts, spec, (&words, &notes), free, &inner.without_summary())?;
    }
    opts.card(&mut frame);
    Ok(frame)
}

/// The largest value drawn in a panel, whatever its sign.
fn most(part: &Table, spec: &LineSpec) -> f64 {
    let values = spec.ys.iter().flat_map(|&y| &part.columns[y].values);
    values.fold(0.0, |m, v| if let Value::Num(v) = v { v.abs().max(m) } else { m })
}

fn draw(
    parts: &[(String, Table)],
    spec: &LineSpec,
    (title, notes): (&str, &[String]),
    free: bool,
    opts: &Options,
) -> Result<Frame> {
    let count = parts.len();
    let rows = match opts.height {
        // Heads, gaps and the axis come out of the height first.
        Some(h) => h.saturating_sub(6 + 3 * count) / count.max(1),
        None => default_rows(opts.width) / count.max(1) + 2,
    };
    let rows = rows.max(LEAST_ROWS);
    // Panels on their own scales may hold unlike things. Where some fit a
    // percent and others go past 100, those are no percents.
    let percent = opts.unit.as_deref().is_some_and(|u| u.trim_start().starts_with('%'))
        && parts.iter().any(|(_, part)| most(part, spec) <= 100.0);
    let drawn = |panel: Panel, part: &Table| {
        // A leader takes the first colour: each panel would have its own.
        let mut own = Options { lead: None, better: None, ..opts.clone() };
        if free && percent && most(part, spec) > 100.0 {
            own.unit = None;
        }
        let own = Options { panel: Some(panel), height: None, title: None, overlay: true, ..own };
        line::draw_panel(part, spec, &own)
    };
    // Once freely, to learn what room each needs; then all alike.
    let first = Panel { rows, left: 0, cells: 0, x: (0.0, 0.0), y: None };
    let infinite = (f64::INFINITY, f64::NEG_INFINITY);
    let mut common = Panel { rows, left: 0, cells: 0, x: infinite, y: None };
    let mut end = usize::MAX;
    let mut tall = infinite;
    for (_, part) in parts {
        let frame = drawn(first, part)?;
        let plot = &frame.meta.plots[0];
        common.left = common.left.max(plot.x);
        end = end.min(plot.x + plot.w);
        common.x = (common.x.0.min(plot.x_scale.min), common.x.1.max(plot.x_scale.max));
        let ys = if spec.by.is_some() { &spec.ys[..1] } else { &spec.ys[..] };
        for column in ys.iter().map(|&y| &part.columns[y]) {
            for value in &column.values {
                if let Value::Num(v) = value {
                    tall = (tall.0.min(*v), tall.1.max(*v));
                }
            }
        }
    }
    common.cells = end.saturating_sub(common.left).max(8);
    common.y = (!free && tall.0 <= tall.1).then_some(tall);

    let mut frames = Vec::new();
    let mut said = Vec::new();
    let mut head_line = Vec::new();
    for (name, part) in parts {
        let frame = drawn(common, part)?;
        let (subtitle, sentence) = match &frame.meta.notes[..] {
            [subtitle, sentence, ..] => (subtitle.clone(), sentence.clone()),
            _ => (String::new(), String::new()),
        };
        head_line.push(subtitle);
        if opts.summary && !sentence.is_empty() {
            said.push(format!("{name}: {sentence}"));
        }
        frames.push(frame);
    }
    let said: Vec<String> = said.into_iter().filter(|s| s.chars().count() <= super::HEADLINE).collect();
    let lines: Vec<String> =
        said.iter().flat_map(|s| wrap_notes(std::slice::from_ref(s), opts.width)).collect();
    let title = opts.title.clone().unwrap_or_else(|| title.to_string());
    let scales = if free { "each panel on its own scale" } else { "shared scales" };
    let subtitle = match head_line.first() {
        Some(s) if !s.is_empty() && head_line.iter().all(|o| o == s) => format!("{s} · {scales}"),
        _ => scales.to_string(),
    };

    // Each panel: a gap, its name, then its rows; the last one with the axis.
    let head = header_rows(&subtitle) + lines.len();
    let heights: Vec<usize> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| if i + 1 == count { f.canvas.height } else { f.meta.plots[0].axis_row })
        .collect();
    let foot = wrap_notes(notes, opts.width);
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
        canvas.text(0, at, &parts[i].0, Role::Empty, None);
        at += 1;
        canvas.paste(&frame.canvas, heights[i], at);
        for mut plot in frame.meta.plots.drain(..) {
            plot.y += at;
            plot.axis_row += at;
            meta.plots.push(plot);
        }
        meta.stats.extend(frame.meta.stats.drain(..).map(|s| format!("{}: {s}", parts[i].0)));
        meta.merged_cells += frame.meta.merged_cells;
        at += heights[i] + 1;
    }
    for (i, line) in foot.iter().enumerate() {
        canvas.text(0, at + i, line, Role::Note, None);
    }
    meta.notes = foot;
    Ok(Frame { canvas, theme: opts.theme, surface: Surface::Plain, meta })
}
