//! Timelines read back: every run from the cells against the printed axis,
//! every length from the numbers.

mod blocks;

use blocks::*;
use trend::chart::more::{self, Asked};
use trend::chart::runs::{columns, duration, render, RunMeta, RunSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::Frame;

const CASES: u64 = 300;

fn at_width(width: usize) -> Options {
    Options {
        width,
        stats: true,
        ..Options::default()
    }
}

fn draw(csv: &str, options: &Options) -> (Frame, RunMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let (start, until, status) = columns(&table, 0, &[]).expect("a start and an end");
    let spec = RunSpec {
        name: 0,
        start,
        until,
        status,
        given: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn asked(csv: &str, ys: &[usize], width: usize) -> Result<String, String> {
    let table = parse_str(csv, "t.csv").unwrap();
    let asked = Asked {
        kind: "timeline",
        ys,
        ..Asked::default()
    };
    more::render(&table, &asked, &at_width(width))
        .map(|f| f.to_plain().split_whitespace().collect::<Vec<_>>().join(" "))
        .map_err(|e| e.to_string())
}

/// How much of a cell is painted, from its left or right side.
fn painted(ch: char) -> Option<(f64, f64)> {
    let eighths = "▏▎▍▌▋▊▉█".chars().position(|c| c == ch);
    match (ch, eighths) {
        ('▐', _) => Some((0.5, 1.0)),
        ('░', _) => Some((0.0, 1.0)),
        (_, Some(e)) => Some((0.0, (e + 1) as f64 / 8.0)),
        _ => None,
    }
}

#[test]
fn runs_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let by_length = rng.chance(0.5);
        let head = if by_length { "duration_ms" } else { "end_ms" };
        let mut csv = format!("job,start_ms,{head},status\n");
        let mut want = Vec::new();
        let mut top = 0;
        for i in 0..rng.between(1, 12) {
            let start = rng.below(50_000);
            let most = if rng.chance(0.3) { 200 } else { 20_000 };
            let length = 1 + rng.below(most);
            let failed = rng.chance(0.2);
            let second = if by_length { length } else { start + length };
            let status = if failed { "failed" } else { "ok" };
            csv.push_str(&format!("job {i},{start},{second},{status}\n"));
            top = top.max(start + length);
            want.push((format!("job {i}"), start as f64, (start + length) as f64, failed));
        }
        let width = rng.between(50, 200);
        let (frame, meta) = draw(&csv, &at_width(width));
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width}\n{csv}\n{plain}");
        assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{context}");
        assert_eq!(meta.lanes.len(), want.len(), "{context}");
        let low = want.iter().map(|w| w.1).fold(f64::INFINITY, f64::min);
        let cells = meta.reach.scale.cells;
        let per_cell = (top as f64 - low) / cells as f64;
        let lines = grid(&plain);
        for lane in &meta.lanes {
            let (_, start, end, failed) = want.iter().find(|w| w.0 == lane.name).unwrap();
            let line = &lines[lane.row];
            let panel = &line[meta.x..(meta.x + cells).min(line.len())];
            let marks: Vec<(usize, (f64, f64))> = panel
                .iter()
                .enumerate()
                .filter_map(|(i, c)| Some((i, painted(*c)?)))
                .collect();
            let (first, last) = (marks[0], *marks.last().unwrap());
            assert_eq!(last.0 - first.0 + 1, marks.len(), "a hole in {}: {context}", lane.name);
            let from = low + (first.0 as f64 + first.1 .0) * per_cell;
            let to = low + (last.0 as f64 + last.1 .1) * per_cell;
            // Plain text shades whole cells of a failure.
            let slack = if *failed { 1.6 } else { 1.01 } * per_cell;
            assert!((from - start).abs() <= slack, "{} starts: {context}", lane.name);
            assert!((to - end).abs() <= slack, "{} ends: {context}", lane.name);
            assert_eq!(panel.contains(&'░'), *failed, "{}: {context}", lane.name);
            let text: String = line.iter().collect();
            assert!(text.trim_end().ends_with(&duration(end - start)), "{}: {context}", lane.name);
        }
        // In the order they started.
        assert!(meta.lanes.windows(2).all(|w| w[0].runs[0].start <= w[1].runs[0].start), "{context}");
        // The axis agrees with the bars.
        let axis = meta.lanes.iter().map(|l| l.row).max().unwrap() + 1;
        for (i, c) in lines[axis].iter().enumerate().filter(|(_, c)| **c == '│') {
            let label: String = lines[axis][i + 1..].iter().take_while(|c| **c != '│').collect();
            let ms = milliseconds(label.trim()).unwrap_or_else(|| panic!("tick {label:?} {c} {context}"));
            let at = low + ((i - meta.x) as f64 + 0.5) * per_cell;
            assert!((at - ms).abs() <= 1.01 * per_cell, "tick {label}: {at} {ms}: {context}");
        }
    }
}

