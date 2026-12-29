//! A dense line of dots, its cells' means over faint single values, read back.

mod readback;

use readback::{noisy, range, strip_ansi, table};
use trend::canvas::Role;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::frame::{Frame, Surface};
use trend::theme::{luminance, Theme, Tone};

fn draw(csv: &str, width: usize) -> Frame {
    let spec = LineSpec {
        x: 0,
        ys: (1..table(csv).columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    let options = Options {
        width,
        surface: Surface::Colour,
        stats: true,
        ..Options::default()
    };
    render(&table(csv), &spec, &options).unwrap()
}

/// `n` values of each series, given as level, wave, its length and the noise
/// on it.
fn waves(n: usize, shapes: &[(f64, f64, f64, f64)]) -> Vec<Vec<f64>> {
    let mut seed = 11u64;
    // Uniform in -1 to 1.
    let mut noise = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f64 / f64::from(1u32 << 23) - 1.0
    };
    shapes
        .iter()
        .map(|&(level, wave, length, spread)| {
            (0..n)
                .map(|i| {
                    let turn = i as f64 / length * std::f64::consts::TAU;
                    ((level + wave * turn.sin() + spread * noise()) * 10.0).round() / 10.0
                })
                .collect()
        })
        .collect()
}

/// Two series of a year of days, the first always far above the second.
fn two() -> Vec<Vec<f64>> {
    waves(365, &[(200.0, 20.0, 365.0, 25.0), (80.0, 15.0, 120.0, 25.0)])
}

/// Three series of two weeks of hours, none of which meet.
fn three() -> Vec<Vec<f64>> {
    let shapes = [(200.0, 40.0, 24.0, 15.0), (100.0, 15.0, 336.0, 12.0), (30.0, 8.0, 24.0, 8.0)];
    waves(336, &shapes)
}

/// Two series that run through each other.
fn crossing() -> Vec<Vec<f64>> {
    waves(365, &[(20.0, 12.0, 365.0, 9.0), (14.0, 12.0, 300.0, 9.0)])
}

fn csv_of(series: &[Vec<f64>]) -> String {
    let names: Vec<String> = (0..series.len()).map(|s| format!("s{s}")).collect();
    let mut csv = format!("x,{}\n", names.join(","));
    for i in 0..series[0].len() {
        let row: Vec<String> = series.iter().map(|s| s[i].to_string()).collect();
        csv.push_str(&format!("{i},{}\n", row.join(",")));
    }
    csv
}

/// Each series as a chart of its own, raised far above zero: from zero a lone
/// series is an area, not a line.
fn lone(sets: Vec<Vec<f64>>) -> Vec<Vec<Vec<f64>>> {
    sets.into_iter().map(|s| vec![s.iter().map(|v| v + 1000.0).collect()]).collect()
}

/// Each set of series with its chart at three widths.
fn charts(sets: &[Vec<Vec<f64>>]) -> Vec<(Vec<Vec<f64>>, Frame)> {
    let drawn = sets.iter().flat_map(|series| {
        [66, 80, 110].map(|width| (series.clone(), draw(&csv_of(series), width)))
    });
    drawn.collect()
}

/// The dots of one series as `(dot column, dot row)`: faint or those of its
/// line.
fn dots(frame: &Frame, series: usize, faint: bool) -> Vec<(usize, usize)> {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let plot = &frame.meta.plots[0];
    let tone = if faint { Tone::Faint(series) } else { Tone::Series(series) };
    let mut lit = Vec::new();
    for row in 0..=plot.h {
        for c in 0..plot.w {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            if !matches!(cell.role, Role::Paint { fg, .. } if fg == tone) {
                continue;
            }
            let code = u32::from(cell.ch);
            for (side, bits) in BITS.iter().enumerate() {
                for (dy, bit) in bits.iter().enumerate() {
                    if (code - 0x2800) & bit != 0 {
                        lit.push((2 * c + side, row * 4 + dy));
                    }
                }
            }
        }
    }
    lit
}

/// The dot column and row of value `v` at row `i` of the data: a tick's value
/// is at the middle of its row, four dots to a row.
fn place(frame: &Frame, i: usize, v: f64) -> (usize, usize) {
    let plot = &frame.meta.plots[0];
    let y = &plot.y_scale;
    // Apple Terminal draws the dot rows of a cell at these pixels of 28, and
    // the rule of a tick's row at 16.6: the dot seen nearest to the value.
    let seen = |dot: usize| (dot / 4) as f64 + [9.9, 14.65, 19.4, 24.2][dot % 4] / 28.0;
    let height = y.pos(v) / 8.0 - 1.0 + 16.6 / 28.0;
    let off = |dot: &usize| (seen(*dot) - height).abs();
    let row = (0..y.rows() * 4).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
    (plot.x_scale.dot(i as f64), row)
}

/// Whether series `s` of `all` is drawn as a line of means: where one of the
/// plot is noisy, which here always has more values than one and a half a cell,
/// all are. A calm plot never is.
fn averages(_frame: &Frame, all: &[Vec<f64>], _s: usize) -> bool {
    (0..all.len()).any(|s| scattered(all, s))
}

/// Whether series `s` of `all` is noisy.
fn scattered(all: &[Vec<f64>], s: usize) -> bool {
    noisy(&all[s], range(all.iter().flatten()))
}

/// Where the first of the highest and of the lowest values are.
fn extremes(frame: &Frame, values: &[f64]) -> [(usize, usize); 2] {
    [f64::max, f64::min].map(|pick| {
        let v = values.iter().copied().reduce(pick).unwrap();
        let i = values.iter().position(|&w| w == v).unwrap();
        place(frame, i, v)
    })
}

#[test]
fn faint_dots_are_true_values_and_most_values_show() {
    // Faint dots are a lone noisy series' only: each of these is drawn by
    // itself.
    let (mut faint_ones, mut exact) = (0, 0);
    // The last set has few enough values to be a line through every one.
    let sparse = waves(150, &[(200.0, 20.0, 60.0, 2.0)]);
    for (series, frame) in charts(&lone([two(), three(), crossing(), sparse].concat())) {
        let plain = frame.to_plain();
        let (mut shown, mut all) = (0, 0);
        for (s, values) in series.iter().enumerate() {
            let places: Vec<(usize, usize)> =
                values.iter().enumerate().map(|(i, &v)| place(&frame, i, v)).collect();
            let near = |a: &(usize, usize), b: &(usize, usize)| a.0 == b.0 && a.1.abs_diff(b.1) <= 1;
            let faint = dots(&frame, s, true);
            if !averages(&frame, &series, s) {
                // Every value is a dot of the line.
                let line = dots(&frame, s, false);
                assert!(faint.is_empty(), "s{s}\n{plain}");
                assert!(places.iter().all(|p| line.contains(p)), "s{s}\n{plain}");
                exact += 1;
                continue;
            }
            if scattered(&series, s) {
                faint_ones += 1;
                assert!(!faint.is_empty(), "s{s}\n{plain}");
            }
            for dot in &faint {
                assert!(places.iter().any(|p| near(p, dot)), "s{s} {dot:?}\n{plain}");
            }
            let lit = [faint, dots(&frame, s, false)].concat();
            shown += places.iter().filter(|&p| lit.iter().any(|d| near(p, d))).count();
            all += places.len();
        }
        // A calm series past the limit lies close to its means: its values
        // hide under the line.
        let noise = scattered(&series, 0);
        assert!(all == 0 || !noise || shown * 100 >= all * 60, "{shown} of {all}\n{plain}");
    }
    assert!(faint_ones >= 6 && exact >= 1, "{faint_ones} noisy, {exact} exact");
}

#[test]
fn a_dense_line_is_the_mean_of_each_cell_and_a_sparse_calm_one_passes_through_every_value() {
    // Waves with little noise on them: the ends of these are kept.
    let calm = waves(365, &[(200.0, 20.0, 60.0, 2.0), (80.0, 15.0, 45.0, 2.0)]);
    // The same, few enough to be a line through every value.
    let sparse = waves(150, &[(200.0, 20.0, 60.0, 2.0), (80.0, 15.0, 45.0, 2.0)]);
    let (mut meant, mut smooth) = (0, 0);
    for (series, frame) in charts(&[two(), three(), calm, sparse]) {
        let plain = frame.to_plain();
        let plot = &frame.meta.plots[0];
        for (s, values) in series.iter().enumerate() {
            let line = dots(&frame, s, false);
            let mut held = vec![Vec::new(); plot.w];
            for (i, &v) in values.iter().enumerate() {
                held[plot.x_scale.dot(i as f64) / 2].push(v);
            }
            // The highest and lowest are dots of their own, off the line, but
            // in a noisy series, where they are values like the others.
            let noise = noisy(values, range(series.iter().flatten()));
            let apart = if noise { Vec::new() } else { extremes(&frame, values).to_vec() };
            // A noisy line does not bend to its ends, so its end cells are
            // means like any other.
            let skip = usize::from(!noise);
            let means = averages(&frame, &series, s);
            meant += usize::from(means);
            smooth += usize::from(!means);
            for (i, &v) in values.iter().enumerate().filter(|_| !means) {
                assert!(line.contains(&place(&frame, i, v)), "s{s} at {i}\n{plain}");
            }
            for (c, inside) in held.iter().enumerate().take(plot.w - skip).skip(skip).filter(|_| means) {
                let mean = inside.iter().sum::<f64>() / inside.len() as f64;
                let want = place(&frame, 0, mean).1;
                let on_line = line.iter().filter(|&d| d.0 / 2 == c && !apart.contains(d));
                let rows: Vec<usize> = on_line.map(|d| d.1).collect();
                let top = *rows.iter().min().expect(&plain);
                let bottom = *rows.iter().max().expect(&plain);
                assert!(top <= want + 1 && want <= bottom + 1, "s{s} cell {c}\n{plain}");
            }
            for i in [0, values.len() - 1].into_iter().filter(|_| !means) {
                assert!(line.contains(&place(&frame, i, values[i])), "s{s} at {i}\n{plain}");
            }
            for extreme in apart.into_iter().filter(|_| !means) {
                assert!(line.contains(&extreme), "s{s} {extreme:?}\n{plain}");
            }
        }
    }
    assert!(meant >= 6 && smooth >= 6, "{meant} of means, {smooth} not");
}

#[test]
fn lines_of_series_that_never_meet_keep_their_order() {
    for (series, frame) in charts(&[two(), three()]) {
        for upper in 0..series.len() - 1 {
            let (above, below) = (dots(&frame, upper, false), dots(&frame, upper + 1, false));
            for column in 0..2 * frame.meta.plots[0].w {
                let rows = |dots: &[(usize, usize)]| {
                    dots.iter().filter(|d| d.0 == column).map(|d| d.1).collect::<Vec<_>>()
                };
                let lowest = rows(&above).into_iter().max().expect("unbroken");
                let highest = rows(&below).into_iter().min().expect("unbroken");
                assert!(lowest < highest, "column {column}\n{}", frame.to_plain());
            }
        }
    }
}

/// Two digits, never less than `v`.
fn rounded_up(v: f64) -> f64 {
    let place = 10f64.powi(v.log10().floor() as i32 - 1);
    (v / place - 1e-9).ceil() * place
}

/// Three digits, never more than `v`: how a farthest distance is written.
fn rounded_down(v: f64) -> f64 {
    let place = 10f64.powi(v.log10().floor() as i32 - 2);
    (v / place + 1e-9).floor() * place
}

/// The farthest a value of the series lies from the mean of those in its cell,
/// two dot columns, as `place` measures them.
fn spread(frame: &Frame, series: &[Vec<f64>], place: &dyn Fn(f64) -> f64) -> f64 {
    let plot = &frame.meta.plots[0];
    let mut far = 0.0f64;
    for values in series {
        let mut held = vec![Vec::new(); plot.w];
        for (i, &v) in values.iter().enumerate() {
            held[plot.x_scale.dot(i as f64) / 2].push(v);
        }
        for cell in held.iter().filter(|c| !c.is_empty()) {
            let mean = cell.iter().sum::<f64>() / cell.len() as f64;
            far = cell.iter().fold(far, |far, &v| far.max((place(v) - place(mean)).abs()));
        }
    }
    far
}

const ONE: &str = "the line averages the points that fall in one column · faint dots are the \
                   single values";

/// The distance the last `--stats` line gives, before `unit`, of a chart whose
/// notes begin with `lead` and give none of it.
#[track_caller]
fn away(frame: &Frame, lead: &str, unit: &str) -> f64 {
    let notes = frame.meta.notes.join(" · ");
    assert!(notes.starts_with(lead) && !notes.contains("lie up to"), "{lead}: {notes}");
    let line = frame.meta.stats.last().unwrap();
    // Where the note says that a named value stands apart, so does this line.
    let own = ", but a value the chart names is a dot at its own height";
    let but = if notes.contains(own) { own } else { "" };
    let start = format!("columns: each shows the mean of the values in it{but}; a single value lies up to ");
    let rest = line
        .strip_prefix(&start)
        .unwrap_or_else(|| panic!("{line}"));
    let said = rest.strip_suffix(&format!("{unit} from what its column shows"));
    let said = said.unwrap_or_else(|| panic!("{line}"));
    said.replace(',', "").parse().unwrap_or_else(|_| panic!("{line}"))
}

/// The note that says which lines are means: each named where some are not.
fn averaged(frame: &Frame, series: &[Vec<f64>]) -> String {
    let (means, others): (Vec<usize>, Vec<usize>) =
        (0..series.len()).partition(|&s| averages(frame, series, s));
    let each = if means.len() > 1 { "each line" } else { "the line" };
    let names: Vec<String> = means.iter().map(|s| format!("s{s}")).collect();
    let who = if others.is_empty() { String::new() } else { format!("{}: ", names.join(", ")) };
    format!("{who}{each} averages the points that fall in one column")
}

#[test]
fn the_note_of_a_dense_chart_says_what_is_seen() {
    let mut told = 0;
    for (series, frame) in charts(&[two(), three(), crossing()]) {
        let n = series[0].len();
        let means: Vec<Vec<f64>> = (0..series.len())
            .filter(|&s| averages(&frame, &series, s))
            .map(|s| series[s].clone())
            .collect();
        // Long lines that cross all along are means of periods, not of columns.
        let periods = frame.meta.notes.iter().any(|n| n.contains("every point of a line is the mean of"));
        if !means.is_empty() && !periods {
            let lead = format!("{n} points each · {}", averaged(&frame, &series));
            let said = away(&frame, &lead, "");
            let want = rounded_down(spread(&frame, &means, &|v| v));
            assert!((said - want).abs() < want * 1e-9, "{said} for {want}");
            told += 1;
        }

        let one = &lone(series)[0];
        let alone = draw(&csv_of(one), 80);
        let notes = alone.meta.notes.join(" · ");
        if averages(&alone, one, 0) {
            let shows = !dots(&alone, 0, true).is_empty();
            let said = if shows { ONE } else { ONE.split(" · ").next().unwrap() };
            assert_eq!(notes, format!("{n} points · {said}"));
        } else {
            let said = format!("{n} points, every one on the line");
            assert!(notes.starts_with(&said) && !notes.contains("faint"), "{notes}");
        }
    }
    assert!(told > 0);
}

/// The distance is in points between percents, and in rows on a log scale.
#[test]
fn the_distance_of_dense_lines_is_in_points_or_rows_where_those_are_meant() {
    // Far apart, so that a log scale is taken when asked for.
    let series = waves(365, &[(900.0, 0.0, 365.0, 300.0), (200.0, 0.0, 120.0, 150.0)]);
    assert!(scattered(&series, 0) && scattered(&series, 1));
    for (unit, log) in [(Some("%"), false), (None, true)] {
        let spec = LineSpec { x: 0, ys: vec![1, 2], by: None, auto_ys: false };
        let options = Options {
            width: 80,
            surface: Surface::Colour,
            unit: unit.map(String::from),
            log,
            stats: true,
            ..Options::default()
        };
        let frame = render(&table(&csv_of(&series)), &spec, &options).unwrap();
        let y = &frame.meta.plots[0].y_scale;
        let rows = |v: f64| y.pos(v) / 8.0;
        let place: &dyn Fn(f64) -> f64 = if log { &rows } else { &|v| v };
        // A log scale's distance is in rows, two digits rounded up.
        let round = if log { rounded_up } else { rounded_down };
        let want = round(spread(&frame, &series, place));
        let word = if log { " rows" } else { " points" };
        let lead = format!("365 points each · {}", averaged(&frame, &series));
        let said = away(&frame, &lead, word);
        assert!((said - want).abs() < want * 1e-9, "{said} for {want}");
    }
}

#[test]
fn only_a_chart_of_one_series_has_faint_dots() {
    let faint = |frame: &Frame| {
        let canvas = &frame.canvas;
        (0..canvas.height)
            .flat_map(|y| canvas.row(y))
            .filter(|c| matches!(c.role, Role::Paint { fg: Tone::Faint(_), .. }))
            .count()
    };
    for (series, frame) in charts(&[two(), three(), crossing()]) {
        assert_eq!(faint(&frame), 0, "{}", frame.to_plain());
        for one in lone(series) {
            let alone = draw(&csv_of(&one), frame.canvas.width);
            let notes = alone.meta.notes.join(" · ");
            if scattered(&one, 0) {
                assert!(faint(&alone) > 20, "{}", alone.to_plain());
            } else if !averages(&alone, &one, 0) {
                assert_eq!(faint(&alone), 0, "{}", alone.to_plain());
            }
            assert_eq!(notes.contains("faint"), faint(&alone) > 0, "{notes}");
        }
    }
}

/// Flat lines are not noisy: with three values a cell or fewer they pass
/// through their values, and the note promises no faint dots and no mean. Past
/// that they are means like any other, and no faint dot is promised.
#[test]
fn long_flat_lines_pass_through_every_value() {
    for (a, b) in [(0.0, 0.0), (10.0, 20.0), (0.1, 0.7)] {
        let mut csv = String::from("x,a,b\n");
        let rows = |n: usize| (0..n).map(|i| format!("{i},{a},{b}\n")).collect::<String>();
        let past = draw(&format!("{csv}{}", rows(600)), 80).meta.notes.join(" · ");
        assert!(past.starts_with("600 points each, every one on its line"), "{past}");
        assert!(!past.contains("faint"), "{past}");
        csv.push_str(&rows(200));
        let frame = draw(&csv, 80);
        let notes = frame.meta.notes.join(" · ");
        let said = "200 points each, every one on its line";
        assert!(notes.starts_with(said), "{notes}");
        assert!(!notes.contains("faint") && !notes.contains("averages"), "{notes}");
        let stats = frame.meta.stats.join(" · ");
        assert!(!stats.contains("lies up to"), "{stats}");
    }
}

/// A series with few values beside a dense one is drawn by the same rule: the
/// note states it once, for both. Neither has faint dots.
#[test]
fn a_sparse_series_beside_a_dense_one_is_drawn_by_the_same_rule() {
    let mut csv = String::from("x,day,week\n");
    for (i, v) in two()[0].iter().enumerate() {
        let week = if i % 7 == 0 { (60 + i % 5 * 9).to_string() } else { String::new() };
        csv.push_str(&format!("{i},{v},{week}\n"));
    }
    let frame = draw(&csv, 80);
    assert!(dots(&frame, 0, true).is_empty());
    assert!(dots(&frame, 1, true).is_empty());
    let notes = frame.meta.notes.join(" · ");
    // 365 days and every seventh of them again.
    let weeks = (0..365).filter(|i| i % 7 == 0).count();
    assert_eq!(365 + weeks, 418);
    let said = "53 to 365 points a series · each line averages the points that fall in one column";
    assert!(notes.starts_with(said), "{notes}");
    assert!(!notes.contains("day:") && !notes.contains("week:"), "{notes}");
    assert!(!notes.contains("passes through every value"), "{notes}");
}

/// The text of the binary's chart of `csv`, with its escapes.
fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "always"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn panels_have_their_own_dense_lines() {
    let mut csv = String::from("x,v,of\n");
    // Short waves swing in a narrow panel; below zero too, so that no panel
    // is an area.
    let shapes = [(0.0, 10.0, 40.0, 14.0), (0.0, 8.0, 50.0, 14.0)];
    for (name, values) in ["a", "b"].iter().zip(waves(365, &shapes)) {
        for (i, v) in values.iter().enumerate() {
            csv.push_str(&format!("{i},{v},{name}\n"));
        }
    }
    let out = run("panels", &csv, &["--auto", "-x", "x", "-y", "v", "--facet", "of", "-w", "100"]);
    assert!(out.contains(&format!("38;5;{};", Theme::Ember.faint(0))), "{out}");
    let plain = strip_ansi(&out);
    let said = format!("365 points a panel · {ONE}");
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words(&plain).contains(&words(&said)), "{plain}");
    assert!(!plain.contains("lie up to"), "{plain}");
}

