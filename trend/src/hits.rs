//! Marks that know their rows: what a cell shows, said by the chart in words,
//! and exactly which rows of the table went into it.
//!
//! [`crate::under::Axes`] says what a cell stands for as conditions on
//! columns. A tile of a heat map, a candle or a pooled step is no such
//! condition. A kind that draws those makes a [`Hits`] beside its marks: one
//! hit for each thing drawn, put on the cells that thing was painted on. A cell
//! painted over belongs to the last one put there, as on the canvas.
//!
//! The rows are those of the table the kind was given by the command line,
//! never of a table made on the way.

use std::collections::HashSet;

use crate::num::full_grouped;
use crate::under::{Spot, Under};

/// One thing that was drawn.
#[derive(Debug, Clone, Default)]
struct Hit {
    said: String,
    rows: Vec<usize>,
}

/// The things drawn on `width` by `height` cells.
#[derive(Debug, Clone)]
pub struct Hits {
    width: usize,
    cells: Vec<Option<usize>>,
    hits: Vec<Hit>,
    tiled: bool,
    pick: bool,
    values: Vec<usize>,
}

impl Hits {
    pub fn new(width: usize, height: usize) -> Hits {
        Hits {
            width,
            cells: vec![None; width * height],
            hits: Vec::new(),
            tiled: false,
            pick: false,
            values: Vec::new(),
        }
    }

    /// A thing, what it reads as, and the rows in it. With no rows it is only
    /// read. Returns its number.
    pub fn add(&mut self, said: String, mut rows: Vec<usize>) -> usize {
        rows.sort_unstable();
        rows.dedup();
        self.hits.push(Hit { said, rows });
        self.hits.len() - 1
    }

    /// Thing `hit` was painted on this cell.
    pub fn put(&mut self, x: usize, y: usize, hit: usize) {
        if x < self.width {
            if let Some(cell) = self.cells.get_mut(y * self.width + x) {
                *cell = Some(hit);
            }
        }
    }

    /// Nothing is on this cell any more.
    pub fn clear(&mut self, x: usize, y: usize) {
        if let Some(cell) = self.cells.get_mut(y * self.width + x).filter(|_| x < self.width) {
            *cell = None;
        }
    }

    /// Whole cells are painted.
    pub fn tiled(mut self) -> Hits {
        self.tiled = true;
        self
    }

    /// The columns a picked range is summed up by.
    pub fn summed_by(mut self, columns: Vec<usize>) -> Hits {
        self.values = columns;
        self
    }

    /// Ready to be put under the canvas. A range may be picked only where no
    /// row lies in two things, for the chats add things up and cannot tell, and
    /// where nothing with rows is hidden, for all of the chart is all of it.
    pub fn done(mut self) -> Hits {
        let mut all: Vec<usize> = self.hits.iter().flat_map(|h| &h.rows).copied().collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        let seen: HashSet<usize> = self.cells.iter().flatten().copied().collect();
        let hidden = self.hits.iter().enumerate().any(|(i, h)| !h.rows.is_empty() && !seen.contains(&i));
        self.pick = count > 0 && all.len() == count && !hidden;
        self
    }
}

impl Under for Hits {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let hit = &self.hits[self.hit(x, y)?];
        Some(Spot { spans: Vec::new(), said: hit.said.clone() })
    }

    fn row_ids(&self, x: usize, y: usize) -> Option<&[usize]> {
        Some(&self.hits[self.hit(x, y)?].rows)
    }

    fn hit(&self, x: usize, y: usize) -> Option<usize> {
        self.cells.get(y * self.width + x).copied().flatten()
    }

    fn is_exact(&self) -> bool {
        true
    }

    fn can_pick(&self) -> bool {
        self.pick
    }

    fn is_tiled(&self) -> bool {
        self.tiled
    }

    fn values(&self) -> &[usize] {
        &self.values
    }
}

/// Four figures: enough to read, and never a rounded number shown as exact.
pub fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return full_grouped(v);
    }
    let decimals = (3 - v.abs().log10().floor() as i32).clamp(0, 12) as usize;
    let rounded: f64 = format!("{v:.decimals$}").parse().unwrap_or(v);
    full_grouped(rounded)
}

/// A name as it is read out: a control character would break the line.
pub fn clean(name: &str) -> String {
    name.replace(char::is_control, " ")
}

/// The boxes `(left, top, right, bottom)`, ends included, that cover exactly
/// these cells, given row by row from the left.
pub fn boxes(cells: &[(usize, usize)]) -> Vec<(usize, usize, usize, usize)> {
    let mut runs: Vec<(usize, usize, usize, usize)> = Vec::new();
    for &(x, y) in cells {
        match runs.last_mut() {
            Some(run) if run.1 == y && run.2 + 1 == x => run.2 = x,
            _ => runs.push((x, y, x, y)),
        }
    }
    let mut out: Vec<(usize, usize, usize, usize)> = Vec::new();
    for run in runs {
        // The same stretch on the row above makes one box of the two.
        match out.iter_mut().find(|b| b.3 + 1 == run.1 && (b.0, b.2) == (run.0, run.2)) {
            Some(held) => held.3 = run.1,
            None => out.push(run),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_covered_by_its_own_cells_only() {
        // An L, and one cell apart from it.
        let cells = [(0, 0), (4, 0), (0, 1), (0, 2), (1, 2)];
        assert_eq!(boxes(&cells), [(0, 0, 0, 1), (4, 0, 4, 0), (0, 2, 1, 2)]);
    }

    #[test]
    fn a_row_in_two_things_or_in_a_hidden_one_cannot_be_picked() {
        let hits = |b: Vec<usize>, at: usize| {
            let mut hits = Hits::new(2, 1);
            for (x, rows) in [(0, vec![1, 1, 2]), (at, b)] {
                let hit = hits.add(String::new(), rows);
                hits.put(x, 0, hit);
            }
            hits.done()
        };
        assert!(hits(vec![3], 1).can_pick());
        assert!(!hits(vec![2], 1).can_pick());
        assert!(!hits(vec![3], 0).can_pick(), "painted over");
        assert!(!Hits::new(1, 1).done().can_pick());
    }
}
