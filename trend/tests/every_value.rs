//! A line of dots of a calm series passes through every value, however many it
//! has to a cell, read back from the drawn cells: each value lit at its own
//! dot, joined to the next, so a dot column is lit from its lowest to its
//! highest. No note says more than the cells show.

mod readback;

use readback::{noisy, range, table, Rng};
use trend::canvas::Role;
use trend::chart::line::{render, LineSpec};
use trend::chart::{Options, Style};
use trend::frame::{Frame, Surface};
use trend::scale::YScale;
use trend::theme::Tone;

/// Where Apple Terminal draws the four dot rows of a braille cell and the rule
/// of a tick's row, in pixels from the top of a cell 28 high.
const DOT_PX: [f64; 4] = [9.9, 14.65, 19.4, 24.2];
const RULE_PX: f64 = 16.6;

/// Where a dot row is seen, in rows from the top of the panel.
fn seen(dot: usize) -> f64 {
    (dot / 4) as f64 + DOT_PX[dot % 4] / 28.0
}

/// The dot row seen nearest to a value.
fn row_of(y: &YScale, v: f64) -> usize {
    let at = y.pos(v) / 8.0 - 1.0 + RULE_PX / 28.0;
    let off = |dot: &usize| (seen(*dot) - at).abs();
    (0..y.rows() * 4).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap()
}