/// 60 values on some 65 cells, too few for means: drawn through every value,
/// two dots thick, with no faint dot.
const SPARSE: [&str; 16] = [
    " 150 ───────────────────────────────────────────────────────────────────",
    "        ⢠     ⡄    ⢰⡄    ⡼⡄       ⢠     ⡄    ⢰     ⣧        ⡄     ⡄    ⢰  a 142",
    "        ⡼⡄  ⡄⢠⢷  ⢠ ⡞⢣  ⡆ ⡇⢧ ⢸⡄    ⡜⡄ ⢠ ⢠⢷  ⢠ ⡞⡇  ⡆⢸⠘⡆ ⢸⡄   ⢠⢷  ⢠ ⢠⢳  ⡄ ⡞",
    " 125 ─⣧─⡇⢣─⢠⢣⢸⠘⡆─⡜⡆⡇⠘⡆⢰⢻⢸─⢸─⡇⠸⡄─⣧⢠⠃⢣─⡼⡆⢸⠘⡆─⡞⡆⡇⢸─⢰⢻⡼─⢸─⡇⢣──⣧⢸─⢧─⡼⡄⡜⠘⡆⢠⠻⡄⡇",
    "     ⢸ ⢷⠃⠘⡄⡜⠘⡞ ⢳ ⡇⢻  ⢳⢸ ⠇  ⣧⠇ ⢧⢸⠘⡜ ⠘⡄⡇⠸⡞ ⢣⢠⠃⢻  ⢧⢸ ⠇  ⣧⠇⠘⡄⢸⠘⡞ ⠘⡄⡇⢣⠃ ⢣⢸ ⢻",
    "     ⡜ ⠘  ⢣⠃ ⠃  ⢷⠃   ⠘⡇    ⠸  ⠸⡜ ⠃  ⢳⠃ ⠃ ⠘⡜    ⠘⡇    ⠸  ⢳⡜ ⠃  ⢳⠃⠘  ⠘⡞",
    " 100 ⠃────⠘─────⠘──────────────⠃────⠘─────⠃──────────────⠃────⠘─────⠃───",
    "",
    "",
    "  75 ───────────────────────────────────────────────────────────────────",
    "",
    "             ⡄       ⡄          ⡄       ⡄          ⡄       ⡄          ⢠",
    "  50 ⢠⠳⣤─⡜⢦⣤⡴⠛⢦⡄─⡜⢦─⡜⠘⢦──⡜⢦─⡜⠶⣤⡴⠛⢦⣤─⡜⢦⡄⡴⠛⢦──⡜⢦─⡴⠳⣤⡴⠛⠳⣤─⡜⢦⡄⡴⠛⢦⡄─⡜⢦─⢠⠳⣤⢠⠃⠳  b 51",
    "     ⡜  ⠛   ⠃  ⠘⠶⠃ ⠛   ⠳⡜  ⠛   ⠃   ⠳⠃ ⠘⠃  ⠳⣤⠃ ⠳⠃  ⠃   ⠳⠃ ⠘⠃  ⠘⢦⠃ ⠛⠃  ⠃",
    "",
    "  25 ───────────────────────────────────────────────────────────────────",
];

