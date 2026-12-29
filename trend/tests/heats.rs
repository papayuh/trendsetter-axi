//! Heatmaps, read back from the drawn text.

mod blocks;

use blocks::*;
use trend::canvas::Role;
use trend::chart::heat::{by_hour, render, HeatMeta, HeatSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::{luminance, Theme};

const CASES: u64 = 260;

fn draw(csv: &str, options: &Options) -> (Frame, HeatMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let spec = HeatSpec { x: 0, y: 1, z: 2 };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn at_width(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// The level a value should have, worked out from the data alone.
fn true_level(v: f64, min: f64, max: f64) -> usize {
    let t = if min < 0.0 && max > 0.0 {
        (v / max.max(-min) + 1.0) / 2.0
    } else if max > min {
        (v - min) / (max - min)
    } else {
        0.5
    };
    (t * 255.0).round() as usize
}

fn shade(level: usize) -> char {
    ['·', '░', '▒', '▓', '█'][level * 5 / 256]
}

/// The background colours along the scale key, read from the ANSI output.
fn key_colours(frame: &Frame, meta: &HeatMeta) -> Vec<u8> {
    let ansi = frame.to_ansi();
    let line = ansi.lines().nth(meta.key_row).expect("a key row");
    let mut colours = Vec::new();
    for run in line.split("\x1b[").skip(1) {
        let Some((codes, text)) = run.split_once('m') else {
            continue;
        };
        if let Some((_, bg)) = codes.split_once("48;5;") {
            let bg: u8 = bg.parse().expect("a colour index");
            colours.extend(text.chars().map(|_| bg));
        }
    }
    colours
}

/// The number a cell is coloured by.
fn printed(meta: &HeatMeta, v: f64) -> f64 {
    if meta.whole {
        v.round()
    } else {
        v
    }
}

fn check_key(frame: &Frame, meta: &HeatMeta, theme: Theme, context: &str) {
    let mut light: Vec<f64> = key_colours(frame, meta)
        .into_iter()
        .map(luminance)
        .collect();
    // Along the ramp lightness rises on dark and falls on light; the
    // diverging ramp does so from zero outwards.
    let sign = if theme == Theme::Paper { -1.0 } else { 1.0 };
    let outwards = |side: &[f64]| side.windows(2).all(|w| w[0] * sign <= w[1] * sign);
    if !meta.diverging {
        assert_eq!(light.len(), meta.key_cells, "{context}");
        // From exactly zero the key starts with the neutral swatch, which is
        // no step of the ramp: it has the width of one.
        let smallest = meta.grid.iter().flatten().flatten().map(|&v| printed(meta, v)).reduce(f64::min);
        let neutral = if smallest == Some(0.0) {
            light.iter().take_while(|&&l| l == light[0]).count()
        } else {
            0
        };
        assert!(outwards(&light[neutral..]), "{light:?}: {context}");
        return;
    }
    // Zero is marked under the key; it has a colour only if a cell is zero.
    let plain = frame.to_plain();
    let under: Vec<char> = plain.lines().nth(meta.key_row + 1).unwrap().chars().collect();
    // A nought on its own, not a digit of a number that stands there too.
    let blank = |i: usize| under.get(i).is_none_or(|&c| c == ' ');
    let zero = (0..under.len())
        .find(|&i| under[i] == '0' && (i == 0 || blank(i - 1)) && blank(i + 1))
        .expect("a zero mark")
        - meta.key_x;
    let has_zero = meta.grid.iter().flatten().flatten().any(|&v| printed(meta, v) == 0.0);
    assert_eq!(light.len(), meta.key_cells - usize::from(!has_zero), "{context}");
    let above = light.split_off(zero + usize::from(has_zero));
    let below: Vec<f64> = light[..zero].iter().rev().copied().collect();
    assert!(outwards(&below) && outwards(&above), "{below:?} {above:?}: {context}");
}

/// `truth[row][column]` in drawing order, for the rows and columns shown.
fn check(
    truth: &[Vec<Option<f64>>],
    frame: &Frame,
    meta: &HeatMeta,
    options: &Options,
    context: &str,
) {
    let plain = frame.to_plain();
    let context = format!("{context}\n{plain}");
    check_lines(&plain, options.width, &context);
    let lines = grid(&plain);
    let shown: Vec<Vec<Option<f64>>> = truth
        .iter()
        .take(meta.y_names.len())
        .map(|row| row[..meta.x_names.len()].to_vec())
        .collect();
    assert_eq!(shown.len(), meta.grid.len(), "{context}");
    let values = || shown.iter().flatten().flatten().copied();
    let min = values().fold(f64::INFINITY, f64::min);
    let max = values().fold(f64::NEG_INFINITY, f64::max);

    let cw = meta.cell_width;
    // Up to 8, or a blank more than the longest name shown.
    assert!((1..=17).contains(&cw), "{context}");
    // Where the top cells are more than twice the 90th percentile, the top
    // glyph starts at the 95th, and the cells above it carry their number.
    let cap = {
        let mut sorted: Vec<f64> = values().collect();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| {
            let place = q * (sorted.len() - 1) as f64;
            let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
            low + (high - low) * place.fract()
        };
        (min >= 0.0 && sorted.len() >= 20)
            .then(|| (at(0.9), at(0.95).round()))
            .filter(|&(ninety, cap)| ninety > 0.0 && max > 2.0 * ninety && cap > min && cap < max)
            .map(|c| c.1)
    };
    assert_eq!(cap.is_some(), plain.replace('\n', " ").contains("the top colour is"), "{context}");
    let mut levels: Vec<(f64, u8)> = Vec::new();
    for (r, row) in shown.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            let at_x = meta.x + c * cw;
            let cell: String = (0..cw).map(|k| at(&lines, at_x + k, meta.y + r)).collect();
            let Some(v) = *value else {
                assert_eq!(cell.trim(), "", "row {r} column {c}: {context}");
                continue;
            };
            // On the diverging ramp the glyph shows the size alone.
            let strength = match cap {
                Some(cap) if v >= cap => 255,
                Some(cap) => true_level(v, min, cap) * 4 / 5,
                None if min < 0.0 && max > 0.0 => (true_level(v, min, max) * 2).abs_diff(255),
                None => true_level(v, min, max),
            };
            if meta.whole {
                let label = cell.trim();
                assert_eq!(parse_label(label), Some(v.round()), "{label} for {v}: {context}");
                assert!(!label.contains('.') && label != "−0", "{context}");
                assert!(label.chars().count() < cw, "{context}");
            } else if meta.numbers {
                let label = cell.trim();
                let read = parse_label(label)
                    .unwrap_or_else(|| panic!("cell {cell:?} row {r} column {c}: {context}"));
                assert!(
                    (read - v).abs() <= 0.5 * last_digit(label) * (1.0 + 1e-9),
                    "{label} for {v}: {context}"
                );
                assert!(label.chars().count() < cw, "{context}");
            } else if cap.is_some_and(|c| v > c) && !cell.trim().is_empty() && cell.trim().starts_with(|c: char| c.is_ascii_digit()) {
                assert_eq!(parse_label(cell.trim()), Some(v.round()), "{context}");
            } else {
                let expected = shade(strength);
                assert!(
                    cell.chars().all(|g| g == expected),
                    "{cell:?} for {v}, expected {expected}: {context}"
                );
            }
            match frame.canvas.get(at_x, meta.y + r).role {
                Role::HeatCell(level) => levels.push((v, level)),
                other => panic!("{other:?} at row {r} column {c}: {context}"),
            }
        }
    }
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(levels.windows(2).all(|w| w[0].1 <= w[1].1), "{context}");
    check_key(frame, meta, options.theme, &context);
}

fn normal(rng: &mut Rng) -> f64 {
    let r = (-2.0 * (1.0 - rng.unit()).ln()).sqrt();
    r * (std::f64::consts::TAU * rng.unit()).cos()
}

/// Category names of one axis, in the order they should be drawn when given
/// in the order `seen`.
fn names(rng: &mut Rng, n: usize, numeric: bool) -> Vec<String> {
    (0..n)
        .map(|i| {
            if numeric {
                (i * 3).to_string()
            } else {
                let tail = "abcdefghij東京".chars();
                let tail: String = tail.take(rng.below(12)).collect();
                format!("c{i}{tail}")
            }
        })
        .collect()
}

#[test]
fn random_heatmaps_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let width = rng.between(40, 200);
        let nx = if rng.chance(0.5) {
            rng.between(1, 12)
        } else {
            rng.between(1, 60)
        };
        let ny = rng.between(1, 30);
        let (x_numeric, y_numeric) = (rng.chance(0.5), rng.chance(0.3));
        let xs = names(&mut rng, nx, x_numeric);
        let ys = names(&mut rng, ny, y_numeric);
        let magnitude = 10f64.powi(rng.below(16) as i32 - 5);
        let shape = rng.below(5);
        let value = |r: &mut Rng| match shape {
            0 => magnitude * normal(r),
            1 => magnitude * r.unit(),
            2 => r.below(100) as f64,
            3 => -magnitude * (1.0 + r.unit()),
            _ => magnitude,
        };
        let holes = if rng.chance(0.4) { 0.2 } else { 0.0 };
        let repeats = if rng.chance(0.2) { 0.1 } else { 0.0 };
        let mut rows: Vec<(usize, usize, f64)> = Vec::new();
        for y in 0..ny {
            for x in 0..nx {
                // The first row and column are whole, so every name appears.
                if x > 0 && y > 0 && rng.chance(holes) {
                    continue;
                }
                rows.push((x, y, value(&mut rng)));
                if rng.chance(repeats) {
                    rows.push((x, y, value(&mut rng)));
                }
            }
        }
        if rng.chance(0.5) {
            for i in (1..rows.len()).rev() {
                rows.swap(i, rng.below(i + 1));
            }
        }
        // Numbers sort; text keeps the order of first appearance.
        let order = |pick: fn(&(usize, usize, f64)) -> usize, numeric: bool| {
            let mut seen: Vec<usize> = Vec::new();
            for row in &rows {
                if !seen.contains(&pick(row)) {
                    seen.push(pick(row));
                }
            }
            if numeric {
                seen.sort_unstable();
            }
            seen
        };
        let x_order = order(|r| r.0, x_numeric);
        let y_order = order(|r| r.1, y_numeric);
        let truth: Vec<Vec<Option<f64>>> = y_order
            .iter()
            .map(|&y| {
                x_order
                    .iter()
                    .map(|&x| {
                        let here: Vec<f64> = rows.iter().filter(|r| r.0 == x && r.1 == y).map(|r| r.2).collect();
                        match here[..] {
                            [] => None,
                            [one] => Some(one),
                            // A mean is held to the digits it is told with.
                            _ => Some(trend::num::derived(here.iter().sum::<f64>() / here.len() as f64)),
                        }
                    })
                    .collect()
            })
            .collect();
        let mut csv = String::from("a,b,v\n");
        for &(x, y, v) in &rows {
            csv.push_str(&format!("{},{},{v}\n", xs[x], ys[y]));
        }
        let theme = if rng.chance(0.5) {
            Theme::Paper
        } else {
            Theme::Ember
        };
        let options = Options {
            theme,
            ..at_width(width)
        };
        let (frame, meta) = draw(&csv, &options);
        let context = format!("seed={seed} width={width} nx={nx} ny={ny} shape={shape}");
        check(&truth, &frame, &meta, &options, &context);
        let expected: Vec<&str> = x_order.iter().map(|&x| xs[x].as_str()).collect();
        assert_eq!(meta.x_names, expected[..meta.x_names.len()], "{context}");
        // Columns are left out only when they cannot have a cell each.
        assert!(meta.x_names.len() == nx || meta.x + nx > width, "{context}");
    }
}

