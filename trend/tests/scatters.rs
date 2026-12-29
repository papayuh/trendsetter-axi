//! Scatter plots, read back from the drawn text.

mod blocks;

use std::collections::HashSet;

use blocks::*;
use trend::canvas::{Resolution, Role};
use trend::chart::scatter::{render, ScatterMeta, ScatterSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::{Theme, Tone};

const CASES: u64 = 340;

type Point = (Option<f64>, Option<f64>, usize);

fn csv_of(points: &[Point]) -> String {
    let mut csv = String::from("a,b,g\n");
    for &(x, y, g) in points {
        let text = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
        // Names without an order of their own.
        let name = ["oak", "ash", "elm", "fir", "yew", "bay"].get(g).map_or(format!("tree {}", (b'a' + g as u8) as char), |n| n.to_string());
        csv.push_str(&format!("{},{},{name}\n", text(x), text(y)));
    }
    csv
}

fn draw(points: &[Point], by: bool, options: &Options) -> (Frame, ScatterMeta) {
    let table = parse_str(&csv_of(points), "test.csv").expect("test data parses");
    let spec = ScatterSpec {
        x: 0,
        y: 1,
        by: by.then_some(2),
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}"))
}

/// The pixels within half a pixel of a position along one axis.
fn near(pos: f64, pixels: usize) -> impl Iterator<Item = usize> {
    let base = pos.floor() as i64;
    (base - 1..=base + 1)
        .filter(move |&i| {
            i >= 0 && (i as usize) < pixels && (i as f64 + 0.5 - pos).abs() <= 0.5 + 1e-6
        })
        .map(|i| i as usize)
}

/// Check everything the text says against the data.
fn check(points: &[Point], frame: &Frame, meta: &ScatterMeta, options: &Options, context: &str) {
    let plain = frame.to_plain();
    let context = format!("{context}\n{plain}");
    check_lines(&plain, options.width, &context);
    let lines = grid(&plain);
    let fine = options.marks == Resolution::Braille;
    // Places a mark can go: braille dots, or else whole cells, which hold two
    // half rows of the scale each.
    let (across, down, per_row) = if fine { (2, 4, 4) } else { (1, 1, 2) };
    // A tall plot draws a lone point as a braille dot, in the row it falls in.
    let dotted = !fine && meta.h >= 16;

    let mut lit = HashSet::new();
    for cy in 0..meta.h {
        for cx in 0..meta.w {
            let glyph = at(&lines, meta.x + cx, meta.y + cy);
            if fine {
                for (dx, dy) in cell_pixels(glyph) {
                    lit.insert((cx * 2 + dx, cy * down + dy));
                }
            } else if dotted && ('\u{2801}'..='\u{28ff}').contains(&glyph) {
                lit.insert((cx, cy));
                assert_eq!(meta.counts[cy * meta.w + cx], 1, "{context}");
            } else if !meta.groups.is_empty() && "ox+*#@%&=$^~:?".contains(glyph) {
                lit.insert((cx, cy));
            } else if "·•●".contains(glyph) {
                lit.insert((cx, cy));
                let count = meta.counts[cy * meta.w + cx];
                let want = match count {
                    // A labelled point keeps the heavier dot.
                    1 if dotted => '•',
                    1 => '·',
                    2 | 3 => '•',
                    _ => '●',
                };
                assert_eq!(glyph, want, "{count} points at {cx},{cy}: {context}");
            }
        }
    }
    let total: u32 = meta.counts.iter().sum();
    assert_eq!(total as usize, meta.points, "{context}");
    // Every mark holds a point, and every point's place a mark.
    assert_eq!(meta.counts.len(), meta.w * meta.h * across * down, "{context}");
    for (i, &count) in meta.counts.iter().enumerate() {
        let place = (i % (meta.w * across), i / (meta.w * across));
        assert_eq!(lit.contains(&place), count > 0, "{place:?}: {context}");
    }

    let (xs, ys) = (&meta.x_scale, &meta.y_scale);
    let (wide, high) = (meta.w * 2, meta.h * per_row);
    let mut allowed = HashSet::new();
    let mut present = 0;
    for &(x, y, _) in points {
        let (Some(x), Some(y)) = (x, y) else {
            continue;
        };
        present += 1;
        let on = |v: f64, log: bool, lo: f64, hi: f64| {
            let v = if log { v.log10() } else { v };
            v >= lo - 1e-9 && v <= hi + 1e-9
        };
        assert!(on(x, meta.x_log, xs.lo, xs.hi), "x {x} off the plot: {context}");
        assert!(on(y, ys.log, ys.lo, ys.hi), "y {y} off the plot: {context}");
        // On a log axis a point is placed by the log of its value.
        let x = if meta.x_log { x.log10() } else { x };
        let y = if ys.log { y.log10() } else { y };
        let px = (x - xs.lo) / (xs.hi - xs.lo) * wide as f64;
        // The grid's first row is the top rule's.
        let py = (ys.hi - y) / (ys.hi - ys.lo) * (high - per_row) as f64 + per_row as f64;
        // A mark in a cell is in the row whose tick is nearest: half a row up.
        let py = if fine { py } else { py - per_row as f64 / 2.0 };
        let mut found = false;
        for i in near(px, wide) {
            for j in near(py, high) {
                let place = if fine { (i, j) } else { (i / 2, j / per_row) };
                allowed.insert(place);
                found |= lit.contains(&place);
            }
        }
        assert!(found, "point ({x}, {y}) not drawn: {context}");
    }
    assert_eq!(present, meta.points, "{context}");
    let invented: Vec<_> = lit.difference(&allowed).collect();
    assert!(invented.is_empty(), "no point at {invented:?}: {context}");
    assert_eq!(lit.len(), meta.marks, "{context}");

    // X ticks sit on the left edge of their cell.
    let axis = &lines[meta.axis_row];
    let marks: Vec<usize> = (0..axis.len()).filter(|&i| axis[i] == '▏').collect();
    assert!(!marks.is_empty(), "no x labels: {context}");
    for (k, &mark) in marks.iter().enumerate() {
        let next = marks.get(k + 1).copied().unwrap_or(axis.len());
        let label = text(axis, mark + 1, next);
        let label = label.trim_end();
        let value = parse_label(label).unwrap_or_else(|| panic!("label {label:?}: {context}"));
        let edge = xs.lo + (mark - meta.x) as f64 / meta.w as f64 * (xs.hi - xs.lo);
        // A log tick is on the cell edge nearest to its value.
        let (value, within) = match meta.x_log {
            true => (value.log10(), 0.5 * (xs.hi - xs.lo) / meta.w as f64 + 1e-9),
            false => (value, 1e-9 * (xs.hi - xs.lo)),
        };
        assert!(
            (value - edge).abs() <= within,
            "x label {label} on {edge}: {context}"
        );
    }

    // Y ticks name the value at the bottom edge of their row.
    let top = meta.y;
    let mut seen = 0;
    for row in 0..meta.h {
        let label = text(&lines[top + row], 0, meta.x);
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        seen += 1;
        let value = parse_label(label).unwrap_or_else(|| panic!("tick {label:?}: {context}"));
        // Mantissas of a shared power, which the subtitle states.
        let value = value * ys.power.map_or(1.0, |p| 10f64.powi(p));
        if ys.power.is_some() {
            assert!(plain.contains("×10"), "{context}");
        }
        let edge = ys.hi - row as f64 / (meta.h - 1) as f64 * (ys.hi - ys.lo);
        let (value, within) = match ys.log {
            true => (value.log10(), 0.5 * (ys.hi - ys.lo) / (meta.h - 1) as f64 + 1e-9),
            false => (value, 1e-9 * (ys.hi - ys.lo)),
        };
        assert!(
            (value - edge).abs() <= within,
            "y label {label} on {edge}: {context}"
        );
    }
    assert!(seen >= 2, "{context}");
}

fn normal(rng: &mut Rng) -> f64 {
    let r = (-2.0 * (1.0 - rng.unit()).ln()).sqrt();
    r * (std::f64::consts::TAU * rng.unit()).cos()
}

/// One coordinate's distribution.
fn axis(rng: &mut Rng) -> impl FnMut(&mut Rng) -> f64 {
    let magnitude = 10f64.powi(rng.below(16) as i32 - 6);
    let shape = rng.below(7);
    move |r| match shape {
        0 => magnitude * normal(r),
        1 => magnitude * r.unit(),
        2 => magnitude,
        3 => -magnitude * (1.0 + r.unit()),
        4 => magnitude * r.below(7) as f64,
        // A long tail, which takes a log axis by itself.
        6 => magnitude * (2.5 * normal(r)).exp(),
        _ => magnitude * (1000.0 + r.unit()),
    }
}

#[test]
fn random_scatters_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let width = rng.between(40, 200);
        let n = match rng.below(8) {
            0 => rng.between(1, 4),
            1..=3 => rng.between(1, 100),
            4..=6 => rng.between(1, 800),
            _ => rng.between(1, 5000),
        };
        let mut make_x = axis(&mut rng);
        let mut make_y = axis(&mut rng);
        let null_rate = if rng.chance(0.3) { 0.1 } else { 0.0 };
        let groups = if rng.chance(0.4) {
            rng.between(1, 9)
        } else {
            1
        };
        let keep = rng.below(n);
        let points: Vec<Point> = (0..n)
            .map(|i| {
                let drop = i != keep && rng.chance(null_rate);
                let x = make_x(&mut rng);
                let y = make_y(&mut rng);
                let x_missing = drop && rng.chance(0.5);
                (
                    (!x_missing).then_some(x),
                    (!drop || x_missing).then_some(y),
                    rng.below(groups),
                )
            })
            .collect();
        let marks = if rng.chance(0.5) {
            Resolution::Braille
        } else {
            Resolution::Quadrant
        };
        let options = Options {
            width,
            height: rng.chance(0.3).then(|| rng.between(8, 50)),
            marks,
            ..Options::default()
        };
        let by = groups > 1;
        let (frame, meta) = draw(&points, by, &options);
        let context = format!(
            "seed={seed} width={width} n={n} marks={marks:?} height={:?}",
            options.height
        );
        check(&points, &frame, &meta, &options, &context);
    }
}

