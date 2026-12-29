//! The marks a line is drawn with: ribbons painted with backgrounds (the area
//! under a lone series, or blocks for several), box-drawing strokes and lines
//! of braille dots.
//!
//! A ribbon's top edge is a value of its column, exact to an eighth of a row,
//! so a value on a tick is flush with that tick's rule, as the top of a bar is:
//! the column's largest in a block, the one a stroke takes in an area. Nothing
//! goes below the lowest tick. So that a value on that floor can be seen, a top
//! edge is at least one eighth above it: the one place a mark may sit up to an
//! eighth above its value. Blocks in columns the line runs between both hold
//! the value where it crosses, so they touch.
//!
//! A lone series is an area: one tone from its top edge down to the floor, the
//! lowest tick, whatever the sign of the values. Several series as blocks run
//! down to the floor of the row holding the column's smallest value, one row
//! further when that would leave less than half a row.
//!
//! Everything under a top edge ends on a cell edge, and a cell with two zones
//! has the series in its lower one: no block glyph takes a background tone as
//! its ink, which a translucent background would show as another colour. A cell
//! the series owns whole is a full block on paint of the same tone, so the two
//! read as one.
//!
//! A stroke is within half a row of its value, where a tick's value is the
//! centre of its label's row. It is drawn in one of two ways, the same for all
//! lines of a plot (`fine_strokes`).
//!
//! On the rows, for lines that swing and for several lines in plain text: at
//! the middle of the row whose centre is nearest the value, the upper one for a
//! value exactly between two. It leaves a column on the row of that column's
//! value and comes in on the row the column before left, joined by a vertical
//! run.
//!
//! Inside the rows, for calm lines: every column takes a level piece at one of
//! six heights, a slant, or an upright with its arcs, chosen for the whole line
//! at once so that the pieces are near the values and meet (`fit`). A line
//! behind is never on the wrong side of one in front, and two level pieces that
//! share a cell take turns by column.
//!
//! Strokes take one value per column. A column with one point takes it. A
//! column with several shows its level: inside the rows the mean of the column,
//! and on the rows the median, half way between the middle two for an even
//! count. Only a value the chart names by itself takes its place: a mark, the
//! series' first value in its first column and its last value in its last, or
//! its largest or smallest value in the first column that holds it (the largest
//! if one holds both). A noisy series names none of those four. Any other
//! value, however far from the rest, moves its column's level and is not drawn
//! apart. A column with no point, between two points, takes the line between
//! them at its centre. A point with a gap or nothing on both sides is a dot in
//! a stroke.
//!
//! An area is drawn unasked only where no column holds several values. One
//! asked for on more takes the mean in every column, with no value apart.
//!
//! A line of dots passes through every value, each at its own dot column and
//! dot row; a dot column with several is lit from the lowest to the highest. A
//! noisy series with more than a value and a half to a cell, and any with more
//! than three, is the line of its cells' means instead, over faint dots for the
//! single values: past three values a cell the line through every value is a
//! band of upright runs in which nothing can be read.

use super::smooth;
use super::line::Series;
use crate::canvas::{thickened_with, Canvas, Pixels, Role};
use crate::scale::{XScale, YScale};
use crate::theme::Tone;

/// The range of a series inside one cell column, in eighths of a row down from
/// the top of the top rule's row (`YScale::pos`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    /// The highest value (smallest position).
    top: f64,
    bottom: f64,
}

fn include(part: &mut Option<Part>, p: f64) {
    let part = part.get_or_insert(Part { top: p, bottom: p });
    part.top = part.top.min(p);
    part.bottom = part.bottom.max(p);
}

/// The column, in cells across, holding `u`.
fn column_of(u: f64, cells: usize) -> usize {
    (u.max(0.0) as usize).min(cells - 1)
}

/// The polyline through the series' points, broken at missing values, clipped
/// to each cell column `[c, c + 1]`. A point with no neighbour is in its own
/// column only.
pub(super) fn trace(series: &Series, x: &XScale, y: &YScale) -> Vec<Option<Part>> {
    let cells = x.cells;
    let mut parts: Vec<Option<Part>> = vec![None; cells];
    // A point in cell units across and eighths down.
    let at = |i: usize| {
        let (vx, vy) = *series.points.get(i)?;
        Some((x.pos(vx) / 2.0, y.pos(vy?)))
    };
    for i in 0..series.points.len() {
        let Some((u0, p0)) = at(i) else {
            continue;
        };
        let Some((u1, p1)) = at(i + 1) else {
            if i.checked_sub(1).and_then(at).is_none() {
                include(&mut parts[column_of(u0, cells)], p0);
            }
            continue;
        };
        let on_line = |u: f64| {
            if u <= u0 {
                p0
            } else if u >= u1 {
                p1
            } else {
                p0 + (p1 - p0) * ((u - u0) / (u1 - u0))
            }
        };
        let first = (u0.ceil() - 1.0).max(0.0) as usize;
        let last = column_of(u1, cells);
        for (c, part) in parts.iter_mut().enumerate().take(last + 1).skip(first) {
            let (a, b) = (u0.max(c as f64), u1.min(c as f64 + 1.0));
            if a > b {
                continue;
            }
            // A step straight up or down has both ends at one place.
            let (pa, pb) = if u1 > u0 {
                (on_line(a), on_line(b))
            } else {
                (p0, p1)
            };
            include(part, pa);
            include(part, pb);
        }
    }
    parts
}

/// The eighths of a ribbon panel: the plot's rows. Its floor is the lowest
/// tick.
pub(super) fn slices(y: &YScale) -> usize {
    y.rows() * 8
}

/// A position in whole eighths, a tie going up.
fn slice(p: f64) -> usize {
    (p - 0.5).ceil().max(0.0) as usize
}

/// The thinnest a block may be, above the floor.
const LEAST: usize = 4;

/// The slice a top edge at `p` is on, over a panel `floor` slices tall.
fn top_edge(p: f64, floor: usize) -> usize {
    slice(p).min(floor - 1)
}

/// Where the top of an area's cell is drawn, in pixels from the top of the
/// cell: in Apple Terminal, and where a block fills the cell. A lower block of
/// n eighths, then the full block on panel, then paint, which fills the cell.
const TOPS: [(f64, f64); 10] = [
    (28.0, 28.0),
    (25.0, 24.5),
    (22.0, 21.0),
    (19.0, 17.5),
    (16.0, 14.0),
    (14.0, 10.5),
    (11.0, 7.0),
    (8.0, 3.5),
    (5.0, 0.0),
    (0.0, 0.0),
];
/// The index in [`TOPS`] of a full block on panel.
const OPEN: usize = 8;

/// The most a top may be from its value, in pixels, where blocks fill the cell.
/// Any less would leave Apple Terminal with tops over an eighth of a row off.
const FILLED: f64 = 4.5;

/// The slice an area's top edge at `p` is on, and whether its cell is a full
/// block on panel: the top nearest to the value in Apple Terminal, an eighth of
/// a row off at most, among those [`FILLED`] allows.
fn area_edge(p: f64, floor: usize) -> (usize, bool) {
    let row = (p.max(0.0) / 8.0).floor();
    let want = (p.max(0.0) - row * 8.0) * ROW / 8.0;
    let near = |i: &usize| (TOPS[*i].1 - want).abs() <= FILLED;
    let off = |i: &usize| (TOPS[*i].0 - want).abs();
    let best = (0..TOPS.len())
        .filter(near)
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(OPEN + 1);
    let slice = row as usize * 8 + 8 - best.min(8);
    // A value on the floor is one eighth above it, so that it can be seen.
    (slice.min(floor - 1), best == OPEN)
}

/// The slices `from..to` a block owns in a column: a mark under half a row
/// takes the row below as well.
pub(super) fn block_span(part: &Part, floor: usize) -> (usize, usize) {
    let top = top_edge(part.top, floor);
    // A value on a row edge ends there, whatever the last bits of it say.
    let lowest = (part.bottom - 1e-9).max((top + 1) as f64);
    let mut bottom = ((lowest / 8.0).ceil() as usize * 8).min(floor);
    if bottom - top < LEAST && bottom + 8 <= floor {
        bottom += 8;
    }
    (top, bottom)
}

/// The panel row holding the top edge of a ribbon at position `p`.
pub(super) fn value_row(p: f64, y: &YScale) -> usize {
    slice(p).min(slices(y) - 1) / 8
}

/// The text row of a stroke at `p`. A tick's position is the bottom edge of its
/// label's row and stands for that row's centre, half a row up.
pub(super) fn text_row(p: f64, y: &YScale) -> usize {
    let above = (p - 12.0) / 8.0;
    ((above - 1e-9).ceil().max(0.0) as usize).min(y.rows() - 1)
}

/// Who a slice of a ribbon panel belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Panel,
    Area,
    Ribbon(usize),
}

