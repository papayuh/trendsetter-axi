//! `trend pairs`: a scatterplot matrix of two to four columns of numbers. The
//! lower half holds a scatter of every pair, the diagonal how each column is
//! spread. A column has one domain wherever it is drawn: that of all its
//! values, not of those a pair happens to share.

use super::forms::{clean, columns_here, count, many, number, numeric, rows_left, Ask, Sheet, Units};
use super::{draw_plot, draw_rules, draw_x_axis, paint_panel, y_gutter, Options};
use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::data::Table;
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, full_grouped};
use crate::scale::{x_cells, y_linear, CellScale, YScale};
use crate::width::{str_width, truncate};

const LEAST: usize = 2;
const MOST: usize = 4;
/// The narrowest a panel can be and still show a shape and two ticks.
const PANEL: usize = 14;
/// Blank columns between two panels.
const GAP: usize = 2;
/// Rows of a panel, the row over it apart.
const ROWS: (usize, usize) = (5, 14);
/// A panel with more points than this has one dot for each, not four.
const DENSE: usize = 80;

/// One column: what it is called, and the values that can be drawn.
struct Variable {
    column: usize,
    name: String,
    values: Vec<f64>,
    domain: (f64, f64),
}

/// The rows that hold both `across` and `up`, which count in [`Plan::of`].
struct Pair {
    across: usize,
    up: usize,
    rows: Vec<(f64, f64)>,
}

/// What every panel shows, before anything is placed.
struct Plan {
    of: Vec<Variable>,
    /// Row by row down the lower half.
    pairs: Vec<Pair>,
}

