//! Histograms, read back from the drawn text.

mod blocks;

use blocks::*;
use trend::chart::hist::{render, HistMeta, HistSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::canvas::Role;
use trend::frame::{Frame, Surface};
use trend::theme::Tone;

const CASES: u64 = 360;

fn draw(csv: &str, bins: Option<usize>, options: &Options) -> (Frame, HistMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let spec = HistSpec { column: 0, bins };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn at_width(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

fn csv_of(values: &[Option<f64>]) -> String {
    let mut csv = String::from("v,id\n");
    for v in values {
        let v = v.map_or(String::new(), |v| v.to_string());
        csv.push_str(&format!("{v},1\n"));
    }
    csv
}

/// Check everything the text says against the data.
fn check(values: &[Option<f64>], frame: &Frame, meta: &HistMeta, width: usize, context: &str) {
    let plain = frame.to_plain();
    let context = format!("{context}\n{plain}");
    check_lines(&plain, width, &context);
    let lines = grid(&plain);
    let present: Vec<f64> = values.iter().copied().flatten().collect();
    if meta.rows {
        return check_rows(&present, &lines, meta, &context);
    }

    // Bins: every value inside the range counted once, in the bin that holds
    // it; only a long tail is left outside.
    let mut sorted = present.clone();
    sorted.sort_by(f64::total_cmp);
    let percentile = |q: f64| {
        let at = (sorted.len() - 1) as f64 * q;
        let (low, high) = (sorted[at.floor() as usize], sorted[at.ceil() as usize]);
        low + (high - low) * at.fract()
    };
    let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
    let (first, last) = (meta.edges[0], meta.edges[meta.edges.len() - 1]);
    let (mut below, mut above) = (0, 0);
    assert_eq!(meta.edges.len(), meta.counts.len() + 1, "{context}");
    let mut counts = vec![0; meta.counts.len()];
    // A largest value on the last edge is in the last bin, and the note says so.
    let closed = plain.contains("the last bin, ");
    for &v in &present {
        let mut i = meta.edges.partition_point(|&e| e <= v);
        if closed && v == last {
            i -= 1;
        }
        if i == 0 {
            below += 1;
        } else if i == meta.edges.len() {
            assert!(v > last, "{v} on the cut edge: {context}");
            above += 1;
        } else {
            counts[i - 1] += 1;
        }
    }
    assert_eq!(counts, meta.counts, "{context}");
    assert_eq!((below, above), (meta.below, meta.above), "{context}");
    let (low_q, high_q) = (percentile(0.005), percentile(0.995));
    if below > 0 {
        assert!(low_q - min > 1.5 * (max - low_q), "{context}");
        assert!(first <= low_q, "{context}");
        assert!(plain.contains("not shown (min "), "{context}");
    }
    if above > 0 {
        assert!(max - high_q > 1.5 * (high_q - min), "{context}");
        assert!(last > high_q, "{context}");
        assert!(plain.contains("not shown (max "), "{context}");
    }

    // Edges are multiples of a 1, 2, 2.5 or 5 width.
    let w = meta.bin_width;
    let mantissa = w / 10f64.powf(w.log10().floor());
    assert!(
        [1.0, 2.0, 2.5, 5.0, 10.0]
            .iter()
            .any(|m| (mantissa - m).abs() < 1e-9),
        "width {w}: {context}"
    );
    for &e in &meta.edges {
        let k = e / w;
        assert!(
            (k - k.round()).abs() <= 1e-9 * k.abs().max(1.0),
            "edge {e} width {w}: {context}"
        );
    }

    // Columns.
    assert_eq!(meta.w, meta.counts.len() * meta.cells_per_bin, "{context}");
    assert!((1..=6).contains(&meta.cells_per_bin), "{context}");
    let bottom = meta.y + meta.h - 1;
    for (i, &count) in meta.counts.iter().enumerate() {
        let heights: Vec<usize> = (0..meta.cells_per_bin)
            .map(|k| {
                let x = meta.x + i * meta.cells_per_bin + k;
                column_height(&lines, x, bottom, meta.h)
            })
            .collect();
        assert!(
            heights.iter().all(|&h| h == heights[0]),
            "bin {i} {heights:?}: {context}"
        );
        let drawn = heights[0];
        let ideal = count as f64 / meta.hi * (meta.h * 8) as f64;
        let minimum = count > 0 && ideal < 0.5 && drawn == 1;
        assert!(
            (drawn as f64 - ideal).abs() <= 0.5 + 1e-6 || minimum,
            "bin {i} count {count} drawn {drawn} ideal {ideal}: {context}"
        );
        assert_eq!(drawn == 0, count == 0, "bin {i}: {context}");
    }

    // The note names the one fullest bin, right above its column.
    let most = *meta.counts.iter().max().unwrap();
    let fullest: Vec<usize> = (0..meta.counts.len()).filter(|&i| meta.counts[i] == most).collect();
    let noted = (meta.y - 1..=bottom).find_map(|y| {
        let line = text(&lines[y], meta.x, lines[y].len());
        let (_, rest) = line.split_once("peak ")?;
        Some((y, rest.trim_end().to_string()))
    });
    if let Some((y, note)) = noted {
        let (count, range) = note.split_once(", ").expect("a count and a range");
        assert_eq!(fullest.len(), 1, "{context}");
        assert_eq!(parse_label(count), Some(most as f64), "{context}");
        let (from, to) = range.split_once('–').expect("a range");
        let near = |label: &str, edge: f64| {
            (parse_label(label).unwrap() - edge).abs() <= 1e-9 * edge.abs().max(meta.bin_width)
        };
        assert!(near(from, meta.edges[fullest[0]]), "{context}");
        assert!(near(to.split(' ').next().unwrap(), meta.edges[fullest[0] + 1]), "{context}");
        let x = meta.x + fullest[0] * meta.cells_per_bin;
        // Over its column, or beside the column's top where that would run off.
        let rows = column_height(&lines, x, bottom, meta.h).div_ceil(8);
        if y + 1 + rows != bottom + 1 {
            assert_eq!(y + rows, bottom + 1, "{context}");
            let line = text(&lines[y], meta.x, lines[y].len());
            let at = line.find("peak ").map(|b| line[..b].chars().count()).unwrap();
            let end = (fullest[0] + 1) * meta.cells_per_bin;
            assert!(at > end || at < fullest[0] * meta.cells_per_bin, "{context}");
        }
    }

    // X flags sit on the left edge of the cell their edge starts.
    let axis = &lines[meta.axis_row];
    let marks: Vec<usize> = (0..axis.len()).filter(|&i| axis[i] == '▏').collect();
    assert!(!marks.is_empty(), "no x labels: {context}");
    for (k, &mark) in marks.iter().enumerate() {
        let next = marks.get(k + 1).copied().unwrap_or(axis.len());
        let label = text(axis, mark + 1, next);
        let label = label.trim_end();
        let value = parse_label(label).unwrap_or_else(|| panic!("label {label:?}: {context}"));
        let offset = mark - meta.x;
        assert_eq!(offset % meta.cells_per_bin, 0, "{context}");
        let edge = meta.edges[offset / meta.cells_per_bin];
        assert!(
            (value - edge).abs() <= 1e-9 * edge.abs(),
            "label {label} on edge {edge}: {context}"
        );
        if k + 1 < marks.len() {
            assert!(mark + 1 + label.chars().count() + 2 <= next, "{context}");
        }
    }

    // Y labels name the count at the bottom edge of their row.
    let top = meta.y - 1;
    let mut seen = 0;
    for row in 0..=meta.h {
        let label = text(&lines[top + row], 0, meta.x);
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        seen += 1;
        let value = parse_label(label).unwrap_or_else(|| panic!("tick {label:?}: {context}"));
        let edge = meta.hi * (meta.h - row) as f64 / meta.h as f64;
        assert!(
            (value - edge).abs() <= 1e-9 * meta.hi,
            "tick {label} on {edge}: {context}"
        );
    }
    assert!(seen >= 1, "{context}");
}

/// Doubling bins as rows: every value counted once, from the smallest to the
/// largest, and each row's bar as long as its count.
fn check_rows(present: &[f64], lines: &[Vec<char>], meta: &HistMeta, context: &str) {
    let inner = &meta.edges[1..meta.edges.len() - 1];
    let mut counts = vec![0; meta.counts.len()];
    present.iter().for_each(|v| counts[inner.partition_point(|e| e <= v)] += 1);
    assert_eq!(counts, meta.counts, "{context}");
    assert_eq!((meta.below, meta.above), (0, 0), "{context}");
    assert!((4..=12).contains(&meta.counts.len()) && meta.h == meta.counts.len(), "{context}");
    assert!(inner.windows(2).all(|p| p[1] >= 2.0 * p[0] * (1.0 - 1e-9)), "{context}");
    for (i, &count) in meta.counts.iter().enumerate() {
        let row = &lines[meta.y + i];
        let drawn: usize = row[meta.x..]
            .iter()
            .map_while(|&c| "▏▎▍▌▋▊▉█".chars().position(|b| b == c).map(|p| p + 1))
            .sum();
        let ideal = count as f64 / meta.hi * (meta.w * 8) as f64;
        let least = count > 0 && ideal < 0.5 && drawn == 1;
        assert!((drawn as f64 - ideal).abs() <= 0.5 + 1e-6 || least, "row {i}: {context}");
        let said = trend::num::group_thousands(&count.to_string());
        let tail: String = row[meta.x..].iter().collect();
        assert!(tail.split_whitespace().any(|w| w == said), "row {i}: {context}");
    }
}

/// Box-Muller.
fn normal(rng: &mut Rng) -> f64 {
    let r = (-2.0 * (1.0 - rng.unit()).ln()).sqrt();
    r * (std::f64::consts::TAU * rng.unit()).cos()
}

#[test]
fn random_histograms_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let width = rng.between(40, 200);
        let n = match rng.below(10) {
            0 => rng.between(1, 4),
            1..=4 => rng.between(1, 100),
            5..=8 => rng.between(1, 2000),
            _ => rng.between(1, 50_000),
        };
        let magnitude = 10f64.powi(rng.below(19) as i32 - 7);
        let shape = rng.below(5);
        let shift = if rng.chance(0.3) {
            (rng.unit() - 0.5) * 1000.0 * magnitude
        } else {
            0.0
        };
        let null_rate = if rng.chance(0.3) { 0.1 } else { 0.0 };
        let keep = rng.below(n);
        let values: Vec<Option<f64>> = (0..n)
            .map(|i| {
                let v = match shape {
                    0 => shift + magnitude * normal(&mut rng),
                    1 => shift + magnitude * normal(&mut rng).exp(),
                    2 => shift + magnitude * rng.unit(),
                    3 => magnitude,
                    _ => rng.between(0, 1 + (seed as usize % 500)) as f64 - 50.0,
                };
                (i == keep || !rng.chance(null_rate)).then_some(v)
            })
            .collect();
        let bins = rng.chance(0.2).then(|| rng.between(1, 80));
        let options = Options {
            height: rng.chance(0.3).then(|| rng.between(8, 50)),
            ..at_width(width)
        };
        let (frame, meta) = draw(&csv_of(&values), bins, &options);
        let context = format!(
            "seed={seed} width={width} n={n} shape={shape} bins={bins:?} height={:?}",
            options.height
        );
        check(&values, &frame, &meta, width, &context);
    }
}

fn fixed(values: &[f64], bins: Option<usize>, width: usize) -> (String, HistMeta) {
    let values: Vec<Option<f64>> = values.iter().copied().map(Some).collect();
    let (frame, meta) = draw(&csv_of(&values), bins, &at_width(width));
    check(&values, &frame, &meta, width, "fixed");
    (frame.to_plain(), meta)
}

#[test]
fn one_value_and_all_equal() {
    for values in [&[42.0][..], &[42.0; 9], &[0.0], &[-3.5; 4]] {
        let (plain, meta) = fixed(values, None, 80);
        assert_eq!(meta.counts, [values.len()], "{plain}");
        assert_eq!(meta.cells_per_bin, 6);
    }
}

#[test]
fn negative_huge_and_tiny() {
    fixed(&[-5.0, -1.0, -0.5, 3.0], None, 80);
    fixed(&[-9e8, -1e8], None, 40);
    fixed(&[1e200, 2e200, 9e200], None, 80);
    fixed(&[1e-12, 2e-12, 9e-12], None, 80);
    fixed(&[1e12, 1e12 + 1.0], None, 60);
    fixed(&[0.1, 0.2, 0.3], None, 80);
}

#[test]
fn a_long_tail_is_cut_and_noted() {
    let mut values: Vec<f64> = (0..2000).map(|i| f64::from(i % 100)).collect();
    values.push(1750.0);
    let (plain, meta) = fixed(&values, None, 80);
    assert_eq!((meta.below, meta.above), (0, 1), "{plain}");
    assert!(
        plain.ends_with("\n\n1 value above 100 not shown (max 1,750)\n"),
        "{plain}"
    );
    assert!(plain.contains("2,001 values · "), "{plain}");
    let mirrored: Vec<f64> = values.iter().map(|v| -v).collect();
    let (plain, meta) = fixed(&mirrored, None, 80);
    assert_eq!((meta.below, meta.above), (1, 0), "{plain}");
    assert!(plain.contains("not shown (min -1,750)"), "{plain}");
}

#[test]
fn a_rare_value_is_still_drawn() {
    let mut values = vec![1.0; 20_000];
    values.push(50.0);
    for width in [40, 80, 81, 82, 200] {
        fixed(&values, None, width);
    }
}

#[test]
fn whole_numbers_get_whole_bins() {
    let values: Vec<f64> = (0..=100).map(f64::from).collect();
    for width in 40..=200 {
        let (_, meta) = fixed(&values, None, width);
        assert_eq!(meta.bin_width.fract(), 0.0, "{width}");
    }
}

#[test]
fn scores_get_wide_bins() {
    let csv = include_str!("../gallery/data/scores.csv");
    let table = parse_str(csv, "scores.csv").unwrap();
    let spec = HistSpec {
        column: 1,
        bins: None,
    };
    let (_, meta) = render(&table, &spec, &at_width(80)).unwrap();
    assert_eq!(meta.bin_width, 5.0);
    assert!(meta.cells_per_bin >= 3);
}

#[test]
fn bins_flag_sets_about_that_many() {
    let values: Vec<f64> = (0..1000).map(|i| f64::from(i) / 10.0).collect();
    let (plain, meta) = fixed(&values, Some(10), 80);
    assert_eq!(meta.counts.len(), 10, "{plain}");
    assert_eq!(meta.bin_width, 10.0);
    assert!(
        plain.starts_with("v\n1,000 values · median 49.95 · bins of 10\n"),
        "{plain}"
    );
}

#[test]
fn missing_values_are_noted() {
    let values = [Some(1.0), None, Some(2.0), None];
    let (frame, meta) = draw(&csv_of(&values), None, &at_width(80));
    check(&values, &frame, &meta, 80, "missing");
    assert!(frame.to_plain().ends_with("\n\n2 missing values skipped\n"));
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
fn cli_picks_and_draws_histograms() {
    let csv = "ms\n1\n2\n2\n9\n";
    let (code, auto, err) = trend(&[], csv);
    assert_eq!(code, 0, "{err}");
    assert!(auto.starts_with("ms\n4 values · median 2 · "), "{auto}");
    assert_eq!(trend(&["hist", "-y", "ms"], csv).1, auto);
    let (_, out, _) = trend(&["hist", "--unit", "ms", "--title", "T", "--bins=2"], csv);
    assert!(out.starts_with("T\n4 values · median 2 ms · "), "{out}");
    assert!(out.contains(" ms\nhalf are between 1.75 and 3.75 ms"), "{out}");
}

#[test]
fn cli_errors() {
    fails(
        &["hist", "-y", "v"],
        "v\n1\nlots\n",
        "trend: column 'v' is not numeric\n  row 2 (line 3): 'lots'\n  leave the cell empty for a gap\n  or name what stands for missing: --na VALUE",
    );
    fails(
        &["hist", "-y", "v"],
        "v,w\n,1\n,2\n",
        "trend: column 'v' has no numeric values to plot\n  pick another column with -y",
    );
    fails(
        &["hist"],
        "a,b\nx,y\n",
        "trend: no number column to plot\n  columns: a (text), b (text)\n  pass one with -y COL",
    );
}

#[test]
fn stats_list_the_drawn_bins() {
    let options = Options {
        stats: true,
        ..at_width(80)
    };
    let values = [Some(1.0), Some(2.0), Some(2.0), Some(9.0)];
    let (frame, _) = draw(&csv_of(&values), Some(4), &options);
    assert_eq!(
        frame.meta.stats,
        [
            "v: n=4 min=1 max=9 mean=3.5 median=2 p95=7.95",
            "bin 0–2: 1",
            "bin 2–4: 2",
            "bin 8–10: 1",
        ]
    );
    let mut rng = Rng::new(11);
    for _ in 0..100 {
        let magnitude = 10f64.powi(rng.below(10) as i32 - 4);
        let values: Vec<Option<f64>> = (0..rng.between(1, 500))
            .map(|_| Some(magnitude * normal(&mut rng)))
            .collect();
        let bins = rng.chance(0.3).then(|| rng.between(1, 200));
        let options = Options {
            stats: true,
            ..at_width(rng.between(40, 200))
        };
        let (frame, meta) = draw(&csv_of(&values), bins, &options);
        let given: Vec<f64> = values.iter().copied().flatten().collect();
        check_stats(&frame.meta.stats, &given);
        let filled = meta.counts.iter().filter(|&&c| c > 0).count();
        // The percentiles, with enough values for them, and what two groups there are.
        let more = frame.meta.stats.iter().filter(|l| l.contains("percentiles: ") || l.starts_with("two groups"));
        let head = 1 + more.count();
        assert_eq!(head > 1, values.len() >= 20 || head > 2);
        assert_eq!(frame.meta.stats.len(), head + filled.min(60));
        if filled <= 60 {
            let listed: usize = frame.meta.stats[head..]
                .iter()
                .map(|l| l.rsplit(' ').next().unwrap().parse::<usize>().unwrap())
                .sum();
            assert_eq!(listed, meta.counts.iter().sum::<usize>());
        }
    }
}

/// A colour frame's cells as text, a cell painted in the series tone reading
/// as a full block.
fn painted(frame: &Frame) -> Vec<Vec<char>> {
    (0..frame.canvas.height)
        .map(|y| {
            frame
                .canvas
                .row(y)
                .iter()
                .map(|c| match c.role {
                    Role::Paint {
                        fg,
                        bg: Tone::Area,
                    } => {
                        assert_eq!((fg, c.ch), (Tone::Area, '█'), "{c:?}");
                        '█'
                    }
                    // Neither a rule nor the note is part of a column.
                    Role::Paint { fg: Tone::Rule | Tone::Mark, .. } => ' ',
                    Role::Paint { fg, bg } if c.ch != ' ' => {
                        assert_eq!((fg, bg), (Tone::Area, Tone::Panel), "{c:?}");
                        c.ch
                    }
                    _ => c.ch,
                })
                .collect()
        })
        .collect()
}

#[test]
fn colour_columns_keep_exact_heights() {
    for seed in 0..120 {
        let mut rng = Rng::new(seed);
        let width = rng.between(42, 200);
        let height = rng.chance(0.3).then(|| rng.between(12, 50));
        let values: Vec<Option<f64>> = (0..rng.between(1, 2000))
            .map(|_| Some(normal(&mut rng)))
            .collect();
        let csv = csv_of(&values);
        let colour = Options {
            height,
            surface: Surface::Colour,
            ..at_width(width)
        };
        // The same chart without the card around it.
        let plain = Options {
            height: height.map(|h| h - 2),
            ..at_width(width - 2)
        };
        let (frame, meta) = draw(&csv, None, &colour);
        let (flat, flat_meta) = draw(&csv, None, &plain);
        assert_eq!(meta.counts, flat_meta.counts, "seed {seed}");
        let (lines, flat) = (painted(&frame), grid(&flat.to_plain()));
        let bottom = meta.y + meta.h - 1;
        for column in 0..meta.w {
            assert_eq!(
                column_height(&lines, meta.x + column, bottom, meta.h),
                column_height(&flat, flat_meta.x + column, bottom - 1, meta.h),
                "seed {seed} column {column}"
            );
        }
    }
}

#[test]
fn the_fullest_bin_is_named() {
    let values: Vec<f64> = (0..60).map(|i| f64::from(i % 10) + f64::from(i32::from(i % 3 == 0)) * 20.0).chain([5.5; 30]).collect();
    // Too narrow for a count over every bin.
    let (plain, meta) = fixed(&values, None, 40);
    assert!(meta.counts.iter().any(|c| c.to_string().len() >= meta.cells_per_bin), "{plain}");
    assert!(plain.contains("peak "), "{plain}");
    // Nothing to name when all are alike.
    let even: Vec<f64> = (0..100).map(f64::from).collect();
    let (plain, _) = fixed(&even, Some(10), 80);
    assert!(!plain.contains("peak "), "{plain}");
}

#[test]
fn every_width_has_the_same_bins() {
    let mut rng = Rng::new(11);
    let mut draws = |n: usize, f: &dyn Fn(f64) -> f64| -> Vec<f64> {
        (0..n).map(|_| f(rng.unit())).collect()
    };
    let sets = [
        ("whole", draws(500, &|u| (u * u * 90.0).floor())),
        ("tail", draws(2000, &|u| 20.0 - (1.0 - u).ln() * 40.0)),
        ("thirty", draws(30, &|u| 3.0 + u * 4.0)),
        ("thirty thousand", draws(30_000, &|u| 4.0 + (u - 0.5) * (u - 0.5) * 9.0)),
        ("small", draws(300, &|u| u * 0.0031)),
        ("signed", draws(900, &|u| (u - 0.4) * 1234.5)),
    ];
    for (name, values) in &sets {
        let csv = csv_of(&values.iter().copied().map(Some).collect::<Vec<_>>());
        let at = |width| {
            let table = parse_str(&csv, "test.csv").unwrap();
            let spec = HistSpec {
                column: 0,
                bins: None,
            };
            let options = Options {
                width,
                stats: true,
                ..Options::default()
            };
            let (frame, meta) = render(&table, &spec, &options).unwrap();
            // The sentence is wrapped to the width: compare its words.
            let plain = frame.to_plain();
            let said: Vec<&str> = plain
                .lines()
                .skip(1)
                .take_while(|line| !line.is_empty())
                .flat_map(str::split_whitespace)
                .filter(|word| *word != "·")
                .collect();
            (meta.edges, meta.counts, frame.meta.stats, said.join(" "))
        };
        let wide = at(80);
        // Thousands of values take a bin a column: a narrow plot joins them.
        for width in [48, 64, 100, 120, 144].into_iter().filter(|&w| w >= 80 || values.len() < 2000) {
            assert_eq!(at(width), wide, "{name} at {width}");
        }
    }
}
