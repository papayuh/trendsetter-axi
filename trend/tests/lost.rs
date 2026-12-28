//! Rows of a lone series that have an x but no value: a row of `×` under the
//! plot where the line does not show each of them as an open gap, and their
//! number in the sentence.

mod readback;

use readback::table;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::frame::Frame;

/// `n` rows, `i,v`, without a value at each `i` in `lost`.
fn pings(n: usize, lost: &[usize]) -> String {
    let mut csv = String::from("i,v\n");
    for i in 0..n {
        let v = if lost.contains(&i) { String::new() } else { (20 + i * 7 % 11).to_string() };
        csv.push_str(&format!("{i},{v}\n"));
    }
    csv
}

fn draw(csv: &str, width: usize) -> Frame {
    let spec = LineSpec {
        x: 0,
        ys: vec![1],
        by: None,
        auto_ys: false,
    };
    let options = Options {
        width,
        ..Options::default()
    };
    render(&table(csv), &spec, &options).unwrap()
}

/// The plot columns holding `×` on the row above the x labels.
fn signs(frame: &Frame) -> Vec<usize> {
    let plot = &frame.meta.plots[0];
    let row = plot.axis_row - 1;
    (0..plot.w).filter(|&c| frame.canvas.get(plot.x + c, row).ch == '×').collect()
}

fn flat(frame: &Frame) -> String {
    frame.to_plain().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_signs_stand_at_the_columns_of_the_rows_without_a_value() {
    let lost = [100, 400, 401, 402, 403, 404, 405, 1500];
    for width in [64, 76, 100, 116] {
        let frame = draw(&pings(2000, &lost), width);
        let x = &frame.meta.plots[0].x_scale;
        let mut want: Vec<usize> = lost
            .iter()
            .map(|&i| ((x.pos(i as f64) / 2.0).max(0.0) as usize).min(x.cells - 1))
            .collect();
        want.dedup();
        assert_eq!(signs(&frame), want, "{width}\n{}", frame.to_plain());
        let out = flat(&frame);
        assert!(out.contains("× under the plot: rows with no value (8)"), "{out}");
        // The plot is as wide as that of the same rows with values.
        let whole = draw(&pings(2000, &[]), width);
        assert_eq!(frame.meta.plots[0].w, whole.meta.plots[0].w, "{out}");
        assert!(frame.meta.notes[0].starts_with("× under the plot"), "{:?}", frame.meta.notes);
        assert!(!out.contains(" gaps"), "{out}");
    }
}

#[test]
fn rows_spread_far_apart_have_no_stretch_named() {
    let frame = draw(&pings(2000, &[100, 700, 1300, 1900]), 100);
    let out = flat(&frame);
    assert!(out.contains("4 of 2,000 rows have no value"), "{out}");
    assert!(!out.contains("of them"), "{out}");
}

#[test]
fn no_row_where_no_value_is_lost_or_every_gap_shows() {
    // Nothing lost; then a few rows of a short series, each an open gap.
    for lost in [&[][..], &[10, 11, 12, 30, 31, 32]] {
        let frame = draw(&pings(40, lost), 100);
        let out = frame.to_plain();
        assert!(!out.contains('×') && !out.contains("no value"), "{out}");
    }
}
