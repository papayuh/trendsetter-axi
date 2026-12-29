//! Unweighted ordinary least squares on the original numeric coordinates.

use super::forms::{clean, columns_here, many, numeric, Ask};
use super::xy::{finite, Point, PointPlot};
use super::Options;
use crate::data::Table;
use crate::error::{Error, Result};
use crate::frame::Frame;

struct Fit {
    slope: f64,
    intercept: f64,
    ends: [Point; 2],
}

fn least_squares(points: &[Point]) -> Result<Fit> {
    let (lo, hi) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(x, _)| {
        (lo.min(x), hi.max(x))
    });
    if points.len() < 2 || lo == hi {
        return Err(Error::new("fit needs at least two usable pairs with distinct x values"));
    }
    let n = points.len() as f64;
    let (mx, my) = points.iter().fold((0.0, 0.0), |(a, b), &(x, y)| (a + x / n, b + y / n));
    let (xx, xy) = points.iter().fold((0.0, 0.0), |(xx, xy), &(x, y)| {
        let dx = x - mx;
        (dx.mul_add(dx, xx), dx.mul_add(y - my, xy))
    });
    let slope = xy / xx;
    let intercept = slope.mul_add(-mx, my);
    let ends = [lo, hi].map(|x| (x, slope.mul_add(x - mx, my)));
    if xx <= 0.0 || ![xx, xy, slope, intercept, ends[0].1, ends[1].1].iter().all(|v| v.is_finite()) {
        return Err(Error::new("fit could not compute finite least squares at this numeric range"));
    }
    Ok(Fit { slope, intercept, ends })
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let usage = "trend fit FILE -x COL -y COL";
    if ask.by.is_some() || ask.z.is_some() {
        return Err(Error::new("fit does not take --by or -z").hint(usage));
    }
    let (Some(x), &[y]) = (ask.x, ask.ys.as_slice()) else {
        return Err(Error::new("fit needs an explicit numeric -x and one numeric -y")
            .hint(usage)
            .hint(columns_here(table)));
    };
    numeric(table, x, "-x")?;
    numeric(table, y, "-y")?;
    let points: Vec<_> = (0..table.row_count)
        .filter_map(|r| Some((finite(table, x, r)?, finite(table, y, r)?)))
        .collect();
    let omitted = table.row_count - points.len();
    let fit = least_squares(&points).map_err(|e| {
        e.hint(format!("{} used, {omitted} skipped", many(points.len(), "pair", "pairs")))
    })?;
    let xc = &table.columns[x];
    let yc = &table.columns[y];
    let title = opts.title.clone().unwrap_or_else(|| {
        let y = super::words::for_people(&yc.name, opts.unit.as_deref());
        format!("{y} against {}", super::words::for_people(&xc.name, None))
    });
    let subtitle = vec![
        "least squares on linear axes".into(),
        format!("y: {}, x: {}", clean(&yc.name), clean(&xc.name)),
        many(points.len(), "pair", "pairs"),
    ];
    let mut notes = table.notes.clone();
    if omitted > 0 {
        notes.push(format!("{} skipped without a numeric pair", many(omitted, "row", "rows")));
    }
    let stats = if opts.stats {
        vec![format!("fit: n={}, skipped={omitted}, slope={}, intercept={}", points.len(), crate::num::derived(fit.slope), crate::num::derived(fit.intercept))]
    } else {
        Vec::new()
    };
    PointPlot { points: &points, guide: Some((fit.ends, "fitted line")), title, subtitle, notes, stats }
        .draw(table, y, ask.ascii, opts)
}
