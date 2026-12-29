//! Swarms: every value a dot in its place, stacked about the middle where
//! several share one. Where not all fit as whole dots they are braille dots,
//! and where not even those fit each dot stands for several, which is said.

use super::board::{Column, Reach};
use super::dist::{self, count, Band, Line, Set, Values};
use super::{rows, Options};
use crate::canvas::Pixels;
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::Hits;
use crate::theme::{Tone, SERIES_HUES};

/// The dots of one group, or of one part of it.
#[derive(Debug, Clone)]
pub struct Swarm {
    pub name: String,
    pub part: usize,
    /// Its first canvas row, and how many it has.
    pub row: usize,
    pub rows: usize,
    /// How many values each place holds: a cell, or half of one with `fine`.
    pub held: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct SwarmMeta {
    pub x: usize,
    pub reach: Reach,
    /// Braille dots.
    pub fine: bool,
    /// The most values a dot stands for.
    pub each: usize,
    pub swarms: Vec<Swarm>,
}

/// The most rows of one stack.
const TALL: usize = 21;
const USUAL: usize = 40;
const MOST: usize = 16;

pub fn render(set: Set, opts: &Options) -> Result<(Frame, SwarmMeta)> {
    if set.parts.len() > SERIES_HUES {
        return Err(Error::new(format!("--by has {} values, and a swarm {SERIES_HUES} colours", set.parts.len()))
            .hint("keep some of them with --where, or name the groups with -x and drop --by"));
    }
    let inner = opts.content();
    let (mut frame, mut meta) = dist::within(&inner, |opts, less| draw(set.clone(), opts, less));
    let by = opts.card(&mut frame);
    meta.x += by;
    for swarm in &mut meta.swarms {
        swarm.row += by;
    }
    Ok((frame, meta))
}

/// How many values each cell holds, or each half cell.
fn held(values: &Values, reach: &Reach, fine: bool) -> Vec<usize> {
    let mut held = vec![0; reach.scale.cells * if fine { 2 } else { 1 }];
    for &v in &values.sorted {
        let at = if reach.log { v.log10() } else { v };
        held[reach.scale.dot(at) / if fine { 1 } else { 2 }] += 1;
    }
    held
}

/// The rows a stack about the middle takes: an odd number, so that there is a
/// middle one.
fn rows_of(stack: usize, fine: bool) -> usize {
    if fine { (stack.saturating_sub(4).div_ceil(8) * 2) + 1 } else { stack.max(1) | 1 }
}

/// The largest stack of a part.
fn stack(values: &Values, reach: &Reach, fine: bool) -> usize {
    held(values, reach, fine).into_iter().max().unwrap_or(0)
}

/// The parts in the order they are drawn: group, part and hue.
fn drawn(set: &Set, split: bool) -> Vec<(usize, usize, Option<usize>)> {
    (0..set.groups.len())
        .flat_map(|g| (0..set.parts.len()).map(move |p| (g, p, split.then_some(p))))
        .collect()
}

fn draw(mut set: Set, opts: &Options, less: usize) -> (Frame, SwarmMeta) {
    let summary = opts.summary_lines(|| set.sentence(opts));
    let parts = set.parts.len();
    let split = set.split();
    let most = opts.top.unwrap_or(MOST).min(set.groups.len());
    let room = dist::room(opts, less, USUAL.max(most * (parts + 1)));
    let flat = Band { rows: parts, gap: 0 };
    set.keep(most.min((room / parts).max(1)), opts);

    let lines = drawn(&set, split);
    let line = |&(group, part, series): &(usize, usize, Option<usize>)| Line {
        group,
        row: part,
        values: &set.groups[group].parts[part],
        series,
    };
    let columns = dist::columns(&set, flat, &lines.iter().map(line).collect::<Vec<_>>());
    let names = dist::names(&set, flat, (parts - 1) / 2, opts.width);
    let reach = dist::board(&set, names.clone(), columns.clone(), Vec::new(), Vec::new(), opts).reach;

    // The rows each part takes, and whether all of them fit.
    let groups = set.groups.len();
    let part = |i: usize| &set.groups[lines[i].0].parts[lines[i].1];
    let taken = |fine: bool, each: usize| -> Vec<usize> {
        (0..lines.len()).map(|i| rows_of(stack(part(i), &reach, fine).div_ceil(each), fine)).collect()
    };
    let gap = usize::from(room > groups * parts + groups - 1);
    let fits = |rows: &[usize]| rows.iter().sum::<usize>() + gap * (groups - 1) <= room;
    let whole = taken(false, 1);
    let all = fits(&whole) && whole.iter().all(|&r| r <= TALL);
    // ASCII has no smaller dots, so there each stands for more.
    let fine = !all && !opts.ascii;
    let (rows, each) = match all {
        true => (whole, 1),
        false => {
            let top = (0..lines.len()).map(|i| stack(part(i), &reach, fine)).max().unwrap_or(1);
            // The fewest values a dot with which all stacks fit; with every
            // stack in one row they do.
            let each = |n: &usize| { let r = taken(fine, *n); fits(&r) && r.iter().all(|&r| r <= TALL) };
            let (mut low, mut high) = (1, top.div_ceil(if fine { 4 } else { 1 }).max(1));
            while low < high {
                let middle = (low + high) / 2;
                if each(&middle) { high = middle } else { low = middle + 1 }
            }
            (taken(fine, low), low)
        }
    };
    let said = match each {
        1 => "a dot for every value".to_string(),
        n => format!("a dot stands for up to {} values in its place", count(n)),
    };
    set.notes.splice(0..0, dist::order(&set, opts).into_iter().chain([said]));

    // Each line of names and numbers on the middle of its rows.
    let mut from = Vec::new();
    let mut total = 0;
    for (i, &r) in rows.iter().enumerate() {
        if i > 0 && i % parts == 0 {
            total += gap;
        }
        from.push(total);
        total += r;
    }
    let spread = |texts: &[String]| {
        let mut out = vec![String::new(); total];
        for (i, text) in texts.iter().enumerate() {
            out[from[i] + rows[i] / 2] = text.clone();
        }
        out
    };
    let names = spread(&names);
    let columns = columns
        .into_iter()
        .map(|column| {
            let mut series = vec![None; total];
            for (i, s) in column.series.iter().enumerate() {
                series[from[i] + rows[i] / 2] = *s;
            }
            Column { cells: spread(&column.cells), series, ..column }
        })
        .collect();

    let mark = if fine { '⣿' } else { '●' };
    let mut keys = Vec::new();
    if split && opts.surface == Surface::Colour {
        keys.extend(set.parts.iter().enumerate().map(|(p, name)| dist::key(mark, Tone::Series(p), name.clone())));
    }
    if opts.surface == Surface::Colour {
        keys.push(dist::key(mark, Tone::Title, "at the median"));
        if !split {
            keys.push(dist::key(mark, Tone::Area, "middle half"));
            keys.push(dist::key(mark, Tone::Rest, "the rest"));
        }
    }
    let keys = dist::fit_keys(keys, opts.width);
    let mut board = dist::board(&set, names, columns, keys, summary, opts);

    let top = board.rows.first().copied().unwrap_or(0);
    let mut hits = Hits::new(board.reach.scale.cells, total);
    let mut swarms = Vec::new();
    for (i, &(g, part, _)) in lines.iter().enumerate() {
        let (values, high) = (&set.groups[g].parts[part], rows[i]);
        if values.is_empty() {
            continue;
        }
        let row = top + from[i];
        let held = held(values, &board.reach, fine);
        let cell = |q: f64| board.reach.cell(values.at(q));
        let (low, centre, up) = (cell(0.25), cell(0.5), cell(0.75));
        let tone = |cell: usize| match cell {
            c if c == centre => Tone::Title,
            _ if split => Tone::Series(part),
            c if (low..=up).contains(&c) => Tone::Area,
            _ => Tone::Rest,
        };
        // A cell of dots stands for all values that fall in it, however many
        // dots they are drawn as.
        let mut bins = vec![None; board.reach.scale.cells];
        for (cell, bin) in values.bins(|v| board.reach.cell(v)) {
            let said = format!("{} {}", set.read_as(g, part), set.ends_said(&values.sorted[bin.clone()]));
            bins[cell] = Some(hits.add(said, values.rows[bin].to_vec()));
        }
        if fine {
            let mut dots = Pixels::new(held.len() / 2, high);
            for (px, &n) in held.iter().enumerate() {
                let n = n.div_ceil(each);
                let first = (4 * high - n) / 2;
                (first..first + n).for_each(|py| dots.set(px, py, 0));
            }
            for y in 0..high {
                for (cell, bin) in bins.iter().enumerate().take(held.len() / 2) {
                    if let Some(ch) = dots.glyph(cell, y) {
                        board.put(cell, row + y, ch, tone(cell));
                        bin.iter().for_each(|&hit| hits.put(cell, from[i] + y, hit));
                    }
                }
            }
        } else {
            for (cell, &n) in held.iter().enumerate() {
                for k in 0..n.div_ceil(each) {
                    // On the middle row, one above it, one below, two above.
                    let off = k.div_ceil(2);
                    let y = if k % 2 == 1 { high / 2 - off } else { high / 2 + off };
                    board.put(cell, row + y, '●', tone(cell));
                    bins[cell].into_iter().for_each(|hit| hits.put(cell, from[i] + y, hit));
                }
            }
        }
        swarms.push(Swarm { name: set.groups[g].name.clone(), part, row, rows: high, held });
    }
    board.canvas.lies_under((board.x, top, board.reach.scale.cells, total), hits.summed_by(set.summed_by()).done());
    let stats = if opts.stats { set.stats() } else { Vec::new() };
    let meta = SwarmMeta { x: board.x, reach: board.reach.clone(), fine, each, swarms };
    (rows::frame(board.canvas, board.notes, stats, opts), meta)
}
