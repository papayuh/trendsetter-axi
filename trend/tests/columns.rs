//! Upright columns, read back from the drawn cells.

mod blocks;

use blocks::*;
use trend::canvas::Role;
use trend::chart::bar::{chart, BarAsk, Order};
use trend::chart::column::{render, suits, ColumnMeta, ColumnSpec};
use trend::chart::more;
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::{Theme, Tone};

const SPEC: ColumnSpec = ColumnSpec {
    name: 0,
    value: Some(1),
};

fn draw(csv: &str, options: &Options) -> Option<(Frame, ColumnMeta)> {
    render(&parse_str(csv, "test.csv").expect("test data parses"), &SPEC, options)
}

fn at_width(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// Every cell as a character. On the card a cell painted all over reads `█`.
fn cells(frame: &Frame) -> Vec<Vec<char>> {
    let canvas = &frame.canvas;
    (0..canvas.height)
        .map(|y| {
            let of = |c: &trend::canvas::Cell| match c.role {
                _ if c.continuation => '\0',
                Role::Paint { fg, bg } if fg == bg => '█',
                _ => c.ch,
            };
            canvas.row(y).iter().map(of).collect()
        })
        .collect()
}

/// Eighths of a row a column covers: up from the zero line, or down.
fn height(grid: &[Vec<char>], x: usize, meta: &ColumnMeta, down: bool) -> usize {
    if down {
        let mut halves = 0;
        for row in meta.zero_row.. {
            match at(grid, x, row) {
                '█' => halves += 2,
                '▀' => return (halves + 1) * 4,
                _ => return halves * 4,
            }
        }
    }
    let mut eighths = 0;
    for row in (0..meta.zero_row).rev() {
        match "▁▂▃▄▅▆▇█".chars().position(|g| g == at(grid, x, row)) {
            Some(7) => eighths += 8,
            Some(i) => return eighths + i + 1,
            None => break,
        }
    }
    eighths
}

fn csv(rng: &mut Rng) -> (String, Vec<Option<f64>>) {
    let n = rng.between(4, 16);
    let magnitude = 10f64.powi(rng.below(9) as i32 - 2);
    let signs = rng.below(3);
    let whole = rng.chance(0.5) && magnitude > 10.0;
    let values: Vec<Option<f64>> = (0..n)
        .map(|i| {
            let v = magnitude * (0.02 + rng.unit());
            let v = if whole { v.round() } else { (v * 1e4).round() / 1e4 };
            let v = match signs {
                0 => v,
                1 => -v,
                _ => v * if rng.chance(0.5) { 1.0 } else { -1.0 },
            };
            (i == 0 || i + 1 == n || rng.chance(0.93)).then_some(v)
        })
        .collect();
    let start = rng.below(12);
    let kind = rng.below(4);
    let rows: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = match kind {
                0 => format!("{}-{:02}", 2024 + (start + i) / 12, (start + i) % 12 + 1),
                1 => format!("2026-03-{:02}", i + 1 + start),
                2 => format!("{}", 1usize << i),
                _ => format!("{}", 2001 + i),
            };
            format!("{x},{}\n", v.map_or(String::new(), |v| v.to_string()))
        })
        .collect();
    (format!("step,v\n{rows}"), values)
}