fn some(rows: &[&[f64]]) -> Vec<Vec<Option<f64>>> {
    rows.iter()
        .map(|r| r.iter().map(|&v| Some(v)).collect())
        .collect()
}

fn fixed(csv: &str, truth: &[Vec<Option<f64>>], width: usize) -> (String, HeatMeta) {
    let options = at_width(width);
    let (frame, meta) = draw(csv, &options);
    check(truth, &frame, &meta, &options, csv);
    (frame.to_plain(), meta)
}

#[test]
fn one_cell_and_all_equal() {
    let (plain, meta) = fixed("x,y,v\na,b,7\n", &some(&[&[7.0]]), 80);
    assert_eq!((meta.cell_width, meta.numbers), (8, true), "{plain}");
    assert!(plain.starts_with("v by y and x\nb, a is 7\n\nb    7\n"), "{plain}");
    fixed("x,y,v\na,b,3\nc,b,3\n", &some(&[&[3.0, 3.0]]), 40);
    fixed("x,y,v\na,b,0\n", &some(&[&[0.0]]), 40);
}

#[test]
fn both_signs_use_the_diverging_ramp() {
    let (plain, meta) = fixed(
        "x,y,v\na,r,-4\nb,r,0\nc,r,2\n",
        &some(&[&[-4.0, 0.0, 2.0]]),
        80,
    );
    assert!(meta.diverging);
    assert!(plain.contains("−4 ") && plain.contains(" +2\n"), "{plain}");
    let zero = plain.lines().last().unwrap();
    assert_eq!(zero.trim(), "0", "{plain}");
    let (_, meta) = fixed("x,y,v\na,r,-4\nb,r,-1\n", &some(&[&[-4.0, -1.0]]), 80);
    assert!(!meta.diverging);
}

