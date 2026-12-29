//! Fixed charts: the awkward inputs.

mod readback;

use readback::*;
use trend::canvas::{Resolution, Role};
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::frame::Frame;
use trend::theme::Theme;
use trend::time::{DateTime, Zone};
use trend::width::str_width;

fn options(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// The checks every chart must pass, and its plain text.
fn sane(frame: &Frame, width: usize) -> String {
    let plain = frame.to_plain();
    assert!(!plain.contains('\x1b'));
    for line in plain.lines() {
        assert!(str_width(line) <= width, "too wide: {line:?}");
        assert!(!line.ends_with(' '), "trailing space: {line:?}");
    }
    let plot = &frame.meta.plots[0];
    assert!(!dots(&grid(&plain), plot).is_empty(), "no marks\n{plain}");
    plain
}

#[test]
fn one_point() {
    for width in [40, 80, 200] {
        for marks in BOTH {
            let o = Options {
                marks,
                ..options(width)
            };
            let frame = draw("date,v\n2026-11-03,42\n", &o);
            let plain = sane(&frame, width);
            let plot = &frame.meta.plots[0];
            let lit = dots(&grid(&plain), plot);
            // A dash in the middle cell: four dots, or one stroke.
            let fine = marks == Resolution::Braille;
            assert_eq!(lit.len(), if fine { 4 } else { 1 }, "{plain}");
            let across = if fine { 2 } else { 1 };
            assert!(lit.iter().all(|d| d.0 / across == plot.w / 2), "{plain}");
            assert!(plain.contains("Nov 3, 2026"), "{plain}");
            assert!(plain.contains("Nov 2026"), "{plain}");
        }
    }
}

#[test]
fn all_equal_and_extreme_values() {
    for (csv, label) in [
        ("x,v\n1,5\n2,5\n3,5\n", "5"),
        ("x,v\n1,0\n2,0\n", "0"),
        ("x,v\n1,1000000000000\n2,3000000000000\n", "3T"),
        ("x,v\n1,0.000000001\n2,0.000000003\n", "3e-9"),
        ("x,v\n1,-50\n2,-20\n3,-90\n", "-90"),
    ] {
        for width in [40, 80, 200] {
            let frame = draw(csv, &options(width));
            let plain = sane(&frame, width);
            assert!(plain.contains(label), "{csv}\n{plain}");
            let labels = y_labels(&grid(&plain), &frame.meta.plots[0]);
            assert_eq!(labels.len(), frame.meta.plots[0].y_scale.ticks.len());
        }
    }
}

#[test]
fn zero_rule_when_both_signs() {
    let frame = draw("x,v\n1,-10\n2,10\n", &options(60));
    let ansi = frame.to_ansi();
    assert!(ansi.contains("38;5;244"), "{ansi:?}");
    let frame = draw("x,v\n1,0\n2,10\n", &options(60));
    assert!(!frame.to_ansi().contains("38;5;244"));
}

#[test]
fn light_theme_and_grey_past_eight() {
    let csv = "x,a,b,c,d,e,f,g\n1,1,2,3,4,5,6,7\n2,2,3,4,5,6,7,8\n";
    let mut o = options(80);
    let dark = draw(csv, &o);
    assert!(dark.to_ansi().contains("38;5;214"));
    // The seventh has a colour of its own; the ninth is grey.
    assert!(dark.to_ansi().contains("38;5;142"));
    assert!(dark.meta.plots[0].series.iter().all(|s| s.color != 247));
    let nine = "x,a,b,c,d,e,f,g,h,i\n1,1,2,3,4,5,6,7,8,9\n2,2,3,4,5,6,7,8,9,10\n";
    let all = draw(nine, &Options { top: Some(9), ..options(80) });
    assert!(all.meta.plots[0].series.iter().any(|s| s.color == 247));
    assert!(!all.to_plain().contains("are grey"));
    o.theme = Theme::Paper;
    assert!(draw(csv, &o).to_ansi().contains("38;5;124"));
    o.theme = Theme::Ink;
    assert!(draw(csv, &o).to_ansi().contains("38;5;253"));
}

#[test]
fn across_a_dst_change() {
    let zone = match Zone::load("America/Chicago") {
        Ok(z) => z,
        Err(_) => {
            eprintln!("skipping: no zone file");
            return;
        }
    };
    // Hourly from 2026-11-01T04:00Z: 23:00 CDT, then 01:00 twice.
    let mut csv = String::from("time,v\n");
    let start = DateTime::date(2026, 11, 1).to_ms() + 4 * 3_600_000;
    for i in 0..8 {
        let d = DateTime::from_ms(start + i * 3_600_000);
        csv.push_str(&format!("2026-11-01T{:02}:00:00Z,{i}\n", d.hour));
    }
    let o = Options {
        zone,
        ..options(100)
    };
    let frame = draw(&csv, &o);
    let plain = sane(&frame, 100);
    let plot = &frame.meta.plots[0];
    let marks = x_marks(&grid(&plain), plot);
    assert!(plain.contains("Oct 31"), "{plain}");
    assert!(plain.contains("Nov 1"), "{plain}");
    // Ticks are wall-clock hours at their true instants: 00:00 is 05:00Z, and
    // 03:00 (after the repeated hour) is 09:00Z.
    for (label, utc_hour) in [("00:00", 5), ("03:00", 9)] {
        if let Some((position, _)) = marks.iter().find(|m| m.1 == label) {
            let ms = DateTime::date(2026, 11, 1).to_ms() + utc_hour * 3_600_000;
            let truth = plot.x_scale.pos(ms as f64) / 2.0;
            assert!((position - truth).abs() <= 0.25, "{label}\n{plain}");
        }
    }
    assert!(marks.iter().any(|m| m.1 == "03:00"), "{plain}");
}

#[test]
fn offsets_in_input_are_honoured() {
    // The same instants written two ways give the same chart.
    let a = "t,v\n2026-11-01T10:00Z,1\n2026-11-01T11:00Z,3\n2026-11-01T12:00Z,2\n";
    let b = "t,v\n2026-11-01T04:00-06:00,1\n2026-11-01T16:30+0530,3\n2026-11-01 13:00+01:00,2\n";
    let (a, b) = (draw(a, &options(80)), draw(b, &options(80)));
    assert_eq!(a.to_plain(), b.to_plain());
    assert!(a.to_plain().contains("10:00 – 12:00, Nov 1, 2026"));
}

#[test]
fn naive_times_ignore_the_zone() {
    let csv = "t,v\n2026-11-01T10:00,1\n2026-11-01T12:00,2\n";
    let o = Options {
        zone: Zone::Fixed(-6 * 3600),
        ..options(80)
    };
    assert_eq!(draw(csv, &o).to_plain(), draw(csv, &options(80)).to_plain());
    let zoned = csv.replace(",", "Z,").replace("tZ,", "t,");
    assert!(draw(&zoned, &o).to_plain().contains("04:00 – 06:00"));
}

#[test]
fn calendar_axes() {
    let years = "year,v\n2000,1\n2013,4\n2026,2\n";
    let plain = sane(&draw(years, &options(80)), 80);
    assert!(plain.contains("2000 – 2026"), "{plain}");
    assert!(!plain.contains("Jan"), "{plain}");

    let months = "month,v\n2024-01,1\n2025-02,4\n2026-03,2\n";
    let plain = sane(&draw(months, &options(80)), 80);
    assert!(plain.contains("Jan 2024 – Mar 2026"), "{plain}");

    let days = "d,v\n2026-12-20,1\n2027-01-05,4\n";
    let plain = sane(&draw(days, &options(80)), 80);
    assert!(plain.contains("Dec 20, 2026 – Jan 5, 2027"), "{plain}");
    assert!(plain.contains("Dec 2026"), "{plain}");
    assert!(plain.contains("Jan 2027"), "{plain}");
    assert!(!plain.contains(":00"), "no times for dates\n{plain}");
}

#[test]
fn text_x() {
    let csv = "stage,v\nalpha,3\nbeta,9\ngamma,4\ndelta,7\n";
    let frame = draw(csv, &options(60));
    let plain = sane(&frame, 60);
    let marks = x_marks(&grid(&plain), &frame.meta.plots[0]);
    let labels: Vec<&str> = marks.iter().map(|m| m.1.as_str()).collect();
    assert_eq!(labels, ["alpha", "beta", "gamma", "delta"], "{plain}");
    assert!(plain.contains("alpha – delta"), "{plain}");
}

#[test]
fn wide_character_names_and_title() {
    let csv = "date,東京の売上高と利益の合計金額,🚀 launches\n2026-01-01,1,2\n2026-01-02,3,1\n";
    for width in [40, 57, 80, 200] {
        let o = Options {
            title: Some("売上 — 日次レポート ".repeat(6)),
            ..options(width)
        };
        let frame = draw(csv, &o);
        let plain = sane(&frame, width);
        assert!(plain.lines().next().is_some_and(|l| l.contains("売上")));
        assert!(plain.contains("東…") || plain.contains('東'), "{plain}");
        // The marks still line up with the scale after wide text.
        for line in frame.to_ansi().lines() {
            assert!(str_width(&strip_ansi(line)) <= width);
        }
    }
}

#[test]
fn control_bytes_never_reach_the_output() {
    let csv = "date,\"a\x1b[31mb\",\"c\nd\"\n2026-01-01,1,2\n2026-01-02,3,1\n";
    let plain = sane(&draw(csv, &options(80)), 80);
    assert!(!plain.contains('\x1b'));
}

/// The notes under the chart.
fn happened(frame: &Frame) -> Vec<String> {
    frame.meta.notes.clone()
}

#[test]
fn notes_are_only_what_happened() {
    let frame = draw("x,v\n1,1\n2,2\n", &options(80));
    assert!(happened(&frame).is_empty());

    let gaps = draw("x,v\n1,\n2,1\n3,\n4,\n5,2\n6,\n7,3\n8,\n", &options(80));
    assert_eq!(happened(&gaps), ["2 gaps"]);

    let log = Options {
        log: true,
        ..options(80)
    };
    let frame = draw("x,v\n1,1\n2,0\n3,-4\n4,100\n", &log);
    assert_eq!(happened(&frame), ["2 values ≤ 0 not shown"]);
    assert!(frame.to_plain().contains("log scale"));

    let mut csv = String::from("x,v\n");
    for i in 0..500 {
        csv.push_str(&format!("{i},{}\n", i % 7));
    }
    let frame = draw(&csv, &options(60));
    let columns = frame.meta.plots[0].w;
    assert_eq!(happened(&frame), [format!("500 points in {columns} columns: every one on the line")]);
    sane(&frame, 60);
    // How far single values lie from that is for `--stats`.
    let with_stats = draw(&csv, &Options { stats: true, ..options(60) });
    assert_eq!(
        with_stats.meta.stats.last().unwrap(),
        "drawn: each value within half a row (0.25) of the line"
    );

    let ragged = draw("x,v\n1,1\n2,2,9\n3,4,5\n", &options(80));
    assert_eq!(happened(&ragged), ["2 ragged rows"]);
}

/// Past the dot columns, each column must show its whole min to max span.
#[test]
fn dense_columns_show_min_to_max() {
    let mut rng = Rng::new(7);
    let mut csv = String::from("x,v\n");
    let points: Vec<(f64, f64)> = (0..3000)
        .map(|i| (f64::from(i), rng.unit() * 1000.0))
        .collect();
    for (x, y) in &points {
        csv.push_str(&format!("{x},{y}\n"));
    }
    let o = Options {
        marks: Resolution::Braille,
        ..options(80)
    };
    min_to_max(&csv, &points, &o);
}

fn min_to_max(csv: &str, points: &[(f64, f64)], options: &Options) {
    let frame = draw(csv, options);
    let plot = &frame.meta.plots[0];
    let lit = dots(&grid(&frame.to_plain()), plot);
    for column in 0..plot.w * 2 {
        let inside: Vec<usize> = points
            .iter()
            .filter(|p| plot.x_scale.dot(p.0) == column)
            .map(|p| plot.y_scale.dot(p.1))
            .collect();
        let lo = inside.iter().min().copied().expect("dense data");
        let hi = inside.iter().max().copied().expect("dense data");
        for row in lo..=hi {
            assert!(lit.contains(&(column, row)), "hole at {column},{row}");
        }
    }
}

#[test]
fn tiny_and_huge_ticks_share_a_power() {
    for (csv, power, direct) in [
        ("x,i\n0,3.0e-9\n997.08,3.51e-9\n", "×10⁻⁹", "3.51e-9"),
        ("x,i\n0,1e15\n997.08,4e15\n", "×10¹⁵", "4e15"),
    ] {
        let o = Options {
            unit: Some("A".into()),
            ..options(80)
        };
        let frame = draw(csv, &o);
        let plain = sane(&frame, 80);
        let want = format!("x 0 – 997.08 · A · {power}");
        assert_eq!(plain.lines().nth(1), Some(want.as_str()), "{plain}");
        let plot = &frame.meta.plots[0];
        assert!(plot.y_scale.power.is_some());
        assert!(
            plot.y_scale.ticks.iter().all(|t| !t.label.contains('e')),
            "{plain}"
        );
        assert!(plain.contains(direct), "{plain}");
        let labels = y_labels(&grid(&plain), plot);
        let span = plot.y_scale.hi - plot.y_scale.lo;
        for (row, v) in labels {
            let edge = plot.y_scale.hi - span * row as f64 / plot.h as f64;
            assert!((edge - v).abs() <= 1e-9 * span, "{v} vs {edge}\n{plain}");
        }
    }
}

#[test]
fn lone_points_between_gaps_are_dashes() {
    let frame = draw("x,v\n0,1\n1,\n2,5\n3,\n4,9\n", &options(60));
    let plain = sane(&frame, 60);
    let plot = &frame.meta.plots[0];
    assert_eq!(dots(&grid(&plain), plot).len(), 3, "{plain}");
}

#[test]
fn values_on_ticks_are_drawn_on_their_rules() {
    for marks in [Resolution::Quadrant, Resolution::Braille] {
        for (values, width) in [(vec![1, 2, 3, 2], 80), (vec![0, 50, 100, 50, 0], 61)] {
            let mut csv = String::from("x,v\n");
            for (x, v) in values.iter().enumerate() {
                csv.push_str(&format!("{x},{v}\n"));
            }
            let o = Options {
                marks,
                ..options(width)
            };
            let frame = draw(&csv, &o);
            let plain = frame.to_plain();
            let plot = &frame.meta.plots[0];
            let scale = &plot.y_scale;
            assert_eq!(
                scale.ticks[0].value,
                f64::from(*values.iter().max().unwrap())
            );
            let mut on_ticks = 0;
            for &v in &values {
                let Some(tick) = scale.ticks.iter().find(|t| t.value == f64::from(v)) else {
                    continue;
                };
                on_ticks += 1;
                // The bottom pixel of the text row the rule runs under.
                let want = (tick.row + 1) * scale.marks.rows() - 1;
                assert_eq!(scale.dot(f64::from(v)), want, "{v}\n{plain}");
            }
            assert!(on_ticks >= 3, "{plain}");
            // The maximum is visible in the top rule's row itself.
            let top = (0..plot.w)
                .any(|x| frame.canvas.get(plot.x + x, plot.y - 1).role == Role::Mark);
            assert!(top, "{plain}");
        }
    }
}

#[test]
fn narrow_labels_keep_whole_names() {
    let data = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/gallery/data/revenue.tsv"
    ))
    .unwrap();
    // "revenue $208,500" does not fit, so neither label keeps its value.
    let plain = draw(&data, &options(40)).to_plain();
    for name in ["revenue", "cost"] {
        assert!(plain.lines().any(|l| l.ends_with(name)), "{plain}");
    }
    assert!(!plain.contains('…'), "{plain}");
    let wide = draw(&data, &options(80)).to_plain();
    assert!(wide.contains("revenue $"), "{wide}");
    // A name too long even alone is cut.
    let csv = "x,an_extremely_long_series_name,b\n1,1,2\n2,3,4\n";
    let plain = draw(csv, &options(40)).to_plain();
    assert!(plain.contains("─ an extremel…"), "{plain}");
    // The short name stays whole, and drops its value like the other.
    assert!(plain.lines().any(|l| l.ends_with(" b")), "{plain}");
}

