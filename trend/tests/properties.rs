//! Random data, read back from the drawn text.

mod readback;

use std::collections::HashSet;

use readback::*;
use trend::canvas::{Resolution, Role};
use trend::chart::Options;
use trend::data::json::{parse, Json};
use trend::frame::{Frame, PlotMeta};
use trend::width::str_width;

const CASES: u64 = 320;

struct Case {
    seed: u64,
    csv: String,
    options: Options,
    /// Each series as `(x, y)` sorted by x.
    series: Vec<Vec<(f64, Option<f64>)>>,
}

/// What kind of values a case uses.
fn value_maker(rng: &mut Rng, log: bool) -> Box<dyn FnMut(&mut Rng) -> f64> {
    let magnitude = 10f64.powi(rng.below(22) as i32 - 9);
    let style = rng.below(if log { 3 } else { 6 });
    let mut walk = magnitude * (1.0 + rng.unit());
    match style {
        // All equal.
        0 => Box::new(move |_| magnitude),
        // Positive noise.
        1 => Box::new(move |r| magnitude * (0.001 + r.unit() * 9.0)),
        // A positive walk.
        2 => Box::new(move |r| {
            walk *= 0.9 + r.unit() * 0.2;
            walk
        }),
        // Both signs.
        3 => Box::new(move |r| magnitude * (r.unit() - 0.5)),
        // Negative only.
        4 => Box::new(move |r| -magnitude * (1.0 + r.unit())),
        // A narrow band far from zero.
        _ => Box::new(move |r| magnitude * (1000.0 + r.unit())),
    }
}

fn case(seed: u64, series_count: usize, log: bool) -> Case {
    let mut rng = Rng::new(seed);
    let width = rng.between(40, 200);
    let n = match rng.below(4) {
        0 => rng.between(1, 4),
        1 => rng.between(1, 60),
        2 => rng.between(1, 500),
        _ => rng.between(1, 3000),
    };
    let null_rate = if rng.chance(0.5) {
        0.0
    } else {
        rng.unit() * 0.4
    };
    let x_kind = rng.below(3);
    let mut make = value_maker(&mut rng, log);

    let mut x = 0.0;
    let step = 10f64.powi(rng.below(6) as i32 - 2);
    let mut rows: Vec<(String, f64, Vec<Option<f64>>)> = (0..n)
        .map(|i| {
            let (text, value) = match x_kind {
                // Increasing numbers with uneven spacing.
                0 => {
                    x += step * (0.1 + rng.unit() * 3.0);
                    (x.to_string(), x)
                }
                // Minutes.
                1 => {
                    let ms = 1_790_000_000_000i64 + i as i64 * 60_000 * 7;
                    let d = trend::time::DateTime::from_ms(ms);
                    let text = format!(
                        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                        d.year, d.month, d.day, d.hour, d.minute, d.second
                    );
                    (text, ms as f64)
                }
                // Days.
                _ => {
                    let ms = (18_000 + i as i64 * 3) * trend::time::DAY_MS;
                    let d = trend::time::DateTime::from_ms(ms);
                    let text = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
                    (text, ms as f64)
                }
            };
            let ys = (0..series_count)
                .map(|_| (!rng.chance(null_rate)).then(|| make(&mut rng)))
                .collect();
            (text, value, ys)
        })
        .collect();
    // Every series needs a value somewhere.
    let keep = rng.below(n);
    for y in &mut rows[keep].2 {
        if y.is_none() {
            *y = Some(make(&mut rng));
        }
    }
    let series = (0..series_count)
        .map(|s| rows.iter().map(|r| (r.1, r.2[s])).collect())
        .collect();
    // Rows may arrive in any order.
    if rng.chance(0.3) {
        for i in (1..rows.len()).rev() {
            rows.swap(i, rng.below(i + 1));
        }
    }
    let mut csv = String::from("x");
    for s in 0..series_count {
        csv.push_str(&format!(",s{s}"));
    }
    csv.push('\n');
    for (text, _, ys) in &rows {
        csv.push_str(text);
        for y in ys {
            csv.push(',');
            if let Some(y) = y {
                csv.push_str(&y.to_string());
            }
        }
        csv.push('\n');
    }
    let options = Options {
        // These read the lines back: a random race must not turn into gaps.
        no_gap: true,
        // And every value of them, not the means of periods.
        raw: true,
        width,
        height: rng.chance(0.3).then(|| rng.between(8, 50)),
        log,
        ..Options::default()
    };
    Case {
        seed,
        csv,
        options,
        series,
    }
}