#[test]
fn a_dense_diverging_grid_says_what_shade_means() {
    // 41 columns is past numbers mode.
    let mut csv = String::from("x,y,v\n");
    for i in 0..41 {
        csv.push_str(&format!("{i},r,{}\n", i - 20));
    }
    let truth = vec![(0..41).map(|i| Some(f64::from(i - 20))).collect()];
    let (plain, meta) = fixed(&csv, &truth, 80);
    assert!(meta.diverging && !meta.numbers);
    assert!(
        plain.ends_with("\n\nwithout colour the shade shows size, not sign\n"),
        "{plain}"
    );
    let row: Vec<char> = plain.lines().nth(meta.y).unwrap().chars().skip(meta.x).collect();
    assert_eq!((row[0], row[20], row[40]), ('█', '·', '█'), "{plain}");
    let (plain, _) = fixed("x,y,v\na,r,-1\nb,r,1\n", &some(&[&[-1.0, 1.0]]), 80);
    assert!(!plain.contains("without colour"), "{plain}");
}

#[test]
fn thinned_column_labels_get_ticks() {
    let csv = |name: &str| {
        let rows: String = (0..6).map(|i| format!("{name}{i},r,{i}\n")).collect();
        format!("x,y,v\n{rows}")
    };
    let truth = some(&[&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]]);
    let (plain, meta) = fixed(&csv("a-long-name-"), &truth, 80);
    assert!(meta.cell_width >= 3);
    let axis = grid(&plain)[meta.y + 1].clone();
    let ticks: Vec<usize> = (0..axis.len()).filter(|&i| axis[i] == '▏').collect();
    assert!(ticks.len() >= 2, "{plain}");
    for t in ticks {
        assert_eq!((t - meta.x) % meta.cell_width, 0, "{plain}");
        assert_eq!(axis[t + 1], 'a', "{plain}");
    }
    let (plain, _) = fixed(&csv("c"), &truth, 80);
    assert!(!plain.contains('▏'), "{plain}");
}

