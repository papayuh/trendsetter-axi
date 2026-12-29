//! Violins: the smoothed density of each group, mirrored about its row. The
//! middle half is bright and a line marks the median. `--by` of two values
//! makes the halves above and below the middle two groups.

use super::board::Reach;
use super::dist::{self, Band, Density, Line, Set, Texture};
use super::{rows, Options};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::theme::Tone;

/// One half of a violin as drawn: the canvas row next to the middle, and for
/// each panel cell the eighths of a row it reaches from there.
#[derive(Debug, Clone)]
pub struct Side {
    pub name: String,
    pub part: usize,
    pub row: usize,
    pub down: bool,
    pub eighths: Vec<usize>,
    /// The mean density over each cell; `None` past the values.
    pub density: Vec<Option<f64>>,
}

#[derive(Debug, Clone)]
pub struct ViolinMeta {
    pub x: usize,
    pub reach: Reach,
    pub sides: Vec<Side>,
}

const SIZES: [Band; 5] = [
    Band { rows: 8, gap: 1 },
    Band { rows: 6, gap: 1 },
    Band { rows: 4, gap: 1 },
    Band { rows: 2, gap: 1 },
    Band { rows: 2, gap: 0 },
];
/// The rows all violins take together where no height is asked for.
const USUAL: usize = 36;
const MOST: usize = 20;

pub fn render(set: Set, opts: &Options) -> Result<(Frame, ViolinMeta)> {
    if set.parts.len() > 2 {
        return Err(Error::new(format!(
            "a violin splits into two halves, and --by has {} values",
            set.parts.len()
        ))
        .hint("keep two of them with --where, or name the groups with -x and drop --by"));
    }
    let inner = opts.content();
    let (mut frame, mut meta) = dist::within(&inner, |opts, less| draw(set.clone(), opts, less));
    let by = opts.card(&mut frame);
    meta.x += by;
    for side in &mut meta.sides {
        side.row += by;
    }
    Ok((frame, meta))
}

/// The tones of the middle half and of the rest.
fn tones(split: bool, part: usize) -> (Tone, Tone) {
    if split {
        (Tone::Series(part), Tone::Faint(part))
    } else {
        (Tone::Area, Tone::Rest)
    }
}

