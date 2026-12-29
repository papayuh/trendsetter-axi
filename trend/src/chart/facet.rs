//! Small multiples: one line panel per value of a column, all on the same
//! scales.

use super::line::{self, LineSpec, Series};
use super::{
    draw_header, draw_summary, draw_x_axis, header_rows, trace, wrap_notes, y_gutter, Options,
};
use crate::canvas::{Canvas, Pixels, Role};
use crate::data::Table;
use crate::error::Result;
use crate::frame::{Frame, Meta, PlotMeta, SeriesMeta, Surface};
use crate::num::{format_value, power_text, Unit};
use crate::scale::{place_ticks, PlacedTick, XScale, XTick, YScale};
use crate::under::{Axes, Panel};
use crate::width::{str_width, truncate};

#[derive(Debug, Clone)]
pub struct FacetSpec {
    pub x: usize,
    pub y: usize,
    /// One panel per distinct value of this column.
    pub facet: usize,
    /// Give each panel its own y scale (`--free`).
    pub free: bool,
}

const DEFAULT_TOP: usize = 12;
const MAX_COLUMNS: usize = 4;
const MIN_PANEL: usize = 18;
const GAP: usize = 3;
const MAX_FLAGS: usize = 3;

/// Panels per grid row: as many as fit (at most four), or one fewer when that
/// leaves the last row fuller. `gutter` columns go once per grid row, or once
/// per panel when `each` is set.
fn grid_columns(panels: usize, width: usize, gutter: usize, each: bool) -> usize {
    let (room, each) = if each {
        (width, gutter)
    } else {
        (width.saturating_sub(gutter), 0)
    };
    let fits = ((room + GAP) / (each + MIN_PANEL + GAP)).clamp(1, MAX_COLUMNS);
    let most = fits.min(panels.max(1));
    let empty = |c: usize| (c - panels % c) % c;
    if empty(most) > 1 && most > 1 && empty(most - 1) <= 1 {
        most - 1
    } else {
        most
    }
}

/// At most the first, middle and last of the ticks that fit, each with its
/// date context when that differs from the flag before.
fn few_flags(ticks: &[XTick], x: &XScale, limit: usize) -> Vec<PlacedTick> {
    let fitting = place_ticks(ticks, x, limit);
    let n = fitting.len();
    let mut keep: Vec<usize> = if n <= MAX_FLAGS {
        (0..n).collect()
    } else {
        vec![0, n / 2, n - 1]
    };
    keep.dedup();
    let mut context: Option<String> = None;
    let chosen: Vec<XTick> = keep
        .iter()
        .filter_map(|&i| ticks.iter().find(|t| t.value == fitting[i].value))
        .map(|t| {
            let mut t = t.clone();
            t.group = t.group_full.clone().filter(|g| context.as_ref() != Some(g));
            context = t.group_full.clone();
            t
        })
        .collect();
    place_ticks(&chosen, x, limit)
}

/// Whether shared scales flatten a panel: its largest value is under a quarter
/// of the largest of all.
fn dwarfed_panel(data: &line::Data) -> bool {
    let largest = data
        .series
        .iter()
        .filter_map(|s| s.drawn().map(|p| p.1).reduce(f64::max));
    let least = largest.clone().reduce(f64::min);
    let most = largest.reduce(f64::max);
    matches!((least, most), (Some(least), Some(most)) if most > 0.0 && least < most / 4.0)
}

pub fn render(table: &Table, spec: &FacetSpec, opts: &Options) -> Result<Frame> {
    let inner = opts.content();
    let mut frame = draw(table, spec, &inner)?;
    if inner.over_budget(frame.canvas.height) {
        frame = draw(table, spec, &inner.without_summary())?;
    }
    opts.card(&mut frame);
    Ok(frame)
}