#[test]
fn random_columns_read_back() {
    let mut drawn = 0;
    for seed in 0..1500 {
        let mut rng = Rng::new(seed);
        let (csv, values) = csv(&mut rng);
        let colour = rng.chance(0.5);
        let options = Options {
            unit: rng.chance(0.4).then(|| ["$", "%", "ms"][rng.below(3)].to_string()),
            height: rng.chance(0.3).then(|| rng.between(12, 40)),
            surface: if colour { Surface::Colour } else { Surface::Plain },
            theme: [Theme::Ember, Theme::Ink, Theme::Paper][rng.below(3)],
            ..at_width(rng.between(40, 200))
        };
        let Some((frame, meta)) = draw(&csv, &options) else {
            continue;
        };
        drawn += 1;
        let grid = cells(&frame);
        let show = || format!("seed {seed}\n{csv}\n{}", frame.to_plain());
        assert_eq!(meta.columns.len(), values.len(), "{}", show());
        assert_eq!(frame.canvas.width, options.width);
        if let Some(h) = options.height {
            assert!(frame.canvas.height <= h, "{h}: {}", show());
        }
        let mut seen: Vec<(f64, usize)> = Vec::new();
        for (column, value) in meta.columns.iter().zip(&values) {
            assert_eq!(column.value, *value, "{}", show());
            let Some(v) = *value else {
                // The zero rule and nothing else.
                assert_eq!(height(&grid, column.x, &meta, false), 1, "{}", show());
                assert_eq!(height(&grid, column.x, &meta, true), 0, "{}", show());
                continue;
            };
            // The label is right to its last digit, and off by little.
            let label = parse_label(&column.label).unwrap() * meta.times;
            let digit = last_digit(&column.label) * meta.times;
            assert!((label - v).abs() <= 0.5 * digit * (1.0 + 1e-6), "{v} {}", show());
            // The height is the value, all across the column.
            let want = v.abs() * meta.rows_per_unit * 8.0;
            for x in column.x..column.x + column.w {
                let got = height(&grid, x, &meta, v < 0.0);
                let near = match v < 0.0 {
                    false => 0.5,
                    true if colour => 4.0,
                    true => 2.0,
                };
                let least = if v < 0.0 { 4 } else { 1 };
                assert!(
                    (got as f64 - want).abs() <= near + 1e-6 || got == least && want < least as f64,
                    "{v}: {got} for {want}\n{}",
                    show()
                );
            }
            let got = height(&grid, column.x, &meta, v < 0.0);
            // The label is right beyond the end of the column.
            let row = if v < 0.0 {
                meta.zero_row + got.div_ceil(8)
            } else {
                meta.zero_row - 1 - got.div_ceil(8)
            };
            let line = text(&grid[row], 0, options.width);
            assert!(line.split(' ').any(|t| t == column.label), "{} in {line:?}\n{}", column.label, show());
            seen.push((v, if v < 0.0 { 1000 - got } else { 1000 + got }));
        }
        // No column is lower than one of a smaller value.
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1), "{seen:?} {}", show());
    }
    assert!(drawn > 500, "{drawn}");
}

#[test]
fn a_missing_month_keeps_its_place() {
    let csv = "month,v\n2026-01,3\n2026-02,4\n2026-04,5\n2026-05,2\n2026-06,1\n";
    let (frame, meta) = draw(csv, &at_width(80)).unwrap();
    assert_eq!(meta.columns.len(), 6);
    assert_eq!(meta.columns[2].value, None);
    let plain = frame.to_plain();
    assert!(plain.contains("Jan") && plain.contains("Mar"), "{plain}");
    assert!(plain.contains("–: no value (1)"), "{plain}");
}

#[test]
fn it_steps_aside() {
    let many: String = (1..=31).map(|d| format!("2026-01-{d:02},{d}5000\n")).collect();
    for (csv, why) in [
        ("m,v\n2026-01,1\n2026-02,2\n", "too few"),
        ("m,v\n2026-01-01 10:00:03,1\n2026-01-03,2\n2026-02-09,2\n2026-02-10,2\n", "no even steps"),
        ("city,v\nRome,1\nOslo,2\nLima,3\nKyiv,4\n", "names without an order"),
        ("id,v\n9,1\n2,2\n5,3\n7,4\n", "numbers out of order"),
        (&format!("d,v\n{many}"), "no room for the values"),
    ] {
        assert!(draw(csv, &at_width(80)).is_none(), "{why}");
    }
}