#[test]
fn identical_series_are_called_out() {
    let note = "a and b overlap, the one in front hides the other";
    let frame = draw("x,a,b\n1,5,5\n2,9,9\n3,1,1\n", &options(100));
    assert_eq!(happened(&frame), [note]);
    assert!(frame.to_plain().replace('\n', " ").contains(note));
    // Every line that runs over others is named, not the worst pair only: a
    // reader looks for each line the labels promise.
    let frame = draw("x,a,b,c\n1,5,5,5\n2,9,9,9\n3,1,1,2\n", &options(100));
    let all = "a, b and c run over other lines, the one in front hides the rest";
    assert_eq!(happened(&frame), [all]);
    // Lines that stay apart, or only cross, are not.
    let frame = draw("x,a,b\n1,1,9\n2,5,5\n3,9,1\n", &options(100));
    assert!(happened(&frame).is_empty(), "{:?}", frame.meta.notes);
}

#[test]
fn flattened_series_are_offered_a_log_scale() {
    let way_out = "hint: --log spreads the low series apart";
    let offered = |csv: &str, o: Options| {
        let frame = draw(csv, &Options { stats: true, ..o });
        assert!(!frame.to_plain().contains("--log"), "{}", frame.to_plain());
        frame.meta.stats.iter().any(|s| s == way_out)
    };
    let csv = "x,a,b,c\n1,10,11,900\n2,12,13,100\n3,11,12,950\n4,10,11,200\n";
    let linear = Options {
        linear: true,
        overlay: true,
        ..options(80)
    };
    let frame = draw(csv, &linear);
    assert_eq!(happened(&frame).len(), 1, "{:?}", frame.meta.notes);
    assert!(offered(csv, linear));
    // Not on a log scale, with a value at or below zero, or without the gulf.
    let log = Options {
        log: true,
        ..options(80)
    };
    assert!(!offered(csv, log));
    let with_zero = csv.replace("4,10,11,200", "4,0,11,200");
    assert!(!offered(&with_zero, options(80)));
    let close = "x,a,b\n1,5,5\n2,9,9\n3,1,1\n";
    assert!(!offered(close, options(80)));
}