impl Case {
    fn context(&self) -> String {
        let head: Vec<&str> = self.csv.lines().take(12).collect();
        format!(
            "seed={} marks={:?} width={} height={:?} log={} rows={}\n{}",
            self.seed,
            self.options.marks,
            self.options.width,
            self.options.height,
            self.options.log,
            self.csv.lines().count() - 1,
            head.join("\n")
        )
    }
}

/// Every case in both resolutions.
fn cases(log: bool, series: impl Fn(u64) -> usize) -> impl Iterator<Item = (Case, Frame)> {
    BOTH.into_iter()
        .flat_map(|marks| (0..CASES).map(move |i| (marks, i)))
        .map(move |(marks, i)| {
            let seed = i + if log { 100_000 } else { 0 };
            let mut c = case(seed, series(i), log);
            c.options.marks = marks;
            let frame = draw(&c.csv, &c.options);
            (c, frame)
        })
}

fn truth(plot: &PlotMeta, x: f64, y: f64) -> (f64, f64) {
    (plot.x_scale.pos(x), plot.y_scale.pos(y))
}

/// Every dot inside the box of some pair of consecutive points, ±half a dot.
fn allowed_dots(plot: &PlotMeta, series: &[Vec<(f64, Option<f64>)>]) -> HashSet<(usize, usize)> {
    let mut allowed = HashSet::new();
    let mut add = |a: (f64, f64), b: (f64, f64)| {
        let span = |p: f64, q: f64| {
            let lo = (p.min(q) - 1.0 - 1e-6).ceil().max(0.0) as usize;
            let hi = (p.max(q) + 1e-6).floor().max(0.0) as usize;
            lo..=hi
        };
        for i in span(a.0, b.0) {
            for j in span(a.1, b.1) {
                allowed.insert((i, j));
            }
        }
    };
    let mut lone = Vec::new();
    for points in series {
        let at = |i: usize| {
            let (x, y) = *points.get(i)?;
            Some(truth(plot, x, y?))
        };
        for i in 0..points.len() {
            let Some(here) = at(i) else {
                continue;
            };
            let before = i.checked_sub(1).and_then(at);
            add(before.unwrap_or(here), here);
            if before.is_none() && at(i + 1).is_none() {
                lone.push(here);
            }
        }
    }
    // A lone point is a dash: one more pixel column in its cell, and in
    // braille the other dot row of its half cell.
    for (px, py) in lone {
        let near = |v: f64| {
            let low = (v - 1.0 - 1e-6).ceil().max(0.0) as usize;
            let high = (v + 1e-6).floor().max(0.0) as usize;
            low..=high
        };
        for i in near(px) {
            for j in near(py) {
                allowed.extend([(i, j), (i ^ 1, j)]);
                if plot.y_scale.marks == Resolution::Braille {
                    allowed.extend([(i, j ^ 1), (i ^ 1, j ^ 1)]);
                }
            }
        }
    }
    allowed
}

fn check_marks(c: &Case, frame: &Frame) {
    // Dots only: strokes and ribbons are read back in `ribbons.rs`.
    if c.options.marks != Resolution::Braille {
        return;
    }
    let plain = frame.to_plain();
    let plot = &frame.meta.plots[0];
    let grid = grid(&plain);
    let lit = dots(&grid, plot);
    let drawn = || c.series.iter().flatten().filter_map(|&(x, y)| Some((x, y?)));

    // The scale covers exactly the data.
    let min = drawn().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max = drawn().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(
        (plot.x_scale.min, plot.x_scale.max),
        (min, max),
        "{}",
        c.context()
    );

    // 1. Every point has a dot within half a dot of its true place.
    for (x, y) in drawn() {
        let (px, py) = truth(plot, x, y);
        assert!(
            py >= -1e-6 && py <= ((plot.h + 1) * plot.y_scale.marks.rows()) as f64 + 1e-6,
            "point off the scale\n{}",
            c.context()
        );
        let near = |v: f64| {
            let low = (v - 1.0 - 1e-6).ceil().max(0.0) as usize;
            let high = (v + 1e-6).floor().max(0.0) as usize;
            low..=high
        };
        let found = near(px).any(|i| {
            near(py).any(|j| {
                lit.contains(&(i, j))
                    && (i as f64 + 0.5 - px).abs() <= 0.5 + 1e-6
                    && (j as f64 + 0.5 - py).abs() <= 0.5 + 1e-6
            })
        });
        // Where one of several lines stamps its mark, the mark stands for the
        // dots of that cell.
        let rows = plot.y_scale.marks.rows();
        let stamped = c.series.len() > 1
            && near(px).any(|i| {
                near(py).any(|j| {
                    let cell = grid.get(plot.y - 1 + j / rows).and_then(|r| r.get(plot.x + i / 2));
                    cell.is_some_and(|ch| "ox#@%&=$*^~".contains(*ch))
                })
            });
        assert!(
            found || stamped,
            "no dot for ({x}, {y}) at dot ({px}, {py})\n{}\n{plain}",
            c.context()
        );
    }

    // 2. No ink is invented.
    let allowed = allowed_dots(plot, &c.series);
    for dot in &lit {
        assert!(
            allowed.contains(dot),
            "stray dot {dot:?}\n{}\n{plain}",
            c.context()
        );
    }
}

