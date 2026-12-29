//! What a chart of several lines says of how far apart they lie, where who ends
//! highest is not the story: a lead that closed, or lines that were far apart
//! somewhere else than at their end.

use crate::summary::{Fmt, SeriesFacts};

/// The fewest points on each side of the place where a lead closes.
const SIDE: usize = 3;

/// The points of every series at the places they all have, in order.
fn shared(series: &[SeriesFacts], told: &[usize]) -> Vec<(f64, Vec<f64>)> {
    let mut all: Vec<(f64, usize, f64)> = Vec::new();
    for (k, &i) in told.iter().enumerate() {
        all.extend(series[i].points.iter().map(|&(x, y)| (x, k, y)));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    all.chunk_by(|a, b| a.0 == b.0)
        .filter(|at| at.len() == told.len() && at.iter().enumerate().all(|(k, p)| p.1 == k))
        .map(|at| (at[0].0, at.iter().map(|p| p.2).collect()))
        .collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().map(|v| v / values.len() as f64).sum()
}

/// `B averages 5.2 points above A to Nov 5, 0.07 from Nov 6 on`: of two lines
/// with the same x values, where one lay clear above the other in every one of
/// the first points and in none of the later ones. Clear is more than half of
/// the widest gap; after it the mean gap is under a quarter of the one before.
pub(crate) fn closed(
    series: &[SeriesFacts],
    told: &[usize],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
    size: &dyn Fn(f64) -> String,
) -> Option<String> {
    let &[a, b] = told else { return None };
    let rows = shared(series, told);
    if rows.len() != series[a].points.len() || rows.len() != series[b].points.len() {
        return None;
    }
    let gaps: Vec<f64> = rows.iter().map(|(_, y)| y[0] - y[1]).collect();
    let half = gaps.iter().fold(0.0f64, |m, g| m.max(g.abs())) / 2.0;
    let way = gaps.first()?.signum();
    let k = gaps.iter().position(|g| g * way <= half)?;
    let (before, after) = gaps.split_at(k);
    let fits = k >= SIDE && after.len() >= SIDE && after.iter().all(|g| g.abs() <= half);
    let (led, left) = (mean(before) * way, mean(after) * way);
    if !fits || left.abs() * 4.0 >= led {
        return None;
    }
    let (high, low) = if way > 0.0 { (a, b) } else { (b, a) };
    let (last, next) = ((fmt.x)(rows[k - 1].0), (fmt.x)(rows[k].0));
    let (was, is) = (size(led), size(left.abs()));
    let under = if left < 0.0 && size(0.0) != is { " below" } else { "" };
    Some(format!("{} averages {was} above {} to {last}, {is}{under} from {next} on", name(high), name(low)))
}

/// `widest apart at 8: Working days 74%, Days off 5%`: where the lines lie less
/// than half as far apart at their end as somewhere before it. `None` where the
/// end tells it.
pub(crate) fn widest(
    series: &[SeriesFacts],
    told: &[usize],
    name: &dyn Fn(usize) -> String,
    fmt: &Fmt,
) -> Option<String> {
    let rows = shared(series, told);
    let ends = |ys: &[f64]| {
        let top = (0..ys.len()).reduce(|a, b| if ys[b] > ys[a] { b } else { a });
        let low = (0..ys.len()).reduce(|a, b| if ys[b] < ys[a] { b } else { a });
        (top.unwrap_or(0), low.unwrap_or(0))
    };
    let spread = |ys: &[f64]| {
        let (top, low) = ends(ys);
        ys[top] / 2.0 - ys[low] / 2.0
    };
    if rows.len() < 2 * SIDE {
        return None;
    }
    let most = rows.iter().reduce(|a, b| if spread(&b.1) > spread(&a.1) { b } else { a })?;
    if spread(&rows.last()?.1) >= spread(&most.1) / 2.0 {
        return None;
    }
    let (top, low) = ends(&most.1);
    let value = fmt.value;
    Some(format!(
        "widest apart at {}: {} {}, {} {}",
        (fmt.x)(most.0),
        name(told[top]),
        value(most.1[top]),
        name(told[low]),
        value(most.1[low])
    ))
}

/// The series that reach the last x of all; one that stops before it is not
/// ranked by its last value against those.
pub(crate) fn reaching(series: &[SeriesFacts], ends: &[(usize, f64)]) -> Vec<(usize, f64)> {
    let last = |i: usize| series[i].points.last().map_or(f64::NEG_INFINITY, |p| p.0);
    let end = ends.iter().map(|e| last(e.0)).fold(f64::NEG_INFINITY, f64::max);
    ends.iter().copied().filter(|e| last(e.0) == end).collect()
}
