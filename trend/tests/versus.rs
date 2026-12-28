//! `--vs`: a run against the one before it.


use trend::canvas::Role;
use trend::chart::bar::{render_versus, BarSpec, VersusSide};
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::data::Table;
use trend::frame::Frame;
use trend::summary::{self, Fmt, SeriesFacts};
use trend::versus::{self, Side};

fn table(csv: &str) -> Table {
    parse_str(csv, "test.csv").expect("test data parses")
}

fn file(name: &str, content: &str) -> String {
    let path = format!("{}/versus-{name}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, content).unwrap();
    path
}

fn trend(args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let input = Input {
        reader: &mut reader,
        is_terminal: false,
    };
    let output = Output {
        writer: &mut out,
        is_terminal: false,
    };
    let code = run(&args, input, output, &mut err);
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

#[track_caller]
fn ok(args: &[&str], stdin: &str) -> String {
    let (code, out, err) = trend(args, stdin);
    assert_eq!(code, 0, "{args:?}: {err}");
    out
}

fn lines_of(now: &[(f64, f64)], before: &[(f64, f64)]) -> Frame {
    let csv = |points: &[(f64, f64)]| {
        let rows: String = points.iter().map(|p| format!("{},{}\n", p.0, p.1)).collect();
        table(&format!("x,v\n{rows}"))
    };
    let (now, before) = (csv(now), csv(before));
    let side = |table| Side {
        table,
        x: Some(0),
        y: 1,
    };
    let both = versus::table(side(&now), side(&before), "b.csv").unwrap();
    let spec = LineSpec {
        x: 0,
        ys: vec![1],
        by: Some(2),
        auto_ys: false,
    };
    let options = Options {
        versus: true,
        ..Options::default()
    };
    render(&both, &spec, &options).unwrap()
}

/// Whether the series' stroke crosses the cell of the point.
fn reads_back(frame: &Frame, series: usize, x: f64, y: f64) -> bool {
    let plot = &frame.meta.plots[0];
    let column = plot.x + ((plot.x_scale.pos(x) / 2.0) as usize).min(plot.w - 1);
    let rows = plot.y_scale.rows();
    // The row whose centre is nearest, a tick's position being its row's.
    let above = (plot.y_scale.pos(y) - 12.0) / 8.0 - 1e-9;
    let row = (above.ceil().max(0.0) as usize).min(rows - 1);
    let cell = frame.canvas.get(column, plot.y - 1 + row);
    cell.role == Role::Mark && cell.series == Some(series)
}

#[test]
fn overlapping_files_share_the_x_axis() {
    let now = [(10.0, 100.0), (20.0, 120.0), (40.0, 110.0)];
    let before = [(0.0, 10.0), (15.0, 30.0), (30.0, 20.0)];
    let frame = lines_of(&now, &before);
    let plot = &frame.meta.plots[0];
    assert_eq!((plot.x_scale.min, plot.x_scale.max), (0.0, 40.0));
    for (series, points) in [now, before].iter().enumerate() {
        for &(x, y) in points {
            assert!(reads_back(&frame, series, x, y), "{x},{y}\n{}", frame.to_plain());
        }
    }
    let plain = frame.to_plain();
    assert!(!plain.contains("row number"), "{plain}");
    assert!(plain.contains("now 110") && plain.contains("before 20"), "{plain}");
}

#[test]
fn files_apart_are_drawn_by_row_number() {
    let now = [(100.0, 100.0), (101.0, 120.0), (102.0, 110.0)];
    let before = [(0.0, 10.0), (1.0, 30.0), (2.0, 20.0), (3.0, 25.0)];
    let frame = lines_of(&now, &before);
    let plot = &frame.meta.plots[0];
    assert_eq!((plot.x_scale.min, plot.x_scale.max), (1.0, 4.0));
    for (series, points) in [&now[..], &before[..]].iter().enumerate() {
        for (i, &(_, y)) in points.iter().enumerate() {
            let x = (i + 1) as f64;
            assert!(reads_back(&frame, series, x, y), "{x},{y}\n{}", frame.to_plain());
        }
    }
    let plain = frame.to_plain();
    let last = frame.meta.notes.last().map(String::as_str);
    assert_eq!(
        last,
        Some("x ranges do not overlap: both drawn by row number"),
        "{plain}"
    );
}

#[test]
fn the_sentence_is_that_of_versus() {
    let now = file("s-now.csv", "v\n3\n5\n7\n");
    let before = file("s-before.csv", "v\n2\n4\n3\n");
    let points = |values: [f64; 3]| [(1.0, values[0]), (2.0, values[1]), (3.0, values[2])];
    let (a, b) = (points([3.0, 5.0, 7.0]), points([2.0, 4.0, 3.0]));
    let value = |v: f64| trend::num::format_value(v);
    let fmt = Fmt {
        value: &value,
        x: &value,
        year: false,
    };
    let sentence = summary::versus(
        &SeriesFacts {
            name: "now",
            points: &a,
        },
        &SeriesFacts {
            name: "before",
            points: &b,
        },
        &fmt,
    );
    let out = ok(&["line", &now, "--vs", &before], "");
    assert_eq!(out.lines().next(), Some("v"), "{out}");
    assert_eq!(out.lines().nth(2), Some(sentence.as_str()), "{out}");
    let said = out.replace('\n', " ");
    assert!(said.contains("no x column: drawn by row number"), "{out}");
    let out = ok(&["line", &now, "--vs", &before, "--title", "T"], "");
    assert!(out.starts_with("T\n"), "{out}");
}

#[test]
fn bars_of_two_files_share_rows() {
    let now = table("name,v\na,40\nb,10\nc,20\n");
    let before = table("name,v\nb,20\na,30\nd,5\ne,8\n");
    let spec = BarSpec {
        name: 0,
        value: Some(1),
        sort: false,
    };
    let side = |table, file| VersusSide {
        table,
        spec: &spec,
        file,
    };
    let (frame, meta) = render_versus(
        side(&now, "now.csv"),
        side(&before, "old.csv"),
        &Options::default(),
    )
    .unwrap();
    let plain = frame.to_plain();
    let got: Vec<(&str, [Option<f64>; 2])> =
        meta.rows.iter().map(|r| (r.name.as_str(), r.values)).collect();
    // Before, then now; the largest rise first and names of one file last.
    assert_eq!(
        got,
        [
            ("a", [Some(30.0), Some(40.0)]),
            ("b", [Some(20.0), Some(10.0)]),
            ("d", [Some(5.0), None]),
            ("e", [Some(8.0), None]),
            ("c", [None, Some(20.0)]),
        ],
        "{plain}"
    );
    assert!(plain.contains("1 of 2 rose"), "{plain}");
    assert!(plain.contains("1 only in now.csv, 2 only in old.csv"), "{plain}");
    assert!(plain.contains("○ before  ● now"), "{plain}");
}

#[test]
fn bar_height_holds() {
    let rows: String = (0..30).map(|i| format!("n{i},{i}\n")).collect();
    let now = file("h-now.csv", &format!("name,v\n{rows}"));
    let before = file("h-before.csv", &format!("name,v\n{rows}"));
    for height in 10..30 {
        let h = height.to_string();
        let out = ok(&["bar", &now, "--vs", &before, "--height", &h], "");
        assert!(out.lines().count() <= height, "{height}\n{out}");
        assert!(out.contains("nothing changed"), "{out}");
    }
}

#[test]
fn errors() {
    let now = file("e-now.csv", "name,v,w\na,1,2\n");
    let fails = |args: &[&str], part: &str| {
        let (code, out, err) = trend(args, "name,v\na,1\n");
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        assert!(err.contains(part), "{args:?}: {err}");
    };
    for kind in ["hist", "scatter", "heat", "spark"] {
        fails(&[kind, &now, "--vs", &now], "line and bar charts only");
    }
    fails(&["line", &now, "--vs", "-"], "needs a file");
    fails(&["line", &now, "--vs", &now, "-y", "v,w"], "one y column");
    let missing = format!("{now}.no");
    assert_eq!(
        trend(&["line", &now, "--vs", &missing], "").2,
        trend(&["line", &missing], "").2
    );
    let dollars = file("e-usd.csv", "name,v\na,$1\n");
    let percent = file("e-pct.csv", "name,v\na,1%\n");
    fails(&["bar", &dollars, "--vs", &percent], "write both files in one unit");
}

/// The names and percents of the change column, in the order of the rows.
fn percents(out: &str) -> Vec<(String, f64)> {
    out.lines()
        .filter(|l| l.contains('●') && !l.contains("● now"))
        .map(|l| {
            let name = l.split_whitespace().next().unwrap().to_string();
            let change = l.split_whitespace().next_back().unwrap();
            let number = change.trim_end_matches('%').replace('−', "-").replace(',', "");
            (name, number.parse().unwrap_or_else(|_| panic!("{change:?} in {out}")))
        })
        .collect()
}

#[test]
fn a_change_column_in_percent_orders_the_rows() {
    let names = [
        "parse_small", "parse_large", "hash_1mb", "sort_100k", "json_encode", "json_decode",
        "regex_match", "gzip_10mb", "alloc_churn",
    ];
    let csv = |values: &[f64]| {
        let rows: String = names.iter().zip(values).map(|(n, v)| format!("{n},{v}\n")).collect();
        format!("bench,ms\n{rows}")
    };
    let now = file("o-now.csv", &csv(&[12.2, 34.2, 183.7, 324.9, 67.1, 226.6, 569.4, 122.4, 272.6]));
    let before = file("o-old.csv", &csv(&[14.4, 37.4, 275.2, 383.5, 67.2, 240.2, 360.4, 169.4, 338.4]));
    let out = ok(&["bar", &now, "--vs", &before, "-x", "bench", "-y", "ms", "-w", "76"], "");
    let order: Vec<String> = percents(&out).into_iter().map(|p| p.0).collect();
    assert_eq!(
        order,
        [
            "regex_match", "json_encode", "json_decode", "parse_large", "parse_small",
            "sort_100k", "alloc_churn", "gzip_10mb", "hash_1mb",
        ],
        "{out}"
    );
    assert!(out.contains("largest rise first"), "{out}");
    assert!(out.replace('\n', " ").contains("1 of 9 rose"), "{out}");

    // Sizes far apart, so that the order by difference is not that by percent.
    let mut seed = 5u64;
    let mut next = move |m: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % m
    };
    for case in 0..60 {
        let mut sides = [String::from("name,v\n"), String::from("name,v\n")];
        // Names with no order of their own.
        let names = ["ox", "ant", "yak", "bee", "elk", "cat", "owl", "hen"];
        for name in &names[..2 + next(7) as usize] {
            let size = 10u64.pow(next(4) as u32);
            for side in &mut sides {
                side.push_str(&format!("{name},{}\n", size * (10 + next(90))));
            }
        }
        // Its own files: another run of the tests may be writing at once.
        let own = std::process::id();
        let now = file(&format!("p-now-{own}.csv"), &sides[0]);
        let before = file(&format!("p-old-{own}.csv"), &sides[1]);
        let out = ok(&["bar", &now, "--vs", &before, "-w", "90"], "");
        let got = percents(&out);
        // Where nothing rose the falls lead, the largest first.
        let fell = got.iter().all(|g| g.1 <= 0.0) && out.contains("largest fall first");
        let ordered = |w: &[(String, f64)]| if fell { w[0].1 <= w[1].1 } else { w[0].1 >= w[1].1 };
        assert!(got.windows(2).all(ordered), "case {case}\n{out}");
    }
}