#[test]
fn a_missing_cell_is_blank_and_repeats_are_averaged() {
    let csv = "x,y,v\na,r,1\nb,r,2\na,s,3\na,s,4\nb,s,\n";
    let truth = vec![vec![Some(1.0), Some(2.0)], vec![Some(3.5), None]];
    let (plain, _) = fixed(csv, &truth, 80);
    assert!(plain.contains("1 cell had several rows: averaged"), "{plain}");
    assert!(
        plain.contains("1 row with a missing value skipped"),
        "{plain}"
    );
}

/// The gallery grids, whose rows are already in drawing order.
fn gallery(csv: &str, x: &str, y: &str, z: &str, width: usize) -> (String, HeatMeta) {
    let table = parse_str(csv, "gallery.csv").unwrap();
    let column = |name: &str| table.columns.iter().position(|c| c.name == name).unwrap();
    let spec = HeatSpec {
        x: column(x),
        y: column(y),
        z: column(z),
    };
    let options = at_width(width);
    let (frame, meta) = render(&table, &spec, &options).unwrap();
    let truth: Vec<Vec<Option<f64>>> = meta.grid.clone();
    let total: f64 = truth.iter().flatten().flatten().sum();
    let expected: f64 = table.columns[spec.z]
        .values
        .iter()
        .filter_map(|v| match v {
            trend::data::Value::Num(n) => Some(*n),
            _ => None,
        })
        .sum();
    assert!((total - expected).abs() < 1e-9);
    check(&truth, &frame, &meta, &options, "gallery");
    (frame.to_plain(), meta)
}