impl Owner {
    /// Who is kept when two runs are as long: ribbons over panel.
    fn rank(self) -> (u8, usize) {
        match self {
            Owner::Panel => (0, 0),
            Owner::Area => (1, 0),
            Owner::Ribbon(i) => (2, usize::MAX - i),
        }
    }

    fn tone(self) -> Tone {
        match self {
            Owner::Panel => Tone::Panel,
            Owner::Area => Tone::Area,
            Owner::Ribbon(i) => Tone::Series(i),
        }
    }
}

/// The runs of one cell, top to bottom, cut down to two by merging the shortest
/// into its longer neighbour, though never the first series'. The flag says
/// whether that was needed.
fn two_runs(cell: &[Owner]) -> (Vec<(Owner, usize)>, bool) {
    let mut runs: Vec<(Owner, usize)> = Vec::with_capacity(8);
    for &owner in cell {
        match runs.last_mut() {
            Some((o, n)) if *o == owner => *n += 1,
            _ => runs.push((owner, 1)),
        }
    }
    let merged = runs.len() > 2;
    // The top series is exact in every cell. Its run is at one end, so the
    // rest of the cell becomes whoever has most of it.
    let first = (Owner::Ribbon(0), 0);
    let end = [0, runs.len() - 1]
        .into_iter()
        .find(|&i| runs[i].0 == first.0);
    if let (true, Some(end)) = (merged, end) {
        let own = runs.remove(end);
        let other = runs
            .iter()
            .max_by_key(|r| (r.1, r.0.rank()))
            .map_or(Owner::Panel, |r| r.0);
        let rest = (other, cell.len() - own.1);
        let runs = if end == 0 {
            vec![own, rest]
        } else {
            vec![rest, own]
        };
        return (runs, true);
    }
    while runs.len() > 2 {
        let i = (0..runs.len())
            .min_by_key(|&i| (runs[i].1, runs[i].0.rank()))
            .unwrap_or(0);
        let length = |j: usize| (runs[j].1, runs[j].0.rank());
        let into = if i == 0 {
            1
        } else if i + 1 == runs.len() || length(i - 1) >= length(i + 1) {
            i - 1
        } else {
            i + 1
        };
        runs[into].1 += runs[i].1;
        runs.remove(i);
        runs.dedup_by(|next, kept| {
            let same = next.0 == kept.0;
            if same {
                kept.1 += next.1;
            }
            same
        });
    }
    (runs, merged)
}

/// The lower blocks, by eighths filled.
const LOWER: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// The tone of the rule on a row, if it has one.
fn rule_tone(y: &YScale, row: usize) -> Option<Tone> {
    let tick = y.ticks.iter().find(|t| t.row == row)?;
    let spans_zero = !y.log && y.lo < 0.0 && y.hi > 0.0;
    Some(if (spans_zero || y.shift != 0.0) && tick.value == 0.0 {
        Tone::ZeroRule
    } else {
        Tone::Rule
    })
}

/// A cell of bare panel: a rule on a tick row, or else blank.
fn bare(canvas: &mut Canvas, x: usize, row: usize, rule: Option<Tone>, at_y: usize) {
    let (ch, fg) = rule.map_or((' ', Tone::Panel), |tone| ('▁', tone));
    let role = Role::Paint {
        fg,
        bg: Tone::Panel,
    };
    canvas.put(x, at_y + row, ch, role, None);
}

/// Paint the panel with one ribbon per series, the first on top, or with the
/// area of a lone series. Returns the cells where three or more owners had to
/// be cut to two.
pub(super) fn ribbons(
    canvas: &mut Canvas,
    series: &[Series],
    x: &XScale,
    y: &YScale,
    (left, top): (usize, usize),
) -> usize {
    let height = slices(y);
    let mut columns = vec![vec![Owner::Panel; height]; x.cells];
    // The row of a column whose full block is on panel.
    let mut open: Vec<Option<usize>> = vec![None; x.cells];
    if let [one] = series {
        for ((column, pick), open) in columns.iter_mut().zip(picks(one, x, y, Rule::EveryMean)).zip(&mut open) {
            if let Some(p) = pick {
                let (edge, on_panel) = area_edge(p, height);
                column[edge..].fill(Owner::Area);
                *open = on_panel.then_some(edge / 8);
            }
        }
    } else {
        for (index, one) in series.iter().enumerate().rev() {
            for (column, part) in columns.iter_mut().zip(trace(one, x, y)) {
                if let Some(part) = part {
                    let (from, to) = block_span(&part, height);
                    column[from..to].fill(Owner::Ribbon(index));
                }
            }
        }
    }
    let mut merged_cells = 0;
    for row in 0..height / 8 {
        let rule = rule_tone(y, row);
        for (c, column) in columns.iter().enumerate() {
            let (runs, merged) = two_runs(&column[row * 8..(row + 1) * 8]);
            merged_cells += usize::from(merged);
            let (ch, fg, bg) = match runs[..] {
                [(Owner::Panel, _)] => {
                    bare(canvas, left + c, row, rule, top);
                    continue;
                }
                [(owner, _)] if open[c] == Some(row) => ('█', owner.tone(), Tone::Panel),
                [(owner, _)] => ('█', owner.tone(), owner.tone()),
                [(upper, _), (lower, n), ..] => (LOWER[n], lower.tone(), upper.tone()),
                [] => continue,
            };
            canvas.put(left + c, top + row, ch, Role::Paint { fg, bg }, None);
            if fg != bg && row + 1 < height / 8 {
                canvas.underline(left + c, top + row);
            }
        }
    }
    merged_cells
}

/// The panel behind braille dots.
pub(super) fn dot_panel(
    canvas: &mut Canvas,
    y: &YScale,
    dots: &Pixels,
    left: usize,
    top: usize,
) {
    let mut layer = Canvas::new(dots.cells_wide, dots.cells_high);
    dots.blit(&mut layer, 0, 0);
    for row in 0..y.rows() {
        let rule = rule_tone(y, row);
        for c in 0..dots.cells_wide {
            let dot = (row < layer.height).then(|| layer.get(c, row));
            match dot.and_then(|cell| Some((cell.ch, cell.series?))) {
                Some((ch, series)) => {
                    let role = Role::Paint {
                        fg: Tone::Series(series),
                        bg: Tone::Panel,
                    };
                    canvas.put(left + c, top + row, ch, role, Some(series));
                }
                None => bare(canvas, left + c, row, rule, top),
            }
        }
    }
}

/// Stroke glyphs by arms: left 1, right 2, up 4, down 8. Light with arcs,
/// heavy, double and dashed.
const STROKES: [[char; 16]; 4] = [
    [
        '─', '╴', '╶', '─', '╵', '╯', '╰', '┴', '╷', '╮', '╭', '┬', '│', '┤', '├', '┼',
    ],
    [
        '━', '╸', '╺', '━', '╹', '┛', '┗', '┻', '╻', '┓', '┏', '┳', '┃', '┫', '┣', '╋',
    ],
    [
        '═', '═', '═', '═', '║', '╝', '╚', '╩', '║', '╗', '╔', '╦', '║', '╣', '╠', '╬',
    ],
    [
        '┄', '╴', '╶', '┄', '╵', '╯', '╰', '┴', '╷', '╮', '╭', '┬', '┆', '┤', '├', '┼',
    ],
];

/// The straight piece of a series' stroke, for its label.
pub(super) fn sample(series: usize) -> char {
    STROKES[series % STROKES.len()][3]
}

/// What the columns of a plot show in place of their level, for its notes.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Shown {
    /// Every value of every series is on its line.
    pub(super) through: bool,
    /// A column shows its mean.
    pub(super) mean: bool,
    /// A column of several values shows the first, the last, the highest or
    /// the lowest value of its series: one flag for each, in that order.
    pub(super) own: [bool; 4],
    /// Columns of several values that show another value the chart names.
    pub(super) marked: usize,
}

/// What the columns of the series of a plot show.
pub(super) fn shown(series: &[Series], x: &XScale, y: &YScale, rule: Rule) -> Shown {
    let through = |one: &Series| rule == Rule::Median && one.through();
    if series.iter().all(through) {
        return Shown { through: true, ..Shown::default() };
    }
    let each: Vec<Picked> = series.iter().map(|one| choose(one, x, y, rule)).collect();
    let mut all = Shown::default();
    for one in &each {
        all.mean |= one.shown.mean;
        all.marked += one.shown.marked;
    }
    // `Each series' highest value` is said only where all of them show it. The
    // ones that do are counted with the other named values.
    let stands: Vec<[bool; 4]> =
        series.iter().zip(&each).map(|(one, p)| standing(one, x, y, &p.at)).collect();
    for which in 0..4 {
        let apart = each.iter().filter(|p| p.shown.own[which]).count();
        if stands.iter().all(|s| s[which]) {
            all.own[which] = apart > 0;
        } else {
            all.marked += apart;
        }
    }
    all
}

