//! `--mark`: labels above a line chart and their leaders.

mod readback;

use readback::{noisy, range, Rng};
use trend::canvas::{Cell, Resolution, Role};
use trend::chart::{Options, Style};
use trend::cli::{run, Input, Output};
use trend::frame::{Frame, Surface};
use trend::num::format_value;
use trend::theme::Tone;

fn marked(marks: &[&str], options: &Options) -> Options {
    Options {
        annotations: marks.iter().map(|s| s.to_string()).collect(),
        ..options.clone()
    }
}

/// `x,v` with whole x from 0, and the values.
fn series(rng: &mut Rng) -> (String, Vec<f64>) {
    let n = rng.between(2, 120);
    let values: Vec<f64> = (0..n)
        .map(|_| (rng.below(2001) as f64 - 1000.0) / 8.0)
        .collect();
    let rows: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| format!("{i},{v}\n"))
        .collect();
    (format!("x,v\n{rows}"), values)
}

fn options(rng: &mut Rng) -> Options {
    Options {
        width: rng.between(40, 140),
        surface: if rng.chance(0.5) {
            Surface::Colour
        } else {
            Surface::Plain
        },
        marks: if rng.chance(0.3) {
            Resolution::Braille
        } else {
            Resolution::Quadrant
        },
        summary: false,
        ..Options::default()
    }
}

fn is_leader(cell: &Cell) -> bool {
    // Quiet on the panel, faint where it is long, bright on a fill.
    let quiet = Role::Paint { fg: Tone::Text, bg: Tone::Panel };
    let faint = matches!(cell.role, Role::Paint { fg: Tone::Rule, .. });
    matches!(cell.role, Role::MarkLine | Role::Paint { fg: Tone::Mark, .. })
        || (cell.ch == '│' && (cell.role == quiet || faint))
}

fn leaders(frame: &Frame) -> Vec<(usize, usize)> {
    let canvas = &frame.canvas;
    (0..canvas.height)
        .flat_map(|y| (0..canvas.width).map(move |x| (x, y)))
        .filter(|&(x, y)| is_leader(canvas.get(x, y)))
        .collect()
}

#[test]
fn the_leader_is_in_the_column_of_the_scale() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let (csv, values) = series(&mut rng);
        let at = rng.unit() * (values.len() - 1) as f64;
        let options = options(&mut rng);
        let frame = readback::draw(&csv, &marked(&[&at.to_string()], &options));
        let plot = &frame.meta.plots[0];
        let cell = (plot.x_scale.pos(at) / 2.0) as usize;
        let column = plot.x + cell.min(plot.w - 1);
        assert_eq!(frame.meta.marks[0].column, column, "seed {seed}");
        let drawn = leaders(&frame);
        assert!(
            drawn.iter().all(|&(x, _)| x == column),
            "seed {seed}\n{}",
            frame.to_plain()
        );
        assert!(!drawn.is_empty(), "seed {seed}\n{}", frame.to_plain());
        let glyph = match options.surface {
            Surface::Plain => '┊',
            Surface::Colour => '│',
        };
        for (x, y) in drawn {
            assert_eq!(frame.canvas.get(x, y).ch, glyph);
        }
    }
}

/// Nothing a leader may replace.
fn holds_something(cell: &Cell) -> bool {
    match cell.role {
        Role::Rule | Role::ZeroRule => false,
        Role::Paint { fg, bg } => ![fg, bg].iter().all(|t| {
            matches!(t, Tone::Panel | Tone::Rule | Tone::ZeroRule)
        }),
        _ => cell.ch != ' ' || cell.continuation,
    }
}