#[test]
fn commits_and_correlations() {
    let commits = include_str!("../gallery/data/commits.csv");
    for width in [40, 80, 200] {
        let (plain, meta) = gallery(commits, "hour", "weekday", "commits", width);
        assert_eq!((meta.grid.len(), meta.grid[0].len()), (7, 24), "{plain}");
        assert_eq!(meta.numbers, width >= 80, "{plain}");
    }
    let corr = include_str!("../gallery/data/corr.csv");
    for width in [40, 80] {
        let (plain, meta) = gallery(corr, "a", "b", "r", width);
        assert_eq!((meta.grid.len(), meta.grid[0].len()), (10, 10), "{plain}");
        assert!(meta.diverging);
        assert_eq!(meta.numbers, width == 80, "{plain}");
    }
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
fn cli_draws_and_refuses() {
    let csv = "day,hour,n\nMon,9,1\nTue,10,2\n";
    let (code, out, err) = trend(
        &["heat", "-x", "hour", "-y=day", "-z=n", "--unit", "ms"],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with(
        "n by day and hour\nTue, 10:00 is highest at 2 ms"
    ), "{out}");
    fails(
        &["heat", "-x", "day", "-y", "hour", "-z", "day"],
        csv,
        "trend: column 'day' is not numeric\n  row 1 (line 2): 'Mon'\n  row 2 (line 3): 'Tue'\n  leave the cell empty for a gap",
    );
    fails(
        &["heat"],
        "a,b\nx,1\n",
        "trend: heat needs an x, a y and a value column\n  columns: a (text), b (number)\n  pass them with -x COL -y COL -z COL",
    );
    fails(
        &["bar", "-y", "n", "-z", "n"],
        csv,
        "trend: -z works with heat only\n  drop -z, or use trend heat",
    );
}

#[test]
fn stats_name_the_extreme_and_top_cells() {
    let options = Options {
        stats: true,
        ..at_width(80)
    };
    let csv = "x,y,v\n10,Wed,1\n11,Wed,48\n10,Thu,0.3333333333\n11,Thu,47\n12,Thu,5\n";
    let (frame, _) = draw(csv, &options);
    assert_eq!(
        frame.meta.stats,
        [
            "v: n=5 min=0.3333333333 (Thu 10) max=48 (Wed 11) mean=20.2667",
            "top Wed 11: 48",
            "top Thu 11: 47",
            "top Thu 12: 5",
        ]
    );
    check_stats(&frame.meta.stats, &[1.0, 48.0, 0.3333333333, 47.0, 5.0]);
}

#[test]
fn rows_are_counted_by_hour() {
    use std::collections::HashMap;
    use trend::time::Zone;
    let mut dated = 0;
    for seed in 0..60 {
        let mut rng = Rng::new(seed);
        let days = rng.between(1, 40);
        let mut csv = String::from("at,code\n");
        let mut want: HashMap<(usize, usize), f64> = HashMap::new();
        let n = rng.between(30, 400);
        let mut span = (usize::MAX, 0);
        let mut rows = Vec::new();
        for _ in 0..n {
            let (day, hour, minute) = (rng.below(days), rng.below(24), rng.below(60));
            span = (span.0.min(day), span.1.max(day));
            rows.push((day, hour));
            // Nov 2, 2026 is a Monday.
            let (month, date) = if day < 29 { (11, day + 2) } else { (12, day - 28) };
            csv.push_str(&format!("2026-{month}-{date:02}T{hour:02}:{minute:02}:00Z,500\n"));
        }
        let by_date = span.1 - span.0 + 1 < 14;
        dated += usize::from(by_date);
        for (day, hour) in rows {
            let row = if by_date { day - span.0 } else { day % 7 };
            *want.entry((row, hour)).or_default() += 1.0;
        }
        let table = parse_str(&csv, "test.csv").unwrap();
        let (grid, spec) = by_hour(&table, 0, &Zone::Utc).unwrap();
        let (frame, meta) = render(&grid, &spec, &at_width(100)).unwrap();
        let plain = frame.to_plain();
        assert_eq!(meta.x_names.len(), 24, "{plain}");
        assert_eq!(meta.grid.len(), if by_date { span.1 - span.0 + 1 } else { 7 });
        assert!(meta.y_names[0].starts_with(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][if by_date { span.0 % 7 } else { 0 }]));
        for (r, cells) in meta.grid.iter().enumerate() {
            for (h, &v) in cells.iter().enumerate() {
                let n = want.get(&(r, h)).copied().unwrap_or(0.0);
                assert_eq!(v, Some(n), "row {r} hour {h}\n{plain}");
            }
        }
        assert_eq!(meta.grid.iter().flatten().flatten().sum::<f64>(), n as f64);
    }
    assert!((10..50).contains(&dated), "{dated} by date");
}

#[test]
fn hours_are_those_of_the_zone() {
    use trend::time::Zone;
    let csv = "at,code\n2026-12-22T02:30:00Z,1\n2026-12-22T02:40:00Z,1\n";
    let table = parse_str(csv, "test.csv").unwrap();
    let zone = Zone::load("America/Chicago").unwrap();
    let (grid, spec) = by_hour(&table, 0, &zone).unwrap();
    let (_, meta) = render(&grid, &spec, &at_width(100)).unwrap();
    assert_eq!(meta.y_names, ["Mon Dec 21"]);
    assert_eq!(meta.grid[0][20], Some(2.0));
}

/// Each value beside the colour of its cell, and the colours along the key.
fn colours(frame: &Frame, meta: &HeatMeta) -> (Vec<(f64, u8)>, Vec<u8>) {
    let colour = |x: usize, y: usize| {
        let cell = frame.canvas.get(x, y);
        matches!(cell.role, Role::HeatCell(_))
            .then(|| frame.theme.style(cell.role, cell.series).bg.unwrap())
    };
    let mut cells = Vec::new();
    for (r, row) in meta.grid.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            if let Some(v) = *value {
                let at = colour(meta.x + c * meta.cell_width, meta.y + r);
                cells.push((v, at.expect("a heat cell")));
            }
        }
    }
    let key = (meta.key_x..meta.key_x + meta.key_cells)
        .filter_map(|x| colour(x, meta.key_row))
        .collect();
    (cells, key)
}