fn fixed(points: &[(f64, f64)]) -> (String, ScatterMeta) {
    let points: Vec<Point> = points.iter().map(|p| (Some(p.0), Some(p.1), 0)).collect();
    let mut out = None;
    for marks in [Resolution::Braille, Resolution::Quadrant] {
        let options = Options {
            marks,
            ..Options::default()
        };
        let (frame, meta) = draw(&points, false, &options);
        check(&points, &frame, &meta, &options, "fixed");
        out = Some((frame.to_plain(), meta));
    }
    out.expect("two resolutions")
}

#[test]
fn one_point_and_identical_points() {
    let (plain, meta) = fixed(&[(3.0, 4.0)]);
    assert_eq!(meta.marks, 1, "{plain}");
    assert!(plain.contains("· 1 point\n"), "no r for one point: {plain}");
    let (plain, meta) = fixed(&[(0.0, 0.0); 50]);
    assert_eq!(meta.marks, 1, "{plain}");
    let words = plain.replace('\n', " ");
    assert!(
        words.ends_with("50 points in 1 cell: ⠂ one point, • two or three, ● four or more "),
        "{plain}"
    );
}

#[test]
fn lines_of_points_and_an_outlier() {
    let vertical: Vec<(f64, f64)> = (0..40).map(|i| (5.0, f64::from(i))).collect();
    let (plain, _) = fixed(&vertical);
    assert!(!plain.contains("r = "), "{plain}");
    let horizontal: Vec<(f64, f64)> = (0..40).map(|i| (f64::from(i), -2.0)).collect();
    fixed(&horizontal);
    let mut outlier: Vec<(f64, f64)> = (0..100).map(|i| (f64::from(i % 10), 1.0)).collect();
    outlier.push((1e9, 1e9));
    fixed(&outlier);
}

