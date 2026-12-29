//! The odd days of a daily series that follows the week: the day of a sale, a
//! day closed. A mean would smear them over their week, and a line through
//! every day would be a scribble: they stand out of a line of means, each at
//! its own value.

use super::line::Axis;
use super::smooth;

/// The most odd days that are shown as such. More are part of what the series
/// does.
const MOST: usize = 4;
/// The values a series needs before a day of it can be odd.
const LEAST: usize = 100;

/// The runs of odd days, each as its first, its last and its farthest place.
/// What the day of the week adds is taken off first: a Saturday is not odd.
pub(super) fn runs(axis: &Axis, points: &[(f64, f64)]) -> Vec<(usize, usize, usize)> {
    if points.len() < LEAST || !smooth::jumpy(axis, points, false) {
        return Vec::new();
    }
    let levels = smooth::level_values(axis, points);
    let level: Vec<(f64, f64)> = points.iter().zip(levels).map(|(p, y)| (p.0, y)).collect();
    let (low, high) = crate::stats::range(level.iter().map(|p| p.1));
    let (_, spikes) = smooth::spikes(&level);
    // What is told of a series is a quarter of all it spans, or more.
    let inside = |s: &&smooth::Spike| s.run.0 > 0 && s.run.1 + 1 < points.len();
    // Of a run the value to name is the farthest as it was measured.
    let far = |s: &smooth::Spike| {
        let y = |k: &usize| points[*k].1 * s.off.signum();
        (s.run.0..=s.run.1).rev().max_by(|a, b| y(a).total_cmp(&y(b))).unwrap_or(s.at)
    };
    let found: Vec<_> =
        spikes.iter().filter(inside).filter(|s| s.off.abs() * 4.0 >= high - low).map(|s| (s.run.0, s.run.1, far(s))).collect();
    if found.len() > MOST { Vec::new() } else { found }
}

/// A line of means with the odd days in it, each at its own value between the
/// level the line has the day before and the day after.
pub(super) fn into_line(means: Vec<(f64, f64)>, points: &[(f64, f64)], odd: &[(usize, usize, usize)]) -> Vec<(f64, f64)> {
    let level = |x: f64| {
        let k = means.partition_point(|p| p.0 < x);
        match (k.checked_sub(1).map(|k| means[k]), means.get(k)) {
            (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0),
            (Some(p), None) => p.1,
            (_, Some(p)) => p.1,
            (None, None) => 0.0,
        }
    };
    // Two means at one x are a jump, and stay.
    let mut line = means.clone();
    for &(a, b, _) in odd {
        let (before, after) = (points[a - 1].0, points[b + 1].0);
        let is_odd = |x: f64| odd.iter().any(|&(a, b, _)| points[a].0 <= x && x <= points[b].0);
        let foot = [(before, level(before)), (after, level(after))].into_iter().filter(|p| !is_odd(p.0));
        line.retain(|p| p.0 < before || p.0 > after);
        line.extend(points[a..=b].iter().copied().chain(foot));
    }
    line.sort_by(|a, b| a.0.total_cmp(&b.0));
    line
}