fn in_colour(width: usize, theme: Theme) -> Options {
    Options {
        surface: Surface::Colour,
        theme,
        ..at_width(width)
    }
}

#[test]
fn a_small_negative_end_leaves_the_steps_to_the_positive_side() {
    let mut csv = String::from("x,y,v\n");
    for i in 0..108u32 {
        let v = match i {
            0 => -4.7,
            107 => 59.9,
            _ => f64::from(i * 37 % 108) * 0.59 - 4.0,
        };
        csv.push_str(&format!("{},r{},{v:.1}\n", i % 18, i / 18));
    }
    for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
        for width in [40, 76, 120] {
            let (frame, meta) = draw(&csv, &in_colour(width, theme));
            let plain = frame.to_plain();
            let (cells, key) = colours(&frame, &meta);
            let distinct = |positive: bool| {
                let mut of: Vec<u8> = cells
                    .iter()
                    .filter(|c| (c.0 > 0.0) == positive)
                    .map(|c| c.1)
                    .collect();
                of.sort_unstable();
                of.dedup();
                of.len()
            };
            assert!(distinct(true) >= 7, "{plain}");
            assert_eq!(distinct(false), 1, "{plain}");
            assert!(key.iter().all(|k| cells.iter().any(|c| c.1 == *k)), "{key:?}: {plain}");
            assert!(cells.iter().all(|c| key.contains(&c.1)), "{key:?}: {plain}");
            let row = plain.lines().nth(meta.key_row).unwrap().trim();
            assert!(row.starts_with("−4.7 ") && row.ends_with(" +59.9"), "{row}");
        }
    }
}

#[test]
fn a_larger_value_never_has_a_lower_step() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let theme = [Theme::Ember, Theme::Ink, Theme::Paper][rng.below(3)];
        let (nx, ny) = (rng.between(1, 30), rng.between(1, 12));
        let magnitude = 10f64.powi(rng.below(12) as i32 - 4);
        let shift = [0.0, 1.0, -1.0, 4.0][rng.below(4)];
        let mut csv = String::from("x,y,v\n");
        for y in 0..ny {
            for x in 0..nx {
                let v = if rng.chance(0.05) {
                    0.0
                } else {
                    magnitude * (normal(&mut rng) + shift)
                };
                csv.push_str(&format!("{x},r{y},{v}\n"));
            }
        }
        let (frame, meta) = draw(&csv, &in_colour(rng.between(40, 160), theme));
        let (mut cells, key) = colours(&frame, &meta);
        let context = format!("seed={seed}\n{}", frame.to_plain());
        // A colour's step is its place along the key, which runs upwards.
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        let place: Vec<usize> = cells
            .iter()
            .map(|c| key.iter().position(|&k| k == c.1).expect(&context))
            .collect();
        assert!(place.windows(2).all(|w| w[0] <= w[1]), "{place:?}: {context}");
        if meta.diverging {
            for &(v, colour) in &cells {
                let (r, _, b) = trend::theme::rgb(colour);
                let side = if r > b { 1.0 } else if b > r { -1.0 } else { 0.0 };
                let n = printed(&meta, v);
                let sign = if n == 0.0 { 0.0 } else { n.signum() };
                assert_eq!(side, sign, "{v} is {colour}: {context}");
            }
        }
    }
}

#[test]
fn the_note_on_shades_is_for_text_without_colour_and_both_signs() {
    let csv = |from: i32| {
        let rows: String = (0..41).map(|i| format!("{i},r,{}\n", i + from)).collect();
        format!("x,y,v\n{rows}")
    };
    let says = |from: i32, options: &Options| {
        let (frame, _) = draw(&csv(from), options);
        frame.to_plain().contains("without colour")
    };
    assert!(says(-20, &at_width(80)));
    assert!(!says(-20, &in_colour(80, Theme::Ember)));
    assert!(!says(1, &at_width(80)));
    assert!(!says(-60, &at_width(80)));
}

#[test]
fn a_unit_word_goes_with_the_numbers_not_under_the_title() {
    let csv = "x,y,v\na,r,-4.7\nb,r,59.9\n";
    let with = |unit: &str| {
        let options = Options {
            unit: Some(unit.to_string()),
            ..at_width(80)
        };
        draw(csv, &options).0.to_plain()
    };
    let plain = with("min");
    assert!(
        plain.starts_with("v by y and x\nr, b is highest at 59.9 min"),
        "{plain}"
    );
    assert!(plain.contains(" +59.9 min\n"), "{plain}");
    let plain = with("$");
    assert!(plain.starts_with("v by y and x\n$\nr, b is highest at 59.9"), "{plain}");
}