#[test]
fn subtitle_names_axes_and_correlation() {
    let (plain, _) = fixed(&[(1.0, 3.0), (2.0, 2.0), (3.0, 1.0)]);
    assert!(
        plain.starts_with("b against a\nb ↑ · a → · 3 points\nb falls as a rises\n\n"),
        "{plain}"
    );
}

#[test]
fn a_cell_takes_the_group_with_fewest_points_in_all() {
    // Three points of the second group share one pixel; the first group has
    // one point on each of two other pixels of the same cell.
    let corners = [(Some(0.0), Some(0.0), 0), (Some(100.0), Some(100.0), 0)];
    let owner = |points: &[Point]| {
        let options = Options::default();
        let (frame, meta) = draw(points, true, &options);
        check(points, &frame, &meta, &options, "shared cell");
        let cx = meta.x_scale.dot(50.1) / 2;
        let cy = meta.y_scale.nearest_row(50.1);
        let cell = frame.canvas.get(meta.x + cx, meta.y + cy);
        assert_eq!(cell.role, Role::Mark);
        let plain = frame.to_plain();
        assert!(plain.contains("\no oak  x ash\n\n"), "{plain}");
        assert!(plain.replace('\n', " ").contains("? is a cell with points of more than one group"), "{plain}");
        assert_eq!(cell.ch, '?', "{plain}");
        cell.series
    };
    // Three points each in all: the earlier group, though the other has more
    // of them in the cell.
    let mut points: Vec<Point> = corners.to_vec();
    points.extend([(Some(50.0), Some(50.0), 0)]);
    points.extend([(Some(50.1), Some(50.1), 1); 3]);
    assert_eq!(owner(&points), Some(0));
    // A fourth point of the first group, away from the cell: the second is
    // now the smaller.
    points.push((Some(20.0), Some(80.0), 0));
    assert_eq!(owner(&points), Some(1));
}

