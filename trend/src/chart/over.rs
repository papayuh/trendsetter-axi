//! Histograms of a few groups over each other on one plot, a colour each. In
//! every bin the smaller count stands in front of the larger, so that the top
//! of each group is seen.

use super::hist::{Columns, LEVELS};
use crate::canvas::{Canvas, Role};
use crate::theme::Tone;
use crate::under::{Spot, Under};

/// The most groups told apart on one plot; more have a panel each.
pub(super) const MOST: usize = 4;

/// Paint the counts of each group in `tall` rows from `top`, `cells` columns to
/// a bin; `full` is the count that fills them.
pub(super) fn paint(canvas: &mut Canvas, (top, tall): (usize, usize), counts: &[&[usize]], cells: usize, full: usize) {
    let bins = counts.iter().map(|c| c.len()).max().unwrap_or(0);
    for bin in 0..bins {
        // The groups of the bin from the front to the back.
        let mut held: Vec<(usize, usize)> = counts
            .iter()
            .enumerate()
            .filter_map(|(g, c)| {
                let count = *c.get(bin)?;
                let exact = count as f64 / full.max(1) as f64 * (tall * 8) as f64;
                (count > 0).then(|| ((exact.round() as usize).max(1), g))
            })
            .collect();
        held.sort();
        for up in 0..tall {
            let floor = up * 8;
            let mut here = held.iter().filter(|h| h.0 > floor);
            let (ch, fg, bg) = match here.next() {
                None => (' ', Tone::Panel, Tone::Panel),
                Some(&(height, g)) if height >= floor + 8 => ('█', Tone::Series(g), Tone::Series(g)),
                Some(&(height, g)) => {
                    let behind = here.find(|h| h.0 > height).map_or(Tone::Panel, |h| Tone::Series(h.1));
                    (LEVELS[height - floor - 1], Tone::Series(g), behind)
                }
            };
            for k in 0..cells {
                canvas.put(bin * cells + k, top + tall - 1 - up, ch, Role::Paint { fg, bg }, None);
            }
        }
    }
}

/// The bins under groups that share them: a bin says how many of each it holds.
#[derive(Debug)]
pub(super) struct Bins {
    pub(super) under: Columns,
    /// The name of each group and its counts.
    pub(super) groups: Vec<(String, Vec<usize>)>,
}

impl Under for Bins {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let bin = x / self.under.cells.max(1);
        let held: Vec<String> = self.groups.iter().map(|(name, c)| format!("{name} {}", c.get(bin).unwrap_or(&0))).collect();
        Some(Spot { said: held.join(", "), ..self.under.at(x, y)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smaller_count_stands_in_front() {
        let mut canvas = Canvas::new(2, 2);
        paint(&mut canvas, (0, 2), &[&[16, 4], &[8, 16]], 1, 16);
        let role = |x: usize, y: usize| canvas.get(x, y).role;
        // First bin: the second group covers the lower row, the first is over it.
        assert_eq!(role(0, 0), Role::Paint { fg: Tone::Series(0), bg: Tone::Series(0) });
        assert_eq!(role(0, 1), Role::Paint { fg: Tone::Series(1), bg: Tone::Series(1) });
        // Second bin: half a row of the first, the second behind it.
        assert_eq!(canvas.get(1, 1).ch, '▄');
        assert_eq!(role(1, 1), Role::Paint { fg: Tone::Series(0), bg: Tone::Series(1) });
    }
}