/// Seven rows of 18 columns with one decimal, from `low` to `high`.
fn week(low: f64, high: f64) -> (String, Vec<Vec<Option<f64>>>) {
    let mut csv = String::from("x,y,v\n");
    let mut truth = vec![Vec::new(); 7];
    for i in 0..126u32 {
        let t = f64::from(i * 41 % 126) / 125.0;
        let v: f64 = format!("{:.1}", low + t * (high - low)).parse().unwrap();
        // Values that round to nothing from either side.
        let v = match i {
            3 => -0.4,
            4 => 0.4,
            _ => v,
        };
        truth[i as usize / 18].push(Some(v));
        csv.push_str(&format!("{},r{},{v}\n", i % 18, i / 18));
    }
    (csv, truth)
}

#[test]
fn cells_too_narrow_for_values_show_whole_numbers() {
    let (csv, truth) = week(-4.7, 59.9);
    for surface in [Surface::Plain, Surface::Colour] {
        for (unit, note) in [(Some("min"), "each cell's number is rounded to whole min"), (None, "each cell's number is rounded to whole numbers")] {
            let options = Options {
                unit: unit.map(str::to_string),
                surface,
                ..at_width(76)
            };
            let (frame, meta) = draw(&csv, &options);
            let plain = frame.to_plain();
            assert!(meta.whole && !meta.numbers, "{plain}");
            assert_eq!(plain.matches(note).count(), 1, "{plain}");
            assert!(!plain.contains("without colour"), "{plain}");
            assert!(plain.contains("−4.7") && plain.contains("59.9"), "{plain}");
            // The card moves everything by its margin.
            let lines = grid(&plain);
            for (r, row) in truth.iter().enumerate() {
                for (c, v) in row.iter().enumerate() {
                    let cell: String = (0..meta.cell_width)
                        .map(|k| at(&lines, meta.x + c * meta.cell_width + k, meta.y + r))
                        .collect();
                    let want = v.unwrap().round();
                    assert_eq!(parse_label(cell.trim()), Some(want), "{cell:?}: {plain}");
                    if want == 0.0 {
                        assert_eq!(cell.trim(), "0", "{plain}");
                    }
                }
            }
        }
    }
    check(&truth, &draw(&csv, &at_width(76)).0, &draw(&csv, &at_width(76)).1, &at_width(76), "week");

    let (frame, meta) = draw(&csv, &at_width(40));
    let plain = frame.to_plain();
    assert!(!meta.whole && !meta.numbers, "{plain}");
    assert!(!plain.contains("rounded to whole"), "{plain}");
    check(&truth, &frame, &meta, &at_width(40), "narrow week");
}

#[test]
fn a_narrow_range_is_not_rounded_away() {
    for (high, whole) in [(5.2, false), (5.3, true)] {
        // The range is just under ten, then ten.
        let (csv, _) = week(-4.7, high);
        let (frame, meta) = draw(&csv, &at_width(76));
        assert_eq!((meta.numbers, meta.whole), (false, whole), "{}", frame.to_plain());
        assert_eq!(frame.to_plain().contains("rounded to whole"), whole);
    }
}

#[test]
fn a_count_of_nothing_looks_like_nothing() {
    for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
        let neutral = theme.heat(128, true);
        // Numbers in the cells, and too many columns for them.
        for columns in [12, 41] {
            let csv = |from: u32| {
                let rows: String = (0..columns * 3)
                    .map(|i| format!("{},r{},{}\n", i % columns, i / columns, from + i % 7 * 8))
                    .collect();
                format!("x,y,v\n{rows}")
            };
            let (frame, meta) = draw(&csv(0), &in_colour(90, theme));
            let (cells, key) = colours(&frame, &meta);
            let plain = frame.to_plain();
            assert!(!meta.diverging, "{plain}");
            assert!(cells.iter().all(|&(v, c)| (c == neutral) == (v == 0.0)), "{plain}");
            assert_eq!(key[0], neutral, "{key:?}: {plain}");
            let swatch = key.iter().take_while(|&&k| k == neutral).count();
            assert!(!key[swatch..].contains(&neutral), "{key:?}: {plain}");

            let (frame, meta) = draw(&csv(1), &in_colour(90, theme));
            let (cells, key) = colours(&frame, &meta);
            assert!(!key.contains(&neutral), "{key:?}");
            assert!(cells.iter().all(|c| c.1 != neutral));
        }
    }
}