#[test]
fn every_shared_cell_is_the_smaller_groups_and_the_note_counts_them() {
    let (mut seen, mut outnumbered) = (0, 0);
    for seed in 0..40 {
        let mut rng = Rng::new(seed);
        // Each group is now the first and now the second of the key.
        let small = (seed % 2) as usize;
        let (many, few) = (rng.between(600, 2000), rng.between(20, 80));
        let mut points: Vec<Point> = Vec::new();
        for (group, n) in [(1 - small, many), (small, few)] {
            for _ in 0..n {
                let (x, y) = (rng.unit() * 100.0, rng.unit() * 100.0);
                points.push((Some(x), Some(y), group));
            }
        }
        // The key is in the order the groups come, so group 0 comes first.
        points.sort_by_key(|p| p.2);
        let options = Options {
            width: rng.between(50, 140),
            surface: Surface::Colour,
            ..Options::default()
        };
        let (frame, meta) = draw(&points, true, &options);
        let mut cells = vec![[0usize; 2]; meta.w * meta.h];
        for &(x, y, g) in &points {
            let cx = meta.x_scale.dot(x.unwrap()) / 2;
            let cy = meta.y_scale.nearest_row(y.unwrap());
            cells[cy * meta.w + cx][g] += 1;
        }
        let mut shared = 0;
        for (i, held) in cells.iter().enumerate() {
            if held[0] == 0 || held[1] == 0 {
                continue;
            }
            shared += 1;
            outnumbered += usize::from(held[1 - small] > held[small]);
            let cell = frame.canvas.get(meta.x + i % meta.w, meta.y + i / meta.w);
            // The key runs from the largest group, so the smaller is second.
            assert_eq!(cell.series, Some(1), "seed {seed}: {held:?}\n{}", frame.to_plain());
        }
        seen += shared;
        let notes = frame.meta.notes.join(" · ");
        let said = format!("{shared} cells hold more than one group and show the smallest of them");
        assert!(shared < 2 || notes.contains(&said), "seed {seed} {shared}: {notes}");
    }
    assert!(seen > 200 && outnumbered > 100, "{seen} shared, {outnumbered} outnumbered");
}

#[test]
fn the_key_runs_from_the_largest_group() {
    let groups = [0, 1, 1, 2, 2, 2];
    let points: Vec<Point> = groups
        .iter()
        .enumerate()
        .map(|(i, &g)| (Some(i as f64), Some(i as f64), g))
        .collect();
    let options = Options::default();
    let (frame, meta) = draw(&points, true, &options);
    check(&points, &frame, &meta, &options, "order");
    assert_eq!(meta.groups, ["elm", "ash", "oak"]);
    assert!(meta.tones.is_empty());
    assert!(frame
        .to_plain()
        .contains("\no elm  x ash  + oak\n"));
}