#[test]
fn leaders_never_change_a_data_cell() {
    let mut moved_lines = 0;
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let (csv, values) = series(&mut rng);
        let options = options(&mut rng);
        let marks: Vec<String> = (0..rng.between(1, 6))
            .map(|_| rng.below(values.len()).to_string())
            .collect();
        let marks: Vec<&str> = marks.iter().map(String::as_str).collect();
        let before = readback::draw(&csv, &options);
        let after = readback::draw(&csv, &marked(&marks, &options));
        let (a, b) = (&before.meta.plots[0], &after.meta.plots[0]);
        // A noisy series is drawn by its means, but for the highest, lowest and
        // last value where a mark names it: naming one moves the line there.
        // Only its column and the ones beside it may change.
        let first_of = |pick: fn(f64, f64) -> f64| {
            let v = values.iter().copied().reduce(pick).unwrap();
            values.iter().position(|&w| w == v).unwrap()
        };
        let pinned: Vec<usize> = [first_of(f64::max), first_of(f64::min), values.len() - 1]
            .into_iter()
            .filter(|i| noisy(&values, range(&values)) && marks.contains(&i.to_string().as_str()))
            .map(|i| a.x + ((a.x_scale.pos(i as f64) / 2.0) as usize).min(a.w - 1))
            .collect();
        moved_lines += usize::from(!pinned.is_empty());
        let shift = b.y - a.y;
        assert!((1..=3).contains(&shift), "seed {seed}: {shift}");
        // The top rule's row, inside the card or not.
        let top = a.y - 1;
        for y in 0..before.canvas.height {
            let moved = if y < top { y } else { y + shift };
            for x in 0..before.canvas.width {
                let (was, is) = (before.canvas.get(x, y), after.canvas.get(x, moved));
                // And the notes under the axis, which say what is pinned.
                let repinned = pinned.iter().any(|&c| c.abs_diff(x) <= 1)
                    && (a.y - 1..a.y + a.h).contains(&y)
                    // A mark whose label has no room is told under the axis.
                    || y > a.axis_row;
                if repinned {
                    continue;
                } else if holds_something(was) {
                    assert_eq!(was, is, "seed {seed} at {x},{y}\n{}", after.to_plain());
                } else if was != is {
                    assert!(is_leader(is), "seed {seed} at {x},{y}");
                    // It keeps the paint behind it.
                    if let (Role::Paint { bg, .. }, Role::Paint { bg: kept, .. }) =
                        (was.role, is.role)
                    {
                        assert_eq!(bg, kept, "seed {seed} at {x},{y}");
                    }
                }
            }
        }
    }
    // Most charts have nothing that a mark may move.
    assert!(moved_lines < 60, "{moved_lines}");
}

#[test]
fn named_points_carry_the_statistic() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let (csv, values) = series(&mut rng);
        let options = options(&mut rng);
        let frame = readback::draw(&csv, &marked(&["max", "min", "last", "jump"], &options));

        let (mut max, mut min) = (0, 0);
        for (i, &v) in values.iter().enumerate() {
            if v > values[max] {
                max = i;
            }
            if v < values[min] {
                min = i;
            }
        }
        let mut jump = 1;
        for i in 2..values.len() {
            if (values[i] - values[i - 1]).abs() > (values[jump] - values[jump - 1]).abs() {
                jump = i;
            }
        }
        let d = values[jump] - values[jump - 1];
        let sign = if d >= 0.0 { "+" } else { "" };
        let last = values.len() - 1;
        // A value several points hold says how many.
        let end = |what: &str, at: usize| {
            let v = format_value(values[at]);
            match values.iter().filter(|&&x| x == values[at]).count() {
                1 => format!("{what} {v}"),
                k => format!("{what} {v} ({k} times)"),
            }
        };
        let expected = [
            (max, end("max", max)),
            (min, end("min", min)),
            (last, format!("last {}", format_value(values[last]))),
            (jump, format!("largest change {sign}{}", format_value(d))),
        ];
        let got: Vec<(usize, String)> = frame
            .meta
            .marks
            .iter()
            .map(|m| (m.x.parse().unwrap(), m.label.clone()))
            .collect();
        // A peak and a low say where; four marks on a narrow chart may leave no
        // room for that, and then they do not.
        assert_eq!(got.len(), expected.len(), "seed {seed}");
        let mut expected = expected;
        for (want, got) in expected.iter_mut().zip(&got).take(2) {
            let first = if want.1.ends_with("times)") { "first at " } else { "" };
            let dated = format!("{}, {first}{}", want.1, want.0);
            if got.1 == dated {
                want.1 = dated;
            }
        }
        assert_eq!(got, expected, "seed {seed}");
        // With room for every label, both are dated.
        if options.width >= 120 && [max, min, jump, last].windows(2).all(|w| w[0].abs_diff(w[1]) > values.len() / 3) {
            assert!(got[0].1.ends_with(&format!(", {max}")), "seed {seed}: {got:?}");
        }
        let plain = frame.to_plain();
        // Above the plot, or else in the note under it, which wraps.
        let joined = plain.lines().collect::<Vec<_>>().join(" ");
        for (at, label) in &expected {
            let noted = joined.contains(&format!("{label} at {at}"));
            assert!(plain.contains(label.as_str()) || noted, "seed {seed}: {label}\n{plain}");
        }
    }
}

