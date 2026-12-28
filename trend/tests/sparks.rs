//! Sparklines, read back from the plain text.

mod readback;

use readback::*;
use trend::chart::spark::{render, SparkMeta, SparkSpec, GLYPHS};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::frame::Frame;
use trend::num::format_value;
use trend::width::str_width;

/// Every column is a series.
fn draw_columns(csv: &str, options: &Options) -> (Frame, SparkMeta) {
    let table = table(csv);
    let spec = SparkSpec {
        ys: (0..table.columns.len()).collect(),
        by: None,
        x: None,
        auto_ys: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn options(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// What each equal-count run should show, worked out from the values alone.
fn shown(points: &[Option<f64>], cells: usize) -> Vec<Option<f64>> {
    let n = points.len();
    let all: Vec<f64> = points.iter().flatten().copied().collect();
    let hi = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lo = all.iter().copied().fold(f64::INFINITY, f64::min);
    let place = |v: f64| points.iter().position(|&p| p == Some(v));
    let last = points.iter().rposition(|p| p.is_some());
    (0..cells)
        .map(|i| {
            let (from, to) = (i * n / cells, (i + 1) * n / cells);
            let here = |at: Option<usize>| at.is_some_and(|at| (from..to).contains(&at));
            if here(last) {
                return points[last.unwrap()];
            }
            if here(place(hi)) {
                return Some(hi);
            }
            if here(place(lo)) {
                return Some(lo);
            }
            let mut run: Vec<f64> = points[from..to].iter().flatten().copied().collect();
            run.sort_by(|a, b| b.partial_cmp(a).unwrap());
            // The median: half way between the middle two of an even count.
            (!run.is_empty()).then(|| (run[(run.len() - 1) / 2] + run[run.len() / 2]) / 2.0)
        })
        .collect()
}

/// `value` as written, within the formatter's precision.
fn close(written: &str, value: f64) -> bool {
    let parsed = parse_label(written).unwrap_or_else(|| panic!("not a value: {written:?}"));
    written == format_value(value) && (parsed - value).abs() <= 6e-3 * value.abs()
}

fn check(
    context: &str,
    frame: &Frame,
    meta: &SparkMeta,
    series: &[Vec<Option<f64>>],
    width: usize,
) {
    let plain = frame.to_plain();
    let context = format!("{context}\n{plain}");
    assert!(plain.ends_with('\n') && !plain.ends_with("\n\n"), "{context}");
    for line in plain.lines() {
        assert!(str_width(line) <= width, "{line:?}\n{context}");
        assert!(!line.ends_with(' '), "{line:?}\n{context}");
    }
    let grid = grid(&plain);
    let points = series[0].len();
    assert_eq!(meta.points, points, "{context}");
    assert!(meta.cells <= points, "{context}");
    assert!(meta.cells >= points.min(8), "{context}");
    for (i, values) in series.iter().enumerate() {
        let row = meta.y + i;
        let present: Vec<f64> = values.iter().flatten().copied().collect();
        let lo = present.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = present.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for (k, value) in shown(values, meta.cells).iter().enumerate() {
            let c = at(&grid, meta.x + k, row);
            let Some(value) = value else {
                assert_eq!(c, ' ', "cell {k} of row {i}\n{context}");
                continue;
            };
            let level = GLYPHS.iter().position(|&g| g == c).expect("a bar") + 1;
            if hi > lo {
                let truth = 1.0 + (value - lo) / (hi - lo) * 7.0;
                assert!(
                    (level as f64 - truth).abs() <= 0.5 + 1e-6,
                    "level {level} for {truth}\n{context}"
                );
            } else {
                assert_eq!(level, 4, "{context}");
            }
        }
        // The value columns after the sparkline.
        let tail: String = (meta.x + meta.cells..width)
            .map(|x| at(&grid, x, row))
            .collect();
        let words: Vec<&str> = tail.split_whitespace().collect();
        let Some(&last) = present.last() else {
            assert!(words.is_empty(), "{context}");
            continue;
        };
        assert!(close(words[0], last), "last {last}\n{context}");
        if meta.range_shown {
            assert_eq!(words.len(), 4, "{context}");
            assert!(
                close(words[1], lo) && close(words[3], hi),
                "{lo} {hi}\n{context}"
            );
        } else {
            assert_eq!(words.len(), 1, "{context}");
        }
    }
}

#[test]
fn random_rows() {
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let width = rng.between(40, 200);
        let n = match rng.below(3) {
            0 => rng.between(1, 10),
            1 => rng.between(1, 300),
            _ => rng.between(1, 3000),
        };
        let count = rng.between(1, 6);
        let null_rate = if rng.chance(0.5) {
            0.0
        } else {
            rng.unit() * 0.6
        };
        let series: Vec<Vec<Option<f64>>> = (0..count)
            .map(|_| {
                let magnitude = 10f64.powi(rng.below(22) as i32 - 9);
                let style = rng.below(3);
                let keep = rng.below(n);
                (0..n)
                    .map(|i| {
                        let v = match style {
                            0 => magnitude,
                            1 => magnitude * rng.unit(),
                            _ => magnitude * (rng.unit() - 0.5),
                        };
                        (i == keep || !rng.chance(null_rate)).then_some(v)
                    })
                    .collect()
            })
            .collect();
        let mut csv: String = (0..count).map(|i| format!("s{i},")).collect();
        csv.push_str("pad\n");
        for row in 0..n {
            for s in &series {
                csv.push_str(&s[row].map_or(String::new(), |v| v.to_string()));
                csv.push(',');
            }
            // Keeps a row of gaps from reading as a blank line.
            csv.push_str("0\n");
        }
        let table = table(&csv);
        let spec = SparkSpec {
            ys: (0..count).collect(),
            by: None,
            x: None,
            auto_ys: false,
        };
        let (frame, meta) = render(&table, &spec, &options(width)).unwrap();
        let context = format!("seed={seed} width={width} n={n}");
        check(&context, &frame, &meta, &series, width);
    }
}

#[test]
fn one_row_is_one_line() {
    let (frame, _) = draw_columns("v\n1\n5\n9\n", &options(80));
    assert_eq!(frame.to_plain(), "v  ▁▅█   9   1 – 9\n");
    let o = Options {
        unit: Some("ms".into()),
        ..options(80)
    };
    let (frame, _) = draw_columns("v\n1\n5\n9\n", &o);
    assert_eq!(frame.to_plain(), "v  ▁▅█   9   1 – 9 ms\n");
    let o = Options {
        title: Some("Queue".into()),
        ..options(80)
    };
    let (frame, _) = draw_columns("v\n1\n5\n9\n", &o);
    assert_eq!(frame.to_plain(), "Queue\n\nv  ▁▅█   9   1 – 9\n");
}

#[test]
fn one_point_and_all_equal() {
    for (csv, spark) in [("v\n7\n", "v  ▄ "), ("v\n3\n3\n3\n", "v  ▄▄▄ ")] {
        for width in [40, 200] {
            let (frame, _) = draw_columns(csv, &options(width));
            assert!(frame.to_plain().starts_with(spark), "{}", frame.to_plain());
        }
    }
}

#[test]
fn an_all_null_row_is_blank() {
    let (frame, meta) = draw_columns("a,b\n1,\n2,\n", &options(80));
    let plain = frame.to_plain();
    assert_eq!(plain.lines().nth(1), Some("b"), "{plain}");
    assert!(meta.rows[1].levels.iter().all(Option::is_none));
    assert!(plain.contains("each row on its own scale"));
}

#[test]
fn ten_thousand_points_at_width_40() {
    let values: Vec<Option<f64>> = (0..10_000).map(|i| Some(f64::from(i % 100))).collect();
    let mut csv = String::from("v\n");
    for v in values.iter().flatten() {
        csv.push_str(&format!("{v}\n"));
    }
    let (frame, meta) = draw_columns(&csv, &options(40));
    check("10000", &frame, &meta, &[values], 40);
    assert!(frame.to_plain().contains("medians, high and low kept"));
    assert!(frame.to_plain().contains("10,000 points"));
}

#[test]
fn by_shares_one_scale_and_aligns_on_x() {
    let data = "time,host,load\n2026-12-22T08:00,a,0\n2026-12-22T08:01,a,50\n2026-12-22T08:02,a,100\n2026-12-22T08:01,b,50\n";
    let table = table(data);
    let spec = SparkSpec {
        ys: vec![2],
        by: Some(1),
        x: Some(0),
        auto_ys: false,
    };
    let (frame, meta) = render(&table, &spec, &options(80)).unwrap();
    let plain = frame.to_plain();
    assert!(meta.shared);
    assert_eq!(meta.rows[1].levels, [None, Some(5), None], "{plain}");
    assert!(plain.starts_with("a  ▁▅█   100"), "{plain}");
    assert!(
        plain.contains("08:00 – 08:02, Dec 22, 2026 · 3 points · shared scale"),
        "{plain}"
    );
}

#[test]
fn by_rows_are_ordered_by_last_value() {
    let data = "t,host,load\n1,low,90\n1,high,1\n2,low,5\n2,high,70\n2,none,\n1,mid,3\n2,mid,40\n";
    let table = table(data);
    let spec = SparkSpec {
        ys: vec![2],
        by: Some(1),
        x: Some(0),
        auto_ys: false,
    };
    let o = Options {
        stats: true,
        ..options(80)
    };
    let (frame, meta) = render(&table, &spec, &o).unwrap();
    let names: Vec<&str> = meta.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["high", "mid", "low", "none"]);
    assert!(meta.shared && meta.rows.iter().take(3).all(|r| (r.lo, r.hi) == (1.0, 90.0)));
    assert_eq!(
        frame.meta.stats,
        [
            "high: n=2 first=1 (1) min=1 (1) max=70 (2) mean=35.5 last=70 (2) change=+69 (+6900%)",
            "mid: n=2 first=3 (1) min=3 (1) max=40 (2) mean=21.5 last=40 (2) change=+37 (+1233.33%)",
            "low: n=2 first=90 (1) min=5 (2) max=90 (1) mean=47.5 last=5 (2) change=-85 (-94.4444%)",
            "none: n=0"
        ]
    );
    // --top keeps the largest.
    let o = Options {
        top: Some(1),
        ..options(80)
    };
    let (_, meta) = render(&table, &spec, &o).unwrap();
    assert_eq!(meta.rows[0].name, "high");
}

#[test]
fn the_range_is_one_left_aligned_column() {
    let (frame, _) = draw_columns("a,b\n20.4,0.1\n53.6,87.8\n", &options(80));
    let plain = frame.to_plain();
    assert!(plain.contains("53.6   20.4 – 53.6\n"), "{plain}");
    assert!(plain.contains("87.8   0.1 – 87.8\n"), "{plain}");
}

#[test]
fn narrow_width_with_long_values() {
    let csv = "a_very_long_series_name,b\n-0.0000001234,1\n999000000000000,2\n";
    for width in [40, 60, 200] {
        let (frame, _) = draw_columns(csv, &options(width));
        for line in frame.to_plain().lines() {
            assert!(str_width(line) <= width, "{line}");
        }
    }
}

#[test]
fn command_line() {
    let cli = |args: &[&str], stdin: &str| {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut reader = stdin.as_bytes();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            &args,
            Input {
                reader: &mut reader,
                is_terminal: false,
            },
            Output {
                writer: &mut out,
                is_terminal: false,
            },
            &mut err,
        );
        let text = |b| String::from_utf8(b).unwrap();
        (code, text(out), text(err))
    };
    let data = "day,a,b\n2026-01-01,1,2\n2026-01-02,3,1\n";
    let (code, out, err) = cli(&["spark"], data);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "a  ▁█   3   1 – 3\nb  █▁   1   1 – 2\n\nJan 1 – Jan 2, 2026 · 2 points · each row on its own scale\n"
    );
    assert!(cli(&["spark", "-y", "b", "--stats"], data)
        .1
        .contains(
            "b: n=2 first=2 (2026-01-01) min=1 (2026-01-02) max=2 (2026-01-01) mean=1.5 \
             last=1 (2026-01-02) change=-1 (-50%)"
        ));
    let many = format!("{}\n{}1\n", "c,".repeat(20) + "d", "1,".repeat(20));
    assert!(cli(&["spark"], &many).1.contains("showing 12 of 21 series"));
    assert_eq!(
        cli(&["spark", "--log"], data).2,
        "trend: --log works with line, scatter and hist charts only\n  drop --log, or use trend line\n"
    );
}

#[test]
fn the_printed_high_low_and_last_are_in_the_row() {
    // One spike and one dip among 600 calm points.
    let mut csv = String::from("v\n");
    let mut values = Vec::new();
    for i in 0..600 {
        let v = match i {
            211 => 90.0,
            405 => 2.0,
            _ => 40.0 + f64::from(i % 5),
        };
        values.push(Some(v));
        csv.push_str(&format!("{v}\n"));
    }
    let (frame, meta) = draw_columns(&csv, &options(80));
    check("spike", &frame, &meta, &[values], 80);
    let levels = &meta.rows[0].levels;
    assert_eq!(levels.iter().filter(|&&l| l == Some(8)).count(), 1);
    assert_eq!(levels.iter().filter(|&&l| l == Some(1)).count(), 1);
}
