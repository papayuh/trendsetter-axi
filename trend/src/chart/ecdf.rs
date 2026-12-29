//! Cumulative shares: for each value on the axis, the percent of the values at
//! or below it. A step for every value, nothing smoothed and nothing binned.

use std::collections::HashMap;

use super::board::{draw_key, Reach, Span};
use super::dist::{self, Set, Values};
use super::rows::{self, Page};
use super::{default_rows, draw_x_axis, Options};
use crate::canvas::{Pixels, Role};
use crate::error::Result;
use crate::frame::{Frame, Surface};
use crate::hits::{clean, short, Hits};
use crate::scale::place_ticks;
use crate::theme::{Tone, SERIES_HUES};
use crate::width::{str_width, truncate};

/// One line: for each dot column the lowest and the highest dot it takes,
/// counted from the bottom rule; `None` beside its values.
#[derive(Debug, Clone)]
pub struct Curve {
    pub name: String,
    pub dots: Vec<Option<(usize, usize)>>,
}

#[derive(Debug, Clone)]
pub struct EcdfMeta {
    /// The panel's first column, its first row, and its rows.
    pub x: usize,
    pub y: usize,
    pub rows: usize,
    pub reach: Reach,
    pub curves: Vec<Curve>,
}

/// The left labels, `100%`, and a blank.
const GUTTER: usize = 5;
const NAME: usize = 24;

pub fn render(set: Set, opts: &Options) -> Result<(Frame, EcdfMeta)> {
    let inner = opts.content();
    let (mut frame, mut meta) = dist::within(&inner, |opts, less| draw(set.clone(), opts, less));
    let by = opts.card(&mut frame);
    meta.x += by;
    meta.y += by;
    Ok((frame, meta))
}

/// The least value with this part of the values at or below it.
fn least(values: &Values, part: f64) -> f64 {
    let n = values.count();
    values.sorted[((part * n as f64 - 1e-9).ceil() as usize).clamp(1, n) - 1]
}

fn sentence(set: &Set, opts: &Options) -> String {
    match &set.pieces().collect::<Vec<_>>()[..] {
        [(_, one)] if one.count() > 1 && one.at(0.0) < one.at(1.0) => format!(
            "Half of the {} values are at most {}, nine in ten at most {}",
            dist::count(one.count()),
            set.show(least(one, 0.5)),
            set.show(least(one, 0.9))
        ),
        _ => set.sentence(opts),
    }
}