/// The positions that show a value of `column`: its own, and in the last
/// column of a series (`end`) the one before, where a named value stands when
/// the line has to end on its last value ([`end_on_last`]).
pub(super) fn beside(
    at: &[Option<f64>],
    column: usize,
    end: Option<usize>,
) -> impl Iterator<Item = f64> + '_ {
    let before = column.checked_sub(1).filter(|_| end == Some(column));
    [Some(column), before].into_iter().flatten().filter_map(|c| at.get(c).copied().flatten())
}

/// Whether the columns `at` hold the first, the last, the highest and the
/// lowest value of a series at its own height.
fn standing(series: &Series, x: &XScale, y: &YScale, at: &[Option<f64>]) -> [bool; 4] {
    let points: Vec<(f64, f64)> = series.drawn().collect();
    let end = points.last().map(|p| column_of(x.pos(p.0) / 2.0, x.cells));
    let here = |p: &(f64, f64)| {
        let column = column_of(x.pos(p.0) / 2.0, x.cells);
        beside(at, column, end).any(|pick| pick == y.pos(p.1))
    };
    let highest = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let lowest = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    [
        points.first().is_none_or(here),
        points.last().is_none_or(here),
        points.is_empty() || points.iter().any(|p| p.1 == highest && here(p)),
        points.is_empty() || points.iter().any(|p| p.1 == lowest && here(p)),
    ]
}

/// A series ends on its last value, the one its end label gives. A named value
/// in that same column stands in the column before, when that one holds values
/// and names none of its own: the high of a last year is then drawn, and the
/// line still ends where its label says.
fn end_on_last<T: Copy + PartialEq>(
    kept: &mut [Option<T>],
    column: usize,
    last: T,
    held: impl Fn(usize) -> bool,
) {
    let Some(named) = kept[column].filter(|&v| v != last) else {
        return;
    };
    if column > 0 && kept[column - 1].is_none() && held(column - 1) {
        kept[column - 1] = Some(named);
    }
    kept[column] = Some(last);
}

/// The middle value, or half way between the two middle ones of an even
/// count: never the larger of the two, which in columns of two values each
/// would draw every column at its top.
fn median(bucket: &[f64]) -> f64 {
    let mut sorted = bucket.to_vec();
    sorted.sort_by(f64::total_cmp);
    let half = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[half]
    } else {
        (sorted[half - 1] + sorted[half]) / 2.0
    }
}

/// The places in [`Shown::own`].
const FIRST: usize = 0;
const LAST: usize = 1;
const HIGHEST: usize = 2;
const LOWEST: usize = 3;

/// What the columns of a stroke take, and how they came by it.
struct Picked {
    at: Vec<Option<f64>>,
    shown: Shown,
}

/// The positions of a series' points, by the column each falls in.
fn columns_of(series: &Series, x: &XScale, y: &YScale) -> Vec<Vec<f64>> {
    let mut buckets: Vec<Vec<f64>> = vec![Vec::new(); x.cells];
    for (vx, vy) in series.drawn() {
        buckets[column_of(x.pos(vx) / 2.0, x.cells)].push(y.pos(vy));
    }
    buckets
}

/// How a column of several values comes by its position: see the module's
/// account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    /// A stroke on the rows: the median, but a named value stands apart.
    Median,
    /// A stroke inside the rows: the mean, but a named value stands apart. A
    /// median of a cycle and a part depends on where the column starts, and
    /// draws dips that are not in the data.
    Mean,
    /// An area: the mean in every column, with none apart.
    EveryMean,
}

/// The position each column of a stroke or an area takes.
pub(super) fn picks(series: &Series, x: &XScale, y: &YScale, rule: Rule) -> Vec<Option<f64>> {
    choose(series, x, y, rule).at
}

fn choose(series: &Series, x: &XScale, y: &YScale, rule: Rule) -> Picked {
    let cells = x.cells;
    let at = |i: usize| {
        let (vx, vy) = *series.points.get(i)?;
        Some((x.pos(vx) / 2.0, y.pos(vy?)))
    };
    let buckets = columns_of(series, x, y);
    // A value the chart names is drawn where it is, whatever else its column
    // holds.
    let mut kept: Vec<Option<f64>> = vec![None; cells];
    for &(vx, vy) in series.keep.iter().rev() {
        kept[column_of(x.pos(vx) / 2.0, cells)] = Some(y.pos(vy));
    }
    let mut means: Vec<f64> = vec![0.0; cells];
    for (vx, vy) in series.drawn() {
        let c = column_of(x.pos(vx) / 2.0, cells);
        means[c] += vy / buckets[c].len() as f64;
    }
    let mut shown = Shown::default();
    // The largest value is the highest, so the least position.
    let all = || buckets.iter().flatten().copied();
    let largest = all().fold(f64::INFINITY, f64::min);
    let smallest = all().fold(f64::NEG_INFINITY, f64::max);
    // The columns that hold points, and their medians.
    let held: Vec<(usize, f64)> = buckets
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.is_empty())
        .map(|(c, b)| (c, median(b)))
        .collect();
    // The first column that holds the largest value, and the smallest: where
    // the value comes again, those columns are as any other.
    let first_with = |p: f64| buckets.iter().position(|b| b.contains(&p));
    let (high_at, low_at) = (first_with(largest), first_with(smallest));
    let end = series.drawn().last().map(|(_, vy)| y.pos(vy));
    // In a noisy series one value is no better than the next: an end or an
    // extreme at its own height would bend the shape to a chance.
    let noisy = series.noisy;
    if let Some((vx, vy)) = series.drawn().last().filter(|_| !noisy || series.ends_own) {
        // Not onto a column that shows the first value or the other extreme.
        let open = |c: usize| {
            let b = &buckets[c];
            !b.is_empty() && c != held[0].0 && !b.contains(&largest) && !b.contains(&smallest)
        };
        end_on_last(&mut kept, column_of(x.pos(vx) / 2.0, cells), y.pos(vy), open);
    }
    let mut picks: Vec<Option<f64>> = vec![None; cells];
    for (i, &(c, middle)) in held.iter().enumerate() {
        let bucket = &buckets[c];
        let several = bucket.len() > 1;
        let ends = i + 1 == held.len();
        // The end label gives the last value, so that one comes first.
        let single = !noisy || !several;
        let pick = if rule == Rule::EveryMean {
            shown.mean |= several;
            y.pos(means[c])
        } else if let Some(p) = kept[c] {
            let own = match p {
                _ if ends && Some(p) == end => Some(LAST),
                _ if p == largest => Some(HIGHEST),
                _ if p == smallest => Some(LOWEST),
                _ if i == 0 && p == bucket[0] => Some(FIRST),
                _ => None,
            };
            match own {
                Some(which) => shown.own[which] |= several,
                None => shown.marked += usize::from(several),
            }
            p
        } else if ends && (single || series.ends_own) {
            shown.own[LAST] |= several;
            bucket[bucket.len() - 1]
        } else if i == 0 && single {
            shown.own[FIRST] |= several;
            bucket[0]
        } else if Some(c) == high_at && single {
            shown.own[HIGHEST] |= several;
            largest
        } else if Some(c) == low_at && single {
            shown.own[LOWEST] |= several;
            smallest
        } else if rule == Rule::Mean && several {
            shown.mean = true;
            y.pos(means[c])
        } else {
            middle
        };
        picks[c] = Some(pick);
    }
    for i in 1..series.points.len() {
        let (Some((u0, p0)), Some((u1, p1))) = (at(i - 1), at(i)) else {
            continue;
        };
        for c in column_of(u0, cells)..=column_of(u1, cells) {
            let centre = c as f64 + 0.5;
            if buckets[c].is_empty() && u0 <= centre && centre <= u1 && u1 > u0 {
                picks[c] = Some(p0 + (p1 - p0) * ((centre - u0) / (u1 - u0)));
            }
        }
    }
    Picked { at: picks, shown }
}

/// A stroke in one column: the rows it comes in and leaves on, and the arms
/// it has to the sides.
#[derive(Debug, Clone, Copy)]
struct Step {
    enter: usize,
    leave: usize,
    /// The first and last row it covers.
    span: (usize, usize),
    left: bool,
    right: bool,
    /// A point the line does not run to or from.
    dot: bool,
}