const TEN: &str = "x,v\n0,1\n1,2\n2,3\n3,4\n4,5\n5,6\n6,7\n7,8\n8,9\n9,10\n";

#[test]
fn an_asked_peak_and_low_say_when() {
    let labels = |csv: &str, options: &Options| {
        let frame = readback::draw(csv, options);
        let plain = frame.to_plain();
        for mark in &frame.meta.marks {
            assert!(plain.contains(&mark.label), "{}: {plain}", mark.label);
        }
        frame.meta.marks.iter().map(|m| m.label.clone()).collect::<Vec<_>>()
    };
    let o = Options { width: 100, summary: false, ..Options::default() };
    let one = "day,v\n2022-11-15,3\n2022-11-16,1\n2022-11-17,7\n2022-11-18,4\n";
    assert_eq!(
        labels(one, &marked(&["max", "min", "last"], &o)),
        ["max 7, Nov 17", "min 1, Nov 16", "last 4"]
    );
    // A label of the caller's own is theirs.
    assert_eq!(labels(one, &marked(&["max=peak day"], &o)), ["peak day"]);
    // Several series: the one that holds it leads, as before.
    let two = "t,p50,p99\n2026-12-20T14:00,1,10\n2026-12-20T14:05,2,90\n2026-12-20T14:10,5,20\n";
    let ms = Options { unit: Some("ms".into()), ..o.clone() };
    assert_eq!(
        labels(two, &marked(&["max", "min"], &ms)),
        ["p99 max 90 ms, 14:05", "p50 min 1 ms, 14:00"]
    );
    // Too narrow for the whole label: today's, not a cut one.
    let name = "latency_of_the_public_api_v2";
    let long = format!("day,{name},b\n2022-11-15,3,1\n2022-11-16,90,2\n2022-11-17,7,3\n");
    let narrow = Options { width: 40, ..o };
    assert_eq!(labels(&long, &marked(&["max"], &narrow)), [format!("{} max 90", name.replace('_', " "))]);
}