#[test]
fn many_by_series_point_at_facet() {
    let mut csv = String::from("x,region,v\n");
    for x in 0..3 {
        for r in 0..12 {
            csv.push_str(&format!("{x},r{r},{}\n", r * 100 + x));
        }
    }
    let table = table(&csv);
    let spec = LineSpec {
        x: 0,
        ys: vec![2],
        by: Some(1),
        auto_ys: false,
    };
    let o = Options { stats: true, ..options(80) };
    let frame = render(&table, &spec, &o).unwrap();
    assert_eq!(happened(&frame), ["not shown: r0, r1, r2, r3 (lowest peaks)"]);
    let hints: Vec<&String> = frame.meta.stats.iter().filter(|s| s.starts_with("hint: ")).collect();
    let want = ["hint: --top 12 shows the rest", "hint: --facet region draws one panel each"];
    assert_eq!(hints, want);
    // After the numbers.
    assert!(frame.meta.stats.ends_with(&want.map(String::from)), "{:?}", frame.meta.stats);
}

#[test]
fn units_and_stats() {
    let csv = "date,cost\n2026-11-01,$85\n2026-11-02,$181\n2026-11-03,$95\n";
    let o = Options {
        stats: true,
        ..options(80)
    };
    let frame = draw(csv, &o);
    let plain = frame.to_plain();
    assert!(plain.contains("$95"), "{plain}");
    assert_eq!(plain.lines().nth(1), Some("Nov 1 – Nov 3, 2026"), "{plain}");
    let plot = &frame.meta.plots[0];
    assert!(
        plot.y_scale.ticks.iter().all(|t| t.label.starts_with('$')),
        "{plain}"
    );
    assert_eq!(
        frame.meta.stats,
        ["cost: n=3 first=85 (2026-11-01) min=85 (2026-11-01) max=181 (2026-11-02) \
          mean=120.3 last=95 (2026-11-03) change=+10 (+11.7647%)",
         "drawn: each value within $1.6 of the line"]
    );
}

