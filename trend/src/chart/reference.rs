//! A line that points are read against, on a scatter or on lines: a level, or
//! where y equals x. It is drawn faint, in the cells the data leaves free, and
//! the points on each side of it are counted.

use super::Options;
use crate::canvas::{Canvas, Pixels, Role};
use crate::num::full_grouped;
use crate::scale::{YScale, YTick};
use crate::theme::Tone;

/// Dot rows in a row of cells.
const DOTS: f64 = 4.0;

/// How many points lie on each side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Sides {
    pub above: usize,
    pub below: usize,
    pub on: usize,
}

impl Sides {
    /// Of `--target`; `None` where there is none.
    pub fn of(points: impl Iterator<Item = (f64, f64)>, opts: &Options) -> Option<Sides> {
        if opts.level.is_none() && !opts.diagonal {
            return None;
        }
        let mut sides = Sides::default();
        for (x, y) in points {
            match y.total_cmp(&opts.level.unwrap_or(x)) {
                _ if y == opts.level.unwrap_or(x) => sides.on += 1,
                std::cmp::Ordering::Greater => sides.above += 1,
                _ => sides.below += 1,
            }
        }
        Some(sides)
    }

    /// `121 points lie above 0, 118 below, 2 on it`
    pub fn said(&self, one: &str, line: &str) -> String {
        let count = |n: usize| crate::num::group_thousands(&n.to_string());
        let (s, lie) = if self.above == 1 { ("", "lies") } else { ("s", "lie") };
        let on = if self.on > 0 { format!(", {} on it", count(self.on)) } else { String::new() };
        format!("{} {one}{s} {lie} above {line}, {} below{on}", count(self.above), count(self.below))
    }

    pub fn stat(&self, line: &str) -> String {
        format!("target {line}: above={} below={} on={}", self.above, self.below, self.on)
    }
}

/// What the line is called: `y = x`, else the level as `say` writes it.
pub(super) fn name(opts: &Options, say: impl Fn(&str) -> String) -> String {
    opts.level.map_or_else(|| "y = x".to_string(), |v| say(&full_grouped(v)))
}

/// A level is a tick of its own: no other is written on its row or next to it.
pub(super) fn tick(y: &mut YScale, level: f64) {
    if y.power.is_some() || y.log && level <= 0.0 || y.ticks.iter().any(|t| t.value == level) {
        return;
    }
    let row = y.nearest_row(level);
    y.ticks.retain(|t| t.row.abs_diff(row) > 1);
    y.ticks.push(YTick { value: level, row, label: full_grouped(level) });
    y.ticks.sort_by_key(|t| t.row);
}

/// The dots of the line y = x in a plot of `cells` by `rows`. `value` is the x
/// in the middle of a dot column, `height` where a y stands in rows from the
/// top: on two unlike scales the line is a curve, through equal values.
pub(super) fn diagonal(
    (cells, rows): (usize, usize),
    value: impl Fn(usize) -> f64,
    height: impl Fn(f64) -> f64,
) -> Pixels {
    let mut dots = Pixels::new(cells, rows);
    let last = rows as f64 * DOTS - 1.0;
    let mut before: Option<f64> = None;
    for column in 0..cells * 2 {
        // A value with no place on a log axis is below it.
        let at = height(value(column));
        let at = if at.is_nan() { last + 1.0 } else { (at * DOTS).floor().clamp(-1.0, last + 1.0) };
        let from = before.replace(at).unwrap_or(at);
        // Where it is steep a column has every dot from the one before.
        let (high, low) = match at < from {
            true => (at, from - 1.0),
            false => ((from + 1.0).min(at), at),
        };
        let mut dot = high.max(0.0);
        while dot <= low.min(last) && (column % 4 < 3 || low > high) {
            dots.set(column, dot as usize, 0);
            dot += 1.0;
        }
    }
    dots
}

/// Put `dots` in the cells that no mark has.
pub(super) fn under(canvas: &mut Canvas, dots: &Pixels, (left, top): (usize, usize)) {
    for row in 0..dots.cells_high {
        for column in 0..dots.cells_wide {
            let Some(ch) = dots.glyph(column, row) else { continue };
            let (x, y) = (left + column, top + row);
            let cell = canvas.get(x, y);
            let free = matches!(cell.ch, ' ' | '─') || cell.ch == '▁' && cell.series.is_none();
            match cell.role {
                Role::Paint { bg, .. } if free => {
                    let series = cell.series;
                    canvas.put(x, y, ch, Role::Paint { fg: Tone::Text, bg }, series);
                }
                Role::Empty | Role::Rule | Role::ZeroRule => canvas.put(x, y, ch, Role::MarkLine, None),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_from_corner_to_corner_and_is_cut_at_the_edge() {
        let lit = |dots: &Pixels, x: usize, y: usize| dots.glyph(x, y).is_some();
        // x and y from 0 to 1.
        let dots = diagonal((10, 5), |c| (c as f64 + 0.5) / 20.0, |v| (1.0 - v) * 5.0);
        assert!(lit(&dots, 0, 4) && lit(&dots, 9, 0) && !lit(&dots, 0, 0) && !lit(&dots, 9, 4));
        // y from 0 to 0.5 only: it leaves at the top, half way along.
        let dots = diagonal((10, 5), |c| (c as f64 + 0.5) / 20.0, |v| (0.5 - v) * 10.0);
        assert!(lit(&dots, 0, 4) && lit(&dots, 4, 0) && (6..10).all(|x| (0..5).all(|y| !lit(&dots, x, y))));
    }
}