/// A series' stroke column by column.
fn steps(series: &Series, x: &XScale, y: &YScale, averaged: bool) -> Vec<Option<Step>> {
    let cells = x.cells;
    let picks = picks(series, x, y, if averaged { Rule::Mean } else { Rule::Median });
    // Whether the line runs on into each column from the one before.
    let mut linked = vec![false; cells + 1];
    for pair in series.points.windows(2) {
        let (Some(_), Some(_)) = (pair[0].1, pair[1].1) else {
            continue;
        };
        let column = |i: usize| column_of(x.pos(pair[i].0) / 2.0, cells);
        let (from, to) = (column(0), column(1));
        linked[from + 1..=to].fill(true);
    }
    let mut points = vec![0usize; cells];
    for (vx, _) in series.drawn() {
        points[column_of(x.pos(vx) / 2.0, cells)] += 1;
    }
    // A calm series on the rows runs through every value: a column goes from
    // the highest to the lowest of its values and leaves on its last one.
    let through = !averaged && series.through();
    let buckets = if through { columns_of(series, x, y) } else { Vec::new() };
    let mut left_at = None;
    (0..cells)
        .map(|c| {
            let own = buckets.get(c).filter(|b| !b.is_empty());
            let leave = match own.and_then(|b| b.last()) {
                Some(&p) => text_row(p, y),
                None => text_row(picks[c]?, y),
            };
            let after_gap = !linked[c] && left_at.is_some();
            let before_gap = !linked[c + 1] && picks[c + 1..].iter().any(Option::is_some);
            let enter = left_at.filter(|_| linked[c]).unwrap_or(leave);
            left_at = Some(leave);
            let rows = own.into_iter().flatten().map(|&p| text_row(p, y));
            let span = rows.fold((enter.min(leave), enter.max(leave)), |s, row| {
                (s.0.min(row), s.1.max(row))
            });
            let turns = enter != leave || span.0 != span.1;
            Some(Step {
                enter,
                leave,
                span,
                left: turns || !after_gap,
                right: turns || !before_gap,
                dot: !linked[c] && !linked[c + 1] && points[c] == 1,
            })
        })
        .collect()
}

/// How a mark stands in its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stands {
    /// A stroke placed inside its rows.
    Fine,
    /// A stroke on the rows.
    Rows,
    /// The top edge of an area.
    Area,
}

/// How far the marks of a plot are from the values: every value of the data
/// against the height drawn in its column, in rows, and whether a column holds
/// several.
pub(super) fn farthest(series: &[Series], x: &XScale, y: &YScale, stands: Stands) -> (f64, bool) {
    let (mut most, mut dense) = (0.0f64, false);
    let fitted = match stands {
        Stands::Fine => fits(series, x, y),
        _ => Vec::new(),
    };
    for (index, one) in series.iter().enumerate() {
        let rule = match stands {
            Stands::Fine => Rule::Mean,
            Stands::Rows => Rule::Median,
            Stands::Area => Rule::EveryMean,
        };
        let picks = picks(one, x, y, rule);
        for (c, bucket) in columns_of(one, x, y).iter().enumerate() {
            dense |= bucket.len() > 1;
            let Some(pick) = picks[c] else {
                continue;
            };
            for &p in bucket {
                let off = match stands {
                    Stands::Fine => match fitted[index][c] {
                        Some(piece) => piece.off(height(p), through(&picks, c, piece)),
                        None => 0.0,
                    },
                    Stands::Rows => {
                        let at = if one.through() { p } else { pick };
                        (text_row(at, y) as f64 * ROW + MIDDLE - height(p)).abs()
                    }
                    // A tick is the bottom edge of its row here.
                    Stands::Area => {
                        let (edge, on_panel) = area_edge(pick, slices(y));
                        (area_ink(edge, on_panel) - p / 8.0 * ROW).abs()
                    }
                };
                most = most.max(off / ROW);
            }
        }
    }
    (most, dense)
}

/// Where the ink of an area with its top edge on slice `edge` starts, in
/// [`ROW`]s from the top of the panel.
fn area_ink(edge: usize, on_panel: bool) -> f64 {
    let top = match edge % 8 {
        _ if on_panel => TOPS[OPEN].0,
        0 => 0.0,
        below => TOPS[8 - below].0,
    };
    (edge / 8) as f64 * ROW + top
}

/// Whether the line goes through column `c` the way the diagonal `piece` does:
/// from a value on one side of the column's to one on the other, and no farther
/// than those.
fn through(picks: &[Option<f64>], c: usize, piece: Piece) -> bool {
    let Piece::Slant { row, up } = piece else {
        return false;
    };
    let (top, bottom) = (row as f64 * ROW + SLANT.0, row as f64 * ROW + SLANT.1);
    let within = |high: f64, low: f64| {
        top >= height(high) - NEAR && bottom <= height(low) + NEAR
    };
    let before = c.checked_sub(1).and_then(|b| picks[b]);
    let after = picks.get(c + 1).copied().flatten();
    match (before, picks[c], after) {
        // Positions grow downwards.
        (Some(a), Some(b), Some(c)) if up => a > b && b > c && within(c, a),
        (Some(a), Some(b), Some(c)) => a < b && b < c && within(a, c),
        _ => false,
    }
}

/// The row each series' stroke ends on.
pub(super) fn end_rows(series: &[Series], x: &XScale, y: &YScale, fine: bool) -> Vec<Option<usize>> {
    if fine {
        let last = |line: Vec<Option<Piece>>| line.into_iter().rev().flatten().next();
        return fits(series, x, y).into_iter().map(|line| last(line).map(Piece::leave)).collect();
    }
    let last = |one| steps(one, x, y, false).into_iter().rev().flatten().next();
    series.iter().map(|one| last(one).map(|s| s.leave)).collect()
}

/// What the strokes in front have in one column: the rows they use, and the
/// true and the drawn height of each.
#[derive(Debug, Clone, Default)]
struct Front {
    rows: Vec<usize>,
    lines: Vec<(f64, f64)>,
}

/// Where a position belongs, in the units of [`ROW`]. A tick's position stands
/// for the middle of its label's row.
fn height(p: f64) -> f64 {
    (p / 8.0 - 1.0) * ROW + MIDDLE
}

/// The fine stroke of every series. One behind keeps out of the cells of those
/// in front where its value allows, on the side of them it belongs on.
fn fits(series: &[Series], x: &XScale, y: &YScale) -> Vec<Vec<Option<Piece>>> {
    let mut front = vec![Front::default(); x.cells];
    series
        .iter()
        .map(|one| {
            let line = fit(one, x, y, &front);
            for ((front, piece), p) in front.iter_mut().zip(&line).zip(picks(one, x, y, Rule::Mean)) {
                if let (Some(piece), Some(p)) = (piece, p) {
                    front.rows.extend(piece.rows());
                    front.lines.push((height(p), piece.heights().1));
                }
            }
            line
        })
        .collect()
}

/// The height of a row in the units the pieces of a fine stroke are measured
/// in: the pixels of a cell in Apple Terminal.
pub(super) const ROW: f64 = 28.0;
/// The middle of a row, where the arms of the box-drawing glyphs are.
const MIDDLE: f64 = 16.0;
/// How far down its row a stroke's value is, and the value of a line of dots,
/// in rows.
pub(super) const STROKE_AT: f64 = MIDDLE / ROW;
pub(super) const LINE_AT: f64 = RULE_AT / ROW;

/// How far down its row dot row `dot` of a cell is seen, in rows.
pub(super) fn dot_at(dot: usize) -> f64 {
    DOT_AT[dot.min(3)] / ROW
}

/// Level pieces by the height of their middle, from the top of the cell. Each
/// is as wide as the cell.
pub(super) const LEVELS: [(f64, char); 6] = [
    (6.0, '⎺'),
    (10.0, '⎻'),
    (MIDDLE, '─'),
    (19.0, '⎼'),
    (23.0, '⎽'),
    (26.0, '▁'),
];
/// Where a diagonal meets the sides of its cell, high and low.
const SLANT: (f64, f64) = (5.0, 27.0);

/// What a fine stroke draws in one column.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece {
    /// A level line in `row`.
    Level { row: usize, level: usize },
    /// A diagonal through `row`.
    Slant { row: usize, up: bool },
    /// Arms and uprights from one row's middle to another's, as in [`Step`].
    Turn { enter: usize, leave: usize },
    /// Half a level line, next to a gap.
    Half { row: usize, right: bool },
    Dot { row: usize },
}

impl Piece {
    fn leave(self) -> usize {
        match self {
            Piece::Level { row, .. }
            | Piece::Slant { row, .. }
            | Piece::Half { row, .. }
            | Piece::Dot { row } => row,
            Piece::Turn { leave, .. } => leave,
        }
    }

