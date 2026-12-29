//! Ridges: the smoothed density of each group on a line of its own, each a
//! little over the one before it, as a row of hills.
//!
//! A hill has the colour of its median on the heat ramp, and a rim of panel
//! keeps it off the one behind it. Plain text has no tones: there the hills
//! stand apart.

use std::collections::HashMap;
use std::ops::Range;

use super::board::Reach;
use super::dist::{self, Band, Density, Line, Set, Texture};
use super::{rows, Options};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::{short, Hits};
use crate::theme::Tone;
use crate::under::edges;

/// One hill: the canvas row it stands on, and the eighths of a row it is high
/// in each panel cell.
#[derive(Debug, Clone)]
pub struct Hill {
    pub name: String,
    pub row: usize,
    pub eighths: Vec<usize>,
    pub density: Vec<Option<f64>>,
}

#[derive(Debug, Clone)]
pub struct RidgeMeta {
    pub x: usize,
    pub reach: Reach,
    pub hills: Vec<Hill>,
    /// The rows from one hill's foot to the next one's.
    pub step: usize,
}

/// The rows from foot to foot; a hill is up to twice that high in colour.
const SIZES: [Band; 3] =
    [Band { rows: 4, gap: 0 }, Band { rows: 3, gap: 0 }, Band { rows: 2, gap: 0 }];
const USUAL: usize = 30;
const MOST: usize = 24;
/// How many times the lowest peak the highest may be on one density scale.
const APART: f64 = 4.0;

pub fn render(set: Set, opts: &Options) -> Result<(Frame, RidgeMeta)> {
    if set.split() {
        return Err(Error::new("a ridge chart has one shape per group: it takes no second split")
            .hint("drop --by, or use trend violin for two halves"));
    }
    let inner = opts.content();
    let (mut frame, mut meta) = dist::within(&inner, |opts, less| draw(set.clone(), opts, less));
    let by = opts.card(&mut frame);
    meta.x += by;
    for hill in &mut meta.hills {
        hill.row += by;
    }
    Ok((frame, meta))
}

/// A median's place on the axis.
fn place(set: &Set, v: f64) -> f64 {
    if set.log { v.log10() } else { v }
}

/// The middle of the ramp: its first steps are close to the panel, and the
/// median would not show on its last.
fn tone_of(part: f64) -> Tone {
    Tone::Heat((70.0 + 121.0 * part).round() as u8, false)
}