#[test]
fn crowded_cells_are_toned_by_their_counts() {
    // A pile of points at each of 20 places, from 1 to 20 deep.
    let points: Vec<Point> = (1..=20)
        .flat_map(|i| vec![(Some(f64::from(i)), Some(f64::from(i)), 0); i as usize])
        .collect();
    for (theme, word) in [(Theme::Ember, "brighter"), (Theme::Paper, "darker")] {
        let options = Options {
            theme,
            ..Options::default()
        };
        let (frame, meta) = draw(&points, false, &options);
        check(&points, &frame, &meta, &options, "tones");
        let mut cells: Vec<(u32, u8)> = Vec::new();
        for cy in 0..meta.h {
            for cx in 0..meta.w {
                let count = meta.counts[cy * meta.w + cx];
                let tone = meta.tones[cy * meta.w + cx];
                assert_eq!(tone.is_some(), count > 0);
                if let Some(tone) = tone {
                    let role = frame.canvas.get(meta.x + cx, meta.y + cy).role;
                    assert_eq!(role, Role::Density(tone));
                    cells.push((count, tone));
                }
            }
        }
        cells.sort_unstable();
        assert!(cells.windows(2).all(|w| w[0].1 <= w[1].1), "{cells:?}");
        assert_eq!((cells[0].1, cells[cells.len() - 1].1), (0, 3));

        let unwrap = |s: String| s.replace('\n', " ");
        let plain = unwrap(frame.to_plain());
        assert!(plain.contains("● four or more"), "{plain}");
        assert!(!plain.contains("holds more"), "{plain}");

        let options = Options {
            surface: Surface::Colour,
            ..options
        };
        let (frame, meta) = draw(&points, false, &options);
        for cy in 0..meta.h {
            for cx in 0..meta.w {
                let count = meta.counts[cy * meta.w + cx];
                let cell = frame.canvas.get(meta.x + cx, meta.y + cy);
                let Role::Paint { fg, bg } = cell.role else {
                    panic!("unpainted {cell:?}");
                };
                assert_eq!(bg, Tone::Panel);
                match count {
                    0 => assert!(matches!(cell.ch, ' ' | '▁'), "{cell:?}"),
                    1 => assert_eq!(cell.ch, '•'),
                    _ => assert_eq!(cell.ch, '●'),
                }
                if count > 0 {
                    let tone = meta.tones[cy * meta.w + cx].unwrap();
                    assert_eq!(fg, Tone::Density(tone));
                }
            }
        }
        let words = unwrap(frame.to_plain());
        assert!(words.contains("• one, ● two or more"), "{words}");
        assert!(words.contains(&format!("{word} holds more")), "{words}");
    }
}