#[test]
fn height_is_a_budget() {
    let csv = "date,a,b\n2026-11-01,1,9\n2026-11-02,5,2\n2026-11-03,3,4\n";
    for height in [8, 12, 20, 40, 80] {
        let o = Options {
            height: Some(height),
            ..options(80)
        };
        let lines = sane(&draw(csv, &o), 80).lines().count();
        assert!(lines <= height, "{lines} > {height}");
        assert!(height < 12 || lines * 3 >= height * 2, "{lines} of {height}");
    }
}

#[test]
fn the_design_layout() {
    let csv = "date,api\n2026-11-01,110\n2026-11-02,140\n2026-11-03,95\n";
    let o = Options {
        title: Some("Requests per day".into()),
        ..options(60)
    };
    let plain = draw(csv, &o).to_plain();
    let lines: Vec<&str> = plain.lines().collect();
    assert_eq!(lines[0], "Requests per day");
    assert_eq!(lines[1], "Nov 1 – Nov 3, 2026");
    assert_eq!(lines[2], "api peaked at 140 on Nov 2, with a low of 95 on Nov 3");
    assert_eq!(lines[3], "");
    assert!(lines[4].contains("·   ·   ·"), "{plain}");
}

#[test]
fn labels_that_share_a_row_follow_their_values() {
    // Last values 50.3, 50.1 and 50.2 all fall on one row.
    let csv = "x,low,high,mid\n1,0,100,20\n2,50.1,50.3,50.2\n";
    for width in [40, 80, 200] {
        let frame = draw(csv, &options(width));
        let plain = sane(&frame, width);
        let row = |name: &str| {
            plain
                .lines()
                .position(|l| l.contains(name))
                .unwrap_or_else(|| panic!("no {name}\n{plain}"))
        };
        let (high, mid, low) = (row("high 50.3"), row("mid 50.2"), row("low 50.1"));
        assert_eq!((mid, low), (high + 1, high + 2), "{plain}");
        // The one in the middle keeps the shared row.
        let plot = &frame.meta.plots[0];
        let row = ((plot.y_scale.pos(50.2) - 12.0) / 8.0).ceil() as usize;
        assert_eq!(mid, plot.y - 1 + row, "{plain}");
    }
}

