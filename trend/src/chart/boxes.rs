//! Boxes as Tukey drew them: the middle half, the median, whiskers to the last
//! value within 1.5 times the middle half of it, and each value beyond.

use super::bar::stat;
use super::board::{Column, Reach};
use super::dist::{self, Band, Line, Set, Values, SHAPE};
use super::{rows, Options};
use crate::canvas::Role;
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::Hits;
use crate::theme::{Tone, SERIES_HUES};

/// One box: its middle row, and the numbers it is drawn from.
#[derive(Debug, Clone)]
pub struct BoxRow {
    pub name: String,
    pub part: usize,
    pub row: usize,
    /// Lower quartile, median and upper quartile; `None` for a few values
    /// drawn one by one.
    pub quartiles: Option<[f64; 3]>,
    pub whiskers: Option<(f64, f64)>,
    /// The values drawn as marks of their own.
    pub beyond: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct BoxMeta {
    pub x: usize,
    pub reach: Reach,
    pub boxes: Vec<BoxRow>,
}

const USUAL: usize = 30;
const MOST: usize = 30;
/// How many times the middle half a whisker reaches beyond it.
const FAR: f64 = 1.5;
/// More values than this beyond the whiskers of one box are a second bar, not
/// points: the 1% and the 99% are marked in their place.
const CROWD: usize = 300;

pub fn render(set: Set, opts: &Options) -> Result<(Frame, BoxMeta)> {
    if set.parts.len() > SERIES_HUES {
        return Err(Error::new(format!("--by has {} values, and a box chart {SERIES_HUES} colours", set.parts.len()))
            .hint("keep some of them with --where, or name the groups with -x and drop --by"));
    }
    let inner = opts.content();
    let (mut frame, mut meta) = dist::within(&inner, |opts, less| draw(set.clone(), opts, less));
    let by = opts.card(&mut frame);
    meta.x += by;
    for b in &mut meta.boxes {
        b.row += by;
    }
    Ok((frame, meta))
}

/// The whiskers, and the values beyond them.
fn reach_of(values: &Values) -> ((f64, f64), Vec<f64>) {
    let (low, high) = (values.at(0.25), values.at(0.75));
    // A value on the limit is within it, whatever the last binary digit says.
    let far = (FAR + 1e-9) * (high - low);
    let inside = |v: f64| v >= low - far && v <= high + far;
    let held = || values.sorted.iter().copied().filter(|&v| inside(v));
    let ends = crate::stats::range(held());
    (ends, values.sorted.iter().copied().filter(|&v| !inside(v)).collect())
}

fn draw(mut set: Set, opts: &Options, less: usize) -> (Frame, BoxMeta) {
    let plain = opts.surface == Surface::Plain;
    let summary = opts.summary_lines(|| set.sentence(opts));
    let parts = set.parts.len();
    let split = set.split();
    let most = opts.top.unwrap_or(MOST).min(set.groups.len());
    // A box is three rows high where there is room, its whiskers in the middle.
    let sizes: Vec<Band> = [(3, 1), (1, 1), (1, 0)]
        .into_iter()
        .filter(|&(high, gap)| !split || high == 1 && gap == 1)
        .map(|(high, gap)| Band { rows: high * parts, gap })
        .collect();
    let rows = dist::room(opts, less, USUAL.max(most * (parts + usize::from(split))));
    let (band, fits) = dist::band(&sizes, most, rows);
    set.keep(most.min(fits), opts);
    let high = band.rows / parts;
    let middle = high / 2;

    let mut notes: Vec<String> = dist::order(&set, opts).into_iter().collect();
    if set.pieces().any(|(_, v)| v.count() >= SHAPE) {
        notes.push(format!("whiskers end at the last value within {FAR} times the middle half of it"));
    }
    if set.pieces().any(|(_, v)| v.count() < SHAPE) {
        notes.push(format!("under {SHAPE} values: drawn one by one"));
    }
    if set.pieces().any(|(_, v)| v.count() < SHAPE || (2..=CROWD).contains(&reach_of(v).1.len())) {
        notes.push("each ● is several values".to_string());
    }
    let crowded = |v: &Values| v.count() >= SHAPE && reach_of(v).1.len() > CROWD;
    if set.pieces().any(|(_, v)| crowded(v)) {
        notes.push(format!("where over {CROWD} values lie beyond the whiskers, ╎ marks the 1% and the 99% in their place"));
    }
    set.notes.splice(0..0, notes);

    let lines: Vec<Line> = (0..set.groups.len())
        .flat_map(|group| (0..parts).map(move |part| (group, part)))
        .map(|(group, part)| Line {
            group,
            row: part * high + middle,
            values: &set.groups[group].parts[part],
            series: split.then_some(part),
        })
        .collect();
    let mut columns = dist::columns(&set, band, &lines);
    let mut beyond = vec![String::new(); band.total(set.groups.len())];
    for line in lines.iter().filter(|l| l.values.count() >= SHAPE) {
        let n = reach_of(line.values).1.len();
        beyond[line.group * (band.rows + band.gap) + line.row] = stat(n as f64);
    }
    if beyond.iter().any(|t| !t.is_empty() && t != "0") {
        let column = Column { head: "beyond".into(), cells: beyond, role: Role::Subtitle, rank: 4, series: Vec::new() };
        columns.insert(2, column);
    }
    let mut keys = Vec::new();
    if split && !plain {
        keys.extend(set.parts.iter().enumerate().map(|(p, name)| dist::key('█', Tone::Series(p), name.clone())));
    }
    keys.push(dist::key(if plain { '┃' } else { '█' }, Tone::Title, "median"));
    if !split {
        keys.push(dist::key('█', Tone::Area, "middle half"));
    }
    keys.push(dist::key('─', Tone::Text, "whiskers"));
    // In ASCII a small dot is a dot of the grid.
    let one = if opts.ascii { 'o' } else { '•' };
    keys.push(dist::key(one, Tone::Text, "beyond"));
    let keys = dist::fit_keys(keys, opts.width);
    let names = dist::names(&set, band, (band.rows - 1) / 2, opts.width);
    let mut board = dist::board(&set, names, columns, keys, summary, opts);

    let top = board.rows.first().copied().unwrap_or(0);
    let cells = board.reach.scale.cells;
    let mut hits = Hits::new(cells, band.total(set.groups.len()));
    let mut boxes = Vec::new();
    for (g, group) in set.groups.iter().enumerate() {
        for (part, values) in group.parts.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
            let row = top + g * (band.rows + band.gap) + part * high + middle;
            let tone = if split { Tone::Series(part) } else { Tone::Area };
            let few = values.count() < SHAPE;
            let (whiskers, beyond) = match few {
                true => (None, values.sorted.clone()),
                false => {
                    let (ends, beyond) = reach_of(values);
                    (Some(ends), beyond)
                }
            };
            let quartiles = (!few).then(|| [0.25, 0.5, 0.75].map(|q| values.at(q)));
            let mut held = vec![0usize; board.reach.scale.cells];
            let crowd = !few && beyond.len() > CROWD;
            for &v in beyond.iter().filter(|_| !crowd) {
                held[board.reach.cell(v)] += 1;
            }
            if let (Some((low, up)), Some(q)) = (whiskers, quartiles) {
                let (from, to) = (board.reach.cell(low), board.reach.cell(up));
                let line = if split { tone } else { Tone::Rest };
                board.stroke(from, to, row, '─', line);
                board.put(from, row, '├', line);
                board.put(to, row, '┤', line);
                let [a, m, b] = q.map(|v| board.reach.cell(v));
                let hit = hits.add(
                    format!(
                        "{} median {} · middle half {} to {} · whiskers {} to {}",
                        set.read_as(g, part), set.quartile(q[1]), set.without_unit(q[0], true), set.without_unit(q[2], true),
                        set.without_unit(low, false), set.without_unit(up, false)
                    ),
                    values.rows.clone(),
                );
                (from..=to).for_each(|cell| hits.put(cell, row - top, hit));
                for y in row - middle..=row - middle + high - 1 {
                    (a..=b).for_each(|cell| hits.put(cell, y - top, hit));
                }
                for y in row - middle..=row - middle + high - 1 {
                    for cell in a..=b {
                        let (tone, texture) = match cell == m {
                            true => (Tone::Title, dist::Texture::Line),
                            false => (tone, dist::Texture::Solid),
                        };
                        dist::fill(&mut board, (cell, y), 8, false, tone, texture);
                    }
                }
            }
            if let Some((low, up)) = whiskers.filter(|_| crowd) {
                for v in [values.at(0.01), values.at(0.99)] {
                    if v < low || v > up {
                        board.put(board.reach.cell(v), row, if opts.ascii { ':' } else { '╎' }, Tone::Text);
                    }
                }
            }
            // Last: one beside a whisker's end may share its cell.
            for (cell, &n) in held.iter().enumerate().filter(|h| *h.1 > 0) {
                board.put(cell, row, if n == 1 { one } else { '●' }, tone);
            }
            // The marks of single values: each says the values it stands for.
            let alone = |v: f64| whiskers.is_none_or(|(low, up)| v < low || v > up);
            let what = if few { "" } else { " beyond the whiskers" };
            for (cell, bin) in values.bins(|v| if alone(v) { board.reach.cell(v) } else { cells }) {
                if cell < cells {
                    let said = format!("{} {}{what}", set.read_as(g, part), set.ends_said(&values.sorted[bin.clone()]));
                    let hit = hits.add(said, values.rows[bin].to_vec());
                    hits.put(cell, row - top, hit);
                }
            }
            boxes.push(BoxRow { name: group.name.clone(), part, row, quartiles, whiskers, beyond });
        }
    }
    board.canvas.lies_under((board.x, top, cells, band.total(set.groups.len())), hits.summed_by(set.summed_by()).done());
    let mut stats = if opts.stats { set.stats() } else { Vec::new() };
    let all = set.groups.iter().flat_map(|g| &g.parts);
    for (line, values) in stats.iter_mut().zip(all).filter(|(_, v)| v.count() >= SHAPE) {
        let ((low, high), beyond) = reach_of(values);
        let full = crate::num::full_grouped;
        line.push_str(&format!(" whiskers={},{} beyond={}", full(low), full(high), beyond.len()));
    }
    let meta = BoxMeta { x: board.x, reach: board.reach.clone(), boxes };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}
