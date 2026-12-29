//! Bin widths are whole steps of the data, and counts stand over the bins.

mod blocks;

use blocks::*;
use trend::chart::hist::{render, HistMeta, HistSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};

fn draw(values: &[f64], bins: Option<usize>, width: usize, surface: Surface) -> (Frame, HistMeta) {
    let mut csv = String::from("v,id\n");
    for v in values {
        csv.push_str(&format!("{v},1\n"));
    }
    let table = parse_str(&csv, "test.csv").expect("test data parses");
    let options = Options {
        width,
        surface,
        ..Options::default()
    };
    render(&table, &HistSpec { column: 0, bins }, &options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

/// The multiples of `units / per` in each bin, a step the values are all a
/// whole number of.
fn possible(meta: &HistMeta, units: i64, per: i64) -> Vec<i64> {
    let first_at_or_over = |edge: f64| {
        let k = edge * per as f64 / units as f64;
        if (k - k.round()).abs() < 1e-6 {
            k.round() as i64
        } else {
            k.ceil() as i64
        }
    };
    meta.edges
        .windows(2)
        .map(|w| first_at_or_over(w[1]) - first_at_or_over(w[0]))
        .collect()
}

fn check(values: &[f64], units: i64, per: i64, meta: &HistMeta, frame: &Frame, context: &str) {
    let context = format!("{context}\n{}", frame.to_plain());
    let closed = frame.to_plain().contains("the last bin, ");
    let end = meta.edges[meta.edges.len() - 1];
    let held = possible(meta, units, per);
    assert!(held.iter().all(|&h| h == held[0] && h >= 1), "{held:?} {:?}\n{context}", meta.edges);
    let counted: Vec<usize> = meta
        .edges
        .windows(2)
        .map(|w| {
            let both = closed && w[1] == end;
            values.iter().filter(|&&v| v >= w[0] && (v < w[1] || (both && v == w[1]))).count()
        })
        .collect();
    assert_eq!(counted, meta.counts, "{context}");
    assert_eq!(counted.iter().sum::<usize>(), values.len(), "{context}");
}

/// The number printed over each bin, if any.
fn printed(frame: &Frame, meta: &HistMeta) -> Vec<String> {
    let lines = grid(&frame.to_plain());
    (0..meta.counts.len())
        .map(|bin| {
            let from = meta.x + bin * meta.cells_per_bin;
            (meta.y - 1..meta.y + meta.h)
                .map(|row| {
                    let cells = lines[row].iter().skip(from).take(meta.cells_per_bin);
                    cells.filter(|c| c.is_ascii_digit() || **c == ',').collect::<String>()
                })
                .collect()
        })
        .collect()
}

fn grouped(n: usize) -> String {
    match n {
        0 => String::new(),
        1..=999 => n.to_string(),
        _ => format!("{},{:03}", n / 1000, n % 1000),
    }
}

/// Steps as `(units, per)`: `units / per`.
const STEPS: [(i64, i64); 8] = [(1, 10), (1, 2), (1, 4), (1, 1), (5, 1), (10, 1), (1, 100), (100, 1)];

#[test]
fn every_bin_holds_the_same_number_of_possible_values() {
    for (s, &(units, per)) in STEPS.iter().enumerate() {
        for seed in 0..60 {
            let mut rng = Rng::new(seed * 8 + s as u64);
            let span = rng.between(4, 600) as i64;
            let low = rng.below(200) as i64 - 100;
            let values: Vec<f64> = (0..rng.between(20, 800))
                .map(|_| ((low + rng.below(span as usize + 1) as i64) * units) as f64 / per as f64)
                .collect();
            if values.iter().all(|&v| v == values[0]) {
                continue;
            }
            let width = rng.between(40, 200);
            let asked = rng.chance(0.5).then(|| rng.between(5, 40));
            let (frame, meta) = draw(&values, asked, width, Surface::Plain);
            let context = format!("step {units}/{per} seed {seed} width {width} bins {asked:?}");
            check(&values, units, per, &meta, &frame, &context);
        }
    }
}

#[test]
fn ratings_in_tenths_get_bins_of_half_with_a_count_on_each() {
    let mut rng = Rng::new(3);
    let values: Vec<f64> = (0..1000)
        .map(|_| {
            let sum: f64 = (0..6).map(|_| rng.unit()).sum();
            ((sum - 3.0) * 15.0 + 65.0).round().clamp(10.0, 100.0) / 10.0
        })
        .collect();
    for width in [80, 120, 200] {
        for surface in [Surface::Plain, Surface::Colour] {
            let (frame, meta) = draw(&values, None, width, surface);
            assert_eq!(meta.bin_width, 0.5, "{}", frame.to_plain());
            check(&values, 1, 10, &meta, &frame, "ratings");
            let expected: Vec<String> = meta.counts.iter().map(|&c| grouped(c)).collect();
            assert_eq!(printed(&frame, &meta), expected, "{}", frame.to_plain());
            assert!(!frame.to_plain().contains("peak "), "{}", frame.to_plain());
        }
    }
}

#[test]
fn counts_are_printed_only_where_every_one_fits_and_the_bins_stay() {
    let values: Vec<f64> = (0..20_000).map(|i| f64::from(i * i % 97)).collect();
    let (_, wide) = draw(&values, None, 200, Surface::Plain);
    for width in 40..=200 {
        let (frame, meta) = draw(&values, None, width, Surface::Plain);
        // A count needs a blank on both sides, so that it touches no column.
        let fits =
            meta.counts.iter().all(|&c| c == 0 || grouped(c).len() + 2 <= meta.cells_per_bin);
        let shown = printed(&frame, &meta);
        if fits {
            let expected: Vec<String> = meta.counts.iter().map(|&c| grouped(c)).collect();
            assert_eq!(shown, expected, "{}", frame.to_plain());
        } else {
            // At most the one peak note.
            let lines = grid(&frame.to_plain());
            let noted = lines[meta.y - 1..meta.y + meta.h]
                .iter()
                .filter(|l| l.get(meta.x..).is_some_and(|l| l.iter().any(char::is_ascii_digit)))
                .count();
            assert!(noted <= 1, "{}", frame.to_plain());
        }
        if width >= 80 {
            assert_eq!(meta.edges, wide.edges, "{width}");
        }
    }
}

#[test]
fn a_few_possible_values_get_a_bin_each() {
    let values: Vec<f64> = (0..300).map(|i| f64::from(i % 9) / 2.0 + 1.0).collect();
    for width in [40, 80, 160] {
        let (frame, meta) = draw(&values, None, width, Surface::Plain);
        assert_eq!((meta.bin_width, meta.counts.len()), (0.5, 9), "{}", frame.to_plain());
    }
}

#[test]
fn values_off_the_multiples_of_their_step_make_no_comb() {
    // Odd numbers, and twentieths that are a tenth apart.
    for (first, apart, per) in [(1i64, 2i64, 1i64), (5, 10, 100), (1, 3, 1), (7, 7, 1)] {
        let values: Vec<f64> = (0..900).map(|i| (first + apart * (i % 41)) as f64 / per as f64).collect();
        for width in [40, 80, 130, 200] {
            for asked in [None, Some(7), Some(25)] {
                let (frame, meta) = draw(&values, asked, width, Surface::Plain);
                let step = apart as f64 / per as f64;
                let k = meta.bin_width / step;
                let context = frame.to_plain();
                assert!((k - k.round()).abs() < 1e-9 && k >= 0.5, "{}\n{context}", meta.bin_width);
            }
        }
    }
}
