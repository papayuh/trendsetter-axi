//! A series that repeats is said to, in the sentence and in `--stats`; one that
//! does not is not. The bars of `stats::period` are held here by simulation.

mod readback;

use readback::Rng;
use trend::summary::period;

const LENGTHS: [usize; 7] = [40, 60, 100, 150, 250, 400, 600];
const SEEDS: usize = 300;
const TURN: f64 = std::f64::consts::TAU;

fn normal(rng: &mut Rng) -> f64 {
    let (a, b) = (1.0 - rng.unit(), rng.unit());
    (-2.0 * a.ln()).sqrt() * (TURN * b).cos()
}

/// Of [`SEEDS`] series of each length, at most one in a hundred has a period.
fn never(what: &str, make: impl Fn(&mut Rng, usize) -> Vec<f64>) {
    for n in LENGTHS {
        let claimed = (0..SEEDS)
            .filter(|&seed| period(&make(&mut Rng::new((n * 1000 + seed) as u64), n)).is_some())
            .count();
        println!("{what}, {n} values: {claimed} of {SEEDS}");
        assert!(claimed * 100 <= SEEDS, "{what}, {n} values: {claimed} of {SEEDS}");
    }
}

/// A walk that keeps `keep` of where it stood.
fn walk(rng: &mut Rng, n: usize, keep: f64) -> Vec<f64> {
    let mut y = 0.0;
    (0..n)
        .map(|_| {
            y = keep * y + normal(rng);
            y
        })
        .collect()
}

#[test]
fn white_noise_has_no_period() {
    never("white noise", |rng, n| (0..n).map(|_| normal(rng)).collect());
}

#[test]
fn a_random_walk_has_no_period() {
    never("random walk", |rng, n| walk(rng, n, 1.0));
}

#[test]
fn a_series_that_follows_itself_closely_has_no_period() {
    never("AR(1) 0.9", |rng, n| walk(rng, n, 0.9));
}

#[test]
fn a_straight_trend_with_noise_has_no_period() {
    never("trend", |rng, n| {
        let slope = 0.2 * (rng.unit() - 0.5);
        (0..n).map(|i| slope * i as f64 + normal(rng)).collect()
    });
}

#[test]
fn one_step_with_noise_has_no_period() {
    never("step", |rng, n| {
        let at = (n as f64 * (0.1 + 0.8 * rng.unit())) as usize;
        let height = 1.0 + 9.0 * rng.unit();
        (0..n).map(|i| normal(rng) + if i < at { 0.0 } else { height }).collect()
    });
}

#[test]
fn heavy_tails_have_no_period() {
    never("Cauchy", |rng, n| (0..n).map(|_| (TURN / 2.0 * (rng.unit() - 0.5)).tan()).collect());
    never("lognormal", |rng, n| (0..n).map(|_| 100.0 * (1.5 * normal(rng)).exp()).collect());
    never("Pareto", |rng, n| (0..n).map(|_| (1.0 - rng.unit()).powf(-1.2)).collect());
}

/// Stairs of 3 to 12 steps with noise of up to a third of a step: their only
/// way back is the noise, or once, at the top. Off the line that fits them,
/// even stairs are a sawtooth all the same.
fn stairs(rng: &mut Rng, n: usize, even: bool, levels: impl Fn(usize, usize) -> usize) -> Vec<f64> {
    let steps = rng.between(3, 12);
    let noise = rng.unit() / 3.0;
    let mut cuts: Vec<usize> = (1..steps).map(|k| if even { k * n / steps } else { rng.below(n) }).collect();
    cuts.sort_unstable();
    (0..n)
        .map(|i| {
            let step = cuts.iter().filter(|&&c| c <= i).count();
            100.0 + 10.0 * (levels(step, steps) as f64 + noise * normal(rng))
        })
        .collect()
}

#[test]
fn stairs_up_or_down_have_no_period() {
    for even in [true, false] {
        never(&format!("stairs up, even {even}"), |rng, n| stairs(rng, n, even, |step, _| step));
        never(&format!("stairs down, even {even}"), |rng, n| stairs(rng, n, even, |step, of| of - step));
    }
}

#[test]
fn stairs_up_and_then_down_have_no_period() {
    for even in [true, false] {
        never(&format!("stairs up and down, even {even}"), |rng, n| {
            stairs(rng, n, even, |step, of| step.min(of - 1 - step))
        });
    }
}