    fn rows(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Piece::Turn { enter, leave } => enter.min(leave)..=enter.max(leave),
            _ => self.leave()..=self.leave(),
        }
    }

    /// How far the piece is from a value of its column. A diagonal on a line that
    /// climbs or falls through the column passes through every height between its
    /// ends, so it is off by what lies beyond them.
    fn off(self, value: f64, through: bool) -> f64 {
        match self {
            Piece::Slant { row, .. } if through => {
                let top = row as f64 * ROW;
                (top + SLANT.0 - value).max(value - top - SLANT.1).max(0.0)
            }
            _ => (self.heights().1 - value).abs(),
        }
    }

    /// Heights on the left side, over the column's middle and on the right.
    fn heights(self) -> (f64, f64, f64) {
        let at = |row: usize, h: f64| row as f64 * ROW + h;
        match self {
            Piece::Level { row, level } => {
                let h = at(row, LEVELS[level].0);
                (h, h, h)
            }
            Piece::Slant { row, up } => {
                let (high, low) = (at(row, SLANT.0), at(row, SLANT.1));
                let middle = at(row, MIDDLE);
                if up { (low, middle, high) } else { (high, middle, low) }
            }
            Piece::Turn { enter, leave } => {
                (at(enter, MIDDLE), at(leave, MIDDLE), at(leave, MIDDLE))
            }
            Piece::Half { row, .. } | Piece::Dot { row } => {
                (at(row, MIDDLE), at(row, MIDDLE), at(row, MIDDLE))
            }
        }
    }
}

/// A fine stroke: for each column the piece that is near the column's value
/// and meets the pieces beside it, the best over the whole line. No piece is
/// farther from its value than half a row.
fn fit(series: &Series, x: &XScale, y: &YScale, front: &[Front]) -> Vec<Option<Piece>> {
    let picks = picks(series, x, y, Rule::Mean);
    let steps = steps(series, x, y, true);
    let first = steps.iter().position(Option::is_some);
    let last = steps.iter().rposition(Option::is_some);
    // The candidates of each column: cost so far, piece, candidate before.
    let mut table: Vec<Vec<(f64, Piece, usize)>> = Vec::with_capacity(x.cells);
    for (c, step) in steps.iter().enumerate() {
        let (Some(step), Some(p)) = (step, picks[c]) else {
            table.push(Vec::new());
            continue;
        };
        let value = height(p);
        let home = text_row(p, y);
        let mut here: Vec<Piece> = Vec::new();
        if step.dot {
            here.push(Piece::Dot { row: home });
        } else if !step.left || !step.right {
            here.push(Piece::Half { row: home, right: step.right });
        } else {
            for row in home.saturating_sub(1)..=(home + 1).min(y.rows() - 1) {
                here.extend((0..LEVELS.len()).map(|level| Piece::Level { row, level }));
                // A slant at an end would point past the value there.
                if Some(c) != first && Some(c) != last {
                    here.extend([true, false].map(|up| Piece::Slant { row, up }));
                }
            }
            here.push(Piece::Turn { enter: home, leave: home });
        }
        let before = c.checked_sub(1).map_or(&[][..], |b| &table[b][..]);
        let mut column = Vec::with_capacity(here.len());
        for piece in here {
            let off = (piece.heights().1 - value).abs();
            let through = through(&picks, c, piece);
            if matches!(piece, Piece::Slant { .. }) && !through {
                continue;
            }
            if piece.off(value, through) > NEAR + 1e-6 && !matches!(piece, Piece::Half { .. } | Piece::Dot { .. }) {
                continue;
            }
            let weight = if Some(c) == last { 4.0 } else { 1.0 };
            // Above a line in front that it is below, or the other way round.
            let shown = piece.heights().1;
            let crossed = front[c]
                .lines
                .iter()
                .any(|&(other, drawn)| (shown - drawn) * (value - other) < 0.0);
            let hidden = front[c].rows.contains(&piece.leave());
            let clash = if crossed { CROSSED } else if hidden { CLASH } else { 0.0 };
            let own = weight * (off / WANDER).powi(2) + clash;
            // An upright starts in the row the line is on.
            let joined = |from: Piece| {
                let right = from.heights().2;
                match piece {
                    Piece::Turn { leave, .. } => {
                        let enter = ((right - MIDDLE) / ROW).round().max(0.0) as usize;
                        let turn = Piece::Turn { enter, leave };
                        // Its end is behind a line it comes from the other side
                        // of: what shows of it would be on the wrong side.
                        let from = turn.heights().0;
                        let short = hidden
                            && front[c]
                                .lines
                                .iter()
                                .any(|&(other, _)| (from - other) * (value - other) < 0.0);
                        // Nor may it start past the value it comes from.
                        let past = c
                            .checked_sub(1)
                            .and_then(|b| picks[b])
                            .is_some_and(|p| (from - height(p)) * (from - value) > 0.0
                                && (from - height(p)).abs() > NEAR);
                        let extra = match (enter == leave || past, short) {
                            (true, _) => f64::INFINITY,
                            (false, true) => CROSSED,
                            (false, false) => UPRIGHT,
                        };
                        (turn, (right - from).abs(), extra)
                    }
                    // Two slants in a point would reach past both values.
                    Piece::Slant { up, .. } => {
                        let point = matches!(from, Piece::Slant { up: other, .. } if other != up);
                        let extra = if point { POINT } else { SLANTED };
                        (piece, (right - piece.heights().0).abs(), extra)
                    }
                    _ => (piece, (right - piece.heights().0).abs(), 0.0),
                }
            };
            let best = before
                .iter()
                .enumerate()
                .map(|(i, &(cost, from, _))| {
                    let (piece, gap, extra) = joined(from);
                    let gap = (gap - 3.0).max(0.0);
                    (cost + own + extra + (gap / GAP).powi(2), piece, i)
                })
                .filter(|b| b.0.is_finite())
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match best {
                Some(best) => column.push(best),
                None if before.is_empty() && !matches!(piece, Piece::Turn { .. }) => {
                    column.push((own, piece, 0));
                }
                None => {}
            }
        }
        table.push(column);
    }
    let mut out = vec![None; x.cells];
    let mut next: Option<usize> = None;
    for (c, column) in table.iter().enumerate().rev() {
        let at = next.or_else(|| {
            (0..column.len()).min_by(|&a, &b| column[a].0.total_cmp(&column[b].0))
        });
        next = None;
        if let Some(&(_, piece, before)) = at.and_then(|i| column.get(i)) {
            out[c] = Some(piece);
            if c > 0 && !table[c - 1].is_empty() {
                next = Some(before);
            }
        }
    }
    out
}

/// The farthest a piece may be from a point of the data: half the widest space
/// between two level pieces, the one from the lowest of a row to the highest of
/// the next.
const NEAR: f64 = 4.0;
/// How far a piece may be from its value, and from the piece before, at a cost
/// of one; and what an upright and a diagonal cost. An upright costs more than
/// a gap of half a row: readers took one in a gentle fall for a fault.
const WANDER: f64 = 5.0;
const GAP: f64 = 3.0;
const UPRIGHT: f64 = 14.0;
const SLANTED: f64 = 1.0;
const POINT: f64 = 1e3;
/// What it costs to go behind another series' stroke.
const CLASH: f64 = 6.0;
/// And to be drawn on the wrong side of one: more than any gap.
const CROSSED: f64 = 1e6;

/// What a cell of a stroke plot holds: the series in front, and the arms of
/// the glyph (left 1, right 2, up 4, down 8).
#[derive(Debug, Clone, Copy)]
pub(super) struct Stroke {
    series: usize,
    arms: usize,
    dot: bool,
    /// A piece with no arms, drawn as it is.
    ch: Option<char>,
}

impl Stroke {
    fn glyph(&self, style: &[char; 16]) -> char {
        if let Some(ch) = self.ch {
            ch
        } else if self.dot {
            '●'
        } else {
            style[self.arms]
        }
    }
}

/// Each series' stroke, the first in front: rows of the plot, a cell per
/// column. With `joined`, a cell two strokes use has the arms of both, so that
/// one behind is not cut; else it has those of the one in front.
pub(super) fn stroke_cells(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    joined: bool,
    fine: bool,
) -> Vec<Vec<Option<Stroke>>> {
    cells_and_spans(series, x, y, joined, fine).0
}

/// The first and last row each series inks in each column.
pub(super) type Spans = Vec<Vec<Option<(usize, usize)>>>;

