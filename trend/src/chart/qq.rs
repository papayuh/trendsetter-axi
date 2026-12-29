//! One sample against the standard normal: the i-th smallest of n values at the
//! quantile of `(i - 0.5) / n`. The reference line goes through the first and
//! third quartiles of both, so the tails do not set it.

use super::forms::{clean, columns_here, many, numeric, Ask};
use super::hist::percentile;
use super::xy::{finite, Point, PointPlot};
use super::Options;
use crate::data::Table;
use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::num::format_value;

/// The standard normal quantile for `0 < p < 1`, by Acklam's rational
/// approximation (relative error under 1.2e-9).
fn normal_quantile(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969683028665376e1, 2.209460984245205e2, -2.759285104469687e2,
        1.383577518672690e2, -3.066479806614716e1, 2.506628277459239,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e1, 1.615858368580409e2, -1.556989798598866e2,
        6.680131188771972e1, -1.328068155288572e1,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-3, -3.223964580411365e-1, -2.400758277161838,
        -2.549732539343734, 4.374664141464968, 2.938163982698783,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-3, 3.224671290700398e-1, 2.445134137142996, 3.754408661907416,
    ];
    const TAIL: f64 = 0.02425;
    let poly = |c: &[f64], x: f64| c.iter().fold(0.0, |sum, &k| sum * x + k);
    if p < TAIL {
        let q = (-2.0 * p.ln()).sqrt();
        poly(&C, q) / (poly(&D, q) * q + 1.0)
    } else if p > 1.0 - TAIL {
        -normal_quantile(1.0 - p)
    } else {
        let q = p - 0.5;
        let r = q * q;
        poly(&A, r) * q / (poly(&B, r) * r + 1.0)
    }
}

/// `(theoretical, observed)` for each value of a sorted sample. Ties keep one
/// rank each, so every value has a point of its own.
fn points(sorted: &[f64]) -> Vec<Point> {
    let n = sorted.len() as f64;
    sorted.iter().enumerate().map(|(i, &v)| (normal_quantile((i as f64 + 0.5) / n), v)).collect()
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let usage = "trend qq FILE -y COL";
    if ask.x.is_some() || ask.by.is_some() || ask.z.is_some() {
        return Err(Error::new("qq takes one sample: it does not take -x, --by or -z").hint(usage));
    }
    let &[y] = ask.ys.as_slice() else {
        return Err(Error::new("qq needs one explicit numeric -y").hint(usage).hint(columns_here(table)));
    };
    numeric(table, y, "-y")?;
    let mut sorted: Vec<f64> = (0..table.row_count).filter_map(|r| finite(table, y, r)).collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let omitted = table.row_count - n;
    if n < 2 {
        return Err(Error::new("qq needs at least two numeric values").hint(format!("{n} used, {omitted} skipped")));
    }
    let points = points(&sorted);
    let constant = sorted[0] == sorted[n - 1];
    let line = (!constant).then(|| {
        let (q1, q3) = (percentile(&sorted, 0.25), percentile(&sorted, 0.75));
        let z = normal_quantile(0.75);
        let slope = (q3 - q1) / (2.0 * z);
        let intercept = q1 / 2.0 + q3 / 2.0;
        let ends = [points[0].0, points[n - 1].0].map(|x| (x, slope.mul_add(x, intercept)));
        (slope, intercept, ends)
    });
    let held = clean(&table.columns[y].name);
    let title = opts.title.clone().unwrap_or_else(|| {
        format!("{} against a normal", super::words::for_people(&table.columns[y].name, opts.unit.as_deref()))
    });
    let subtitle = vec![
        "normal Q–Q".into(),
        format!("y: {held}, x: standard normal quantiles"),
        many(n, "value", "values"),
    ];
    let mut notes = table.notes.clone();
    if omitted > 0 {
        notes.push(format!("{} skipped without a number", many(omitted, "row", "rows")));
    }
    if constant {
        notes.push(format!("every value is {}: no reference line", format_value(sorted[0])));
    }
    let stats = match (opts.stats, line) {
        (false, _) => Vec::new(),
        (true, None) => vec![format!("qq: n={n}, skipped={omitted}, no line")],
        (true, Some((slope, intercept, _))) => {
            vec![format!("qq: n={n}, skipped={omitted}, quartile line slope={slope}, intercept={intercept}")]
        }
    };
    let guide = line.map(|l| (l.2, "line through the quartiles"));
    PointPlot { points: &points, guide, title, subtitle, notes, stats }.draw(table, y, ask.ascii, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_quantiles() {
        for (p, z) in [(0.5, 0.0), (0.75, 0.6744897501960817), (0.975, 1.959963984540054), (0.001, -3.090232306167813)] {
            assert!((normal_quantile(p) - z).abs() < 1e-8, "{p}");
        }
    }

    #[test]
    fn symmetric_ranks_and_every_tie_has_a_point() {
        let p = points(&[1.0, 2.0, 2.0, 2.0, 9.0]);
        assert_eq!(p.len(), 5);
        assert_eq!(p[2].0, 0.0);
        for i in 0..5 {
            assert!((p[i].0 + p[4 - i].0).abs() < 1e-12);
        }
        assert!(p.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