#[test]
fn a_series_that_is_not_dense_is_drawn_as_before() {
    let mut csv = String::from("x,a,b\n");
    for i in 0..60 {
        csv.push_str(&format!("{i},{},{}\n", 100 + (i * 37 % 23) * 2, 40 + i * 29 % 17));
    }
    // Both series are noisy, and --raw draws every value all the same.
    let a: Vec<f64> = (0..60).map(|i| (100 + (i * 37 % 23) * 2) as f64).collect();
    let b: Vec<f64> = (0..60).map(|i| (40 + i * 29 % 17) as f64).collect();
    let both = range(a.iter().chain(&b));
    assert!(noisy(&a, both) && noisy(&b, both));
    let plain = strip_ansi(&run("sparse", &csv, &["-w", "80", "--auto", "--raw"]));
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    assert!(lines.windows(SPARSE.len()).any(|w| w == SPARSE), "{plain}");
}

/// A faint tone is between the panel and its series' colour in lightness, and
/// not close to either.
#[test]
fn faint_tones_are_quieter_than_their_series_and_stand_off_the_panel() {
    for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
        // Lightness as the eye has it, near enough.
        let light = |index: u8| luminance(index).cbrt();
        let panel = light(theme.tone(Tone::Panel));
        // The ninth series has the grey of all further ones.
        for series in 0..9 {
            let part = (light(theme.faint(series)) - panel) / (light(theme.series(series)) - panel);
            assert!((0.16..=0.84).contains(&part), "{theme:?} {series}: {part}");
        }
    }
}