#[test]
fn subtitle_units_and_series_names() {
    let csv = "date,p50,p99\n2026-11-01,10,90\n2026-11-02,20,80\n";
    let with = |unit: &str| {
        let o = Options {
            unit: Some(unit.into()),
            title: Some("Latency".into()),
            ..options(80)
        };
        draw(csv, &o)
    };
    let ms = with("ms").to_plain();
    assert_eq!(ms.lines().nth(1), Some("Nov 1 – Nov 2, 2026 · ms"), "{ms}");
    assert!(ms.contains("p99 80") && !ms.contains("80ms"), "{ms}");
    let percent = with("%");
    let plain = percent.to_plain();
    assert_eq!(plain.lines().nth(1), Some("Nov 1 – Nov 2, 2026"), "{plain}");
    assert!(plain.contains("p99 80%"), "{plain}");
    let plot = &percent.meta.plots[0];
    assert!(
        plot.y_scale.ticks.iter().all(|t| t.label.ends_with('%')),
        "{plain}"
    );
}

/// p50 near 17 and p95 near 80 under spikes to 2,800.
fn latency() -> String {
    let mut csv = String::from("x,p50_ms,p95_ms\n");
    for i in 0..300 {
        let spike = if i % 97 == 50 { 2800 } else { 80 + i % 7 };
        csv.push_str(&format!("{i},{},{spike}\n", 12 + 5 * (i % 3)));
    }
    csv
}

