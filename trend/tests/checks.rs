//! Pass and fail grids read back cell by cell, and what is said about them
//! against counts made here.

mod blocks;

use blocks::*;
use trend::canvas::Role;
use trend::chart::checks::{columns, render, CheckMeta, CheckSpec, Outcome};
use trend::chart::more::{self, Asked};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::{Theme, Tone};

const CASES: u64 = 300;

fn at_width(width: usize) -> Options {
    Options {
        width,
        stats: true,
        ..Options::default()
    }
}

fn draw(csv: &str, options: &Options) -> (Frame, CheckMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let (name, run, outcome) = columns(&table, None, &[]).expect("a run and a result");
    let spec = CheckSpec {
        name,
        run,
        outcome,
        given: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn asked(csv: &str, ys: &[usize], width: usize) -> Result<String, String> {
    let table = parse_str(csv, "t.csv").unwrap();
    let asked = Asked {
        kind: "checks",
        ys,
        ..Asked::default()
    };
    more::render(&table, &asked, &at_width(width))
        .map(|f| f.to_plain().split_whitespace().collect::<Vec<_>>().join(" "))
        .map_err(|e| e.to_string())
}

#[test]
fn grids_read_back() {
    let mut cut = 0;
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let builds = rng.between(1, 70);
        let tests = rng.between(1, 11);
        let bad = rng.unit() * 0.6;
        let mut rows = Vec::new();
        let mut want = vec![vec![None; builds]; tests];
        for (t, row) in want.iter_mut().enumerate() {
            for (b, cell) in row.iter_mut().enumerate() {
                // Every build has the first test, so that none is missing.
                if t > 0 && rng.chance(0.1) {
                    continue;
                }
                let (word, o) = match () {
                    () if rng.chance(bad) => ("failure", Outcome::Failed),
                    () if rng.chance(0.1) => ("skipped", Outcome::Other),
                    () => ("success", Outcome::Passed),
                };
                *cell = Some(o);
                rows.push(format!("{},test {t},{word}\n", 100 + b));
            }
        }
        // The file may be in any order.
        for i in (1..rows.len()).rev() {
            let j = rng.below(i + 1);
            rows.swap(i, j);
        }
        let csv = format!("build,test,conclusion\n{}", rows.concat());
        let colour = rng.chance(0.5);
        let width = rng.between(40, 200);
        let options = Options {
            surface: if colour { Surface::Colour } else { Surface::Plain },
            theme: [Theme::Ember, Theme::Ink, Theme::Paper][rng.below(3)],
            ..at_width(width)
        };
        let light = options.theme == Theme::Paper;
        let (frame, meta) = draw(&csv, &options);
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width} colour={colour}\n{plain}");
        assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{context}");
        let with_results = want.iter().filter(|r| r.iter().any(Option::is_some)).count();
        assert_eq!(meta.rows.len(), with_results, "{context}");
        let shown = meta.rows[0].outcomes.len();
        cut += usize::from(shown < builds);
        assert_eq!(shown < builds, plain.contains("runs drawn, all"), "{context}");
        let mut last = usize::MAX;
        for row in &meta.rows {
            let t: usize = row.name.strip_prefix("test ").unwrap().parse().unwrap();
            for i in 0..shown {
                let cell = frame.canvas.get(meta.x + i * meta.step, row.row);
                let read = match (colour, cell.ch, cell.role) {
                    (false, '█', _) => Some(Outcome::Passed),
                    (false, '×', _) => Some(Outcome::Failed),
                    (_, '─', _) => Some(Outcome::Other),
                    (true, '█' | '▊', Role::Paint { fg: Tone::Series(s), .. }) => {
                        let failed = if light { 1 } else { 0 };
                        Some(if s == failed { Outcome::Failed } else { Outcome::Passed })
                    }
                    (_, ' ' | '·' | '│', _) => None,
                    _ => panic!("{cell:?} {context}"),
                };
                assert_eq!(read, want[t][builds - shown + i], "test {t}, run {i}: {context}");
            }
            let known = want[t].iter().flatten().filter(|o| **o != Outcome::Other).count();
            let failed = want[t].iter().filter(|o| **o == Some(Outcome::Failed)).count();
            let line = plain.lines().nth(row.row).unwrap();
            assert!(line.contains(&format!("{failed} of {known}")), "test {t}: {context}");
            assert!(failed <= last, "most failures first: {context}");
            last = failed;
        }
    }
    assert!(cut > 20, "{cut} cases with more runs than cells");
}

