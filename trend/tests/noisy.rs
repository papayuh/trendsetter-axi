//! Noisy series told and drawn by their means, the notes that count points and
//! distances, and lines of dots that hold together. All data is made here.

mod readback;

use readback::{noisy, range, table, Rng};
use trend::num::format_value;
use trend::canvas::{Cell, Role};
use trend::chart::line::{render, LineSpec};
use trend::chart::{Options, Style};
use trend::frame::{Frame, Surface};
use trend::theme::Tone;

/// Standard output of `trend line` on `csv`.
fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/noisy-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The title, subtitle and sentence: all above the first blank line that
/// follows them, as one line.
fn head(out: &str) -> String {
    let lines = out.lines().skip_while(|l| l.trim().is_empty());
    let head: Vec<&str> = lines.map(str::trim).take_while(|l| !l.is_empty()).collect();
    head.join(" ")
}

fn csv_of(columns: &[(&str, &[f64])]) -> String {
    let names: Vec<&str> = columns.iter().map(|c| c.0).collect();
    let mut csv = format!("x,{}\n", names.join(","));
    for i in 0..columns[0].1.len() {
        let row: Vec<String> = columns.iter().map(|c| c.1[i].to_string()).collect();
        csv.push_str(&format!("{i},{}\n", row.join(",")));
    }
    csv
}

