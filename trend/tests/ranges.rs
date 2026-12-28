//! Percentile charts read back: positions from the printed axis, numbers
//! against percentiles worked out here.

mod blocks;

use blocks::*;
use trend::chart::more::{self, Asked};
use trend::chart::range::{render, RangeMeta, RangeSpec, Source};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::Frame;

const CASES: u64 = 200;

fn at_width(width: usize) -> Options {
    Options {
        width,
        stats: true,
        ..Options::default()
    }
}

fn draw(csv: &str, options: &Options) -> (Frame, RangeMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let spec = RangeSpec {
        name: Some(0),
        source: Source::Values(1),
        given: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

/// Interpolated between neighbours, as spreadsheets do.
fn percentile(values: &mut [f64], p: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let at = p / 100.0 * (values.len() - 1) as f64;
    let (i, part) = (at as usize, at.fract());
    let next = values[(i + 1).min(values.len() - 1)];
    values[i] * (1.0 - part) + next * part
}

fn ticks(row: &[char]) -> Vec<(usize, f64)> {
    (0..row.len())
        .filter(|&i| row[i] == '│')
        .map(|i| {
            let label = text(row, i + 1, row.len()).replace('-', "−");
            let label = label.split([' ', '│']).next().unwrap().to_string();
            (i, parse_label(&label).unwrap_or_else(|| panic!("tick {label:?}")))
        })
        .collect()
}

#[test]
fn percentiles_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let wait = rng.chance(0.5);
        let header = if wait { "latency_ms" } else { "yield_kg" };
        let mut csv = format!("group,{header}\n");
        let mut groups: Vec<(String, Vec<f64>)> = Vec::new();
        let wide = rng.chance(0.4);
        for g in 0..rng.between(1, 9) {
            let level = if wide { 10f64.powi(rng.below(5) as i32) } else { 10.0 + 30.0 * rng.unit() };
            // Under 100 values a name is told by its typical value instead.
            let values: Vec<f64> = (0..rng.between(100, 160))
                .map(|_| (level * (0.2 + rng.unit() + rng.unit()) * 100.0).round() / 100.0 + 0.01)
                .collect();
            for v in &values {
                csv.push_str(&format!("group {}{g},{v}\n", ["q", "rr"][g % 2]));
            }
            groups.push((format!("group {}{g}", ["q", "rr"][g % 2]), values));
        }
        let width = rng.between(60, 200);
        let (frame, meta) = draw(&csv, &at_width(width));
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width}\n{plain}");
        assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{context}");
        assert_eq!(meta.heads.len(), if wait { 3 } else { 5 }, "{context}");
        assert_eq!(meta.rows.len(), groups.len(), "{context}");

        let lines = grid(&plain);
        let axis = meta.rows.iter().map(|r| r.row).max().unwrap() + 1;
        let ticks = ticks(&lines[axis]);
        let log = plain.contains("log scale");
        let on = |v: f64| if log { v.log10() } else { v };
        for row in &meta.rows {
            let (name, values) = groups.iter_mut().find(|g| g.0 == row.name).unwrap();
            let places: &[f64] = if wait { &[50.0, 95.0, 99.0] } else { &[5.0, 25.0, 50.0, 75.0, 95.0] };
            for (got, p) in row.values.iter().zip(places) {
                let want = percentile(values, *p);
                assert!((got.unwrap() - want).abs() <= 1e-9 * want.abs(), "{name} p{p}: {context}");
            }
            if ticks.len() < 2 {
                continue;
            }
            // The full dot is the middle, wherever the axis starts.
            let ((c0, v0), (c1, v1)) = (ticks[0], *ticks.last().unwrap());
            let per_cell = (on(v1) - on(v0)) / (c1 - c0) as f64;
            let line = &lines[row.row];
            let dot = (meta.x..line.len()).find(|&x| line[x] == '●').expect("a dot");
            let middle = row.values[if wait { 0 } else { 2 }].unwrap();
            let off = (on(v0) + (dot as f64 - c0 as f64) * per_cell - on(middle)).abs() / per_cell;
            assert!(off <= 1.7, "{off} cells: {name}: {context}");
            // The key column prints what it says.
            let printed: Vec<String> = line.iter().collect::<String>()
                .split_whitespace().map(str::to_string).collect();
            let key = row.values[if wait { 1 } else { 2 }].unwrap();
            let found = printed.iter().filter_map(|p| Some((p, parse_label(p)?)))
                .any(|(p, v)| (v - key).abs() <= 0.5 * last_digit(p) * (1.0 + 1e-6));
            assert!(found, "{key} is not printed for {name}: {context}");
        }
        // Largest first by the key.
        let key = if wait { 1 } else { 2 };
        assert!(meta.rows.windows(2).all(|w| w[0].values[key] >= w[1].values[key]), "{context}");
        let given: Vec<f64> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
        check_stats(&frame.meta.stats, &given);
    }
}

fn asked(csv: &str, kind: &str, ys: &[usize], options: &Options) -> Result<String, String> {
    let table = parse_str(csv, "t.csv").unwrap();
    let asked = Asked {
        kind,
        ys,
        ..Asked::default()
    };
    more::render(&table, &asked, options)
        .map(|f| f.to_plain())
        .map_err(|e| e.to_string())
}

#[test]
fn columns_of_percentiles() {
    let csv = "path,p99_ms,p50_ms,p95_ms\n/a,900,100,400\n/b,90,20,\n/c,95,30,60\n";
    let out = asked(csv, "bar", &[1, 2, 3], &at_width(90)).unwrap();
    // In their own order, whatever the file's.
    assert!(out.contains("● p50_ms  ◆ p95_ms  ○ p99_ms"), "{out}");
    assert!(out.contains("/a has the highest p95 ms, 400"), "{out}");
    let row = out.lines().find(|l| l.contains("/b")).unwrap();
    assert!(row.trim_end().ends_with("20       –      90"), "{out}");
    assert_eq!(asked(csv, "range", &[], &at_width(90)).unwrap(), out);
    let err = asked("n,p50,price\na,1,2\n", "range", &[1, 2], &at_width(90)).unwrap_err();
    assert!(err.contains("not one: price"), "{err}");
}

#[test]
fn few_values_are_said() {
    let mut csv = String::from("path,ms\n");
    (0..120).for_each(|i| csv.push_str(&format!("/busy,{i}\n")));
    csv.push_str("/rare,7\n");
    let (frame, _) = draw(&csv, &at_width(80));
    let plain = frame.to_plain();
    assert!(plain.contains("7–7       1") && !plain.contains("p99"), "{plain}");
}

#[test]
fn one_group_equal_values_and_zeros() {
    for csv in ["g,ms\na,5\n", "g,ms\na,5\na,5\nb,5\n", "g,v\na,0\nb,0\n", "g,v\na,-3\nb,4\n", "g,ms\na,0\nb,9000\n"] {
        for width in [40, 80, 200] {
            let (frame, _) = draw(csv, &at_width(width));
            let plain = frame.to_plain();
            assert!(plain.contains('●') && !plain.contains("NaN") && !plain.contains("inf"), "{plain}");
            assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{width}\n{plain}");
        }
    }
}