#[test]
fn colliding_labels_go_down_a_row_then_to_a_note() {
    let o = Options {
        width: 60,
        summary: false,
        ..Options::default()
    };
    let marks = ["5=alpha", "5=beta", "5=gamma", "5=delta"];
    let plain = readback::draw(TEN, &marked(&marks, &o)).to_plain();
    let lines: Vec<&str> = plain.lines().collect();
    let column = lines[3].find("alpha").unwrap();
    assert_eq!(lines[4].find("beta"), Some(column), "{plain}");
    assert_eq!(lines[5].find("gamma"), Some(column), "{plain}");
    assert_eq!(plain.matches("delta").count(), 1, "{plain}");
    assert!(plain.ends_with("delta at 5\n"), "{plain}");
    // Apart, they share a row; a label at the edge ends there.
    let plain = readback::draw(TEN, &marked(&["0=a", "9=a long label"], &o)).to_plain();
    let row = plain.lines().nth(3).unwrap();
    assert!(row.contains("a ") && row.ends_with("a long label"), "{plain}");
    assert_eq!(row.chars().count(), 60, "{plain}");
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
fn fails(args: &[&str], stdin: &str, part: &str) {
    let (code, out, err) = trend(args, stdin);
    assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
    assert!(err.contains(part), "{args:?}: {err}");
}

#[test]
fn errors() {
    let line = |mark: &'static str| ["line", "--mark", mark];
    fails(&line("10"), TEN, "--mark 10 is outside the x range: x 0 – 9");
    fails(&line("-1=a"), TEN, "outside the x range");
    fails(&line("soon"), TEN, "--mark soon is not an x value");
    let dates = "date,v\n2026-11-01,1\n2026-11-03,2\n";
    fails(&line("2026-11-04"), dates, "outside the x range: 2026-11-01 to 2026-11-03");
    fails(&["bar", "--mark", "max"], "n,v\na,1\n", "line charts only");
    fails(&["line", "--facet", "v", "--mark", "max"], TEN, "line charts only");
    let mut many = vec!["line"];
    many.extend(["--mark", "max"].repeat(7));
    fails(&many, TEN, "at most 6");
}

#[test]
fn times_are_read_in_any_form_and_written_as_the_axis_does() {
    let csv = "date,v\n2026-11-01,110\n2026-11-02,140\n2026-11-03,95\n";
    for mark in ["2026-11-02", "Nov 2, 2026", "2 Nov 2026"] {
        let (code, out, err) = trend(&["line", "--mark", mark], csv);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("\nNov 2, 2026") || out.contains(" Nov 2, 2026"), "{out}");
    }
    // A slash date is taken when only one order reads it.
    let late = "date,v\n2026-11-12,1\n2026-11-13,2\n2026-11-14,3\n";
    for mark in ["11/13/2026", "13/11/2026"] {
        let (code, out, err) = trend(&["line", "--mark", mark], late);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains(" Nov 13, 2026"), "{out}");
    }
    for mark in ["11/02/2026", "01/02/2026=x", "01/02/2026 10:00"] {
        fails(&["line", "--mark", mark], csv, "write the date as 2026-01-02");
    }
    let (code, out, _) = trend(&["line", "--mark", "2026-11-02=deploy"], csv);
    assert_eq!(code, 0);
    assert!(out.split_whitespace().collect::<Vec<_>>().join(" ").contains("(deploy) and 117.5 from then on"), "{out}");
    let (_, out, _) = trend(&["line", "--mark", "jump", "--format", "runs"], csv);
    assert!(out.contains("\"marks\":[{\"x\":\"Nov 3, 2026\",\"column\":"), "{out}");
    assert!(out.contains("\"label\":\"largest change -45\""), "{out}");
}

#[test]
fn marks_count_against_the_height() {
    let csv: String = (0..50).map(|i| format!("{i},{}\n", i % 7)).collect();
    let csv = format!("x,v\n{csv}");
    for height in 12..30 {
        let h = height.to_string();
        let args = [
            "line", "--height", &h, "--mark", "20=one", "--mark", "20=two", "--mark", "20=three",
        ];
        let (code, out, err) = trend(&args, &csv);
        assert_eq!(code, 0, "{err}");
        assert!(out.lines().count() <= height, "{height}\n{out}");
    }
}

#[test]
fn over_an_area_the_leader_stops_above_the_top_edge() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let (csv, values) = series(&mut rng);
        let at = rng.unit() * (values.len() - 1) as f64;
        let options = Options {
            surface: Surface::Colour,
            marks: Resolution::Quadrant,
            style: Style::Area,
            ..options(&mut rng)
        };
        let frame = readback::draw(&csv, &marked(&[&at.to_string()], &options));
        let plot = &frame.meta.plots[0];
        let column = frame.meta.marks[0].column;
        let edge = (0..frame.canvas.height).find(|&y| {
            matches!(
                frame.canvas.get(column, y).role,
                Role::Paint {
                    fg: Tone::Area,
                    ..
                }
            )
        });
        let Some(edge) = edge else {
            continue;
        };
        assert!(edge >= plot.y - 1);
        assert!(
            leaders(&frame).iter().all(|&(_, y)| y < edge),
            "seed {seed}\n{}",
            frame.to_plain()
        );
    }
}

