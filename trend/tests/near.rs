//! The note on how near the marks are, checked by reading the drawn cells back
//! against every value of the data.

mod readback;

use readback::table;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::data::Value;
use trend::frame::Frame;

/// The tuning sets: a rising level with a yearly cycle, months; and a year of
/// daily highs and lows.
fn gas() -> String {
    let mut csv = String::from("month,ppm\n");
    for i in 0..825 {
        let (year, month) = (1958 + (i + 2) / 12, (i + 2) % 12 + 1);
        let t = f64::from(i);
        let v = 315.0 + t * 0.08 + t * t * 0.00007 + 3.0 * (t * std::f64::consts::TAU / 12.0).sin();
        csv.push_str(&format!("{year}-{month:02},{v:.2}\n"));
    }
    csv
}

fn temps() -> String {
    let mut csv = String::from("day,high_c,low_c\n");
    let (mut day, mut seed) = (0u32, 7u64);
    for (month, days) in [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31].iter().enumerate() {
        for d in 1..=*days {
            let mut noise = || {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (seed >> 40) as f64 / f64::from(1u32 << 24) * 8.0 - 4.0
            };
            let season = 14.0 - 12.0 * (f64::from(day + 10) * std::f64::consts::TAU / 365.0).cos();
            let (high, low) = (season + 6.0 + noise(), season - 4.0 + noise());
            csv.push_str(&format!("2025-{:02}-{d:02},{high:.1},{low:.1}\n", month + 1));
            day += 1;
        }
    }
    csv
}

/// Each series as `(x, value)`.
fn series(csv: &str) -> Vec<Vec<(f64, f64)>> {
    let table = table(csv);
    let x = |row: usize| match table.columns[0].values[row] {
        Value::Time { ms, .. } => ms as f64,
        Value::Num(n) => n,
        _ => panic!("no x"),
    };
    table.columns[1..]
        .iter()
        .map(|column| {
            let values = column.values.iter().enumerate();
            values.filter_map(|(row, v)| match v {
                Value::Num(v) => Some((x(row), *v)),
                _ => None,
            })
            .collect()
        })
        .collect()
}