fn draw(mut set: Set, opts: &Options, less: usize) -> (Frame, EcdfMeta) {
    let summary = opts.summary_lines(|| sentence(&set, opts));
    // A line for each colour; every part of a group is a line.
    let most = opts.top.unwrap_or(SERIES_HUES).min(SERIES_HUES);
    let parts = set.parts.len();
    set.keep((most / parts).clamp(1, set.groups.len()), opts);
    let mut curves: Vec<(String, Values)> = set.pieces().map(|(n, v)| (n, v.clone())).collect();
    let lines = curves.len();
    curves.truncate(most.max(1));
    if curves.len() < lines {
        set.notes.push(format!("showing {} of {lines} lines", curves.len()));
    }

    let width = opts.width;
    let cells = width - GUTTER;
    // Steps of a quarter fall on whole rows.
    let usual = default_rows(width) / 4 * 4;
    let high = match opts.height {
        Some(h) => (h.saturating_sub(less) / 4 * 4).clamp(4, 40),
        None => usual,
    };
    let span: Span = set.span();
    let reach = span.reach(cells);
    let ticks = place_ticks(&span.ticks(&reach, cells, set.unit), &reach.scale, cells);
    let mut subtitle = set.subtitle.clone();
    subtitle.insert(usize::from(set.word.is_some()), "percent of values at or below".to_string());
    let scale = &reach.scale;
    let value = |dot: f64| {
        let at = scale.min + (dot - 0.5) / (2 * scale.cells - 1) as f64 * (scale.max - scale.min);
        if reach.log { 10f64.powf(at) } else { at }
    };
    // From the top line first, so that a crossing shows the first group.
    let level = |part: f64| (part * (4 * high) as f64).round() as usize;
    let mut dots = Pixels::new(cells, high + 1);
    let mut out = Vec::new();
    // For each line, how many values are placed before each dot column, and one
    // more for those before the end.
    let mut steps: Vec<Vec<usize>> = Vec::new();
    for (i, (name, values)) in curves.iter().enumerate() {
        let place = |v: f64| scale.dot(if reach.log { v.log10() } else { v });
        let (first, last) = (place(values.at(0.0)), place(values.at(1.0)));
        let mut drawn = vec![None; 2 * cells];
        // The line rises in the column its values are placed in.
        let mut below = 0;
        let mut counted = vec![0; 2 * cells + 1];
        for (px, slot) in drawn.iter_mut().enumerate().take(last + 1).skip(first) {
            let guess = values.sorted.partition_point(|&v| v < value(px as f64));
            let from = guess.saturating_sub(2).max(below);
            let here = from + values.sorted[from..].partition_point(|&v| place(v) <= px);
            let n = values.count() as f64;
            *slot = Some((level(below as f64 / n), level(here as f64 / n)));
            below = here;
            counted[px + 1] = here;
        }
        steps.push(counted);
        for (px, span) in drawn.iter().enumerate() {
            let Some((a, b)) = *span else { continue };
            for up in a..=b {
                dots.set(px, 4 * high + 3 - up, i);
            }
        }
        out.push(Curve { name: name.clone(), dots: drawn });
    }
    let bare = dots.clone();
    let hits = under(&set, &curves, &out, &steps, (cells, high));
    // Each name beside its own line, where nothing else is: on the right of it
    // in the lower half, else on the left in the upper one.
    let mut placed: Vec<(usize, usize, usize, String)> = Vec::new();
    let mut unplaced: Vec<usize> = Vec::new();
    if set.named || set.split() {
        let mut taken = vec![vec![false; cells]; high + 1];
        for (i, curve) in out.iter().enumerate() {
            let text = truncate(&curve.name, NAME);
            let long = str_width(&text);
            let free = |row: usize, from: usize, taken: &Vec<Vec<bool>>| {
                from + long < cells
                    && (from.saturating_sub(1)..=from + long).all(|c| bare.is_blank(c, row) && !taken[row][c])
            };
            // The cells the line itself takes in a row.
            let own = |row: usize| {
                let (hi, lo) = (4 * (high - row) + 3, 4 * (high - row));
                let hit = |px: &usize| curve.dots[*px].is_some_and(|(a, b)| a <= hi && b >= lo);
                let mut held = (0..2 * cells).filter(hit);
                let first = held.next()?;
                Some((first / 2, held.next_back().unwrap_or(first) / 2))
            };
            // Staggered, so that names of lines close by do not chase each other.
            let start = high / 2 + i % 3;
            let order = (0..=high).flat_map(|d| [start + d, start.wrapping_sub(d)]).filter(|r| *r >= 1 && *r < high);
            let spot = order.filter_map(|row| own(row).map(|o| (row, o))).find_map(|(row, (first, last))| {
                let right = last + 2;
                let left = first.checked_sub(long + 1).filter(|&f| f >= 1);
                if free(row, right, &taken) {
                    Some((row, right))
                } else {
                    left.filter(|&f| free(row, f, &taken)).map(|f| (row, f))
                }
            });
            if let Some((row, from)) = spot {
                taken[row][from.saturating_sub(1)..=from + long].fill(true);
                placed.push((row, from, i, text));
            } else {
                unplaced.push(i);
            }
        }
    }
    // A line with no room beside it has its name over the panel, which only
    // colour can tell apart.
    let colour = opts.surface == Surface::Colour;
    let all: Vec<_> =
        unplaced.iter().map(|&i| dist::key('█', Tone::Series(i), truncate(&out[i].name, NAME))).collect();
    let keys = if colour { dist::fit_keys(all, width) } else { Vec::new() };
    let left: Vec<&str> = unplaced[keys.len()..].iter().map(|&i| out[i].name.as_str()).collect();
    if !left.is_empty() {
        set.notes.push(format!("no room for the name of {}", left.join(", ")));
    }
    let over = usize::from(!keys.is_empty());
    let x = GUTTER;
    let Page { mut canvas, top } =
        rows::page(&set.title, &subtitle, &summary, over + high + 2, &set.notes, width);

    draw_key(&mut canvas, &keys, (x, width), top, opts.surface);
    let top = top + over;
    dots.thicken();
    dots.blit_in_turns(&mut canvas, x, top);
    for step in 0..=4 {
        let row = top + high / 4 * step;
        let text = format!("{}%", 100 - 25 * step);
        canvas.text(GUTTER - 1 - str_width(&text), row, &text, Role::TickLabel, None);
        for cell in 0..cells {
            if bare.is_blank(cell, row - top) {
                // Half of the values is where the medians are read.
                let role = if step == 2 { Role::ZeroRule } else { Role::Rule };
                canvas.rule(x + cell, row, cell, role);
            }
        }
    }
    draw_x_axis(&mut canvas, &ticks, x, top + high + 1);

    for (row, from, i, text) in &placed {
        canvas.text(x + from, top + row, text, Role::Label, Some(*i));
    }
    if colour {
        paint(&mut canvas, (x, top), cells, high + 1);
    }
    canvas.lies_under((x, top, cells, high + 1), hits);
    let stats = if opts.stats { set.stats() } else { Vec::new() };
    let notes = set.notes.clone();
    let meta = EcdfMeta { x, y: top, rows: high + 1, reach, curves: out };
    (rows::frame(canvas, notes, stats, opts), meta)
}