#[test]
fn groups_past_eight_are_noted_and_missing_rows_counted() {
    let mut points: Vec<Point> = (0..10)
        .map(|i| (Some(f64::from(i)), Some(f64::from(i)), i as usize))
        .collect();
    points.push((None, Some(1.0), 0));
    let options = Options::default();
    let (frame, meta) = draw(&points, true, &options);
    check(&points, &frame, &meta, &options, "groups");
    let plain = frame.to_plain();
    let colour = Options { surface: Surface::Colour, ..Options::default() };
    let shown = draw(&points, true, &colour).0.to_plain();
    assert!(shown.split_whitespace().collect::<Vec<_>>().join(" ").contains("○ groups have the colours of ▪ groups, with hollow dots"), "{shown}");
    assert!(!shown.contains("grey"), "{shown}");
    assert!(!plain.contains("grey"), "{plain}");
    assert!(
        plain
            .replace('\n', " ")
            .contains("1 row with a missing value skipped"),
        "{plain}"
    );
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
fn fails(args: &[&str], stdin: &str, expected: &str) {
    let (code, out, err) = trend(args, stdin);
    assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
    assert_eq!(err, format!("{expected}\n"), "{args:?}");
}

#[test]
fn cli_picks_and_draws_scatters() {
    let csv = "a,b\n2,1\n1,5\n3,2\n";
    let (code, auto, err) = trend(&[], csv);
    assert_eq!(code, 0, "{err}");
    assert!(auto.starts_with("b against a\n"), "{auto}");
    assert_eq!(trend(&["scatter", "-x", "a", "-y", "b"], csv).1, auto);
    let (_, out, _) = trend(&["scatter", "--title", "T", "--unit", "kg", "--fine"], csv);
    assert!(out.starts_with("T\nb ↑ · a → · kg · 3 points"), "{out}");
}

#[test]
fn cli_errors() {
    fails(
        &["scatter", "--log"],
        "a,b\n1,2\n",
        "trend: --log: neither axis is crowded at its low end, and neither is all above zero with the most 10 times the least\n  leave --log out, or force one with --logx or --logy",
    );
    fails(
        &["scatter"],
        "name,v\nx,1\n",
        "trend: scatter needs two number columns\n  columns: name (text), v (number)\n  pass them with -x COL -y COL",
    );
    fails(
        &["scatter", "-x", "name", "-y", "v"],
        "name,v\nx,1\n",
        "trend: column 'name' is not numeric\n  row 1 (line 2): 'x'\n  leave the cell empty for a gap",
    );
    fails(
        &["scatter", "-x", "a", "-y", "b"],
        "a,b\n1,\n,2\n",
        "trend: no row has a value in both 'a' and 'b'\n  pick other columns with -x and -y",
    );
}

#[test]
fn stats_give_ranges_correlation_and_groups() {
    let options = Options {
        stats: true,
        ..Options::default()
    };
    let points: Vec<Point> = vec![
        (Some(1.0), Some(1500.25), 0),
        (Some(2.0), Some(1.0 / 3.0), 1),
        (Some(3.0), Some(-2.0), 1),
    ];
    let (frame, _) = draw(&points, true, &options);
    assert_eq!(
        frame.meta.stats,
        [
            "n=3 r=-0.866698",
            "a: min=1 max=3",
            "b: min=-2 max=1,500.25",
            "ash: n=2",
            "oak: n=1",
            "max b=1,500.25 at a=1",
            "min b=-2 at a=3",
            "max a=3 at b=-2",
            "min a=1 at b=1,500.25",
            "b by a:",
            "  1–1.4: mean 1,500.25 median 1,500.25 n=1",
            "  1.8–2.2: mean 0.333333 median 0.3333333333333333 n=1",
            "  2.6–3: mean -2 median -2 n=1",
        ]
    );
    check_stats(&frame.meta.stats, &[1500.25, 1.0 / 3.0, -2.0]);
}

#[test]
fn a_lone_point_is_not_faint_where_cells_hold_few() {
    // Pairs of points along a line, and one far from it.
    let mut points: Vec<Point> = (0..40)
        .flat_map(|i| vec![(Some(f64::from(i)), Some(f64::from(i % 5)), 0); 2])
        .collect();
    points.push((Some(35.0), Some(90.0), 0));
    let options = Options::default();
    let (frame, meta) = draw(&points, false, &options);
    check(&points, &frame, &meta, &options, "lone");
    let lone = meta.counts.iter().position(|&c| c == 1).expect("a cell with one point");
    assert_eq!(meta.tones[lone], Some(1));
    assert!(meta.tones.iter().flatten().all(|&t| t > 0));
}

/// A mark stands in the middle of its row and a tick's label beside the
/// middle of its own: a value is in the row of the tick it is nearest to, not
/// in the row of the tick below it.
#[test]
fn a_mark_is_in_the_row_of_the_nearest_tick() {
    let mut points: Vec<Point> = vec![(Some(0.0), Some(40.0), 0), (Some(10.0), Some(100.0), 0)];
    points.extend([(Some(2.0), Some(43.0), 0), (Some(4.0), Some(41.0), 0), (Some(6.0), Some(58.4), 0)]);
    let options = Options::default();
    let (frame, meta) = draw(&points, false, &options);
    let y = &meta.y_scale;
    let row_of = |v: f64| y.ticks.iter().find(|t| t.value == v).map(|t| t.row).expect("a tick");
    let worth = (y.hi - y.lo) / y.body_rows as f64;
    assert!(worth > 2.0 && worth < 6.0, "{worth}");
    let lit = |row: usize| (0..meta.w).any(|c| frame.canvas.get(meta.x + c, meta.y + row).role == Role::Mark);
    let rows: Vec<usize> = (0..meta.h).filter(|&r| lit(r)).collect();
    // 40 and 41 on the row of 40, 43 a row above it, 58.4 on the row of 60.
    let (floor, sixty) = (row_of(40.0), row_of(60.0));
    assert_eq!(y.nearest_row(41.0), floor, "{}", frame.to_plain());
    assert_eq!(y.nearest_row(43.0), floor - 1, "{}", frame.to_plain());
    assert_eq!(y.nearest_row(58.4), sixty, "{}", frame.to_plain());
    for row in [floor, floor - 1, sixty, row_of(100.0)] {
        assert!(rows.contains(&row), "row {row} of {rows:?}\n{}", frame.to_plain());
    }
    assert_eq!(rows.len(), 4, "{}", frame.to_plain());
}

/// Twelve countries, seven with no region, and one region that is named
/// `(none)`.
fn countries() -> String {
    let mut csv = String::from("country,region,gdp,life_expectancy\n");
    for i in 0..12 {
        let region = match i {
            0..=6 => "",
            7 => "(none)",
            _ => "Europe",
        };
        csv.push_str(&format!("c{i},{region},{},{}\n", 1000 + 500 * i, 60 + i));
    }
    csv
}

#[test]
fn a_blank_group_is_counted_and_stays_apart_from_one_named_none() {
    let data = countries();
    for flag in ["--by", "--facet"] {
        let out = plain_cli(&["scatter", "-x", "gdp", "-y", "life_expectancy", flag, "region", "--stats", "-w", "100"], &data);
        assert!(out.contains("7 countries have no region"), "{out}");
        assert!(out.contains("(no region): n=7") || flag == "--facet" && out.contains("(no region)"), "{out}");
        assert!(out.contains("(none)"), "{out}");
    }
    // Without a column that says what a row is, they are rows.
    let rows = data.replace("country,", "code,");
    let out = plain_cli(&["scatter", "-x", "gdp", "-y", "life_expectancy", "--by", "region"], &rows);
    assert!(out.contains("7 rows have no region"), "{out}");
    // A row that is not plotted is not counted.
    let gap = data.replace("c0,,1000,60", "c0,,1000,");
    let out = plain_cli(&["scatter", "-x", "gdp", "-y", "life_expectancy", "--by", "region"], &gap);
    assert!(out.contains("6 countries have no region"), "{out}");
}

#[test]
fn a_default_title_reads_as_words_and_a_given_one_wins() {
    let data = countries();
    let args = ["scatter", "-x", "gdp", "-y", "life_expectancy"];
    let out = plain_cli(&args, &data);
    assert!(out.starts_with("life expectancy against gdp\n"), "{out}");
    let out = plain_cli(&[&args[..], &["--title", "who_lives", "--unit", "years"]].concat(), &data);
    assert!(out.starts_with("who_lives\n"), "{out}");
    assert!(out.contains("years"), "{out}");
}

#[test]
fn seven_groups_have_a_keyed_mark_each_in_plain_and_ascii() {
    // One point a group, far apart, and two groups on one more spot.
    let mut points: Vec<Point> = Vec::new();
    for g in 0..7 {
        for i in 0..(9 - g) {
            points.push((Some((g * 14) as f64), Some((g * 14 + i / 8) as f64), g));
        }
    }
    points.extend([(Some(84.0), Some(0.0), 0), (Some(84.0), Some(0.0), 1)]);
    for width in [48, 80] {
        let options = Options { width, ..Options::default() };
        let (frame, meta) = draw(&points, true, &options);
        check(&points, &frame, &meta, &options, "seven groups");
        let plain = frame.to_plain();
        for out in [plain.clone(), trend::frame::ascii(&plain)] {
            let body: String = grid(&out)
                .iter()
                .skip(meta.y)
                .take(meta.h)
                .flat_map(|row| row.iter().skip(meta.x))
                .collect();
            for (mark, name) in "ox+*#@%".chars().zip(["oak", "ash", "elm", "fir", "yew", "bay", "tree g"]) {
                assert!(out.contains(&format!("{mark} {name}")), "{out}");
                assert!(body.contains(mark), "{mark} at {width}: {out}");
            }
            assert!(body.contains('?'), "{out}");
        }
    }
}