#[test]
fn a_tick_stands_on_its_run() {
    for (builds, width) in [(5, 80), (22, 80), (30, 60), (60, 90), (90, 60)] {
        let rows: String = (0..builds).map(|b| format!("{},a,passed\n", 400 + b)).collect();
        let (frame, meta) = draw(&format!("build,test,status\n{rows}"), &at_width(width));
        let plain = frame.to_plain();
        let axis = &grid(&plain)[meta.rows[0].row + 1];
        let shown = meta.rows[0].outcomes.len();
        let ticks: Vec<usize> = (0..axis.len()).filter(|&i| axis[i] == '│').collect();
        assert!(!ticks.is_empty(), "{plain}");
        for x in ticks {
            let label: usize = text(axis, x + 1, x + 4).trim().parse().unwrap();
            assert_eq!((x - meta.x) / meta.step, label - 400 - (builds - shown), "{plain}");
        }
    }
}

#[test]
fn broken_and_unsteady_are_told_apart() {
    let mut csv = String::from("build,test,status\n");
    for b in 1..=10 {
        let word = |bad: bool| if bad { "failed" } else { "passed" };
        csv.push_str(&format!("{b},sum,{}\n{b},net,{}\n{b},ok,passed\n", word(b > 7), word(b % 3 == 0)));
    }
    let out = asked(&csv, &[], 100).unwrap();
    assert!(out.contains("1 of 3 failed in build 10: sum, 3 runs in a row"), "{out}");
    let good: String = (1..5).map(|b| format!("{b},x,passed\n{b},y,passed\n")).collect();
    let out = asked(&format!("build,test,status\n{good}"), &[], 100).unwrap();
    assert!(out.contains("all 2 passed in build 4"), "{out}");
}

#[test]
fn the_ways_results_are_written() {
    for (head, pass, fail) in [
        ("exit_code", "0", "137"),
        ("passed", "true", "false"),
        ("failed", "false", "true"),
        ("ok", "1", "0"),
        ("failures", "0", "4"),
        ("status", "PASS", "FAIL"),
    ] {
        let csv = format!("date,{head}\n2026-12-01,{pass}\n2026-12-02,{pass}\n2026-12-03,{fail}\n");
        let out = asked(&csv, &[], 80).unwrap();
        assert!(out.contains("Dec 3 failed"), "{head}: {out}");
    }
}

#[test]
fn what_is_left_out_is_said() {
    // Retries: the last counts. Many rows: those that never failed go.
    let mut csv = String::from("build,test,status\n1,t0,failed\n1,t0,passed\n1,t1,failed\n1,t2,\n");
    (2..15).for_each(|t| csv.push_str(&format!("1,t{t},passed\n")));
    let out = asked(&csv, &[], 100).unwrap();
    assert!(out.contains("1 repeat within a run: the last result counts"), "{out}");
    assert!(out.contains("1 without a run or a result left out"), "{out}");
    assert!(out.contains("14 that never failed not shown"), "{out}");
    let err = asked("a,b\nx,1\n", &[], 80).unwrap_err();
    assert!(err.contains("a column of runs and one of results"), "{err}");
}

#[test]
fn a_time_for_every_result_is_put_together_by_day() {
    let mut csv = String::from("test,started_at,status\n");
    for day in 1..=9 {
        for (i, t) in ["a", "b", "c", "d"].iter().enumerate() {
            let word = if day == 9 && *t == "b" { "failed" } else { "passed" };
            csv.push_str(&format!("{t},2026-12-0{day}T10:0{i}:11Z,{word}\n"));
        }
    }
    let out = asked(&csv, &[], 100).unwrap();
    assert!(out.contains("9 runs 1 of 4 failed on Dec 9: b"), "{out}");
    assert!(out.contains("by day: one failure makes it a failed day"), "{out}");
}