#[test]
fn a_series_that_would_lie_flat_takes_the_chart_to_a_log_scale() {
    let note = "log scale, because p50_ms would lie flat on a linear one";
    let frame = draw(&latency(), &Options { stats: true, ..options(80) });
    assert!(frame.meta.stats.iter().any(|s| s == "hint: --linear keeps a linear scale"));
    assert!(frame.meta.plots[0].y_scale.log, "{}", frame.to_plain());
    assert_eq!(frame.meta.notes[0], note);
    let linear = Options {
        linear: true,
        overlay: true,
        ..options(80)
    };
    let kept = draw(&latency(), &linear);
    assert!(!kept.meta.plots[0].y_scale.log);
    assert!(kept.meta.notes.iter().all(|n| !n.starts_with("log scale")));
    // The sentence is that of the data, whichever the scale.
    assert_eq!(frame.to_plain().lines().nth(2), kept.to_plain().lines().nth(2));

    let stays = |csv: &str| {
        let frame = draw(csv, &options(80));
        assert!(!frame.meta.plots[0].y_scale.log, "{}", frame.to_plain());
    };
    // Series of a size, a value at or below zero, one series.
    stays("x,a,b\n1,100,200\n2,300,900\n3,500,700\n");
    stays(&latency().replace("\n0,12,", "\n0,0,"));
    stays(&latency().replace("\n0,12,", "\n0,-1,"));
    let one: String = latency()
        .lines()
        .map(|l| format!("{}\n", l.rsplit_once(',').unwrap().0))
        .collect();
    stays(&one.replace("\n50,22", "\n50,2800"));
}

#[test]
fn a_constant_lowest_series_stays_linear() {
    let mut csv = String::from("step,loss,val_loss,lr\n");
    for i in 0..100 {
        let loss = 2.5 / (1.0 + i as f64 / 10.0);
        csv.push_str(&format!("{i},{loss},{},0.0003\n", loss * 1.2));
    }
    let frame = draw(&csv, &options(80));
    assert!(!frame.meta.plots[0].y_scale.log, "{}", frame.to_plain());
    assert!(frame.meta.notes.iter().all(|n| !n.starts_with("log scale")));
}