/// What a duration says.
fn milliseconds(text: &str) -> Option<f64> {
    if text == "0" {
        return Some(0.0);
    }
    text.split(' ')
        .map(|part| {
            let digits = part.trim_end_matches(char::is_alphabetic);
            let ms = match &part[digits.len()..] {
                "µs" => 0.001,
                "ms" => 1.0,
                "s" => 1e3,
                "m" => 60e3,
                "h" => 3600e3,
                _ => return None,
            };
            Some(digits.replace(',', "").parse::<f64>().ok()? * ms)
        })
        .sum()
}

const CI: &str = "job,started_at,completed_at,conclusion
lint,2026-12-21T14:00:00Z,2026-12-21T14:01:00Z,success
test,2026-12-21T14:00:00Z,2026-12-21T14:06:00Z,failure
ship,2026-12-21T14:06:00Z,2026-12-21T14:07:30Z,success
";

#[test]
fn a_ci_run() {
    let out = asked(CI, &[], 90).unwrap();
    assert!(
        out.contains("1 of 3 failed: test, also the longest at 6m 00s"),
        "{out}"
    );
    assert!(out.contains("█ ran ░ failed"), "{out}");
}

#[test]
fn a_clock_with_seconds_and_exit_codes() {
    let csv = "task,start,duration_s,exit_code\na,2026-12-20T00:00:00,90,0\nb,2026-12-20T00:10:00,30,137\n";
    let out = asked(csv, &[], 80).unwrap();
    assert!(out.contains("1 of 2 failed: b"), "{out}");
}

#[test]
fn the_root_of_a_trace_is_the_whole() {
    let csv = "span,start_ms,duration_ms\nGET /,0,100\ndb,10,60\nrender,75,20\n";
    let out = asked(csv, &[], 80).unwrap();
    assert!(out.contains("db took longest, 60ms"), "{out}");
}

#[test]
fn what_cannot_be_drawn_is_said() {
    let csv = "job,start_s,end_s\na,0,10\nb,5,\nc,9,3\nd,,4\n";
    let out = asked(csv, &[], 90).unwrap();
    assert!(out.contains("1 without a start left out"), "{out}");
    assert!(out.contains("1 ends before it starts: left out"), "{out}");
    assert!(out.contains("1 without an end: drawn as a line to the right edge"), "{out}");
    let many: String = (0..400).map(|i| format!("a,{},{}\n", i * 10, i * 10 + 5)).collect();
    let out = asked(&format!("job,start_s,end_s\n{many}"), &[], 80).unwrap();
    assert!(out.contains("shorter gaps do not show"), "{out}");
    let err = asked("job,price\na,1\n", &[], 80).unwrap_err();
    assert!(err.contains("a start and an end or a duration"), "{err}");
}

#[test]
fn small_and_wide() {
    for csv in [CI, "j,start,end\na,5,5\n", "j,start,end\na,0,1e300\nb,1,2\n", "j,start_ms,took_ms\na,0,0.4\n"] {
        for width in [40, 80, 200] {
            let (frame, _) = draw(csv, &at_width(width));
            let plain = frame.to_plain();
            assert!(!plain.contains("NaN") && !plain.contains("inf"), "{plain}");
            assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{width}\n{plain}");
        }
    }
}

#[test]
fn a_narrow_chart_keeps_its_whole_key() {
    let out = asked(CI, &[], 40).unwrap();
    assert!(out.contains("█ ran ░ failed took"), "{out}");
}