fn plan(table: &Table, columns: &[usize]) -> Result<Plan> {
    let of = columns
        .iter()
        .map(|&column| {
            let name = clean(&table.columns[column].name);
            let values: Vec<f64> = (0..table.row_count).filter_map(|r| number(table, column, r)).collect();
            let domain = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |d, v| (d.0.min(*v), d.1.max(*v)));
            match values.is_empty() {
                true => Err(Error::new(format!("no pairs: {name} holds no number to draw"))),
                false => Ok(Variable { column, name, values, domain }),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let mut pairs = Vec::new();
    for up in 1..columns.len() {
        for across in 0..up {
            let both = |r| number(table, columns[across], r).zip(number(table, columns[up], r));
            pairs.push(Pair { across, up, rows: (0..table.row_count).filter_map(both).collect() });
        }
    }
    Ok(Plan { of, pairs })
}

/// The columns in the order they were named, or why they cannot be drawn.
fn chosen(table: &Table, ask: &Ask) -> Result<Vec<usize>> {
    let usage = "trend pairs FILE -y COL,COL,COL: two to four columns, drawn in that order";
    if let Some((flag, _)) = [("-x", ask.x), ("-z", ask.z), ("--by", ask.by)].into_iter().find(|f| f.1.is_some()) {
        return Err(Error::new(format!("{flag} does not work with pairs")).hint(usage));
    }
    if ask.ys.is_empty() {
        return Err(Error::new("pairs needs its columns named with -y").hint(usage).hint(columns_here(table)));
    }
    let columns: Vec<usize> = ask.ys.iter().map(|&y| numeric(table, y, "-y")).collect::<Result<_>>()?;
    if let Some(i) = (1..columns.len()).find(|&i| columns[..i].contains(&columns[i])) {
        let name = clean(&table.columns[columns[i]].name);
        return Err(Error::new(format!("pairs: {name} is named twice in -y")).hint(usage));
    }
    if !(LEAST..=MOST).contains(&columns.len()) {
        return Err(Error::new(format!("pairs takes two to four columns, -y names {}", columns.len()))
            .hint(usage)
            .hint("trend corr takes more, as one number for each pair"));
    }
    Ok(columns)
}

/// How many values lie in each run of `each` cells of the scale.
fn tally(values: &[f64], scale: &CellScale, each: usize) -> Vec<usize> {
    let mut bins = vec![0; scale.cells() / each];
    for &v in values {
        bins[scale.dot(v) / 2 / each] += 1;
    }
    bins
}

/// Cells to a bin: whole bins between two ticks, and no more of them than the
/// values can fill.
fn bin_cells(n: usize, scale: &CellScale) -> usize {
    let most = (2.0 * (n as f64).sqrt()).max(4.0) as usize;
    let per = scale.cells_per_step;
    (1..=per).find(|c| per.is_multiple_of(*c) && scale.cells() / c <= most).unwrap_or(per)
}

/// Columns standing on the last of `rows` rows.
fn draw_spread(canvas: &mut Canvas, (left, top): (usize, usize), rows: usize, bins: &[usize], each: usize) {
    let most = bins.iter().copied().max().unwrap_or(0).max(1);
    for (i, &n) in bins.iter().enumerate() {
        // Even one value is seen.
        let eighths = ((n * rows * 8) as f64 / most as f64).round() as usize;
        let eighths = if n > 0 { eighths.max(1) } else { 0 };
        for row in 0..rows {
            let glyph = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][eighths.saturating_sub(row * 8).min(8)];
            if glyph != ' ' {
                for k in 0..each {
                    canvas.put(left + i * each + k, top + rows - 1 - row, glyph, Role::Mark, Some(0));
                }
            }
        }
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let columns = chosen(table, ask)?;
    if opts.top.is_some() {
        return Err(Error::new("--top does not work with pairs").hint("name the columns to draw with -y"));
    }
    let Plan { of, pairs } = plan(table, &columns)?;
    let n = of.len();

    let title = opts.title.clone().unwrap_or_else(|| {
        let names: Vec<&str> = of.iter().map(|v| v.name.as_str()).collect();
        format!("{} against each other", names.join(", "))
    });
    let subtitle = vec![
        many(table.row_count, "row", "rows"),
        "every pair of columns, and on the diagonal how each is spread".to_string(),
    ];
    let mut notes = Vec::new();
    let held: Vec<usize> = pairs.iter().map(|p| p.rows.len()).collect();
    let (few, lots) = (held.iter().min().copied().unwrap_or(0), held.iter().max().copied().unwrap_or(0));
    if few < table.row_count {
        let span = if few == lots { count(few) } else { format!("{} to {}", count(few), count(lots)) };
        notes.push(format!("a scatter uses the rows that hold both its columns: {span} of {}", count(table.row_count)));
    }
    if !Units::of(table, None, opts).say("").is_empty() {
        notes.push("--unit is not shown: every column has its own".to_string());
    }
    notes.extend(table.notes.iter().cloned());

    // Every scale is made for the same rows and cells, so a column of panels
    // shares one x scale and a row of them one y scale.
    let usual = n * ((opts.width / n / 3).clamp(ROWS.0, ROWS.1) + 1) + 2;
    let room = rows_left(opts, &subtitle, &notes, usual);
    let rows = (room.saturating_sub(2) / n).saturating_sub(1);
    if rows < ROWS.0 {
        return Err(Error::new(format!("pairs of {n} columns does not fit in --height {}", opts.height.unwrap_or(0)))
            .hint("a greater --height, or fewer columns with -y"));
    }
    let ups: Vec<YScale> = of
        .iter()
        .map(|v| {
            let mut up = y_linear(v.domain.0, v.domain.1, rows, false).with_marks(Resolution::Braille);
            if let Some(unit) = table.columns[v.column].unit {
                up.apply_unit(unit);
            }
            up
        })
        .collect();
    // The first column has no y scale on show: its row holds its spread only.
    let left = ups[1..].iter().map(y_gutter).max().unwrap_or(0);
    let cells = (opts.width.saturating_sub(left) + GAP) / n;
    if cells < PANEL + GAP {
        let needed = left + n * (PANEL + GAP) - GAP;
        let fewer = if n > LEAST { ", or fewer columns with -y" } else { "" };
        return Err(Error::new(format!("pairs of {n} columns needs {needed} cells of width, here are {}", opts.width))
            .hint(format!("a greater -w{fewer}")));
    }
    let acrosses: Vec<CellScale> = of.iter().map(|v| x_cells(v.domain.0, v.domain.1, cells - GAP)).collect();
    let at = |j: usize| left + j * cells;
    // The rows of each row of panels, and where it starts: a row for the
    // counts, then the panels.
    let heights: Vec<usize> = (0..n).map(|i| if i == 0 { rows } else { ups[i].rows() }).collect();
    let starts: Vec<usize> = (0..n).map(|i| heights[..i].iter().sum::<usize>() + i).collect();
    let total = heights.iter().sum::<usize>() + n;

    let mut sheet = Sheet::new(&title, &subtitle, String::new, total + 2, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let colour = opts.surface == Surface::Colour;
    for (i, v) in of.iter().enumerate() {
        let (x, y) = (at(i), top + starts[i]);
        let said = format!("n {}", count(v.values.len()));
        let name = truncate(&v.name, (cells - GAP).saturating_sub(str_width(&said) + 1));
        canvas.text(x, y, &name, Role::Title, None);
        canvas.text(x + str_width(&name) + 1, y, &said, Role::Subtitle, None);
        let each = bin_cells(v.values.len(), &acrosses[i]);
        draw_spread(canvas, (x, y + 1), heights[i], &tally(&v.values, &acrosses[i], each), each);
        if colour {
            paint_panel(canvas, (x, y + 1), acrosses[i].cells(), heights[i], true);
        }
    }
    for pair in &pairs {
        let (across, up) = (&acrosses[pair.across], &ups[pair.up]);
        let (x, y) = (at(pair.across), top + starts[pair.up]);
        let said = format!("n {}", count(pair.rows.len()));
        if pair.across == 0 {
            // The name of the row's y axis, from over its labels on.
            let name = truncate(&of[pair.up].name, (left + cells - GAP).saturating_sub(str_width(&said) + 3));
            canvas.text(0, y, &format!("{name} ↑ {said}"), Role::Subtitle, None);
        } else {
            canvas.text(x, y, &said, Role::Subtitle, None);
        }
        let mut dots = Pixels::new(across.cells(), up.rows());
        for p in &pair.rows {
            let (px, py) = (across.dot(p.0), up.dot(p.1));
            match pair.rows.len() > DENSE {
                true => dots.set(px, py, 0),
                false => dots.dash(px, py, 0),
            }
        }
        match pair.across {
            0 => draw_plot(canvas, up, &dots, x, y + 1),
            _ => draw_rules(canvas, up, &dots, x, y + 1),
        }
        if colour {
            paint_panel(canvas, (x, y + 1), across.cells(), up.rows(), false);
        }
    }
    for (j, across) in acrosses.iter().enumerate() {
        draw_x_axis(canvas, &across.flags((cells - 1).min(opts.width - at(j))), at(j), top + total);
        let name = truncate(&of[j].name, cells - GAP - 2);
        canvas.text(at(j), top + total + 1, &format!("{name} →"), Role::Subtitle, None);
    }

    let mut stats = Vec::new();
    if opts.stats {
        for v in &of {
            let mean = v.values.iter().map(|x| x / v.values.len() as f64).sum::<f64>();
            stats.push(format!(
                "{}: n={} min={} max={} mean={}",
                v.name, v.values.len(), full_grouped(v.domain.0), full_grouped(v.domain.1), full_grouped(derived(mean))
            ));
        }
        for p in &pairs {
            stats.push(format!("{} ~ {}: n={}", of[p.across].name, of[p.up].name, p.rows.len()));
        }
    }
    Ok(sheet.done(stats, opts))
}