#[test]
fn a_short_chart_keeps_its_plot_before_its_notes() {
    let mut csv = String::from("x,a,b\n");
    for x in 0..200 {
        let up = if x % 40 < 8 { 2.0 } else { 1.0 };
        csv.push_str(&format!("{x},{},{}\n", 15.0 * up, 900.0 * up));
    }
    let at = |height: Option<usize>| draw(&csv, &Options { height, overlay: true, ..options(80) });
    let tall = at(None);
    assert!(tall.meta.notes.iter().any(|n| n.starts_with("log scale, because")));
    for height in 14..=24 {
        let short = at(Some(height));
        let lines = short.to_plain().lines().count();
        assert!(lines <= height, "{lines} of {height}");
        // What was done to the data is always said.
        let said = |lead: &str| short.meta.notes.iter().any(|n| n.starts_with(lead));
        assert!(said("200 points each in"), "{}", short.to_plain());
        // Three rows to a decade fit in 18 lines once the other notes go: the
        // sentence, with the series that fell most, takes two of them.
        if height == 18 {
            assert_eq!(short.meta.plots[0].h, 9, "{}", short.to_plain());
            assert!(!said("drawn within"), "{:?}", short.meta.notes);
        }
    }
}

/// A file of months, weeks or rounds with `skipped` left out, the rest given
/// by `x`.
fn regular(steps: usize, skipped: &[usize], x: &dyn Fn(usize) -> String) -> String {
    let rows = (0..steps).filter(|i| !skipped.contains(i));
    let rows: String = rows.map(|i| format!("{},{}\n", x(i), 10 + i % 5)).collect();
    format!("x,v\n{rows}")
}

#[test]
fn a_row_a_regular_series_does_not_have_is_said() {
    let month = |i: usize| format!("{}-{:02}", 2024 + i / 12, i % 12 + 1);
    let said = |csv: &str| happened(&draw(csv, &options(100)));
    assert!(said(&regular(24, &[], &month)).is_empty());
    assert_eq!(said(&regular(24, &[21], &month)), ["1 month is missing, drawn straight across: Oct 2025"]);
    let two = "2 months are missing, drawn straight across: Mar 2024, Oct 2025";
    assert_eq!(said(&regular(60, &[2, 21], &month)), [two]);
    let run = "4 months are missing, drawn straight across: Mar 2024, Apr 2024, May 2024, Jun 2024";
    assert_eq!(said(&regular(24, &[2, 3, 4, 5], &month)), [run]);
    // Days, in the zone they are days of, and rounds by their name.
    let day = |i: usize| format!("2025-03-{:02}", i + 1);
    assert_eq!(said(&regular(20, &[8], &day)), ["1 day is missing, drawn straight across: Mar 9"]);
    let round = |i: usize| i.to_string();
    assert_eq!(said(&regular(30, &[14], &round)), ["1 value of x is missing, drawn straight across: 14"]);
    // Every fourth day off is how the file goes: no row is missing. Nor from
    // a series of uneven steps, or one too short to have a step.
    let off: Vec<usize> = (0..60).filter(|i| i % 4 == 3).collect();
    let days = |i: usize| format!("2025-{:02}-{:02}", i / 28 + 1, i % 28 + 1);
    assert!(said(&regular(60, &off, &days)).is_empty());
    let uneven = |i: usize| (i * i).to_string();
    assert!(said(&regular(30, &[], &uneven)).is_empty());
    assert!(said(&regular(8, &[4], &month)).is_empty());
    // Only one of two series has no row there: the note says which.
    let mut long = String::from("month,name,v\n");
    for i in 0..24 {
        long.push_str(&format!("{},a,{}\n", month(i), 10 + i));
        if i != 21 {
            long.push_str(&format!("{},b,{}\n", month(i), 40 + i));
        }
    }
    let table = trend::data::load::parse_str(&long, "long.csv").unwrap();
    let spec = LineSpec { x: 0, ys: vec![2], by: Some(1), auto_ys: false };
    let frame = render(&table, &spec, &options(100)).unwrap();
    assert_eq!(happened(&frame), ["b: 1 month is missing, drawn straight across: Oct 2025"]);
}