fn draw(mut set: Set, opts: &Options, less: usize) -> (Frame, RidgeMeta) {
    let plain = opts.surface == Surface::Plain;
    let summary = opts.summary_lines(|| set.sentence(opts));
    let most = opts.top.unwrap_or(MOST).min(set.groups.len());
    // The first hill needs the room above it that the others share.
    let head = |step: usize| if plain { 0 } else { step };
    let rows = dist::room(opts, less, USUAL.max(2 * most + head(2))).saturating_sub(head(2));
    let (band, fits) = dist::band(&SIZES, most, rows);
    set.keep(most.min(fits), opts);
    let step = band.rows;
    let tall = if plain { step } else { 2 * step };

    let densities: Vec<Vec<Option<Density>>> =
        set.groups.iter().map(|g| vec![Density::of(&g.parts[0], set.log)]).collect();
    let widths: Vec<f64> = densities.iter().flatten().flatten().map(|d| d.width).collect();

    // A blank head for the first hill, then each name on its foot.
    let lines: Vec<Line> = set
        .groups
        .iter()
        .enumerate()
        .map(|(group, g)| Line { group, row: step - 1, values: &g.parts[0], series: None })
        .collect();
    let mut columns = dist::columns(&set, band, &lines);
    let mut names = dist::names(&set, band, step - 1, opts.width);
    for _ in 0..head(step) {
        names.insert(0, String::new());
        for column in &mut columns {
            column.cells.insert(0, String::new());
            column.series.insert(0, None);
        }
    }
    let keys = dist::fit_keys(
        vec![
            dist::key(if plain { '┃' } else { '█' }, Tone::Title, "median"),
            dist::key('█', if plain { Tone::Area } else { tone_of(0.0) }, if plain { "middle half" } else { "lowest median" }),
            dist::key(if plain { '⣿' } else { '█' }, tone_of(1.0), if plain { "the rest" } else { "highest median" }),
        ],
        opts.width,
    );
    let medians: Vec<f64> = set.groups.iter().map(|g| place(&set, g.parts[0].at(0.5))).collect();
    let (least, greatest) = crate::stats::range(medians.iter().copied());
    let ramped = greatest > least;
    let keys = if ramped || plain { keys } else { keys.into_iter().take(1).collect() };
    // The scale is known once the panel is: a first board only measures.
    let measure = dist::board(&set, names.clone(), columns.clone(), Vec::new(), summary.clone(), opts);
    let over: Vec<Option<Vec<Option<f64>>>> =
        densities.iter().map(|d| d[0].as_ref().map(|d| d.over(&measure.reach))).collect();
    let peaks: Vec<Option<f64>> = over
        .iter()
        .map(|o| o.as_ref().map(|o| o.iter().flatten().fold(0.0f64, |m, &v| m.max(v))))
        .collect();
    let (low, high) = crate::stats::range(peaks.iter().flatten().copied());
    let shared = high <= APART * low;
    let mut notes = Vec::new();
    if let Some(said) = dist::smoothing(&set, &widths) {
        notes.push(match (set.groups.len(), shared) {
            (1, _) => said,
            (_, true) => format!("one density scale: a higher hill has its values closer together, {said}"),
            (_, false) => format!("each hill as high as its own peak, {said}"),
        });
        notes.push("cut at the lowest and highest value".to_string());
    }
    notes.extend(dist::bare(&set, &densities));
    set.notes.splice(0..0, notes);
    let mut board = dist::board(&set, names, columns, keys, summary, opts);

    let top_row = board.rows.first().copied().unwrap_or(0);
    let top = top_row + head(step);
    let cells = board.reach.scale.cells;
    let mut hits = Hits::new(cells, head(step) + step * set.groups.len());
    // The values each cell of the axis takes, in the figures of the axis.
    let (min, max) = (board.reach.scale.min, board.reach.scale.max);
    let back = |at: f64| if board.reach.log { 10f64.powf(at) } else { at };
    let edges = edges(cells, (back(min), back(max)), board.reach.log, |v| board.reach.cell(v));
    let mut hills = Vec::new();
    for (g, group) in set.groups.iter().enumerate() {
        let values = &group.parts[0];
        let foot = top + g * step + step - 1;
        let at = |q: f64| board.reach.cell(values.at(q));
        let (low, centre, up) = (at(0.25), at(0.5), at(0.75));
        let mut eighths = vec![0; cells];
        let density = match &over[g] {
            Some(over) => {
                let peak = if shared { high } else { peaks[g].unwrap_or(1.0) };
                for (cell, d) in over.iter().enumerate() {
                    eighths[cell] = d.map_or(0, |d| ((d / peak * (tall * 8) as f64).round() as usize).max(1));
                }
                over.clone()
            }
            None => {
                for &v in &values.sorted {
                    eighths[board.reach.cell(v)] = 8;
                }
                vec![None; cells]
            }
        };
        let bins: HashMap<usize, Range<usize>> = values.bins(|v| board.reach.cell(v)).into_iter().collect();
        for (cell, &height) in eighths.iter().enumerate() {
            let centre = cell == centre && over[g].is_some();
            let texture = match cell {
                _ if centre => Texture::Line,
                c if (low..=up).contains(&c) || over[g].is_none() => Texture::Solid,
                _ => Texture::Dotted,
            };
            let body = match ramped {
                true => tone_of((medians[g] - least) / (greatest - least)),
                false => Tone::Area,
            };
            let tone = if centre { Tone::Title } else { body };
            let top = height.div_ceil(8);
            if height > 0 {
                let bin = bins.get(&cell).cloned().unwrap_or(0..0);
                let rows = values.rows[bin.clone()].to_vec();
                // The hill is smoothed: how high it is counts no rows, so those
                // that are here are said apart from it.
                let what = match (over[g].is_some(), rows.len()) {
                    (false, _) => set.ends_said(&values.sorted[bin]),
                    (true, n) => format!(
                        "{} to {} · smoothed hill{}",
                        short(edges[cell]), short(edges[cell + 1]), if n == 0 { ", 0 rows here" } else { "" }
                    ),
                };
                let hit = hits.add(format!("{} {what}", set.read_as(g, 0)), rows);
                (0..top).for_each(|k| hits.put(cell, foot - k - top_row, hit));
            }
            for k in 0..top {
                dist::fill(&mut board, (cell, foot - k), height - 8 * k, false, tone, texture);
            }
            // A crest that nearly fills its cell gets its rim from the next.
            if !plain && height > 0 && (height - 1) % 8 >= 6 && foot > top_row + top {
                board.clear(cell, foot - top);
                hits.clear(cell, foot - top - top_row);
            }
        }
        hills.push(Hill { name: group.name.clone(), row: foot, eighths, density });
    }
    let rows = head(step) + step * set.groups.len();
    board.canvas.lies_under((board.x, top_row, cells, rows), hits.summed_by(set.summed_by()).done());
    let stats = if opts.stats { dist::with_widths(&set, &densities) } else { Vec::new() };
    let meta = RidgeMeta { x: board.x, reach: board.reach.clone(), hills, step };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}