/// A ramp that starts over does repeat, and may be said to: how often it is.
#[test]
fn a_sawtooth_ramp_repeats() {
    for n in LENGTHS {
        let mut found = 0;
        for seed in 0..SEEDS {
            let mut rng = Rng::new((n * 1000 + seed) as u64);
            let turn = rng.between(6, n / 4);
            let values: Vec<f64> =
                (0..n).map(|i| (i % turn) as f64 / turn as f64 + 0.05 * normal(&mut rng)).collect();
            found += usize::from(period(&values).is_some_and(|p| p.lag.abs_diff(turn) * 10 <= turn));
        }
        println!("sawtooth, {n} values: {found} of {SEEDS}");
        assert!(found * 10 >= SEEDS * 9, "{n}: {found}");
    }
}

/// A sine of any period from 6 to a quarter of the data, with noise of half its
/// height: found within a tenth, nine times in ten. On a slope, which can leave
/// it hardly any way back, fewer are.
#[test]
fn a_noisy_sine_is_found() {
    let series = 1000;
    for (slope, least) in [(0.0, 900), (1.0, 750)] {
        for n in LENGTHS {
            let mut rng = Rng::new(n as u64);
            let (mut near, mut far) = (0, 0);
            for _ in 0..series {
                let turn = 6.0 + rng.unit() * (n as f64 / 4.0 - 6.0);
                let start = rng.unit() * TURN;
                let climb = slope * rng.unit() * 4.0 * (rng.unit() - 0.5) / turn;
                let values: Vec<f64> = (0..n)
                    .map(|i| {
                        let wave = (TURN * i as f64 / turn + start).sin();
                        wave + 0.5 * normal(&mut rng) + climb * i as f64
                    })
                    .collect();
                if let Some(found) = period(&values) {
                    if (found.lag as f64 - turn).abs() <= 0.1 * turn {
                        near += 1;
                    } else {
                        far += 1;
                    }
                }
            }
            println!("sine, slope {slope}, {n} values: {near} near, {far} far of {series}");
            assert!(near >= least, "{n}: {near}");
            assert!(far * 20 <= series, "{n}: {far}");
        }
    }
}

/// A cycle of 9.6 years, its height varying, on a scale of orders of magnitude.
fn lynx(seed: u64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    (0..114)
        .map(|i| {
            let wave = (TURN * f64::from(i) / 9.6).sin();
            (6.7 + 1.5 * wave + 0.4 * normal(&mut rng)).exp().round()
        })
        .collect()
}

/// Twelve months of a season on a rising level.
fn seasons() -> Vec<f64> {
    let mut rng = Rng::new(12);
    (0..144)
        .map(|i| {
            let wave = (TURN * f64::from(i) / 12.0).sin();
            (100.0 + 2.5 * f64::from(i) + (20.0 + 0.3 * f64::from(i)) * wave + 6.0 * normal(&mut rng)).round()
        })
        .collect()
}

#[test]
fn a_cycle_of_about_ten_years_is_found() {
    for seed in 0..50 {
        let lag = period(&lynx(seed)).map(|p| p.lag);
        assert!(lag.is_some_and(|l| (9..=11).contains(&l)), "seed {seed}: {lag:?}");
    }
}

/// Thousands of airline passengers a month, 1949 to 1960: a season that grows
/// on a level that climbs.
#[rustfmt::skip]
const PASSENGERS: [f64; 144] = [
    112.0, 118.0, 132.0, 129.0, 121.0, 135.0, 148.0, 148.0, 136.0, 119.0, 104.0, 118.0,
    115.0, 126.0, 141.0, 135.0, 125.0, 149.0, 170.0, 170.0, 158.0, 133.0, 114.0, 140.0,
    145.0, 150.0, 178.0, 163.0, 172.0, 178.0, 199.0, 199.0, 184.0, 162.0, 146.0, 166.0,
    171.0, 180.0, 193.0, 181.0, 183.0, 218.0, 230.0, 242.0, 209.0, 191.0, 172.0, 194.0,
    196.0, 196.0, 236.0, 235.0, 229.0, 243.0, 264.0, 272.0, 237.0, 211.0, 180.0, 201.0,
    204.0, 188.0, 235.0, 227.0, 234.0, 264.0, 302.0, 293.0, 259.0, 229.0, 203.0, 229.0,
    242.0, 233.0, 267.0, 269.0, 270.0, 315.0, 364.0, 347.0, 312.0, 274.0, 237.0, 278.0,
    284.0, 277.0, 317.0, 313.0, 318.0, 374.0, 413.0, 405.0, 355.0, 306.0, 271.0, 306.0,
    315.0, 301.0, 356.0, 348.0, 355.0, 422.0, 465.0, 467.0, 404.0, 347.0, 305.0, 336.0,
    340.0, 318.0, 362.0, 348.0, 363.0, 435.0, 491.0, 505.0, 404.0, 359.0, 310.0, 337.0,
    360.0, 342.0, 406.0, 396.0, 420.0, 472.0, 548.0, 559.0, 463.0, 407.0, 362.0, 405.0,
    417.0, 391.0, 419.0, 461.0, 472.0, 535.0, 622.0, 606.0, 508.0, 461.0, 390.0, 432.0,
];