/// `n` values uniform within `spread` of `level`, to two decimals.
fn scattered(seed: u64, n: usize, level: f64, spread: f64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    let value = |_| level + spread * (2.0 * rng.unit() - 1.0);
    (0..n).map(value).map(|v| (v * 100.0).round() / 100.0).collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// The number that follows `lead` in `said` is `want` as far as its digits go.
#[track_caller]
fn number_after(said: &str, lead: &str, want: f64) {
    let at = said.find(lead).unwrap_or_else(|| panic!("no {lead:?}: {said}")) + lead.len();
    let text: String = said[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let text = text.trim_end_matches('.');
    let places = text.split_once('.').map_or(0, |p| p.1.len());
    let got: f64 = text.parse().unwrap_or_else(|_| panic!("after {lead:?}: {said}"));
    let half = 0.5 * 10f64.powi(-(places as i32));
    assert!((got - want).abs() <= half + 1e-9, "{lead}{text}, computed {want}: {said}");
}

#[test]
fn values_scattered_around_a_level_are_told_by_their_mean() {
    for seed in 0..10 {
        let values = scattered(seed, 300, 50.0, 5.0);
        assert!(noisy(&values, range(&values)));
        let said = head(&run("level", &csv_of(&[("v", &values)]), &[]));
        assert!(!said.contains("ends at"), "{said}");
        // Low first, or the high first where it came first.
        assert!(said.contains("ranged from ") || said.contains(" high "), "{said}");
        assert!(said.contains("with no clear trend"), "{said}");
        assert!(!said.contains(" before "), "{said}");
    }
}

#[test]
fn walks_curves_a_spike_and_few_values_keep_their_old_sentences() {
    let mut rng = Rng::new(7);
    let mut at = 100.0;
    let walk: Vec<f64> = (0..300)
        .map(|_| {
            at += rng.unit() - 0.5;
            (at * 1000.0_f64).round() / 1000.0
        })
        .collect();
    let sine: Vec<f64> =
        (0..300).map(|i| 50.0 + 20.0 * (i as f64 / 300.0 * std::f64::consts::TAU).sin()).collect();
    let mut spike: Vec<f64> = (0..300).map(|i| 50.0 + i as f64 / 30.0).collect();
    spike[150] = 200.0;
    let few = scattered(3, 15, 50.0, 5.0);
    for (name, values) in [("walk", walk), ("sine", sine), ("spike", spike), ("few", few)] {
        assert!(!noisy(&values, range(&values)), "{name}");
        let said = head(&run(name, &csv_of(&[("v", &values)]), &[]));
        assert!(!said.contains("mean"), "{name}: {said}");
        let old = ["ends at ", "rose ", "fell ", "ranged from ", "peaked at "];
        assert!(old.iter().any(|w| said.contains(w)), "{name}: {said}");
    }
}

#[test]
fn stats_say_that_a_series_is_noisy_and_give_the_means_of_its_levels() {
    let flat = scattered(21, 300, 50.0, 5.0);
    let mut stepped = scattered(22, 300, 50.0, 1.0);
    for v in &mut stepped[200..] {
        *v = ((*v + 3.0) * 100.0).round() / 100.0;
    }
    let lead = "noisy: single values swing, so compare means, not first, last or change";
    let line_of = |out: &str, start: &str| {
        let lines: Vec<&str> = out.lines().collect();
        let main = lines.iter().position(|l| l.starts_with(start)).expect(out);
        lines[main + 1].to_string()
    };
    let check = |line: &str, prefix: &str, values: &[f64], step: Option<usize>| {
        let level = line.strip_prefix(prefix).and_then(|l| l.strip_prefix(lead)).expect(line);
        let Some(k) = step else {
            assert_eq!(level, "");
            return;
        };
        assert!(level.contains(&format!(" before {k}, ")), "{line}");
        let (before, after) = (mean(&values[..k]), mean(&values[k..]));
        let percent = (after - before) / before * 100.0;
        assert!(level.ends_with(&format!(" from then on (+{percent:.1}%)")), "{line}");
        number_after(level, "; mean ", mean(&values[..k]));
        number_after(level, &format!(" before {k}, "), mean(&values[k..]));
    };
    // One series: no name before the line.
    for (name, values, step) in [("flat", &flat, None), ("stepped", &stepped, Some(200))] {
        assert!(noisy(values, range(values)));
        let out = run(name, &csv_of(&[("v", values)]), &["--stats"]);
        check(&line_of(&out, "v: n=300 "), "", values, step);
    }
    // Two: each with its name.
    let out = run("both", &csv_of(&[("a", &flat), ("b", &stepped)]), &["--stats"]);
    check(&line_of(&out, "a: n=300 "), "a ", &flat, None);
    check(&line_of(&out, "b: n=300 "), "b ", &stepped, Some(200));
    // A curve has no such line.
    let curve: Vec<f64> = (0..300).map(|i| (f64::from(i) / 40.0).sin()).collect();
    let out = run("curve", &csv_of(&[("v", &curve)]), &["--stats"]);
    assert!(!out.contains("noisy"), "{out}");
}

#[test]
fn a_level_change_is_told_where_it_happens() {
    // Noise within 1 either way has a spread of 1 / √3; the step is five.
    let step = 5.0 / 3f64.sqrt();
    for (seed, k, sign) in [(1, 180, 1.0), (2, 90, -1.0), (3, 240, 1.0)] {
        let mut values = scattered(seed, 300, 20.0, 1.0);
        for v in &mut values[k..] {
            *v = ((*v + sign * step) * 100.0).round() / 100.0;
        }
        assert!(noisy(&values, range(&values)));
        // Numbers far from the values, so that an x cannot be taken for one.
        let rows: String =
            values.iter().enumerate().map(|(i, v)| format!("{},{v}\n", 1000 + i)).collect();
        let said = head(&run("step", &format!("x,v\n{rows}"), &[]));
        number_after(&said, "averages ", mean(&values[..k]));
        let after = format!(" before {} and ", 1000 + k);
        number_after(&said, &after, mean(&values[k..]));
        assert!(said.contains("from then on"), "{said}");
    }
}

/// Pixels from the top of a 28 pixel cell to the top of its ink, as measured in
/// Apple Terminal.
fn ink(cell: &Cell) -> f64 {
    match (cell.ch, cell.role) {
        ('▁', _) => 25.0,
        ('▂', _) => 22.0,
        ('▃', _) => 19.0,
        ('▄', _) => 16.0,
        ('▅', _) => 14.0,
        ('▆', _) => 11.0,
        ('▇', _) => 8.0,
        ('█', Role::Paint { fg, bg }) if fg != bg => 5.0,
        ('█', _) => 0.0,
        other => panic!("{other:?}"),
    }
}

fn colour_frame(csv: &str, by: Option<usize>, options: &Options) -> Frame {
    let table = table(csv);
    let spec = match by {
        Some(by) => LineSpec { x: 0, ys: vec![2], by: Some(by), auto_ys: false },
        None => LineSpec { x: 0, ys: (1..table.columns.len()).collect(), by: None, auto_ys: false },
    };
    render(&table, &spec, options).unwrap()
}

/// The height of an area's top in column `c`, in rows below the top rule's row.
fn area_top(frame: &Frame, c: usize) -> f64 {
    let plot = &frame.meta.plots[0];
    let is_area = |row: &usize| {
        let role = frame.canvas.get(plot.x + c, plot.y - 1 + row).role;
        matches!(role, Role::Paint { fg: Tone::Area, .. })
    };
    let row = (0..=plot.h).find(is_area).expect("an area in every column");
    row as f64 + ink(frame.canvas.get(plot.x + c, plot.y - 1 + row)) / 28.0
}

/// The text of the labels right of the plot.
fn labels(frame: &Frame) -> Vec<String> {
    let plot = &frame.meta.plots[0];
    (0..frame.canvas.height)
        .filter_map(|y| {
            let cells = (plot.x + plot.w..frame.canvas.width).map(|x| frame.canvas.get(x, y));
            let text: String = cells
                .filter(|c| matches!(c.role, Role::Label | Role::AreaLabel))
                .map(|c| c.ch)
                .collect();
            let text = text.trim().to_string();
            (!text.is_empty()).then_some(text)
        })
        .collect()
}

#[test]
fn a_noisy_area_stands_at_the_mean_of_every_column_and_has_no_label() {
    let mut apart = 0;
    for seed in 0..40 {
        let mut rng = Rng::new(seed + 50);
        let values = scattered(seed, rng.between(400, 900), 100.0, 40.0);
        assert!(noisy(&values, range(&values)));
        // No mark: none pins a value, and no leader is in a column read back.
        let options = Options {
            width: rng.between(50, 130),
            surface: Surface::Colour,
            style: Style::Area,
            annotations: vec!["none".into()],
            ..Options::default()
        };
        let frame = colour_frame(&csv_of(&[("v", &values)]), None, &options);
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        assert_eq!(plot.y_scale.lo, 0.0, "{plain}");
        let mut held = vec![Vec::new(); plot.w];
        for (i, &v) in values.iter().enumerate() {
            held[((plot.x_scale.pos(i as f64) / 2.0) as usize).min(plot.w - 1)].push(v);
        }
        let (low, high) = range(&values);
        for (c, inside) in held.iter().enumerate().filter(|(_, v)| v.len() > 1) {
            let height = |v: f64| plot.y_scale.pos(v) / 8.0;
            let want = height(mean(inside));
            let off = (area_top(&frame, c) - want).abs();
            assert!(off <= 0.125 + 1e-9, "column {c}: {off} rows\n{plain}");
            // In the columns a value could have been pinned to, it would show.
            let extreme = inside.iter().find(|&&v| v == low || v == high);
            let end = (c == 0).then(|| &inside[0]);
            let end = end.or_else(|| (c + 1 == plot.w).then(|| &inside[inside.len() - 1]));
            apart += [extreme, end]
                .into_iter()
                .flatten()
                .filter(|&&v| (height(v) - want).abs() > 0.25)
                .count();
        }
        assert!(labels(&frame).is_empty(), "{:?}\n{plain}", labels(&frame));
    }
    assert!(apart > 100, "only {apart} values told apart from their column's mean");
}

#[test]
fn a_marked_value_of_an_area_does_not_stand_apart_from_its_column() {
    let mut values = scattered(4, 600, 100.0, 30.0);
    values[300] = 160.0;
    assert!(noisy(&values, range(&values)));
    let options = Options {
        width: 80,
        surface: Surface::Colour,
        style: Style::Area,
        annotations: vec!["max".into()],
        ..Options::default()
    };
    let frame = colour_frame(&csv_of(&[("v", &values)]), None, &options);
    let plot = &frame.meta.plots[0];
    let c = ((plot.x_scale.pos(300.0) / 2.0) as usize).min(plot.w - 1);
    let inside: Vec<f64> = (0..600)
        .filter(|&i| ((plot.x_scale.pos(i as f64) / 2.0) as usize).min(plot.w - 1) == c)
        .map(|i| values[i])
        .collect();
    let off = (area_top(&frame, c) - plot.y_scale.pos(mean(&inside)) / 8.0).abs();
    assert!(off <= 0.125 + 1e-9, "{off} rows\n{}", frame.to_plain());
    let notes = frame.meta.notes.join(" · ");
    assert!(notes.contains("each column shows the mean of its"), "{notes}");
    assert!(!notes.contains("its own height"), "{notes}");
}

#[test]
fn a_noisy_chart_split_in_two_counts_all_points_and_labels_names_only() {
    let (a, b) = (scattered(5, 96, 30.0, 4.0), scattered(6, 164, 60.0, 4.0));
    let both = range(a.iter().chain(&b));
    assert!(noisy(&a, both) && noisy(&b, both));
    let mut csv = String::from("x,name,v\n");
    for (name, values) in [("alpha", &a), ("beta", &b)] {
        for (i, v) in values.iter().enumerate() {
            csv.push_str(&format!("{i},{name},{v}\n"));
        }
    }
    for width in [50, 80, 120] {
        let options = Options { width, surface: Surface::Colour, ..Options::default() };
        let frame = colour_frame(&csv, Some(1), &options);
        let notes = frame.meta.notes.join(" · ");
        assert!(notes.starts_with("96 to 164 points a series"), "{notes}");
        let mut said = labels(&frame);
        said.sort();
        let ends = [format!("alpha {}", format_value(a[95])), format!("beta {}", format_value(b[163]))];
        assert_eq!(said, ends, "{}", frame.to_plain());
    }
    // As many in each: the number of series and the count.
    let wide = csv_of(&[("a", &scattered(8, 300, 30.0, 4.0)), ("b", &scattered(9, 300, 60.0, 4.0))]);
    let options = Options { width: 80, surface: Surface::Colour, ..Options::default() };
    let notes = colour_frame(&wide, None, &options).meta.notes.join(" · ");
    assert!(notes.starts_with("300 points each"), "{notes}");
}

#[test]
fn jitter_beside_a_larger_series_is_not_noise() {
    let loud = scattered(11, 300, 50.0, 4.0);
    let quiet = scattered(12, 300, 30.0, 0.1);
    let both = range(loud.iter().chain(&quiet));
    let span = both.1 - both.0;
    let mut steps: Vec<f64> = quiet.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    steps.sort_by(f64::total_cmp);
    assert!(steps[steps.len() / 2] < span / 100.0);
    assert!(noisy(&loud, both) && !noisy(&quiet, both) && noisy(&quiet, range(&quiet)));

    let options = Options { width: 100, surface: Surface::Colour, ..Options::default() };
    let frame = colour_frame(&csv_of(&[("loud", &loud), ("quiet", &quiet)]), None, &options);
    let mut said = labels(&frame);
    said.sort();
    // Both are drawn by means, and each still ends on its last value.
    let ends = [("loud", loud[299]), ("quiet", quiet[299])];
    let ends = ends.map(|(name, v)| format!("{name} {}", format_value(v)));
    assert_eq!(said, ends, "{}", frame.to_plain());

    let alone = csv_of(&[("quiet", &quiet)]);
    let frame = colour_frame(&alone, None, &options);
    assert!(labels(&frame).is_empty(), "{:?}", labels(&frame));
    let said = head(&run("quiet", &alone, &[]));
    assert!(said.contains("quiet ranged from ") && said.contains(", with no clear trend"), "{said}");
}

#[test]
fn a_distance_between_percents_is_in_points() {
    let calm: Vec<f64> = (0..30).map(|i| 40.0 + 20.0 * (i as f64 / 9.0).sin()).collect();
    let dense = scattered(13, 400, 50.0, 20.0);
    let swinging: Vec<f64> = (0..40).map(|i| if i % 2 == 0 { 20.0 } else { 70.0 }).collect();
    let mut seen = 0;
    for (values, args) in [
        (&calm, &["--color", "always"][..]),
        (&calm, &[]),
        (&swinging, &[]),
        (&swinging, &["--color", "always", "--style", "stroke"]),
        (&dense, &[]),
        (&dense, &["--color", "always", "--style", "stroke"]),
    ] {
        // The dense values as two series too, which say how far in the note.
        let columns: &[(&str, &[f64])] =
            if values.len() > 100 { &[("v", values), ("w", values)] } else { &[("v", values)] };
        let csv = csv_of(columns);
        let options = Options {
            unit: Some("%".into()),
            surface: if args.is_empty() { Surface::Plain } else { Surface::Colour },
            style: if args.contains(&"stroke") { Style::Stroke } else { Style::Auto },
            ..Options::default()
        };
        let options = Options { stats: true, ..options };
        let meta = colour_frame(&csv, None, &options).meta;
        for note in meta.notes.iter().chain(&meta.stats) {
            // The distance a note gives, up to the next note.
            let distance = note
                .strip_prefix("drawn: each value within ")
                .and_then(|d| d.strip_suffix(" of the line"))
                .map(|d| d.strip_prefix("half a row (").and_then(|d| d.strip_suffix(')')).unwrap_or(d))
                .or_else(|| note.split_once("a single value lies up to ")?.1.split(" from ").next());
            let Some(distance) = distance.filter(|d| !d.ends_with("of a row")) else {
                continue;
            };
            seen += 1;
            assert!(distance.ends_with(" points") || distance.ends_with(" point"), "{note}");
            assert!(!distance.contains('%'), "{note}");
        }
    }
    assert!(seen >= 4, "only {seen} distances");
}

/// The lit dot rows of each dot column of the plot, those of the lines: faint
/// values are left out.
fn dots(frame: &Frame) -> Vec<Vec<usize>> {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let plot = &frame.meta.plots[0];
    let mut lit = vec![Vec::new(); 2 * plot.w];
    for row in 0..=plot.h {
        for c in 0..plot.w {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            let code = u32::from(cell.ch);
            let line = matches!(cell.role, Role::Paint { fg: Tone::Series(_), .. });
            if !line || !(0x2801..0x2900).contains(&code) {
                continue;
            }
            for (side, bits) in BITS.iter().enumerate() {
                for (dy, bit) in bits.iter().enumerate() {
                    if (code - 0x2800) & bit != 0 {
                        lit[2 * c + side].push(row * 4 + dy);
                    }
                }
            }
        }
    }
    lit
}

/// A wave or a ramp with no noise, at `level`.
fn calm(rng: &mut Rng, n: usize, level: f64) -> Vec<f64> {
    let (wave, turns) = (rng.unit() * 40.0, 0.25 + rng.unit() * 2.0);
    let (phase, slope) = (rng.unit() * 6.0, (rng.unit() - 0.5) * 60.0);
    (0..n)
        .map(|i| {
            let t = i as f64 / n as f64;
            level + slope * t + wave * (t * turns * std::f64::consts::TAU + phase).sin()
        })
        .collect()
}

/// Every dot column between the first and last x is lit, and some dot of each
/// is beside or diagonal to one of the next.
#[track_caller]
fn whole(frame: &Frame, n: usize, context: &str) {
    let lit = dots(frame);
    let x = &frame.meta.plots[0].x_scale;
    let (first, last) = (x.dot(0.0), x.dot((n - 1) as f64));
    for (c, column) in lit.iter().enumerate().take(last + 1).skip(first) {
        assert!(!column.is_empty(), "no dot in dot column {c}: {context}\n{}", frame.to_plain());
    }
    for c in first..last {
        let touch = lit[c].iter().any(|a| lit[c + 1].iter().any(|b| a.abs_diff(*b) <= 1));
        assert!(touch, "dot columns {c} and {} apart: {context}\n{}", c + 1, frame.to_plain());
    }
}

#[test]
fn a_lone_calm_line_of_dots_is_unbroken() {
    let mut checked = 0;
    for seed in 0..300 {
        let mut rng = Rng::new(seed + 900);
        let n = rng.between(30, 400);
        let log = seed % 2 == 0;
        // Far above zero, so that the chart is no area.
        let values = calm(&mut rng, n, 1000.0);
        let options = Options {
            width: rng.between(40, 200),
            surface: Surface::Colour,
            log,
            annotations: vec!["none".into()],
            ..Options::default()
        };
        let frame = colour_frame(&csv_of(&[("v", &values)]), None, &options);
        assert!(log || frame.meta.plots[0].y_scale.lo > 0.0);
        whole(&frame, n, &format!("seed {seed}"));
        checked += 1;
    }
    assert_eq!(checked, 300);
}

/// Several lines share one layer of dots, so a dot cannot be given to its
/// series: what is proved is that together they have no break.
#[test]
fn calm_lines_of_dots_have_no_breaks() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let n = rng.between(30, 400);
        let series: Vec<Vec<f64>> = (0..rng.between(2, 4))
            .map(|_| {
                let level = 100.0 + rng.unit() * 100.0;
                calm(&mut rng, n, level)
            })
            .collect();
        let names = ["a", "b", "c", "d"];
        let columns: Vec<(&str, &[f64])> =
            names.iter().zip(&series).map(|(n, v)| (*n, v.as_slice())).collect();
        let options = Options {
            width: rng.between(40, 200),
            surface: Surface::Colour,
            annotations: vec!["none".into()],
            ..Options::default()
        };
        let frame = colour_frame(&csv_of(&columns), None, &options);
        whole(&frame, n, &format!("seed {seed}"));
        // A series that is not dense has a dot at each value, whosever colour
        // the cell has.
        let (plot, lit) = (&frame.meta.plots[0], dots(&frame));
        for values in series.iter().filter(|_| n <= plot.w) {
            for (i, &v) in values.iter().enumerate() {
                let y = &plot.y_scale;
                // The dot seen nearest to the value: Apple Terminal draws the
                // dot rows of a cell at these pixels of 28, a tick's rule at
                // 16.6.
                let seen = |d: usize| (d / 4) as f64 + [9.9, 14.65, 19.4, 24.2][d % 4] / 28.0;
                let height = y.pos(v) / 8.0 - 1.0 + 16.6 / 28.0;
                let off = |d: &usize| (seen(*d) - height).abs();
                let want = (0..y.rows() * 4).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
                let found = lit[plot.x_scale.dot(i as f64)].contains(&want);
                assert!(found, "seed {seed}: {v} at {i}\n{}", frame.to_plain());
            }
        }
    }
}