#[test]
fn every_point_is_drawn_and_nothing_else() {
    for (c, frame) in cases(false, |i| 1 + (i % 4 == 3) as usize * 2) {
        check_marks(&c, &frame);
    }
}

#[test]
fn log_scale_points() {
    for (c, frame) in cases(true, |i| 1 + (i % 5 == 4) as usize) {
        check_marks(&c, &frame);
    }
}

#[test]
fn gaps_stay_gaps() {
    let mut checked = 0;
    let dotted = cases(false, |_| 1).filter(|(c, _)| c.options.marks == Resolution::Braille);
    for (c, frame) in dotted {
        let plain = frame.to_plain();
        let plot = &frame.meta.plots[0];
        let lit = dots(&grid(&plain), plot);
        let columns: HashSet<usize> = lit.iter().map(|d| d.0).collect();
        let mut before: Option<(f64, bool)> = None;
        let mut broken = false;
        let points = &c.series[0];
        let has = |i: usize| points.get(i).is_some_and(|p| p.1.is_some());
        for (i, &(x, y)) in points.iter().enumerate() {
            if y.is_none() {
                broken = before.is_some();
                continue;
            }
            let here = plot.x_scale.pos(x);
            let lone = !(i > 0 && has(i - 1)) && !has(i + 1);
            if let (true, Some((last, last_lone))) = (broken, before) {
                let reach = |lone: bool| if lone { 1.5 } else { 0.5 };
                for column in 0..plot.w * 2 {
                    let centre = column as f64 + 0.5;
                    if centre > last + reach(last_lone) + 1e-6
                        && centre < here - reach(lone) - 1e-6
                    {
                        checked += 1;
                        assert!(
                            !columns.contains(&column),
                            "ink in a gap, column {column}\n{}\n{plain}",
                            c.context()
                        );
                    }
                }
            }
            broken = false;
            before = Some((here, lone));
        }
    }
    assert!(checked > 50, "only {checked} gap columns were checked");
}

#[test]
fn y_ticks_are_exact_and_round() {
    for (c, frame) in cases(false, |_| 1) {
        let plain = frame.to_plain();
        let plot = &frame.meta.plots[0];
        let scale = &plot.y_scale;
        let labels = y_labels(&grid(&plain), plot);
        assert_eq!(
            labels.len(),
            scale.ticks.len(),
            "{}\n{plain}",
            c.context()
        );
        assert!(labels.len() >= 2);
        let span = scale.hi - scale.lo;
        for &(row, v) in &labels {
            let edge = scale.hi - span * row as f64 / plot.h as f64;
            let tolerance = 1e-9 * span + 4.0 * f64::EPSILON * v.abs();
            assert!(
                (edge - v).abs() <= tolerance,
                "label {v} on a row edge of {edge}\n{}\n{plain}",
                c.context()
            );
        }
        let step = (labels[0].1 - labels[labels.len() - 1].1) / (labels.len() - 1) as f64;
        let mantissa = step / 10f64.powf((step.log10() + 1e-9).floor());
        assert!(
            [1.0, 2.0, 2.5, 5.0]
                .iter()
                .any(|m| (mantissa - m).abs() < 1e-3),
            "step {step}\n{}\n{plain}",
            c.context()
        );
        for pair in labels.windows(2) {
            let gap = pair[0].1 - pair[1].1;
            assert!(
                (gap - step).abs() <= 1e-3 * step,
                "uneven ticks\n{}\n{plain}",
                c.context()
            );
        }
        for &(_, v) in &labels {
            let k = v / step;
            assert!(
                (k - k.round()).abs() <= 1e-9 * k.abs().max(1.0) + 1e-3,
                "{v} is not a multiple of {step}\n{}",
                c.context()
            );
        }
    }
}

#[test]
fn log_ticks_are_true() {
    for (c, frame) in cases(true, |_| 1) {
        let plain = frame.to_plain();
        let plot = &frame.meta.plots[0];
        let scale = &plot.y_scale;
        let per_row = (scale.hi - scale.lo) / plot.h as f64;
        let labels = y_labels(&grid(&plain), plot);
        assert_eq!(
            labels.len(),
            scale.ticks.len(),
            "{}\n{plain}",
            c.context()
        );
        for (row, v) in labels {
            let off = (scale.hi - v.log10()) / per_row - row as f64;
            let power = (v.log10() - v.log10().round()).abs() < 1e-9;
            let limit = if power { 1e-9 } else { 0.25 };
            assert!(
                off.abs() <= limit,
                "label {v} is {off} rows off\n{}\n{plain}",
                c.context()
            );
        }
    }
}