#[test]
fn the_airline_season_is_found() {
    assert_eq!(period(&PASSENGERS).map(|p| p.lag), Some(12));
}

#[test]
fn a_season_on_a_rising_trend_is_found() {
    assert_eq!(period(&seasons()).map(|p| p.lag), Some(12));
}

/// A bundle size with two lasting changes.
fn two_steps() -> Vec<f64> {
    let mut rng = Rng::new(3);
    (0..140)
        .map(|i| {
            let level = match i {
                0..=59 => 414.0,
                60..=99 => 602.0,
                _ => 459.0,
            };
            level + 0.3 * f64::from(i) + normal(&mut rng)
        })
        .collect()
}

/// Deaths by year: most small, a few thousands of times as large.
fn disasters() -> Vec<f64> {
    let mut rng = Rng::new(1900);
    (0..117)
        .map(|i| {
            let usual = (8.0 + 1.2 * normal(&mut rng)).exp();
            (if i % 17 == 5 { usual * 500.0 } else { usual }).round()
        })
        .collect()
}

#[test]
fn steps_and_rare_disasters_are_no_cycle() {
    assert_eq!(period(&two_steps()), None);
    assert_eq!(period(&disasters()), None);
}

#[test]
fn too_few_values_have_no_period() {
    let wave: Vec<f64> = (0..23).map(|i| (TURN * f64::from(i) / 4.0).sin()).collect();
    assert_eq!(period(&wave), None);
}

/// Standard output of `trend line` on `csv`.
fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/cycles-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "never"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // Joined, as a sentence wraps.
    String::from_utf8(out.stdout).unwrap()
}

fn yearly(values: &[f64]) -> String {
    let rows: String = values.iter().enumerate().map(|(i, v)| format!("{},{v}\n", 1821 + i)).collect();
    format!("year,trapped\n{rows}")
}

fn monthly(values: &[f64]) -> String {
    let rows: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| format!("{}-{:02},{v}\n", 1949 + i / 12, i % 12 + 1))
        .collect();
    format!("month,passengers\n{rows}")
}

fn said(out: &str) -> (bool, bool) {
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (words.contains(" and repeats about every ") || words.contains("; repeats about every "), words.contains(" cycle: repeats about every "))
}

#[test]
fn the_sentence_and_the_stats_line_come_together_or_not_at_all() {
    let cases = [
        ("lynx", yearly(&lynx(1)), true),
        ("seasons", monthly(&seasons()), true),
        ("steps", yearly(&two_steps()), false),
        ("disasters", yearly(&disasters()), false),
    ];
    for (name, csv, repeats) in cases {
        for extra in [&[][..], &["--log"][..]] {
            let args = [&["--stats", "-w", "100"][..], extra].concat();
            let out = run(name, &csv, &args);
            let (sentence, stats) = said(&out);
            assert_eq!(stats, repeats, "{name} {extra:?}\n{out}");
            // Where it also rose or fell, that is the one fact told.
            let moved = out.contains("passengers rose ");
            assert_eq!(sentence, repeats && !moved, "{name} {extra:?}\n{out}");
        }
    }
    let out = run("lynx-words", &yearly(&lynx(1)), &["--stats", "-w", "100"]);
    assert!(out.contains("trapped cycle: repeats about every 10 years (autocorrelation of the logs 0."), "{out}");
    let out = run("season-words", &monthly(&seasons()), &["--stats", "-w", "100"]);
    assert!(out.contains("repeats about every 12 months (autocorrelation 0."), "{out}");
}

#[test]
fn a_narrow_card_drops_the_clause_whole() {
    for width in 24..=100 {
        let out = run("narrow", &monthly(&seasons()), &["-w", &width.to_string()]);
        let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words.contains("repeats"), words.contains("repeats about every 12 months"), "{width}\n{out}");
    }
}

#[test]
fn gaps_uneven_steps_and_several_series_say_nothing() {
    let full = monthly(&seasons());
    let lines: Vec<&str> = full.lines().collect();
    let mut missing = lines.clone();
    missing.remove(40);
    let mut blank = lines.clone();
    blank[40] = "1952-04,";
    let two: Vec<String> = lines.iter().enumerate().map(|(i, l)| match i {
        0 => format!("{l},other"),
        _ => format!("{l},{}", l.split(',').nth(1).unwrap()),
    }).collect();
    let cases = [("missing", missing.join("\n")), ("blank", blank.join("\n")), ("two", two.join("\n"))];
    for (name, csv) in cases {
        let out = run(name, &csv, &["--stats", "-w", "100"]);
        assert_eq!(said(&out), (false, false), "{name}\n{out}");
    }
}