fn draw(csv: &str, width: usize) -> Frame {
    let spec = LineSpec {
        x: 0,
        ys: (1..table(csv).columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    let options = Options {
        width,
        stats: true,
        ..Options::default()
    };
    render(&table(csv), &spec, &options).unwrap()
}

/// The distance the chart gives with `--stats`: how near the line is where no
/// column holds several values, else what the columns leave apart.
fn stated(frame: &Frame) -> f64 {
    let notes = frame.meta.notes.join(" · ");
    assert!(!notes.contains("lie up to"), "{notes}");
    let number = |text: &str| text.split(' ').next().unwrap().replace(',', "").parse().unwrap();
    let apart = frame.meta.stats.last().and_then(|line| line.split_once("a single value lies up to "));
    match apart {
        Some((_, rest)) => number(rest),
        None => {
            let said = frame.meta.stats.iter().find(|l| l.starts_with("drawn: "));
            let said = said.expect(&notes).split_once("within ").expect(&notes).1;
            number(&said.strip_prefix("half a row (").unwrap_or(said).replace(')', ""))
        }
    }
}

/// The heights, in rows from the top rule's row, that one cell shows: a level
/// piece or the middle of a row for one with arms, the ends of a slant.
fn shows(ch: char, row: usize) -> (f64, f64) {
    let (top, bottom) = match ch {
        '⎺' => (6.0, 6.0),
        '⎻' => (10.0, 10.0),
        '⎼' => (19.0, 19.0),
        '⎽' => (23.0, 23.0),
        '▁' => (26.0, 26.0),
        '╱' | '╲' => (5.0, 27.0),
        _ => (16.0, 16.0),
    };
    (row as f64 + top / 28.0, row as f64 + bottom / 28.0)
}

/// How far `value` is from what column `c` of series `s` shows, in the units of
/// the data: from the span of its cells, which a calm series runs through from
/// the lowest of its values to the highest. `None` when a line in front hides
/// it.
fn off(frame: &Frame, s: usize, c: usize, value: f64) -> Option<f64> {
    let plot = &frame.meta.plots[0];
    let cells: Vec<(usize, char)> = (0..=plot.h)
        .filter_map(|row| {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            (cell.series == Some(s)).then_some((row, cell.ch))
        })
        .collect();
    let (&first, &last) = (cells.first()?, cells.last()?);
    let y = &plot.y_scale;
    let at = y.pos(value) / 8.0 - 1.0 + 16.0 / 28.0;
    let (top, bottom) = (shows(first.1, first.0).0, shows(last.1, last.0).1);
    let rows = (top - at).max(at - bottom).max(0.0);
    Some(rows * (y.hi - y.lo) / y.body_rows as f64)
}

fn column(frame: &Frame, x: f64) -> usize {
    let plot = &frame.meta.plots[0];
    ((plot.x_scale.pos(x) / 2.0) as usize).min(plot.w - 1)
}

#[test]
fn every_value_is_within_the_distance_the_note_gives() {
    for (name, csv) in [("gas", gas()), ("temps", temps())] {
        for width in [66, 110] {
            let frame = draw(&csv, width);
            let said = stated(&frame);
            let mut most = 0.0f64;
            for (s, points) in series(&csv).iter().enumerate() {
                for &(x, v) in points {
                    if let Some(off) = off(&frame, s, column(&frame, x), v) {
                        most = most.max(off);
                    }
                }
            }
            let context = format!("{name} {width}: {said} {most}\n{}", frame.to_plain());
            // The distance is from the column's mean or median; its glyph is
            // that to a row.
            let row = {
                let y = &frame.meta.plots[0].y_scale;
                (y.hi - y.lo) / y.body_rows as f64
            };
            assert!(most <= said + row, "{context}");
            // And no looser than the rounding, unless a line is hidden where
            // the farthest value is.
            assert!(said <= most * 1.25 + row, "{context}");
        }
    }
}

#[test]
fn a_marked_value_is_drawn_under_its_stem() {
    for (name, csv) in [("gas", gas()), ("temps", temps())] {
        for width in [66, 110] {
            let frame = draw(&csv, width);
            let said = stated(&frame);
            let all = series(&csv);
            for mark in &frame.meta.marks {
                let words: Vec<&str> = mark.label.split([' ', ',']).collect();
                let value: f64 = words.iter().find_map(|w| w.parse().ok()).unwrap();
                let c = mark.column - frame.meta.plots[0].x;
                let near = (0..all.len()).filter_map(|s| off(&frame, s, c, value));
                let least = near.fold(f64::INFINITY, f64::min);
                let plain = frame.to_plain();
                assert!(least <= said, "{name} {width} {}: {least}\n{plain}", mark.label);
                // The mark's own value needs no leeway of a whole column.
                let row = (frame.meta.plots[0].y_scale.hi - frame.meta.plots[0].y_scale.lo)
                    / frame.meta.plots[0].y_scale.body_rows as f64;
                assert!(least <= row / 2.0 + 1e-9, "{name} {width} {}\n{plain}", mark.label);
            }
        }
    }
}

/// A rising level with a yearly cycle, many months to a column: each column's
/// mean shows the level, with no dip that the data do not have.
#[test]
fn a_rising_level_is_never_drawn_falling_by_more_than_a_level_step() {
    let csv = gas();
    for width in [66, 80, 110] {
        let frame = draw(&csv, width);
        let plot = &frame.meta.plots[0];
        let height = |c: usize| {
            let cells: Vec<f64> = (0..=plot.h)
                .filter_map(|row| {
                    let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
                    cell.series.map(|_| {
                        let (top, bottom) = shows(cell.ch, row);
                        (top + bottom) / 2.0
                    })
                })
                .collect();
            cells.iter().sum::<f64>() / cells.len() as f64
        };
        // The widest space between two level pieces is 8 of a row's 28. The
        // last column is left out: the series ends below the high of its last
        // year, and that fall is in the data.
        for c in 1..plot.w - 1 {
            let fall = height(c) - height(c - 1);
            assert!(fall <= 8.0 / 28.0 + 1e-9, "{width} column {c}: {fall}\n{}", frame.to_plain());
        }
    }
}