#[test]
fn dense_lines_with_a_named_value_say_that_it_stands_off_the_line() {
    // Two calm lines of 600 values; one of them has a lone peak, which the
    // chart marks and draws as a dot of its own, above the mean of its column.
    let csv = |peak: f64| {
        let mut csv = String::from("x,a,b\n");
        for i in 0..600 {
            let a = if i == 300 { peak } else { 10.0 + f64::from(i % 3) };
            // b has a value on every fourth row: few enough to be passed
            // through.
            let b = if i % 4 == 0 { (20 + i / 4 % 2).to_string() } else { String::new() };
            csv.push_str(&format!("{i},{a},{b}\n"));
        }
        csv
    };
    const OWN: &str = "each line averages the points that fall in one column and ends on its last \
                       value, but a value the chart names is a dot at its own height";
    let frame = draw(&csv(400.0), 80);
    let notes = frame.meta.notes.join(" · ");
    assert!(frame.meta.marks.iter().any(|m| m.label.contains("400")), "{:?}", frame.meta.marks.len());
    assert!(notes.contains(OWN), "{notes}");
    // No peak, no mark, and nothing stands off the lines.
    let frame = draw(&csv(11.0), 80);
    let notes = frame.meta.notes.join(" · ");
    assert!(frame.meta.marks.is_empty() && !notes.contains("its own height"), "{notes}");
}