fn draw(table: &Table, spec: &FacetSpec, opts: &Options) -> Result<Frame> {
    let line_spec = LineSpec {
        x: spec.x,
        ys: vec![spec.y],
        by: Some(spec.facet),
        auto_ys: false,
    };
    let mut data = line::gather(table, &line_spec, opts, DEFAULT_TOP)?;
    let (unit, unit_word) = line::units(table, &line_spec, opts);
    let width = opts.width;
    let panels = data.series.len();

    // The sentence speaks of every series, shown or not.
    let whole = line::whole(table, &line_spec, opts, &data);
    let summary =
        opts.summary_lines(|| line::sentence(whole.as_ref().unwrap_or(&data), &[], &[], unit, opts, true));
    let value = |v: f64| {
        let text = format_value(v);
        unit.map_or(text.clone(), |u: Unit| u.apply(&text))
    };
    let range = line::x_ends(&data.series);
    let at = |x: f64| line::short_x(&data.axis, range, x);
    line::keep_named(&mut data.series, &[], &summary, &value, &at);
    let summary_row = header_rows("shared scales") - 1;
    let head = header_rows("shared scales") + summary.len();

    let values = || data.series.iter().flat_map(|s| s.drawn());
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for (x, y) in values() {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let scale_of = |(lo, hi): (f64, f64), rows: usize| -> YScale {
        let mut y = line::line_scale(opts, lo, hi, rows);
        if let Some(u) = unit {
            y.apply_unit(u);
        }
        y
    };
    // One scale per panel; all the same unless `--free`. A panel with no data
    // takes the range of the whole.
    let scales = |rows: usize| -> Vec<YScale> {
        if !spec.free {
            return vec![scale_of((y0, y1), rows); panels];
        }
        data.series
            .iter()
            .map(|s| {
                let own = s
                    .drawn()
                    .map(|p| (p.1, p.1))
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                scale_of(own.unwrap_or((y0, y1)), rows)
            })
            .collect()
    };

    let title = opts.title.clone().unwrap_or_else(|| {
        format!(
            "{} by {}",
            super::words::for_people(&table.columns[spec.y].name, opts.unit.as_deref()),
            super::words::for_people(&table.columns[spec.facet].name, None)
        )
    });
    // With --height, shrink the panels until the grid is within budget.
    let mut rows = (width / 10).clamp(6, 10);
    // What `--stats` says of the distance from single values.
    let mut apart: Option<String>;
    let mut within: Option<String>;
    let (ys, gutter, columns, cells, ticks, note_list) = loop {
        let ys = scales(rows);
        let gutter = ys.iter().map(y_gutter).max().unwrap_or(0);
        let columns = grid_columns(panels, width, gutter, spec.free);
        // Columns taken by gutters, and by each further panel besides itself.
        let (fixed, between) = if spec.free {
            (gutter * columns, GAP + gutter)
        } else {
            (gutter, GAP)
        };
        let cells = (width.saturating_sub(fixed + GAP * (columns - 1)) / columns).max(1);
        let x = XScale {
            min: x0,
            max: x1,
            cells,
        };
        // Labels may run two cells into the gap, never off the chart.
        let last = gutter + (columns - 1) * (cells + between);
        let limit = (cells + 2).min(width.saturating_sub(last));
        let ticks = few_flags(&line::x_ticks(&data, &x, limit), &x, limit);
        let panel = |i: usize| std::slice::from_ref(&data.series[i]);
        let marks: Vec<line::Drawn> =
            ys.iter().enumerate().map(|(i, y)| line::mark_of(opts, panel(i), &x, y)).collect();
        // The note speaks of lines of dots when any panel has one.
        let mark = if marks.contains(&line::Drawn::Line) { line::Drawn::Line } else { marks[0] };
        let columns_in_panel = line::line_columns(opts, mark, cells);
        let shapes: Vec<line::Shape> = ys
            .iter()
            .enumerate()
            .map(|(i, y)| line::shape(panel(i), &x, y, opts, marks[i]))
            .collect();
        let shape = line::Shape {
            mean: shapes.iter().any(|s| s.mean),
            through: shapes.iter().all(|s| s.through),
            lone: true,
            own: [0, 1, 2, 3].map(|k| shapes.iter().any(|s| s.own[k])),
            marked: shapes.iter().map(|s| s.marked).sum(),
        };
        let words = line::column_words(mark, shape);
        // Panels whose line is a mean over faint values.
        let faint: Vec<bool> = data
            .series
            .iter()
            .zip(&marks)
            .map(|(s, &drawn)| drawn == line::Drawn::Line && trace::dense(s, &x))
            .collect();
        let any_faint = faint.contains(&true);
        let lines = mark == line::Drawn::Line;
        let counted = if lines { usize::MAX } else { columns_in_panel };
        let mut note_list = line::notes(table, &data, counted, true, words);
        if mark == line::Drawn::Line {
            line::joined_notes(&mut note_list, &data.series, &x);
        }
        // The panel whose marks are farthest from its values speaks for all.
        let nears: Vec<(&YScale, line::Drawn, line::Near)> = ys
            .iter()
            .enumerate()
            .filter_map(|(i, y)| {
                let drawn = marks[i];
                Some((y, drawn, line::near(panel(i), &x, y, opts, drawn)?))
            })
            .collect();
        let worth = |y: &YScale, rows: f64| (y.hi - y.lo) / y.body_rows as f64 * rows;
        let farthest = |among: &dyn Fn(line::Drawn, &line::Near) -> bool| {
            nears
                .iter()
                .filter(|n| among(n.1, &n.2))
                .max_by(|a, b| worth(a.0, a.2.rows).total_cmp(&worth(b.0, b.2.rows)))
        };
        let stroked: Vec<&YScale> = ys
            .iter()
            .enumerate()
            .filter(|(i, _)| matches!(marks[*i], line::Drawn::Strokes | line::Drawn::Line))
            .map(|(_, y)| y)
            .collect();
        let word = unit_word.as_deref();
        let most = data.series.iter().map(|s| s.drawn().count()).max().unwrap_or(0);
        let said = line::most_said(&data.series);
        let several = |near: &line::Near| most > columns_in_panel && near.dense && near.rows > 1.0;
        let instead = farthest(&|_, near| several(near)).and_then(|n| {
            let far = (0..ys.len())
                .map(|i| line::spread_of(panel(i), &x, &ys[i], opts, marks[i]))
                .fold(0.0, f64::max);
            line::spread_note(&said, columns_in_panel, shape, n.0, (n.2.rows, far), unit, word)
        });
        apart = None;
        within = None;
        if any_faint {
            // The other panels with a line, and the farthest one of them is.
            let (others, among): (Vec<&Series>, Vec<_>) = data
                .series
                .iter()
                .zip(&ys)
                .enumerate()
                .filter(|(i, _)| !faint[*i] && marks[*i] != line::Drawn::Area)
                .filter_map(|(i, (s, y))| {
                    let near = line::near(panel(i), &x, y, opts, marks[i])?;
                    Some((s, (y, near)))
                })
                .unzip();
            let worst = among
                .iter()
                .max_by(|a, b| worth(a.0, a.1.rows).total_cmp(&worth(b.0, b.1.rows)));
            let near = worst
                .filter(|_| !among.iter().any(|n| several(&n.1)))
                .filter(|_| !others.is_empty())
                .and_then(|n| line::near_note(n.0, n.1.rows, unit, word));
            let shows = data
                .series
                .iter()
                .zip(&ys)
                .enumerate()
                .any(|(i, (_, y))| faint[i] && trace::faint_shows(panel(i), &x, y));
            let means: Vec<&Series> =
                data.series.iter().zip(&faint).filter(|(_, &f)| f).map(|(s, _)| s).collect();
            within = near.map(|near| {
                let names: Vec<String> =
                    others.iter().map(|s| s.name.replace(char::is_control, " ")).collect();
                line::within_line(&near, &names.join(", "))
            });
            line::dense_notes(&mut note_list, &said, (&means, &others), None, false, false, shows);
        } else if let Some((note, far)) = instead {
            apart = Some(far);
            let start = format!("{said} in ");
            note_list.retain(|n| !n.starts_with(&start));
            note_list.insert(0, note);
        } else if !stroked.is_empty() {
            let past = farthest(&|drawn, near| drawn != line::Drawn::Area && near.rows > 0.5);
            let note = past.and_then(|n| line::near_note(n.0, n.2.rows, unit, word));
            let note = note.unwrap_or_else(|| line::row_note(&stroked, unit, word));
            within = Some(line::within_line(&note, ""));
        }
        if lines && !any_faint {
            if let Some(note) = line::exact_note(&data.series, &x, &said) {
                note_list.insert(0, note);
            }
        }
        let notes = wrap_notes(&note_list, width).len();
        let grid_rows = panels.div_ceil(columns);
        let axis = 1 + usize::from(ticks.iter().any(|t| t.group.is_some()));
        // A short last row puts flags under the row above it too.
        let flagged = 1 + usize::from(!panels.is_multiple_of(columns) && grid_rows > 1);
        let plot_rows: usize = ys
            .chunks(columns)
            .map(|row| 1 + row.iter().map(YScale::rows).max().unwrap_or(0))
            .sum();
        let total = head
            + plot_rows
            + (grid_rows - 1)
            + flagged * axis
            + notes
            + usize::from(notes > 0);
        match opts.height {
            Some(h) if total > h && rows > 3 => rows -= 1,
            _ => {
                break (ys, gutter, columns, cells, ticks, note_list);
            }
        }
    };
    let x = XScale {
        min: x0,
        max: x1,
        cells,
    };
    let step = cells + GAP + if spec.free { gutter } else { 0 };

    let mut subtitle = vec![line::x_range(&data)];
    subtitle.extend(unit_word.clone().filter(|u| !u.is_empty()));
    // Free panels carry their own power of ten in their headers.
    if !spec.free {
        subtitle.extend(ys[0].power.map(power_text));
    }
    if opts.log {
        subtitle.push("log scale".to_string());
    }
    subtitle.push(if spec.free {
        "each panel on its own scale".to_string()
    } else {
        "shared scales".to_string()
    });

    // Rows of the grid: header, plot, then flags where a panel needs them.
    let flagged = |i: usize| i + columns >= panels;
    let axis_rows = 1 + usize::from(ticks.iter().any(|t| t.group.is_some()));
    let mut tops = Vec::new();
    let mut at = head;
    for first in (0..panels).step_by(columns) {
        tops.push(at);
        let bottom = (first..(first + columns).min(panels))
            .map(|i| ys[i].rows() + if flagged(i) { axis_rows } else { 0 })
            .max()
            .unwrap_or(0);
        at += 1 + bottom + 1;
    }
    let below = at - 1;
    let note_lines = wrap_notes(&note_list, width);
    let height = if note_lines.is_empty() {
        below
    } else {
        below + 1 + note_lines.len()
    };

    let mut canvas = Canvas::new(width, height);
    draw_header(&mut canvas, &title, &opts.live_subtitle(&subtitle.join(" · ")));
    draw_summary(&mut canvas, &summary, summary_row);
    let mut plots = Vec::new();
    let mut merged_cells = 0;
    for (i, (series, y)) in data.series.iter().zip(&ys).enumerate() {
        let drawn = line::mark_of(opts, std::slice::from_ref(series), &x, y);
        let px = gutter + (i % columns) * step;
        let header = tops[i / columns];
        let top = header + 1;

        let value = series.drawn().last().map(|(_, v)| {
            let text = format_value(v);
            unit.map_or(text.clone(), |u: Unit| u.apply(&text))
        });
        let power = y.power.filter(|_| spec.free).map(power_text);
        let held = power.as_ref().map_or(0, |p| str_width(p) + 1);
        // In a narrow panel the name and power come before the last value.
        let least = str_width(&series.name).min(4);
        let value = value.filter(|v| str_width(v) + 1 + held + least <= cells);
        let taken = value.as_ref().map_or(0, |v| str_width(v) + 1) + held;
        let name = truncate(&series.name, cells.saturating_sub(taken).max(1));
        canvas.text(px, header, &name, Role::Empty, None);
        if let Some(p) = power {
            let at = px + str_width(&name) + 1;
            canvas.text(at, header, &p, Role::Subtitle, None);
        }
        if let Some(v) = value {
            let at = (px + cells).saturating_sub(str_width(&v));
            canvas.text(at, header, &v, line::label_role(drawn), Some(0));
        }

        let dots = line::fine(opts).then(|| {
            let mut dots = Pixels::new(cells, y.rows());
            line::draw_series(&mut dots, series, &x, y, 0);
            dots
        });
        if spec.free || i % columns == 0 {
            for tick in &y.ticks {
                let at = px.saturating_sub(1 + str_width(&tick.label));
                canvas.text(at, top + tick.row, &tick.label, Role::TickLabel, None);
            }
        }
        merged_cells += line::draw_marks(
            &mut canvas,
            std::slice::from_ref(series),
            dots.as_ref(),
            (&x, y),
            (px, top),
            opts,
        );

        let axis_row = top + y.rows();
        let x_ticks = if flagged(i) { ticks.clone() } else { Vec::new() };
        draw_x_axis(&mut canvas, &x_ticks, px, axis_row);
        let axes = Axes { across: Some(line::across(&data.axis, &x, spec.x)), ..Axes::default() };
        let of = Some((spec.facet, series.name.clone()));
        canvas.lies_under((px, top, cells, y.rows()), Panel { of, under: axes });
        plots.push(PlotMeta {
            x: px,
            y: top + 1,
            w: cells,
            h: y.body_rows,
            x_scale: x,
            y_scale: y.clone(),
            x_ticks,
            axis_row,
            series: vec![SeriesMeta {
                name: series.name.clone(),
                color: line::series_color(opts, drawn, 0),
            }],
        });
    }
    for (i, line) in note_lines.iter().enumerate() {
        canvas.text(0, below + 1 + i, line, Role::Note, None);
    }

    let stats = if opts.stats {
        let mut stats = line::stats(&data, unit);
        stats.extend(within);
        stats.extend(line::hints(&data, None));
        if !spec.free && dwarfed_panel(&data) {
            stats.push("hint: --free gives each panel its own scale".to_string());
        }
        stats.extend(apart);
        stats
    } else {
        Vec::new()
    };

    let meta = Meta {
        plots,
        notes: note_list,
        merged_cells,
        marks: Vec::new(),
        stats,
    };
    Ok(Frame {
        canvas,
        theme: opts.theme,
        surface: Surface::Plain,
        meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_shapes() {
        let shared = |n, width| grid_columns(n, width, 5, false);
        assert_eq!(shared(1, 200), 1);
        assert_eq!(shared(2, 200), 2);
        assert_eq!(shared(5, 200), 3);
        assert_eq!(shared(6, 200), 3);
        assert_eq!(shared(7, 200), 4);
        assert_eq!(shared(12, 200), 4);
        assert_eq!(shared(12, 80), 3);
        assert_eq!(shared(12, 41), 1);
        assert_eq!(shared(12, 44), 2);
        // A gutter on every panel leaves room for fewer.
        assert_eq!(grid_columns(12, 80, 6, true), 3);
        assert_eq!(grid_columns(12, 74, 6, true), 2);
    }
}