#[test]
fn a_maximum_hidden_by_the_last_value_is_marked_in_the_last_column() {
    let mut csv = String::from("x,v\n");
    for i in 0..500 {
        let v = match i {
            498 => 900,
            _ => i % 7,
        };
        csv.push_str(&format!("{i},{v}\n"));
    }
    for surface in [Surface::Plain, Surface::Colour] {
        let options = Options {
            surface,
            ..Options::default()
        };
        let frame = readback::draw(&csv, &marked(&["max"], &options));
        let plot = &frame.meta.plots[0];
        let mark = &frame.meta.marks[0];
        assert_eq!(mark.column, plot.x + plot.w - 1);
        assert_eq!(mark.label, "max 900, 498");
    }
}

/// The turns of a path are marked, and the sentence says when each was.
#[test]
fn the_turns_of_a_path_are_marked() {
    // Down to the low at `low`, up to the high at `high`, a little back.
    let curve = |low: usize, high: usize| {
        let mut csv = String::from("x,v\n");
        for x in 0..101 {
            let v = if x <= low {
                20 + (low - x)
            } else if x <= high {
                20 + (x - low)
            } else {
                20 + (high - low) - (x - high)
            };
            csv.push_str(&format!("{x},{v}\n"));
        }
        csv
    };
    let drawn = |csv: &str| {
        let table = trend::data::load::parse_str(csv, "t.csv").unwrap();
        let spec = trend::chart::line::LineSpec {
            x: 0,
            ys: vec![1],
            by: None,
            auto_ys: false,
        };
        let options = trend::chart::Options::default();
        let frame = trend::chart::line::render(&table, &spec, &options).unwrap();
        let marks: Vec<String> = frame.meta.marks.iter().map(|m| m.label.clone()).collect();
        (marks, frame.to_plain())
    };
    // Each turn of the path is marked with its value, at a side too: the
    // sentence says when.
    let (marks, plain) = drawn(&curve(20, 80));
    assert_eq!(marks, ["20", "80"], "{plain}");
    assert!(plain.contains("to 20 at 20, rose to 80 at 80 and ended at"), "{plain}");
}

/// A wave with one deep low and high room under it, on an axis from zero.
fn dip_of(low: f64) -> Vec<f64> {
    let mut values: Vec<f64> = (0..60).map(|i| 100.0 + f64::from(i % 7) * 3.0).collect();
    values[30] = low;
    values
}

fn csv_of_values(values: &[f64]) -> String {
    let rows: String = values.iter().enumerate().map(|(i, v)| format!("{i},{v}\n")).collect();
    format!("x,v\n{rows}")
}

#[test]
fn no_leader_runs_below_its_point_and_a_low_with_room_is_told_under_it() {
    // In colour the series is filled beneath, and the label stays above.
    {
        for width in [64, 100] {
            let options = Options { width, summary: false, ..Options::default() };
            let frame = readback::draw(&csv_of_values(&dip_of(40.0)), &marked(&["min"], &options));
            let plot = &frame.meta.plots[0];
            let column = frame.meta.marks[0].column;
            let drawn = leaders(&frame);
            // Under the point: one cell of leader, the series above it and
            // the label below.
            assert!(drawn.len() == 1 && drawn[0].0 == column, "{}", frame.to_plain());
            let ink = drawn[0].1 - 1;
            assert!(ink > plot.y && !" ·─".contains(frame.canvas.get(column, ink).ch), "{}", frame.to_plain());
            let text = frame.to_plain();
            let row = text.lines().nth(ink + 2).unwrap_or_default();
            assert!(row.contains("min 40"), "{text}");
        }
    }
}

#[test]
fn a_long_leader_is_as_faint_as_the_grid() {
    // A low on the floor of the plot: no room under it.
    let options = Options { width: 100, surface: Surface::Colour, summary: false, ..Options::default() };
    let mut values = dip_of(0.0);
    values[5] = 1.0;
    let frame = readback::draw(&csv_of_values(&values), &marked(&["min"], &options));
    let drawn = leaders(&frame);
    assert!(drawn.len() * 3 > frame.meta.plots[0].h, "{}", frame.to_plain());
    for (x, y) in drawn {
        let role = frame.canvas.get(x, y).role;
        assert!(matches!(role, Role::Paint { fg: Tone::Rule, .. }), "{role:?}");
    }
}