#[test]
fn what_is_drawn_for_a_short_series_nobody_named_a_kind_for() {
    let short = |csv: &str, width: usize| {
        let table = parse_str(csv, "test.csv").unwrap();
        more::short(&table, None, &[], &at_width(width))
    };
    let profit = "month,profit\n2026-01,-3\n2026-02,4\n2026-03,5\n2026-04,2\n";
    assert_eq!(short(profit, 80), Some((0, 1)));
    // Rows when it is narrow, and still a short series.
    let sizes: String = (0..11).map(|i| format!("{},{}\n", 16 << i, 9.5 + 8.0 * i as f64)).collect();
    let sizes = format!("size_mb,hit_rate\n{sizes}");
    assert_eq!(short(&sizes, 40), Some((0, 1)));
    let table = parse_str(&sizes, "test.csv").unwrap();
    assert!(render(&table, &SPEC, &at_width(40)).is_none() && suits(&table, &SPEC, &at_width(40)));
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Auto,
        share: false,
        target: None,
    };
    let plain = chart(&table, &ask, &at_width(40)).unwrap().to_plain();
    assert!(plain.contains("16384") && plain.contains("rose at every step"), "{plain}");
    // Far from zero, columns would all look alike.
    assert_eq!(short("month,p\n2026-01,101\n2026-02,102\n2026-03,103\n2026-04,99\n", 80), None);
    // Several series are lines.
    assert_eq!(short("month,a,b\n2026-01,1,1\n2026-02,2,1\n2026-03,3,1\n2026-04,9,1\n", 80), None);
}

#[test]
fn stats_give_every_value_and_the_running_total() {
    let options = Options {
        stats: true,
        ..at_width(80)
    };
    let csv = "month,profit\n2026-01,-300\n2026-02,-100\n2026-03,250\n2026-04,400\n";
    let (frame, _) = draw(csv, &options).unwrap();
    assert_eq!(
        frame.meta.stats,
        [
            "profit: n=4 min=-300 (Jan) max=400 (Apr) mean=62.5 sum=250",
            "Jan: -300 (running total -300)",
            "Feb: -100 (change +200, running total -400)",
            "Mar: 250 (change +350, running total -150)",
            "Apr: 400 (change +150, running total 250)",
        ]
    );
    let csv = "size,hit\n1,50\n2,75\n4,90\n8,90\n";
    let (frame, _) = draw(csv, &options).unwrap();
    assert_eq!(frame.meta.stats[2], "2: 75 (change +25 (+50%))");
    assert_eq!(frame.meta.stats[4], "8: 90 (change +0 (+0%))");
}

/// Terminals leave a line of background under a block glyph. The partial top of
/// a column is underlined where it stands on a painted cell, and nothing else is.
#[test]
fn tops_close_onto_the_column_below() {
    let options = Options {
        surface: Surface::Colour,
        ..at_width(100)
    };
    let table = parse_str("month,v\n2026-01,3\n2026-02,-8\n2026-03,17\n2026-04,29\n2026-05,41\n", "t.csv").unwrap();
    let ms: String = (0..200).map(|i| format!("{}\n", i % 17 * (i % 13))).collect();
    let hist = parse_str(&format!("ms\n{ms}"), "t.csv").unwrap();
    let ask = more::HistAsk { x: Some(0), ys: &[], by: None, bins: None, free: false };
    for frame in [render(&table, &SPEC, &options).unwrap().0, more::hist(&hist, &ask, &options).unwrap()] {
        // The tone of a column's cell, and whether it is painted all over.
        let of = |x: usize, y: usize| match frame.canvas.get(x, y).role {
            Role::Paint { fg: fg @ (Tone::Area | Tone::Rest | Tone::Series(_)), bg } => Some((fg, fg == bg)),
            _ => None,
        };
        let mut closed = 0;
        for y in 0..frame.canvas.height - 1 {
            for x in 0..frame.canvas.width {
                let want = matches!((of(x, y), of(x, y + 1)), (Some((a, false)), Some((b, true))) if a == b);
                assert_eq!(frame.canvas.get(x, y).under, want, "{x},{y}\n{}", frame.to_plain());
                closed += usize::from(want);
            }
        }
        assert!(closed > 0, "{}", frame.to_plain());
    }
}
