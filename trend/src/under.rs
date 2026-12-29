//! What lies under the cells of a drawn chart: how `trend explore` can say
//! which rows a cell stands for.
//!
//! A kind says it while it draws, with one line:
//!
//! ```text
//! canvas.lies_under((left, top, w, h), Axes { across: Some(..), up: Some(..), said: vec![] });
//! ```
//!
//! [`Axes`] does for every chart whose columns stand for one thing and whose
//! rows for another: an [`Axis`] is a list of the edges, or of the names, of
//! its cells. A chart of another shape implements [`Under`] itself. The canvas
//! keeps the place right when the chart is put in a card or under another. A
//! kind that says nothing is drawn as ever; `explore` then tells that it has
//! no read-out.

use std::fmt::Debug;
use std::sync::Arc;

/// A condition on one column of the table the chart was drawn from.
#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    /// `from <= v < to`, or `v <= to` when `closed`. A time is in Unix
    /// milliseconds.
    Between { column: usize, from: f64, to: f64, closed: bool },
    /// The rows whose cell in this column reads as one of these names.
    Names { column: usize, names: Vec<String> },
}

/// What one cell stands for: the rows that meet every span.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spot {
    pub spans: Vec<Span>,
    /// What the chart itself shows there, `total 1,204`, where that is more
    /// than the rows say; else empty.
    pub said: String,
}

pub trait Under: Debug + Send + Sync {
    /// What lies under a cell, counted from the left and the top of the area
    /// it was given for. `None` where nothing does.
    fn at(&self, x: usize, y: usize) -> Option<Spot>;

    /// Exact row indices in the table the chart drew, when it tallied them.
    /// `Some(&[])` means this cell is empty, not that spans should be scanned.
    fn row_ids(&self, _x: usize, _y: usize) -> Option<&[usize]> {
        None
    }

    /// The number of the thing drawn on this cell, where the chart knows its
    /// marks one by one ([`crate::hits`]): cells of one number are one unit.
    fn hit(&self, _x: usize, _y: usize) -> Option<usize> {
        None
    }

    /// The rows come from [`Under::row_ids`] and the words from the chart: there
    /// are no conditions to go by.
    fn is_exact(&self) -> bool {
        false
    }

    /// Whether a range may be picked: not where a row lies in several things.
    fn can_pick(&self) -> bool {
        true
    }

    /// The columns a picked range is summed up by, where they are not those of
    /// the chart.
    fn values(&self) -> &[usize] {
        &[]
    }

    /// The cells follow one another, as days do: a range is all from the one
    /// to the other, not a rectangle.
    fn is_run(&self) -> bool {
        false
    }

    /// Whole cells are painted: a mark has to stand on them.
    fn is_tiled(&self) -> bool {
        false
    }
}

/// The cells of one direction, from the left or from the top.
#[derive(Debug, Clone, PartialEq)]
pub enum Axis {
    /// Cell `i` lies between `edges[i]` and `edges[i + 1]`, rising or falling.
    Edges { column: usize, edges: Vec<f64> },
    /// The names each cell stands for; none for a gap between two.
    Names { column: usize, names: Vec<Vec<String>> },
}

impl Axis {
    fn at(&self, i: usize) -> Option<Span> {
        match self {
            Axis::Edges { column, edges } => {
                let (a, b) = (*edges.get(i)?, *edges.get(i + 1)?);
                let most = edges.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let (from, to) = (a.min(b), a.max(b));
                Some(Span::Between { column: *column, from, to, closed: to == most })
            }
            Axis::Names { column, names } => {
                let names = names.get(i).filter(|n| !n.is_empty())?.clone();
                Some(Span::Names { column: *column, names })
            }
        }
    }
}

/// The edges of `cells` cells, rising, as the chart itself sorts values into
/// them: `cell` never falls as its value grows. `ends` are the least and the
/// greatest value drawn. The first and last cell are as wide as their
/// neighbours, or as far as the values go.
pub fn edges(cells: usize, ends: (f64, f64), log: bool, cell: impl Fn(f64) -> usize) -> Vec<f64> {
    let (to, back) = match log {
        true => (f64::log10 as fn(f64) -> f64, (|v| 10f64.powf(v)) as fn(f64) -> f64),
        false => ((|v| v) as fn(f64) -> f64, (|v| v) as fn(f64) -> f64),
    };
    let (lo, hi) = (to(ends.0), to(ends.1));
    // Far enough to pass every cell, those beyond the values too.
    let far = (hi - lo).max(hi.abs() * 1e-6).max(1e-6) * 4.0 * cells as f64;
    let mut out: Vec<f64> = (1..cells)
        .map(|i| {
            let (mut below, mut above) = (lo - far, hi + far);
            for _ in 0..200 {
                let middle = below + (above - below) / 2.0;
                if middle <= below || middle >= above {
                    break;
                }
                if cell(back(middle)) >= i { above = middle } else { below = middle }
            }
            back(above)
        })
        .collect();
    let (first, last) = match out[..] {
        [] => return vec![ends.0, ends.1],
        [one] => (one, one),
        _ => {
            let (a, b, y, z) = (to(out[0]), to(out[1]), to(out[out.len() - 2]), to(out[out.len() - 1]));
            (back(2.0 * a - b), back(2.0 * z - y))
        }
    };
    out.insert(0, first.min(ends.0));
    out.push(last.max(ends.1));
    out
}