#[test]
fn x_ticks_are_where_they_say() {
    for (c, frame) in cases(false, |_| 1) {
        let plain = frame.to_plain();
        let plot = &frame.meta.plots[0];
        let marks = x_marks(&grid(&plain), plot);
        assert_eq!(
            marks.len(),
            plot.x_ticks.len(),
            "{}\n{plain}",
            c.context()
        );
        assert!(!marks.is_empty(), "no x tick\n{}\n{plain}", c.context());
        let numeric = c.csv.lines().nth(1).is_some_and(|l| {
            l.split(',')
                .next()
                .is_some_and(|x| x.parse::<f64>().is_ok())
        });
        for ((position, label), tick) in marks.iter().zip(&plot.x_ticks) {
            assert_eq!(label, &tick.label, "{}\n{plain}", c.context());
            // A numeric label is read back; a time one comes from Meta.
            let value = if numeric && plot.x_scale.max > plot.x_scale.min {
                parse_label(label).expect("numeric tick")
            } else {
                tick.value
            };
            let true_cell = plot.x_scale.pos(value) / 2.0;
            assert!(
                (position - true_cell).abs() <= 0.25 + 1e-6,
                "tick {label} drawn at {position}, belongs at {true_cell}\n{}\n{plain}",
                c.context()
            );
        }
        for pair in marks.windows(2) {
            let end = pair[0].0.floor() as usize + 1 + str_width(&pair[0].1);
            assert!(
                pair[1].0.floor() as usize >= end + 2,
                "labels too close\n{}\n{plain}",
                c.context()
            );
        }
    }
}

#[test]
fn lines_fit_the_width() {
    for (c, frame) in cases(false, |i| 1 + (i % 9) as usize) {
        let plain = frame.to_plain();
        assert!(!plain.contains('\x1b'), "{}", c.context());
        for line in plain.lines() {
            assert!(
                str_width(line) <= c.options.width,
                "too wide: {line:?}\n{}",
                c.context()
            );
            assert!(
                !line.ends_with(' '),
                "trailing space: {line:?}\n{}",
                c.context()
            );
        }
        if let Some(h) = c.options.height {
            // Below the smallest chart the budget cannot be met.
            let floor = 9 + frame.meta.notes.len() * 2;
            assert!(
                plain.lines().count() <= h.max(floor),
                "over the height budget\n{}\n{plain}",
                c.context()
            );
        }
    }
}

#[test]
fn colour_and_runs_say_the_same_as_plain() {
    for (c, frame) in cases(false, |i| 1 + (i % 9) as usize) {
        let plain = frame.to_plain();
        let ansi = frame.to_ansi();
        let stripped = strip_ansi(&ansi);
        assert_eq!(plain.lines().count(), stripped.lines().count());
        let (p, s) = (grid(&plain), grid(&stripped));
        for (row, (a, b)) in p.iter().zip(&s).enumerate() {
            for x in 0..a.len().max(b.len()) {
                let (pc, ac) = (at(&p, x, row), at(&s, x, row));
                if pc != ac {
                    let role = frame.canvas.get(x, row).role;
                    assert!(
                        matches!(role, Role::Rule | Role::ZeroRule)
                            && pc == ' '
                            && matches!(ac, '▁' | '·'),
                        "{pc:?} vs {ac:?} at {x},{row}\n{}",
                        c.context()
                    );
                }
            }
            assert!(a.len() <= b.len());
        }
        let Ok(Json::Object(members)) = parse(&frame.to_runs_json()) else {
            panic!("runs are not JSON\n{}", c.context());
        };
        let Some((_, Json::Array(lines))) = members.iter().find(|m| m.0 == "lines") else {
            panic!("no lines");
        };
        let joined: String = lines
            .iter()
            .map(|line| {
                let Json::Array(runs) = line else {
                    panic!("not a line");
                };
                let mut text = String::new();
                for run in runs {
                    let Json::Object(m) = run else {
                        panic!("not a run");
                    };
                    let Some((_, Json::Str(t))) = m.iter().find(|m| m.0 == "t") else {
                        panic!("no text");
                    };
                    text.push_str(t);
                }
                text + "\n"
            })
            .collect();
        assert_eq!(joined, stripped, "{}", c.context());
    }
}