fn draw(mut set: Set, opts: &Options, less: usize) -> (Frame, ViolinMeta) {
    let summary = opts.summary_lines(|| set.sentence(opts));
    let all = set.groups.len();
    let rows = dist::room(opts, less, USUAL.max(2 * opts.top.unwrap_or(MOST).min(all)));
    let (band, fits) = dist::band(&SIZES, opts.top.unwrap_or(MOST).min(all), rows);
    set.keep(opts.top.unwrap_or(MOST).min(fits).min(all), opts);

    // The halves of each violin: one group twice, or two.
    let halves = |g: usize| [(0, false), (set.parts.len() - 1, true)].map(|(p, down)| (g, p, down));
    let densities: Vec<Vec<Option<Density>>> = set
        .groups
        .iter()
        .map(|g| g.parts.iter().map(|p| Density::of(p, set.log)).collect())
        .collect();
    let widths: Vec<f64> = densities.iter().flatten().flatten().map(|d| d.width).collect();
    let mut notes = Vec::new();
    if let Some(said) = dist::smoothing(&set, &widths) {
        notes.push(match set.groups.len() {
            1 => said,
            _ => format!("each shape as thick as its own peak, {said}"),
        });
        notes.push("cut at the lowest and highest value".to_string());
    }
    notes.extend(dist::bare(&set, &densities));
    set.notes.splice(0..0, notes);

    let middle = band.rows / 2;
    let lines: Vec<Line> = (0..set.groups.len())
        .flat_map(|g| {
            let one = !set.split();
            halves(g).into_iter().filter(move |h| !(one && h.2)).map(move |(g, p, down)| (one, g, p, down))
        })
        .map(|(one, group, part, down)| Line {
            group,
            row: if down { middle } else { middle - 1 },
            values: &set.groups[group].parts[part],
            series: (!one).then_some(part),
        })
        .collect();
    let columns = dist::columns(&set, band, &lines);
    let plain = opts.surface == Surface::Plain;
    let mut keys = Vec::new();
    if set.split() {
        // The two sides must survive even when their full names cannot sit
        // together on the key line.
        let compact = plain && set.parts.iter().map(|n| crate::width::str_width(n) + 12).sum::<usize>() > opts.width + 2;
        for (p, (name, side)) in set.parts.iter().zip(["above", "below"]).enumerate() {
            let label = if compact {
                set.notes.push(format!("{side} = {}", super::rows::key_name(name, opts.width, opts.ascii)));
                side.to_string()
            } else {
                format!("{name} ({side})")
            };
            keys.push(dist::key('█', Tone::Series(p), label));
        }
        keys.push(dist::key(if plain { '┃' } else { '█' }, Tone::Title, "median"));
        keys.push(dist::key(if plain { '⣿' } else { '█' }, Tone::Faint(0), "outside the middle half"));
    } else {
        keys.push(dist::key(if plain { '┃' } else { '█' }, Tone::Title, "median"));
        keys.push(dist::key('█', Tone::Area, "middle half"));
        keys.push(dist::key(if plain { '⣿' } else { '█' }, Tone::Rest, "the rest"));
    }
    let keys = dist::fit_keys(keys, opts.width);
    let names = dist::names(&set, band, middle - 1, opts.width);
    let mut board = dist::board(&set, names, columns, keys, summary, opts);

    let top = board.rows.first().copied().unwrap_or(0);
    let mut sides = Vec::new();
    for g in 0..set.groups.len() {
        // The halves of one violin share a scale: a thicker one is denser.
        let over: Vec<Option<Vec<Option<f64>>>> =
            densities[g].iter().map(|d| d.as_ref().map(|d| d.over(&board.reach))).collect();
        let peak = over.iter().flatten().flatten().flatten().fold(0.0f64, |m, &v| m.max(v));
        let first = top + g * (band.rows + band.gap);
        for p in 0..set.parts.len() {
            let rows = band.rows / set.parts.len();
            if let Some(under) = set.under(g, set.split().then_some(p), &board.reach) {
                board.canvas.lies_under((board.x, first + p * rows, board.reach.scale.cells, rows), under);
            }
        }
        for (_, part, down) in halves(g) {
            let values = &set.groups[g].parts[part];
            if values.is_empty() {
                continue;
            }
            let (bright, dim) = tones(set.split(), part);
            let cells = |q: f64| board.reach.cell(values.at(q));
            let (low, centre, high) = (cells(0.25), cells(0.5), cells(0.75));
            let cells = board.reach.scale.cells;
            let whole = middle * 8;
            let mut eighths = vec![0; cells];
            let shaped = over[part].is_some();
            let density = match &over[part] {
                Some(over) => {
                    for (cell, d) in over.iter().enumerate() {
                        // Between the ends a shape never breaks off, however
                        // few values lie there.
                        eighths[cell] = d.map_or(0, |d| ((d / peak * whole as f64).round() as usize).max(1));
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
            let row = top + g * (band.rows + band.gap) + if down { middle } else { middle - 1 };
            for (cell, &reach) in eighths.iter().enumerate() {
                let (tone, texture) = match cell {
                    c if c == centre && shaped => (Tone::Title, Texture::Line),
                    c if (low..=high).contains(&c) || !shaped => (bright, Texture::Solid),
                    _ => (dim, Texture::Dotted),
                };
                // The thinnest part stands on the middle as one line: hanging
                // ink that thin is a stripe of its own in Apple Terminal.
                let reach = match (reach, set.split(), down) {
                    (1, false, true) => 0,
                    (1, false, false) => 2,
                    _ => reach,
                };
                for k in 0..middle {
                    let at = if down { row + k } else { row - k };
                    dist::fill(&mut board, (cell, at), reach.saturating_sub(8 * k), down, tone, texture);
                }
            }
            sides.push(Side { name: set.groups[g].name.clone(), part, row, down, eighths, density });
        }
    }
    let stats = if opts.stats { dist::with_widths(&set, &densities) } else { Vec::new() };
    let meta = ViolinMeta { x: board.x, reach: board.reach.clone(), sides };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}