/// [`stroke_cells`], and the spans of strokes on the rows, hidden ones too.
/// No spans for `fine` strokes.
fn cells_and_spans(
    series: &[Series],
    x: &XScale,
    y: &YScale,
    joined: bool,
    fine: bool,
) -> (Vec<Vec<Option<Stroke>>>, Spans) {
    let mut spans: Spans = vec![Vec::new(); series.len()];
    let mut cells: Vec<Vec<Option<Stroke>>> = vec![vec![None; x.cells]; y.rows()];
    let fitted = if fine { fits(series, x, y) } else { Vec::new() };
    for (index, one) in series.iter().enumerate().rev() {
        if fine {
            for (c, piece) in fitted[index].iter().copied().enumerate() {
                let Some(piece) = piece else {
                    continue;
                };
                // Two level lines in one cell take turns, so that neither is
                // lost where they run together.
                let level = |ch: char| LEVELS.iter().any(|l| l.1 == ch);
                if let Piece::Level { row, .. } = piece {
                    let other = cells[row][c].and_then(|s| s.ch);
                    let end = c + 1 == x.cells || c == 0;
                    if joined && !end && c % 2 == 1 && other.is_some_and(level) {
                        continue;
                    }
                }
                let mut put = |row: usize, arms: usize, ch: Option<char>, dot: bool| {
                    let behind = cells[row][c]
                        .filter(|s| joined && arms > 0 && !s.dot && s.ch.is_none())
                        .map_or(0, |s| s.arms);
                    cells[row][c] = Some(Stroke { series: index, arms: arms | behind, dot, ch });
                };
                match piece {
                    Piece::Level { row, level } => put(row, 0, Some(LEVELS[level].1), false),
                    Piece::Slant { row, up } => put(row, 0, Some(if up { '╱' } else { '╲' }), false),
                    Piece::Dot { row } => put(row, 0, None, true),
                    Piece::Half { row, right } => put(row, if right { 2 } else { 1 }, None, false),
                    Piece::Turn { enter, leave } => {
                        let (first, last) = (enter.min(leave), enter.max(leave));
                        for row in first..=last {
                            let arms = usize::from(row == enter)
                                | usize::from(row == leave) << 1
                                | usize::from(row > first) << 2
                                | usize::from(row < last) << 3;
                            put(row, arms, None, false);
                        }
                    }
                }
            }
            continue;
        }
        let steps = steps(one, x, y, false);
        spans[index] = steps.iter().map(|s| s.as_ref().map(|s| s.span)).collect();
        for (c, step) in steps.into_iter().enumerate() {
            let Some(step) = step else {
                continue;
            };
            let (first, last) = step.span;
            for (row, cells) in cells.iter_mut().enumerate().take(last + 1).skip(first) {
                let arms = usize::from(row == step.enter && step.left)
                    | usize::from(row == step.leave && step.right) << 1
                    | usize::from(row > first) << 2
                    | usize::from(row < last) << 3;
                let behind = cells[c]
                    .filter(|s| joined && !s.dot)
                    .map_or(0, |s| s.arms);
                cells[c] = Some(Stroke {
                    series: index,
                    arms: arms | behind,
                    dot: step.dot,
                    ch: None,
                });
            }
        }
    }
    (cells, spans)
}

/// Whether the strokes of a plot are placed inside their rows. Not when several
/// are told apart by the style of their arms, and not when a line swings: there
/// level pieces, slants and uprights mix into fragments, and readers would
/// rather have one connected line on the rows.
pub(super) fn fine_strokes(series: &[Series], x: &XScale, y: &YScale, colour: bool) -> bool {
    (colour || series.len() == 1)
        && !series.iter().any(|one| one.joined)
        && series.iter().all(|one| one.noisy || !tall(one, x, y))
        // Pieces inside the rows would leave a spike apart from its line.
        && series.iter().all(|one| !shares_dot_columns(one, x) || far_off(one, x).is_empty())
        && series.iter().all(|one| swings(&picks(one, x, y, Rule::Median)) * SWING_CELLS <= x.cells)
}

/// Whether some column holds values of a series that stand in different rows: a
/// piece placed inside one row cannot span them.
fn tall(series: &Series, x: &XScale, y: &YScale) -> bool {
    columns_of(series, x, y).iter().any(|bucket| {
        let mut rows = bucket.iter().map(|&p| text_row(p, y));
        rows.next().is_some_and(|first| rows.any(|row| row != first))
    })
}

/// A line may turn back once in this many cells and still be calm.
const SWING_CELLS: usize = 6;

/// How often a line turns back by a row or more.
fn swings(picks: &[Option<f64>]) -> usize {
    let mut heights = picks.iter().flatten().map(|p| p / 8.0);
    let Some(first) = heights.next() else {
        return 0;
    };
    // The way the line is going, and the farthest it has been that way.
    let (mut way, mut far, mut turns) = (0.0f64, first, 0);
    for h in heights {
        if way == 0.0 {
            if (h - far).abs() >= 1.0 {
                (way, far) = ((h - far).signum(), h);
            }
        } else if (h - far) * way > 0.0 {
            far = h;
        } else if (h - far).abs() >= 1.0 {
            (way, far) = (-way, h);
            turns += 1;
        }
    }
    turns
}

/// A stretch without values this many times the usual spacing of a series'
/// values is a hole in its line.
const HOLE: f64 = 3.0;
/// A stretch without values that leaves this many dot columns blank can be
/// seen as a gap.
const SEEN: usize = 2;

/// The x on each side of every hole of a line of dots: values missing in the
/// data over a stretch [`HOLE`] times the middle spacing of the values, or
/// longer; and over a shorter stretch that leaves [`SEEN`] dot columns blank,
/// so that the gap shows as one. Unless such short gaps come so often, before
/// a quarter of the values or more, that the line would be loose dots: then
/// they are joined over and the note counts them.
pub(super) fn holes(series: &Series, x: &XScale) -> Vec<(f64, f64)> {
    let (mut spacing, mut stretches) = (Vec::new(), Vec::new());
    let (mut last, mut missing, mut values) = (None::<f64>, false, 0usize);
    for &(at, y) in &series.points {
        if y.is_none() {
            missing = true;
            continue;
        }
        if let Some(before) = last {
            spacing.push(at - before);
            if missing {
                stretches.push((before, at));
            }
        }
        (last, missing) = (Some(at), false);
        values += 1;
    }
    spacing.sort_by(f64::total_cmp);
    let Some(&usual) = spacing.get(spacing.len() / 2) else {
        return Vec::new();
    };
    let long = |&(a, b): &(f64, f64)| b - a >= HOLE * usual * (1.0 - 1e-9);
    let seen = |&(a, b): &(f64, f64)| x.dot(b) > x.dot(a) + SEEN;
    let short = stretches.iter().filter(|s| !long(s) && seen(s)).count();
    let loose = short > 1 && short * 4 >= values;
    if !series.every_gap {
        stretches.retain(|s| long(s) || (!loose && seen(s)));
    }
    stretches
}

/// Where Apple Terminal draws the four dot rows of a braille cell, and the rule
/// `─` of a tick's row, in the units of [`ROW`] from the top of the cell: the
/// middle of each, measured in one capture. The dots do not divide the cell
/// evenly. They stand in its lower two thirds, and between the lowest dot of a
/// row and the highest of the row below is a band of half a row with no dot.
const DOT_AT: [f64; DOTS_A_ROW] = [9.9, 14.65, 19.4, 24.2];
const RULE_AT: f64 = 16.6;

/// The height of `v` on a line of dots, in rows from the top of the panel: a
/// tick's value is where the rule of its row is drawn.
fn line_height(v: f64, y: &YScale) -> f64 {
    y.pos(v) / 8.0 - 1.0 + RULE_AT / ROW
}

/// Where a dot row is drawn, in rows from the top of the panel.
fn dot_place(dot: usize) -> f64 {
    (dot / DOTS_A_ROW) as f64 + DOT_AT[dot % DOTS_A_ROW] / ROW
}

/// The middle of the mark of a dot row: of its two dots in a thick line.
fn mark_place(dot: usize, thick: bool) -> f64 {
    let row = dot - dot % DOTS_A_ROW;
    match thick {
        true => (dot_place(dot) + dot_place(row + thickened_with(dot % DOTS_A_ROW))) / 2.0,
        false => dot_place(dot),
    }
}

const DOTS_A_ROW: usize = 4;

/// The height of `v` in rows from the top of the panel, not yet on a dot.
fn dot_height(v: f64, y: &YScale) -> f64 {
    line_height(v, y)
}

/// The dot row drawn nearest to a height in rows, the upper of two as near:
/// one of the row the height is in, the lowest of the row above or the highest
/// of the row below.
fn dot_row(height: f64, y: &YScale) -> usize {
    let last = y.rows() * DOTS_A_ROW - 1;
    let row = (height.max(0.0).floor() as usize).min(y.rows() - 1);
    let from = (row * DOTS_A_ROW).saturating_sub(1);
    let to = ((row + 1) * DOTS_A_ROW).min(last);
    let off = |dot: &usize| (dot_place(*dot) - height).abs();
    (from..=to)
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(last)
}

/// Whether some column of the plot holds more than one value of a series: an
/// area of it would show a mean there.
pub(super) fn crowded(series: &Series, x: &XScale) -> bool {
    columns_of_x(series, x, 2).is_some()
}

/// Whether some dot column holds more than one value of a series.
pub(super) fn shares_dot_columns(series: &Series, x: &XScale) -> bool {
    columns_of_x(series, x, 1).is_some()
}