/// A plot with one meaning across, another up, or only one of them.
#[derive(Debug, Clone, Default)]
pub struct Axes {
    pub across: Option<Axis>,
    pub up: Option<Axis>,
    /// What the chart shows in each column, or, with no `across`, in each row.
    pub said: Vec<String>,
}

impl Under for Axes {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let mut spans = Vec::new();
        for (axis, i) in [(&self.across, x), (&self.up, y)] {
            if let Some(axis) = axis {
                spans.push(axis.at(i)?);
            }
        }
        let i = if self.across.is_some() { x } else { y };
        let said = self.said.get(i).cloned().unwrap_or_default();
        Some(Spot { spans, said })
    }
}

/// One panel of several: its cells hold the rows of one name only.
#[derive(Debug, Clone)]
pub struct Panel<U> {
    /// The column that splits the chart, and the name of this panel.
    pub of: Option<(usize, String)>,
    pub under: U,
}

impl<U: Under> Under for Panel<U> {
    fn is_run(&self) -> bool {
        self.under.is_run()
    }

    fn is_tiled(&self) -> bool {
        self.under.is_tiled()
    }

    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let mut spot = self.under.at(x, y)?;
        if let Some((column, name)) = &self.of {
            spot.spans.push(Span::Names { column: *column, names: vec![name.clone()] });
        }
        Some(spot)
    }
}

/// One [`Under`] and the cells it speaks of.
#[derive(Debug, Clone)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub under: Arc<dyn Under>,
}

impl Area {
    fn local(&self, x: usize, y: usize) -> Option<(usize, usize)> {
        let (x, y) = (x.checked_sub(self.x)?, y.checked_sub(self.y)?);
        (x < self.w && y < self.h).then_some((x, y))
    }

    pub fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let (x, y) = self.local(x, y)?;
        self.under.at(x, y)
    }

    pub fn row_ids(&self, x: usize, y: usize) -> Option<&[usize]> {
        let (x, y) = self.local(x, y)?;
        self.under.row_ids(x, y)
    }

    pub fn hit(&self, x: usize, y: usize) -> Option<usize> {
        let (x, y) = self.local(x, y)?;
        self.under.hit(x, y)
    }

    /// Whether the cross on this cell is in the area. Between the marks of an
    /// exact chart it is, though nothing lies there.
    pub fn covers(&self, x: usize, y: usize) -> bool {
        self.local(x, y).is_some_and(|(x, y)| self.under.is_exact() || self.under.at(x, y).is_some())
    }
}

/// A plot with its original row indices bucketed by rendered cell.
#[derive(Debug)]
pub(crate) struct Indexed<U> {
    pub under: U,
    pub width: usize,
    pub rows: Vec<Vec<usize>>,
}

impl<U: Under> Under for Indexed<U> {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        self.under.at(x, y)
    }

    fn row_ids(&self, x: usize, y: usize) -> Option<&[usize]> {
        self.rows.get(y * self.width + x).map(Vec::as_slice)
    }
}

/// [`Axes`] whose cells are painted whole.
#[derive(Debug, Clone)]
pub struct Tiles(pub Axes);

impl Under for Tiles {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        self.0.at(x, y)
    }

    fn is_tiled(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_sort_as_the_chart_does() {
        let cell = |v: f64| (v / 10.0 + 0.3).floor().clamp(0.0, 4.0) as usize;
        let found = edges(5, (1.0, 46.0), false, cell);
        for v in 1..=46 {
            let v = f64::from(v);
            assert_eq!(cell(v), (0..5).find(|&i| v >= found[i] && (v < found[i + 1] || i == 4)).unwrap());
        }
        assert_eq!(found.len(), 6);
    }

    #[test]
    fn a_panel_keeps_to_its_own_name() {
        let across = Axis::Edges { column: 0, edges: vec![0.0, 1.0, 2.0] };
        let axes = Axes { across: Some(across), ..Axes::default() };
        let panel = Panel { of: Some((2, "south".to_string())), under: axes };
        let spans = panel.at(1, 0).unwrap().spans;
        assert_eq!(spans[0], Span::Between { column: 0, from: 1.0, to: 2.0, closed: true });
        assert_eq!(spans[1], Span::Names { column: 2, names: vec!["south".to_string()] });
        assert!(panel.at(2, 0).is_none());
    }
}