#[test]
fn cells_that_print_the_same_whole_number_look_the_same() {
    // Both signs, then one side that rounds to nothing at its small end.
    for (low, high) in [(-4.7, 59.9), (-0.3, 40.2), (0.2, 40.2), (-40.2, -0.2), (3.4, 63.4)] {
        let (mut csv, _) = week(low, high);
        if low > 0.0 || high < 0.0 {
            // `week` puts values of both signs near zero; keep to one side.
            let sign = if low > 0.0 { "" } else { "-" };
            csv = csv.replace(",-0.4\n", &format!(",{sign}0.4\n"));
            csv = csv.replace(",0.4\n", &format!(",{sign}0.4\n"));
        }
        for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
            // Wide enough for cells that hold "−40".
            let (frame, meta) = draw(&csv, &in_colour(94, theme));
            let plain = frame.to_plain();
            assert!(meta.whole, "{plain}");
            let (cells, key) = colours(&frame, &meta);
            let mut cells: Vec<(f64, u8)> = cells.iter().map(|&(v, c)| (v.round(), c)).collect();
            cells.sort_by(|a, b| a.0.total_cmp(&b.0));
            let neutral = theme.heat(128, true);
            for &(n, colour) in &cells {
                assert_eq!(colour == neutral, n == 0.0, "{n} is {colour}: {plain}");
                let (r, _, b) = trend::theme::rgb(colour);
                if meta.diverging {
                    assert!(n <= 0.0 || r > b, "{n} is {colour}: {plain}");
                    assert!(n >= 0.0 || b > r, "{n} is {colour}: {plain}");
                }
                assert!(key.contains(&colour), "{n} is {colour}, {key:?}: {plain}");
            }
            assert!(key.iter().all(|k| cells.iter().any(|c| c.1 == *k)), "{key:?}: {plain}");
            let place = |c: u8| key.iter().position(|&k| k == c).unwrap();
            for w in cells.windows(2) {
                assert!(w[0].0 != w[1].0 || w[0].1 == w[1].1, "{w:?}: {plain}");
                assert!(place(w[0].1) <= place(w[1].1), "{w:?}: {plain}");
            }
        }
    }
}

/// The row labels of a heat grid drawn by the command line, top to bottom.
fn rows_of(csv: &str, names: &[&str], flags: &[&str]) -> Vec<String> {
    let args = [&["heat", "-x", "hour", "-y", "day", "-z", "n"], flags].concat();
    let (code, out, err) = trend(&args, csv);
    assert_eq!(code, 0, "{err}");
    out.lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|w| names.contains(w))
        .map(str::to_string)
        .collect()
}

#[test]
fn weekdays_and_months_read_in_calendar_order() {
    let grid = |days: &[&str]| {
        let mut csv = String::from("day,hour,n\n");
        for (i, day) in days.iter().enumerate() {
            csv.push_str(&format!("{day},9,{i}\n{day},10,{}\n", i + 1));
        }
        csv
    };
    let shuffled = ["Fri", "Mon", "Sun", "Wed", "Tue", "Sat", "Thu"];
    let week = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    assert_eq!(rows_of(&grid(&shuffled), &week, &[]), week);
    assert_eq!(rows_of(&grid(&shuffled), &week, &["--as-is"]), shuffled);
    let short = ["Dec", "Feb", "Jan", "Sept", "Mar"];
    assert_eq!(rows_of(&grid(&short), &short, &[]), ["Jan", "Feb", "Mar", "Sept", "Dec"]);
    let long = ["October", "April", "January"];
    assert_eq!(rows_of(&grid(&long), &long, &[]), ["January", "April", "October"]);
    let mixed = ["Fri", "Jan", "Mon"];
    assert_eq!(rows_of(&grid(&mixed), &mixed, &[]), mixed);
    let plain = ["Rome", "Oslo", "Lima"];
    assert_eq!(rows_of(&grid(&plain), &plain, &[]), plain);
}

#[test]
fn a_month_axis_across_keeps_each_value_under_its_name() {
    let csv = "month,row,n\nMar,a,3\nJan,a,1\nFeb,a,2\n";
    let (code, out, err) = trend(&["heat", "-x", "month", "-y", "row", "-z", "n", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    let head = out.lines().find(|l| l.contains("Jan") && l.contains("Mar")).expect("labels");
    assert!(head.find("Jan") < head.find("Feb") && head.find("Feb") < head.find("Mar"), "{out}");
    let row = out.lines().find(|l| l.trim_start().starts_with("a ")).expect("the row");
    let values: Vec<&str> = row.split_whitespace().skip(1).collect();
    assert_eq!(values, ["1", "2", "3"], "{out}");
}