/// The first column `wide` dot columns across that holds two values, as the
/// values are in the order of their x.
fn columns_of_x(series: &Series, x: &XScale, wide: usize) -> Option<usize> {
    // The columns of strokes and areas are cells, `column_of`'s.
    let column = |vx: f64| match wide {
        1 => x.dot(vx),
        _ => column_of(x.pos(vx) / 2.0, x.cells),
    };
    let mut before = None;
    series.drawn().map(|(vx, _)| column(vx)).find(|&c| before.replace(c) == Some(c))
}

/// Whether a series has so many values that its line of dots shows the mean of
/// each cell, with every value as a faint dot behind it: a noisy series with
/// more than one and a half to a cell. A calm series, however many values it
/// has, is the line through every one: in each dot column from the lowest to
/// the highest value that falls into it, joined to the next.
pub(super) fn dense(series: &Series, x: &XScale) -> bool {
    // Several series on a plot count as the fullest of them, so that all are
    // drawn alike.
    let count = series.drawn().count().max(series.crowd);
    series.noisy && count * 2 > x.cells * 3
}

/// The farthest value of every spike of a series ([`smooth::spikes`]) that is
/// a tenth of all the values span or more: one for each thing that happened.
/// Where they come more often than once in [`COMB`] cells the series just
/// jumps, and only the one beyond all others is left.
pub(super) fn far_off(series: &Series, x: &XScale) -> Vec<(f64, f64)> {
    let points: Vec<(f64, f64)> = series.drawn().collect();
    let (low, high) = crate::stats::range(points.iter().map(|p| p.1));
    let mut far = smooth::spikes(&points).1;
    far.retain(|s| s.off.abs() * 10.0 >= high - low);
    if far.len() * COMB > x.cells {
        let lone = smooth::lone(&points);
        far.retain(|s| lone.is_some_and(|(a, b)| (a..=b).contains(&s.at)));
    }
    far.iter().map(|s| points[s.at]).collect()
}

/// The fewest cells to a spike that is drawn.
const COMB: usize = 8;

/// The line of a [`dense`] series: the mean of each cell at the cell's middle,
/// joined by straight runs, from its first value to its last. Where the means
/// turn, both dot columns of the cell take the mean, so that no peak is cut
/// short. A value a mark names is a dot at its own place, which the line does
/// not bend to.
///
/// A value far from the others of its cell is reached by an upright run of the
/// line ([`far_off`]): a mean would hide the one thing that happened.
fn mean_line(series: &Series, x: &XScale, y: &YScale, index: usize) -> Pixels {
    let mut dots = Pixels::new(x.cells, y.rows());
    let far = far_off(series, x);
    let holes = holes(series, x);
    let points: Vec<(f64, f64)> = series.drawn().collect();
    // The stretches between holes.
    let runs = points
        .chunk_by(|a, _| holes.binary_search_by(|h| h.0.total_cmp(&a.0)).is_err());
    for run in runs {
        // Each cell holding values: its middle in dot columns and the height
        // of their mean.
        let nodes: Vec<(f64, f64)> = run
            .chunk_by(|a, b| x.dot(a.0) / 2 == x.dot(b.0) / 2)
            .map(|cell| {
                let mean = cell.iter().map(|p| p.1 / cell.len() as f64).sum::<f64>();
                ((x.dot(cell[0].0) / 2 * 2) as f64 + 0.5, dot_height(mean, y))
            })
            .collect();
        let (first, last) = (x.dot(run[0].0), x.dot(run[run.len() - 1].0));
        let row = |k: usize| {
            let at = k as f64;
            let next = nodes.partition_point(|n| n.0 < at);
            // The node of this cell, where the means turn at it.
            let own = nodes.iter().position(|n| (n.0 - at).abs() < 1.0);
            let turn = own.filter(|&n| {
                n > 0 && n + 1 < nodes.len()
                    && (nodes[n].1 - nodes[n - 1].1) * (nodes[n].1 - nodes[n + 1].1) > 0.0
            });
            if series.ends_own && k == last && run.last() == points.last() {
                return dot_row(dot_height(run[run.len() - 1].1, y), y);
            }
            let height = match (turn, next.checked_sub(1).map(|b| nodes[b]), nodes.get(next)) {
                (Some(n), _, _) => nodes[n].1,
                (None, Some(a), Some(&b)) => a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0),
                (None, Some(a), None) => a.1,
                (None, None, Some(&b)) => b.1,
                (None, None, None) => 0.0,
            };
            dot_row(height, y)
        };
        if first == last {
            dots.dash(first, row(first), index);
        }
        for k in first..last {
            dots.line((k, row(k)), (k + 1, row(k + 1)), index);
        }
        for &(vx, vy) in far.iter().filter(|p| run[0].0 <= p.0 && p.0 <= run[run.len() - 1].0) {
            // As wide as the cell, so that it is no fainter than the line.
            let (k, end) = (x.dot(vx), dot_row(dot_height(vy, y), y));
            for k in [k, k ^ 1] {
                dots.line((k, row(k.clamp(first, last))), (k, end), index);
            }
        }
    }
    for &(vx, vy) in &series.keep {
        dots.set(x.dot(vx), dot_row(dot_height(vy, y), y), index);
    }
    dots
}

/// The farthest a value of a [`dense`] series lies from the mean of its cell,
/// which its line shows: in the units of the data on a linear scale, in rows
/// on a log one.
pub(super) fn mean_spread(series: &Series, x: &XScale, y: &YScale) -> f64 {
    let points: Vec<(f64, f64)> = series.drawn().collect();
    let place = |v: f64| if y.log { line_height(v, y) } else { v };
    points
        .chunk_by(|a, b| x.dot(a.0) / 2 == x.dot(b.0) / 2)
        .flat_map(|cell| {
            let mean = cell.iter().map(|p| p.1 / cell.len() as f64).sum::<f64>();
            cell.iter().map(move |p| (place(p.1) - place(mean)).abs())
        })
        .fold(0.0, f64::max)
}

/// Every value of a series as one dot at its own place.
fn value_dots(series: &Series, x: &XScale, y: &YScale, index: usize) -> Pixels {
    let mut dots = Pixels::new(x.cells, y.rows());
    for (vx, vy) in series.drawn() {
        dots.set(x.dot(vx), dot_row(dot_height(vy, y), y), index);
    }
    dots
}

/// One series as a line of dots. A [`dense`] one is its [`mean_line`]. Else the
/// line passes through every value, each at its own dot column and dot row,
/// joined to the next by the dots between unless a hole lies between them: a
/// dot column with several values is lit from the lowest to the highest. A
/// stretch between holes that stands in one dot column is made of dashes, so
/// that it can be seen.
pub(super) fn line_dots(series: &Series, x: &XScale, y: &YScale, index: usize) -> Pixels {
    if dense(series, x) {
        return mean_line(series, x, y, index);
    }
    let mut dots = Pixels::new(x.cells, y.rows());
    let holes = holes(series, x);
    let points: Vec<(f64, f64)> = series.drawn().collect();
    let hole = |a: f64, b: f64| {
        holes.binary_search_by(|h| h.0.total_cmp(&a).then(h.1.total_cmp(&b))).is_ok()
    };
    for run in points.chunk_by(|a, b| !hole(a.0, b.0)) {
        let at: Vec<(usize, usize)> =
            run.iter().map(|p| (x.dot(p.0), dot_row(dot_height(p.1, y), y))).collect();
        if at.first().map(|d| d.0) == at.last().map(|d| d.0) {
            for &(column, row) in &at {
                dots.dash(column, row, index);
            }
        }
        for pair in at.windows(2) {
            dots.line(pair[0], pair[1], index);
        }
    }
    // Of many values a spike is one dot column: as wide as the cell, it is no
    // fainter than the line.
    if shares_dot_columns(series, x) {
        for (vx, vy) in far_off(series, x) {
            let k = x.dot(vx);
            let near = points.partition_point(|p| p.0 < vx).checked_sub(1).map_or(vy, |i| points[i].1);
            let row = |v: f64| dot_row(dot_height(v, y), y);
            dots.line((k ^ 1, row(near)), (k ^ 1, row(vy)), index);
        }
    }
    dots
}

/// The farthest a value's position lies from the one its column is drawn at.
pub(super) fn column_spread(series: &[Series], x: &XScale, y: &YScale, rule: Rule) -> f64 {
    let mut most = 0.0f64;
    for one in series {
        let picks = picks(one, x, y, rule);
        for (pick, bucket) in picks.iter().zip(columns_of(one, x, y)) {
            let Some(pick) = pick else {
                continue;
            };
            most = bucket.iter().fold(most, |most, p| most.max((p - pick).abs()));
        }
    }
    most
}

/// How far lines of dots through every value are from their values, as
/// [`farthest`] has it, and whether a dot column holds several.
pub(super) fn line_farthest<'a>(
    series: impl IntoIterator<Item = &'a Series>,
    x: &XScale,
    y: &YScale,
    thick: bool,
) -> (f64, bool) {
    let (mut most, mut shared) = (0.0f64, false);
    for one in series {
        for (_, vy) in one.drawn() {
            let drawn = mark_place(dot_row(dot_height(vy, y), y), thick);
            most = most.max((drawn - line_height(vy, y)).abs());
        }
        shared |= shares_dot_columns(one, x);
    }
    (most, shared)
}