fn draw(csv: &str, width: usize, style: Style) -> Frame {
    let spec = LineSpec {
        x: 0,
        ys: (1..table(csv).columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    let options = Options { width, style, surface: Surface::Colour, ..Options::default() };
    render(&table(csv), &spec, &options).unwrap()
}

/// The lit dots of the lines, `lit[column][row]`, and the faint cells.
fn dots(frame: &Frame) -> (Vec<Vec<bool>>, usize) {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let plot = &frame.meta.plots[0];
    let mut lit = vec![vec![false; plot.y_scale.rows() * 4]; 2 * plot.w];
    let mut faint = 0;
    for row in 0..plot.y_scale.rows() {
        for c in 0..plot.w {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            let code = u32::from(cell.ch);
            match cell.role {
                Role::Paint { fg: Tone::Faint(_), .. } => faint += 1,
                Role::Paint { fg: Tone::Series(_), .. } if (0x2801..0x2900).contains(&code) => {
                    for (side, bits) in BITS.iter().enumerate() {
                        for (dy, bit) in bits.iter().enumerate() {
                            lit[2 * c + side][row * 4 + dy] |= (code - 0x2800) & bit != 0;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    (lit, faint)
}

/// Whether lit dots lead from one dot to another, each touching the next,
/// within the columns between them.
fn joined(lit: &[Vec<bool>], from: (usize, usize), to: (usize, usize)) -> bool {
    let (mut todo, mut been) = (vec![from], std::collections::HashSet::from([from]));
    while let Some((c, r)) = todo.pop() {
        if (c, r) == to {
            return true;
        }
        let beside = c.saturating_sub(1).max(from.0);
        for (nc, column) in lit.iter().enumerate().take((c + 1).min(to.0) + 1).skip(beside) {
            for (nr, &on) in column.iter().enumerate().take(r + 2).skip(r.saturating_sub(1)) {
                if on && been.insert((nc, nr)) {
                    todo.push((nc, nr));
                }
            }
        }
    }
    false
}

/// A calm series: a slow wave or a walk, with uneven steps along x.
fn calm(rng: &mut Rng, n: usize) -> Vec<(f64, f64)> {
    let level = rng.unit() * 500.0;
    let (swing, turns) = (20.0 + rng.unit() * 100.0, 1.0 + rng.unit() * 6.0);
    let walk = rng.chance(0.4);
    let uneven = rng.chance(0.5);
    let (mut x, mut at) = (0.0, level);
    (0..n)
        .map(|i| {
            x += if uneven { 1.0 + (rng.unit() * 3.0).floor() } else { 1.0 };
            at += (rng.unit() - 0.5) * swing / 5.0;
            let wave = level + swing * (i as f64 / n as f64 * turns * std::f64::consts::TAU).sin();
            (x, if walk { at } else { wave + rng.unit() })
        })
        .collect()
}

fn csv_of(series: &[&[(f64, f64)]]) -> String {
    let names: Vec<String> = (0..series.len()).map(|s| format!("s{s}")).collect();
    let mut csv = format!("x,{}\n", names.join(","));
    for i in 0..series[0].len() {
        let row: Vec<String> = series.iter().map(|s| s[i].1.to_string()).collect();
        csv.push_str(&format!("{},{}\n", series[0][i].0, row.join(",")));
    }
    csv
}

/// Every value lit at its own dot, and each joined to the next.
#[track_caller]
fn through_every_value(frame: &Frame, series: &[(f64, f64)], context: &str) {
    let plot = &frame.meta.plots[0];
    let (lit, _) = dots(frame);
    let at: Vec<(usize, usize)> =
        series.iter().map(|&(x, v)| (plot.x_scale.dot(x), row_of(&plot.y_scale, v))).collect();
    for (i, &(c, r)) in at.iter().enumerate() {
        assert!(lit[c][r], "value {i} at {c},{r}: {context}");
    }
    for (i, pair) in at.windows(2).enumerate() {
        assert!(joined(&lit, pair[0], pair[1]), "values {i} and the next: {context}");
    }
}

#[test]
fn every_value_of_a_calm_series_is_on_its_line() {
    let (mut checked, mut shared, mut crowded) = (0, 0, 0);
    for seed in 0..500 {
        let mut rng = Rng::new(seed + 900);
        let n = rng.between(2, 600);
        let series = calm(&mut rng, n);
        let values: Vec<f64> = series.iter().map(|p| p.1).collect();
        if noisy(&values, range(&values)) {
            continue;
        }
        let width = rng.between(40, 200);
        let frame = draw(&csv_of(&[&series]), width, Style::Auto);
        // A short or sparse series from zero is an area still.
        if dots(&frame).0.iter().flatten().all(|&d| !d) {
            continue;
        }
        let context = format!("seed {seed} n {n} width {width}\n{}", frame.to_plain());
        crowded += usize::from(n > 3 * frame.meta.plots[0].w);
        through_every_value(&frame, &series, &context);
        let notes = frame.meta.notes.join(" · ");
        assert!(!notes.contains("own height") && !notes.contains("faint"), "{notes}");
        assert!(!notes.contains("mean") && !notes.contains("averages"), "{notes}");
        let plot = &frame.meta.plots[0];
        let mut columns: Vec<usize> = series.iter().map(|p| plot.x_scale.dot(p.0)).collect();
        columns.dedup();
        shared += usize::from(columns.len() < n);
        let said = "every one on the line";
        assert_eq!(notes.contains(said), columns.len() < n || n > plot.w, "{notes}: {context}");
        checked += 1;
    }
    assert!(
        checked > 200 && shared > 30 && crowded > 30,
        "{checked} checked, {shared} shared, {crowded} crowded"
    );
}

/// Many values to a cell are still a line through every one.
#[test]
fn many_values_a_cell_are_still_on_the_line() {
    for width in [50, 80, 120] {
        for n in [3 * width, 8 * width, 30 * width] {
            let wave: Vec<(f64, f64)> =
                (0..n).map(|i| (i as f64, 500.0 + 100.0 * (i as f64 / 40.0).sin())).collect();
            let frame = draw(&csv_of(&[&wave]), width, Style::Auto);
            let context = format!("width {width} n {n}\n{}", frame.to_plain());
            through_every_value(&frame, &wave, &context);
            let notes = frame.meta.notes.join(" · ");
            assert!(notes.contains("every one on the line"), "{notes}: {context}");
        }
    }
}

#[test]
fn several_calm_series_pass_through_their_values() {
    let (mut through, mut crowded) = (0, 0);
    for seed in 0..60 {
        let mut rng = Rng::new(seed + 40);
        let n = rng.between(2, 400);
        let a = calm(&mut rng, n);
        let b: Vec<(f64, f64)> =
            a.iter().enumerate().map(|(i, p)| (p.0, p.1 / 2.0 + i as f64 / 9.0)).collect();
        let values = |s: &[(f64, f64)]| s.iter().map(|p| p.1).collect::<Vec<f64>>();
        let both = range(values(&a).iter().chain(&values(&b)));
        if noisy(&values(&a), both) || noisy(&values(&b), both) {
            continue;
        }
        let width = rng.between(60, 200);
        let frame = draw(&csv_of(&[&a, &b]), width, Style::Auto);
        let context = format!("seed {seed} n {n} width {width}\n{}", frame.to_plain());
        crowded += usize::from(n > 3 * frame.meta.plots[0].w);
        through_every_value(&frame, &a, &context);
        through_every_value(&frame, &b, &context);
        assert!(!frame.meta.notes.join(" · ").contains("averages"), "{context}");
        through += 1;
    }
    assert!(through > 10 && crowded > 5, "{through} through, {crowded} crowded");
}

/// Two peaks 4 percent apart among low values, about 2.3 values to a cell: both
/// are drawn by the same rule, so the drawn gap is the true one.
#[test]
fn peaks_of_the_same_kind_are_drawn_alike() {
    for width in [50, 64, 76, 100, 120, 160] {
        let cells = draw("x,v\n0,1\n1,9000\n", width, Style::Stroke).meta.plots[0].w;
        let n = cells * 23 / 10;
        let (first, second) = (n / 3, 3 * n / 4);
        let series: Vec<(f64, f64)> = (0..n)
            .map(|i| {
                let low = 900.0 + 300.0 * (i as f64 / 9.0).sin();
                let v = if i == first { 6721.0 } else if i == second { 6991.0 } else { low };
                (i as f64, v.round())
            })
            .collect();
        let frame = draw(&csv_of(&[&series]), width, Style::Auto);
        let context = format!("width {width}\n{}", frame.to_plain());
        through_every_value(&frame, &series, &context);
        let plot = &frame.meta.plots[0];
        let (lit, _) = dots(&frame);
        let top = |i: usize| {
            let column = &lit[plot.x_scale.dot(i as f64)];
            seen(column.iter().position(|&d| d).unwrap())
        };
        let y = &plot.y_scale;
        let truly = (y.pos(6721.0) - y.pos(6991.0)) / 8.0;
        let drawn = top(first) - top(second);
        // The dot rows of Apple Terminal are 7 pixels of 28 apart at most.
        assert!((drawn - truly).abs() <= 7.0 / 28.0 + 1e-9, "{drawn} for {truly}: {context}");
    }
}

/// Of any series, noisy or not, with the line or an area that was asked for:
/// faint dots are spoken of where some are seen, and only there, and no column
/// of dots or area is said to stand at its own height.
#[test]
fn the_notes_say_only_what_is_drawn() {
    let (mut faint_ones, mut areas) = (0, 0);
    for seed in 0..300 {
        let mut rng = Rng::new(seed + 7000);
        let n = rng.between(2, 600);
        let spread = if rng.chance(0.5) { 400.0 } else { 3.0 };
        let series: Vec<(f64, f64)> =
            calm(&mut rng, n).into_iter().map(|p| (p.0, p.1 + rng.unit() * spread)).collect();
        let width = rng.between(40, 200);
        for style in [Style::Auto, Style::Area] {
            let frame = draw(&csv_of(&[&series]), width, style);
            let notes = frame.meta.notes.join(" · ");
            let context = format!("seed {seed} {style:?}\n{}", frame.to_plain());
            let (_, faint) = dots(&frame);
            assert_eq!(notes.contains("faint dots"), faint > 0, "{faint}: {context}");
            assert!(!notes.contains("own height"), "{context}");
            faint_ones += usize::from(faint > 0);
            areas += usize::from(notes.contains("each column shows the mean of its "));
        }
    }
    assert!(faint_ones > 50 && areas > 100, "{faint_ones} faint, {areas} areas");
}

/// A noisy series whose every value is under its line shows no faint dot, and
/// the note promises none.
#[test]
fn faint_dots_hidden_by_the_line_are_not_spoken_of() {
    // Two values in turn, a thousandth apart on an axis from zero: noise, all
    // on one dot row.
    let series: Vec<(f64, f64)> =
        (0..600).map(|i| (f64::from(i), 1000.0 + f64::from(i * 7 % 2))).collect();
    let values: Vec<f64> = series.iter().map(|p| p.1).collect();
    assert!(noisy(&values, range(&values)));
    let mut csv = csv_of(&[&series]);
    // One value far off sets the scale, so that the rest lie flat.
    csv.push_str("600,9000\n");
    let frame = draw(&csv, 80, Style::Auto);
    let notes = frame.meta.notes.join(" · ");
    assert_eq!(notes.contains("faint dots"), dots(&frame).1 > 0, "{notes}\n{}", frame.to_plain());
}
