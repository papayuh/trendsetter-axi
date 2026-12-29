//! What a chart must not hide or garble: the one spike in a long series, a daily
//! wave, hours given as numbers, a unit that is a phrase, and names that carry
//! a figure of their own.

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], csv: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["-w", "84"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The text of a chart, without its colours.
fn bare(out: &str) -> String {
    let mut text = String::new();
    let mut rest = out;
    while let Some(at) = rest.find("\u{1b}[") {
        text.push_str(&rest[..at]);
        rest = &rest[at + rest[at..].find('m').unwrap() + 1..];
    }
    text + rest
}

/// Readings every `step` minutes from Dec 1: `at(i)`, and `odd` at one place.
fn readings(n: usize, step: usize, odd: Option<(usize, f64)>, at: impl Fn(usize) -> f64) -> String {
    let mut csv = String::from("time,mem_used\n");
    for i in 0..n {
        let minute = i * step;
        let v = odd.filter(|o| o.0 == i).map_or_else(|| at(i), |o| o.1);
        csv.push_str(&format!(
            "2026-12-{:02} {:02}:{:02},{v:.1}\n",
            1 + minute / 1440,
            minute / 60 % 24,
            minute % 60
        ));
    }
    csv
}

/// Noise from -1 to 1 that is the same in every run.
fn noise(i: usize) -> f64 {
    let x = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    ((x ^ (x >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 40) as f64 / 8_388_608.0 - 1.0
}

/// The columns of the plot in which every row from the first to the last lit
/// one is lit, and that are lit over `least` rows or more.
fn upright(out: &str, least: usize) -> usize {
    let rows: Vec<Vec<char>> = bare(out).lines().map(|l| l.chars().collect()).collect();
    let lit = |r: usize, c: usize| rows[r].get(c).is_some_and(|g| ('\u{2801}'..='\u{28ff}').contains(g));
    let widest = rows.iter().map(Vec::len).max().unwrap();
    (0..widest)
        .filter(|&c| {
            let held: Vec<usize> = (0..rows.len()).filter(|&r| lit(r, c)).collect();
            held.len() >= least && held.windows(2).all(|w| w[1] == w[0] + 1)
        })
        .count()
}

#[test]
fn the_only_spike_is_told_marked_and_reached_by_the_line() {
    // A daily sawtooth from 60 to 85, and one reading of 97 low on it.
    let saw = |i: usize| 60.0 + 25.0 * (i % 288) as f64 / 288.0 + noise(i);
    let csv = readings(2012, 5, Some((1200, 97.0)), saw);
    let out = run(&["line", "--auto", "--color", "never", "--better", "lower"], &csv);
    assert!(out.contains("peaked at 97 on Dec 5, 04:00; otherwise 59"), "{out}");
    assert!(out.contains(", no clear trend"), "{out}");
    assert!(!out.contains(" 0 ·"), "an axis from zero: {out}");
    assert!(out.contains("peak 97"), "{out}");
    assert!(!out.contains("worse") && !out.contains("mean of each"), "{out}");
    // One far value among many that jump: the coloured line goes all the way.
    let csv = readings(1500, 10, Some((903, 480.0)), |i| 240.0 + 40.0 * noise(i));
    let out = run(&["line", "--auto", "--color", "always", "--theme", "ember"], &csv);
    assert_eq!(strokes(&out), 1, "{}", bare(&out));
}

#[test]
fn a_daily_wave_is_told_by_its_extreme_not_by_its_ends() {
    let wave = |i: usize| 300.0 + 120.0 * ((i as f64 / 96.0 - 0.3) * std::f64::consts::TAU).sin() + 5.0 * noise(i);
    let mut csv = readings(96 * 9, 15, None, |i| wave(i) + i as f64 * 0.01);
    // A missing row, as real logs have.
    csv = csv.lines().enumerate().filter(|l| l.0 != 200).map(|l| format!("{}\n", l.1)).collect();
    let out = run(&["line", "--color", "never"], &csv);
    let head: String = out.lines().take(4).collect::<Vec<_>>().join(" ");
    assert!(head.contains("goes up and down each day: highest "), "{out}");
    assert!(!head.contains("rose") && !head.contains("no clear change"), "{out}");
}

#[test]
fn hours_given_as_numbers_are_written_as_hours() {
    let mut bars = String::from("hour,complaints\n");
    let mut grid = String::from("hour,weekday,complaints\n");
    for h in 0..24 {
        let v = if h == 23 { 55 } else { 10 + h * 7 % 13 };
        bars.push_str(&format!("{h},{v}\n"));
        for (d, day) in ["Mon", "Tue", "Wed"].iter().enumerate() {
            grid.push_str(&format!("{h},{day},{}\n", v + d));
        }
    }
    let out = run(&["bar", "--color", "never"], &bars);
    assert!(out.contains("23:00 is highest at 55") && !out.contains("highest 23"), "{out}");
    let out = run(&["heat", "-x", "hour", "-y", "weekday", "-z", "complaints", "--color", "never"], &grid);
    assert!(out.contains("Wed, 23:00"), "{out}");
    // Hours worked are no time of day.
    let out = run(&["bar", "--color", "never"], "hours,people\n1,4\n2,9\n3,2\n");
    assert!(!out.contains(":00"), "{out}");
}

#[test]
fn a_unit_that_is_a_phrase_is_said_once() {
    let bars = "shop,visits\nNorth,120\nSouth,90\nEast,44\n";
    let unit = "visits a day";
    let out = run(&["bar", "--unit", unit, "--title", "Shops", "--color", "never"], bars);
    assert_eq!(out.matches(unit).count(), 1, "{out}");
    let line = readings(300, 60, None, |i| 100.0 + i as f64 + 4.0 * noise(i));
    let out = run(&["line", "--unit", "calls per shift", "--color", "never"], &line);
    assert_eq!(out.matches("calls per shift").count(), 1, "{out}");
}

#[test]
fn a_figure_in_a_name_is_left_out_of_the_sentence() {
    let csv = "item,kg\n\"Pizza slice, 18% of all\",11.83\n\"Salad, 9% of all\",6.1\n\"Hull, 40 of 4,100\",2\n";
    let out = run(&["bar", "--color", "never"], csv);
    assert!(out.contains("Pizza slice is highest at 11.83"), "{out}");
    // The bar itself keeps its whole name.
    assert!(out.contains("Pizza slice, 18% of all  "), "{out}");
    let csv = "place,kg\n\"Springfield, Ohio\",11\n\"Salem, Oregon\",6\n";
    let out = run(&["bar", "--color", "never"], csv);
    assert!(out.contains("Springfield, Ohio is "), "{out}");
}

#[test]
fn a_mean_is_rounded_once() {
    // From Oct 10 on the values average 27,033.45: 27,033 and not 27,034.
    let mut csv = String::from("date,p95\n");
    for i in 0..10 {
        csv.push_str(&format!("2026-09-{:02},{}\n", 10 + i, 24_900 + i * 16));
    }
    for i in 0..20 {
        csv.push_str(&format!("2026-10-{:02},{}\n", 10 + i, 27_033 + usize::from(i < 9)));
    }
    let out = run(&["line", "--mark", "2026-10-10=deploy", "--color", "never"], &csv);
    assert!(out.contains("27,033 from then on"), "{out}");
}

#[test]
fn one_stray_value_inside_the_range_is_not_hidden_in_daily_means() {
    // A slow rise from 200 to 220, and one reading of 201 late on it.
    let csv = readings(1500, 10, Some((1100, 201.0)), |i| 200.0 + i as f64 / 75.0 + noise(i));
    let out = run(&["line", "--auto", "--color", "always", "--theme", "ember"], &csv);
    assert!(!bare(&out).contains("mean of each"), "{}", bare(&out));
    assert!(upright(&out, 6) >= 1, "{}", bare(&out));
}

#[test]
fn a_spike_of_several_readings_is_one_thick_stroke_from_the_line() {
    // Half an hour at 95 on a sawtooth: the shape of a memory log.
    let saw = |i: usize| match i {
        985..=990 => 95.0 + noise(i),
        _ => 58.0 + 25.0 * (i % 288) as f64 / 288.0 + 3.0 * noise(i),
    };
    let csv = readings(2012, 5, None, saw);
    let out = run(&["line", "--auto", "--unit", "%", "--color", "always", "--theme", "ember"], &csv);
    assert!(bare(&out).contains("mem used peaked at 9"), "{}", bare(&out));
    assert!(!bare(&out).contains(" 0% "), "{}", bare(&out));
    assert_eq!(strokes(&out), 1, "{}", bare(&out));
    // Plain text: the line itself goes up to it and comes back.
    let out = run(&["line", "--auto", "--unit", "%", "--color", "never"], &csv);
    assert!(out.lines().filter(|l| l.contains("││")).count() >= 4, "{out}");
}

/// The cells wholly lit on three rows or more in one column: thick strokes.
fn strokes(out: &str) -> usize {
    // The event drawn again below is a plot of its own.
    let rows: Vec<Vec<char>> =
        bare(out).lines().take_while(|l| !l.contains("the event, ")).map(|l| l.chars().collect()).collect();
    let widest = rows.iter().map(Vec::len).max().unwrap();
    let full = |r: &Vec<char>, c: usize| r.get(c) == Some(&'\u{28ff}');
    (0..widest).filter(|&c| rows.windows(3).any(|w| w.iter().all(|r| full(r, c)))).count()
}

#[test]
fn two_hundred_noisy_series_are_no_combs() {
    let draw = |seed: usize| {
        let n = 200 + seed * 37 % 1800;
        let at = |i: usize| {
            let k = i + seed * 10_007;
            let e = noise(k);
            match seed % 5 {
                0 => 50.0 + 20.0 * e,
                // Sums of draws, near a bell.
                1 => 50.0 + 5.0 * (e + noise(k + 1) + noise(k + 2) + noise(k + 3)),
                // Long tails upwards.
                2 => 20.0 * (2.5 * e).exp(),
                3 => 60.0 + 20.0 * (i as f64 / 45.0).sin() + 6.0 * e,
                _ => 40.0 + 30.0 * (i % 144) as f64 / 144.0 + 3.0 * e + if noise(k + 7) > 0.97 { 40.0 } else { 0.0 },
            }
        };
        let out = run(&["line", "--color", "always", "--theme", "ember"], &readings(n, 10, None, at));
        (seed, strokes(&out), bare(&out))
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> =
            (0..4).map(|w| scope.spawn(move || (0..50).map(|i| draw(i * 4 + w)).collect::<Vec<_>>())).collect();
        for (seed, count, chart) in workers.into_iter().flat_map(|w| w.join().unwrap()) {
            // A line through every value of a noisy series is steep all over.
            assert!(count <= 9 || !chart.contains("the line averages"), "series {seed} has {count} strokes\n{chart}");
        }
    });
}