/// Whether the lines of a plot of so many are two dots thick. Blind readers
/// took the thick ones 12 of 12 times; past this many they would run together.
pub(super) fn thick(series: usize) -> bool {
    series <= MOST_THICK
}

const MOST_THICK: usize = 4;

/// The cells of the lines of a plot, and those of the faint values behind a
/// lone [`dense`] one.
fn line_layers(series: &[Series], x: &XScale, y: &YScale) -> (Canvas, Canvas) {
    let mut layer = Canvas::new(x.cells, y.rows());
    let mut behind = Canvas::new(x.cells, y.rows());
    // Every line keeps all its dots. A cell can have one colour only, and a
    // line that lost its dots to the one in front would look broken where the
    // data is whole.
    let own: Vec<Pixels> = series
        .iter()
        .enumerate()
        .map(|(index, one)| {
            let mut dots = line_dots(one, x, y, index);
            if thick(series.len()) {
                dots.thicken();
            }
            dots
        })
        .collect();
    let mut lines = Pixels::new(x.cells, y.rows());
    for (index, one) in series.iter().enumerate().rev() {
        lines.absorb(&own[index]);
        // Behind several lines the single values of each cannot be told from
        // the lines: there the note says how far they lie from them.
        if dense(one, x) && series.len() == 1 {
            value_dots(one, x, y, index).blit(&mut behind, 0, 0);
        }
    }
    for row in 0..y.rows() {
        for c in 0..x.cells {
            let Some(ch) = lines.glyph(c, row) else {
                continue;
            };
            let most = own.iter().map(|dots| dots.lit(c, row)).max().unwrap_or(0);
            let tied: Vec<usize> = (0..own.len()).filter(|&i| own[i].lit(c, row) == most).collect();
            layer.put(c, row, ch, Role::Mark, Some(tied[c % tied.len()]));
        }
    }
    (layer, behind)
}

/// Whether [`dot_lines`] shows any faint dot: a cell with one and none of a
/// line.
pub(super) fn faint_shows(series: &[Series], x: &XScale, y: &YScale) -> bool {
    let (layer, behind) = line_layers(series, x, y);
    (0..y.rows()).any(|row| {
        (0..x.cells).any(|c| layer.get(c, row).series.is_none() && behind.get(c, row).series.is_some())
    })
}

/// Draw the series as lines of dots on the panel of a stroke plot: a cell two
/// of them use holds the dots of both and is the colour of the one with more
/// dots of its own in it, a dot both light counted for both; equals take turns
/// by column, so that two lines running on the same dots are both seen. Under
/// a lone line lie the faint values of the [`dense`] series; a cell with any of
/// a line has no faint dot, and the front series' faint dots have a cell of
/// their own kind.
pub(super) fn dot_lines(
    canvas: &mut Canvas,
    series: &[Series],
    x: &XScale,
    y: &YScale,
    (left, top): (usize, usize),
) {
    let (layer, behind) = line_layers(series, x, y);
    for row in 0..y.rows() {
        let rule = rule_tone(y, row);
        for c in 0..x.cells {
            let cell = layer.get(c, row);
            let faint = behind.get(c, row);
            let (ch, fg, owner) = match (cell.series, faint.series) {
                (Some(i), _) => (cell.ch, Tone::Series(i), Some(i)),
                (None, Some(i)) => (faint.ch, Tone::Faint(i), Some(i)),
                (None, None) => {
                    let (ch, fg) = rule.map_or((' ', Tone::Panel), |tone| ('─', tone));
                    (ch, fg, None)
                }
            };
            let role = Role::Paint { fg, bg: Tone::Panel };
            canvas.put(left + c, top + row, ch, role, owner);
        }
    }
}

/// The lines of dots of a plot in plain text, whose rules are drawn already.
pub(super) fn dot_marks(
    canvas: &mut Canvas,
    series: &[Series],
    x: &XScale,
    y: &YScale,
    (left, top): (usize, usize),
) {
    let (layer, _) = line_layers(series, x, y);
    for row in 0..y.rows() {
        for c in 0..x.cells {
            let cell = layer.get(c, row);
            if cell.series.is_some() {
                canvas.put(left + c, top + row, cell.ch, Role::Mark, cell.series);
            }
        }
    }
}

/// A straight line of dashes from `a` to `b`, each an x and its height in rows:
/// three dot columns lit, one not, so that no cell along it is empty. The last
/// dot lies in the column of `b.0` and in the text row `end`.
pub(super) fn sloped_dashes(a: (f64, f64), b: (f64, f64), end: usize, x: &XScale, y: &YScale) -> Pixels {
    let mut dots = Pixels::new(x.cells, y.rows());
    let (from, to) = (x.dot(a.0), x.dot(b.0));
    let top = dot_row(a.1, y) as f64;
    // The dot of the row the line ends in that is nearest to its height.
    let last = dot_row(b.1, y).clamp(end * DOTS_A_ROW, end * DOTS_A_ROW + DOTS_A_ROW - 1) as f64;
    let at = |column: usize| {
        let share = (column - from) as f64 / (to - from).max(1) as f64;
        (top + (last - top) * share).round() as usize
    };
    for column in from..=to {
        if (column - from) % 4 < 3 || column + 1 >= to {
            dots.set(column, at(column), 0);
        }
    }
    dots
}

/// The row each line of dots ends on.
pub(super) fn line_ends(series: &[Series], x: &XScale, y: &YScale) -> Vec<Option<usize>> {
    series
        .iter()
        .map(|one| {
            let points: Vec<(f64, f64)> = one.drawn().collect();
            let &(vx, last) = points.last()?;
            let mut end = last;
            // A mean line ends on the mean of its last cell.
            if dense(one, x) {
                let cell = x.dot(vx) / 2;
                let tail: Vec<f64> = points
                    .iter()
                    .rev()
                    .take_while(|p| x.dot(p.0) / 2 == cell)
                    .map(|p| p.1)
                    .collect();
                end = tail.iter().map(|v| v / tail.len() as f64).sum::<f64>();
            }
            Some(dot_row(dot_height(end, y), y) / DOTS_A_ROW)
        })
        .collect()
}

/// Draw [`stroke_cells`] with the top rule's row on canvas row `top`. In
/// colour the panel is painted, every series has the light style in its tone
/// and a cell with no stroke holds the row's gridline; in plain text the
/// series differ by style and the rules are already there.
pub(super) fn strokes(
    canvas: &mut Canvas,
    series: &[Series],
    x: &XScale,
    y: &YScale,
    (left, top): (usize, usize),
    colour: bool,
) -> Spans {
    let (cells, spans) = cells_and_spans(series, x, y, colour, fine_strokes(series, x, y, colour));
    for (row, cells) in cells.iter().enumerate() {
        let rule = rule_tone(y, row);
        for (c, cell) in cells.iter().enumerate() {
            let (ch, role, owner) = match cell {
                Some(cell) if colour => {
                    let fg = Tone::Series(cell.series);
                    let role = Role::Paint { fg, bg: Tone::Panel };
                    (cell.glyph(&STROKES[0]), role, Some(cell.series))
                }
                Some(cell) => {
                    let style = &STROKES[cell.series % STROKES.len()];
                    (cell.glyph(style), Role::Mark, Some(cell.series))
                }
                None if colour => {
                    let (ch, fg) = rule.map_or((' ', Tone::Panel), |tone| ('─', tone));
                    (ch, Role::Paint { fg, bg: Tone::Panel }, None)
                }
                None => continue,
            };
            canvas.put(left + c, top + row, ch, role, owner);
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortest_run_joins_its_longer_neighbour() {
        let (a, b, p) = (Owner::Ribbon(0), Owner::Ribbon(1), Owner::Panel);
        let c = Owner::Ribbon(2);
        let cell = [p, p, p, c, b, b, b, b];
        assert_eq!(two_runs(&cell), (vec![(p, 3), (b, 5)], true));
        // As long as each other: the panel goes first.
        let cell = [p, p, c, c, c, c, b, b];
        assert_eq!(two_runs(&cell), (vec![(c, 6), (b, 2)], true));
        // The first series keeps exactly its slices, however few.
        let cell = [a, p, p, p, b, b, b, b];
        assert_eq!(two_runs(&cell), (vec![(a, 1), (b, 7)], true));
        let cell = [p, p, p, b, a, a, a, a];
        assert_eq!(two_runs(&cell), (vec![(p, 4), (a, 4)], true));
        let cell = [a, a, a, a, p, p, p, p];
        assert_eq!(two_runs(&cell), (vec![(a, 4), (p, 4)], false));
    }
}