/// What each cell of a line says: the count and the share of the values at or
/// below the greatest one placed there, off the steps the line was drawn by. A
/// cell that several lines run through says each. The rows below one point are
/// below every later one too, so they are counted in words and never picked.
fn under(
    set: &Set, curves: &[(String, Values)], drawn: &[Curve], steps: &[Vec<usize>], (cells, high): (usize, usize),
) -> Hits {
    /// The most lines named in one cell.
    const NAMED: usize = 3;
    let mut hits = Hits::new(cells, high + 1);
    // Among several a line is said in short, so that all of them fit.
    let say = |i: usize, cell: usize, alone: bool| {
        let (name, values) = &curves[i];
        // The line ends where its last value is, which may be the left half.
        let (before, here) = (steps[i][2 * cell], steps[i][2 * cell + 1].max(steps[i][2 * cell + 2]));
        let n = values.count();
        let at = set.show(values.sorted[here.max(1) - 1]);
        if !alone {
            return format!("{} {} of {} ≤ {at}", clean(name), dist::count(here), dist::count(n));
        }
        let share = short(here as f64 / n as f64 * 100.0);
        let head = if name.is_empty() { String::new() } else { format!("{}: ", clean(name)) };
        let flat = match values.sorted.get(here).filter(|_| here == before) {
            Some(&next) => format!(", none more before {}", set.show(next)),
            None => String::new(),
        };
        format!("{head}{} of {} at or below {at} ({share}%){flat}", dist::count(here), dist::count(n))
    };
    let mut known: HashMap<(usize, Vec<usize>), usize> = HashMap::new();
    for row in 0..=high {
        let (low, top) = (4 * (high - row), 4 * (high - row) + 3);
        for cell in 0..cells {
            let runs = |c: &Curve| c.dots[2 * cell..2 * cell + 2].iter().flatten().any(|&(a, b)| a <= top && b >= low);
            let here: Vec<usize> = (0..drawn.len()).filter(|&i| runs(&drawn[i])).collect();
            if here.is_empty() {
                continue;
            }
            let hit = *known.entry((cell, here.clone())).or_insert_with(|| {
                let mut said: Vec<String> = here.iter().take(NAMED).map(|&i| say(i, cell, here.len() == 1)).collect();
                if here.len() > NAMED {
                    said.push(format!("{} more", here.len() - NAMED));
                }
                if here.len() > 1 {
                    said[0].insert_str(0, &format!("{} lines here: ", here.len()));
                }
                hits.add(said.join(" · "), Vec::new())
            });
            hits.put(cell, row, hit);
        }
    }
    hits.done()
}

/// The panel behind the lines, the rules and the names.
fn paint(canvas: &mut crate::canvas::Canvas, (x, top): (usize, usize), w: usize, rows: usize) {
    for y in top..top + rows {
        for cell in x..x + w {
            let at = canvas.get(cell, y);
            if at.continuation {
                continue;
            }
            let (ch, series) = (at.ch, at.series);
            let fg = match at.role {
                Role::Mark | Role::Label => Tone::Series(series.unwrap_or(0)),
                Role::Rule => Tone::Rule,
                Role::ZeroRule => Tone::ZeroRule,
                _ => Tone::Panel,
            };
            canvas.put(cell, y, ch, Role::Paint { fg, bg: Tone::Panel }, series);
        }
    }
}
