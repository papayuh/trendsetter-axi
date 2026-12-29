//! What the sentence of several series tells: nothing against another where no
//! unit is shared, and the event where one series has one.

mod readback;

use std::process::Command;

use readback::Rng;
use trend::summary::*;

const COMPARING: [&str; 5] = ["averages higher", " above ", "highest", "lowest", "peak "];

/// The sentence of `trend line` on `csv`: the lines under the subtitle.
fn sentence(test: &str, csv: &str, args: &[&str]) -> String {
    let dir = format!("{}/stories-{test}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/data.csv");
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "-w", "200", "--color", "never"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().skip(2).take_while(|l| !l.is_empty()).collect();
    lines.join(" ")
}

fn wheat() -> Vec<(usize, f64, f64)> {
    (0..30)
        .map(|i| {
            let price = 40.0 + ((i * 13) % 17) as f64;
            (1600 + i * 5, price, 5.0 + i as f64)
        })
        .collect()
}

fn wheat_csv() -> String {
    let mut out = String::from("year,wheat_price,weekly_wage\n");
    for (year, price, wage) in wheat() {
        out.push_str(&format!("{year},{price},{wage}\n"));
    }
    out
}

#[test]
fn two_columns_of_no_shared_unit_are_each_told_of_alone() {
    let said = sentence("apart", &wheat_csv(), &["-x", "year", "-y", "wheat_price,weekly_wage", "--raw"]);
    for phrase in COMPARING {
        assert!(!said.contains(phrase), "{phrase}: {said}");
    }
    // Each from its first value to its last, the one that moved most first.
    assert_eq!(said, "weekly wage went from 5 to 34, wheat price from 40 to 43");
}

#[test]
fn a_unit_given_brings_the_comparison_back() {
    let args = ["-x", "year", "-y", "wheat_price,weekly_wage", "--unit", "shillings", "--raw"];
    let said = sentence("unit", &wheat_csv(), &args);
    let mean = |v: Vec<f64>| v.iter().sum::<f64>() / v.len() as f64;
    let price = mean(wheat().iter().map(|r| r.1).collect());
    let wage = mean(wheat().iter().map(|r| r.2).collect());
    assert!(said.starts_with("wheat price averages higher than weekly wage: "), "{said}");
    assert!(said.contains(&format!(": {price:.2} against {wage}")), "{said}");
}

const FMT: Fmt = Fmt {
    year: false,
    value: &|v: f64| format!("{v:?}"),
    x: &|v: f64| format!("@{v}"),
};

fn told(all: &[(String, Vec<f64>)], alike: bool) -> String {
    let points: Vec<Vec<(f64, f64)>> = all
        .iter()
        .map(|s| s.1.iter().enumerate().map(|(i, &y)| (i as f64, y)).collect())
        .collect();
    let series: Vec<SeriesFacts> = all
        .iter()
        .zip(&points)
        .map(|(s, points)| SeriesFacts { name: &s.0, points })
        .collect();
    line_marked(&series, &FMT, &[], alike)
}

fn named(all: &[(&str, &[f64])]) -> Vec<(String, Vec<f64>)> {
    all.iter().map(|s| (s.0.to_string(), s.1.to_vec())).collect()
}

#[test]
fn names_that_end_in_one_unit_word_are_compared() {
    let all = named(&[("read_ms", &[5.0, 9.0]), ("write_ms", &[1.0, 2.0])]);
    assert_eq!(told(&all, false), "read_ms rose from 5.0 to 9.0, write_ms from 1.0 to 2.0");
    let all = named(&[("read", &[5.0, 9.0]), ("write", &[1.0, 2.0])]);
    assert_eq!(
        told(&all, false),
        "read rose 80% from 5.0 to 9.0; write rose 100% from 1.0 to 2.0"
    );
}

#[test]
fn a_long_sentence_of_unlike_series_keeps_one_short_part_for_each() {
    let zigzag = [50.0, 90.0, 10.0, 60.0, 50.0];
    let all = named(&[
        ("the_first_column_of_readings_taken_in_the_morning", &zigzag),
        ("the_second_column_of_readings_taken_in_the_evening", &[1.0, 2.0, 3.0, 4.0, 5.0]),
    ]);
    assert_eq!(
        told(&all, false),
        "the_first_column_of_readings_taken_in_the_morning ranged from 10.0 to 90.0; \
         the_second_column_of_readings_taken_in_the_evening rose 400% from 1.0 to 5.0"
    );
}

#[test]
fn a_sentence_too_long_for_a_narrow_card_keeps_the_first_thing_said_of_each() {
    let zigzag = [50.0, 90.0, 10.0, 60.0, 50.0];
    let all = named(&[
        ("morning_readings_of_the_first_sensor", &zigzag),
        ("evening_readings", &[1.0, 2.0, 3.0, 4.0, 5.0]),
    ]);
    // In full the first would say when it peaked and how low it went, and the
    // whole would pass two lines of a 64 column card, which cuts the evening.
    assert_eq!(
        told(&all, false),
        "morning_readings_of_the_first_sensor ranged from 10.0 to 90.0; \
         evening_readings rose 400% from 1.0 to 5.0"
    );
}

/// Four regions hourly for four days; one of them spikes for four hours.
fn errors() -> Vec<(usize, &'static str, f64)> {
    let mut rng = Rng::new(7);
    let mut out = Vec::new();
    for hour in 0..96 {
        for (k, region) in ["us-east", "eu-west", "ap-south", "sa-east"].into_iter().enumerate() {
            let mut pct = (rng.between(40, 75) as f64) / 100.0;
            if k == 2 && (50..54).contains(&hour) {
                pct = 7.0 + (hour - 50) as f64 / 10.0;
            }
            out.push((hour, region, pct));
        }
    }
    out
}

#[test]
fn a_spike_of_one_region_leads_the_sentence() {
    let mut csv = String::from("time,region,error_pct\n");
    for (hour, region, pct) in errors() {
        csv.push_str(&format!("2026-03-{:02}T{:02}:00:00,{region},{pct}\n", 2 + hour / 24, hour % 24));
    }
    let args = ["--auto", "-x", "time", "-y", "error_pct", "--by", "region", "--unit", "%"];
    // Every row on its line: the stretch that left its level leads.
    let plain = sentence("errors", &csv, &args[1..]);
    assert!(plain.starts_with("ap-south ran 12 times its usual 0.595% from Mar 4, 02:00 to Mar 4, 05:00"), "{plain}");
    let said = sentence("errors", &csv, &args);
    let rows = errors();
    let most = |of: &dyn Fn(&str) -> bool| {
        rows.iter().filter(|r| of(r.1)).map(|r| r.2).fold(f64::NEG_INFINITY, f64::max)
    };
    let (top, rest) = (most(&|r| r == "ap-south"), most(&|r| r != "ap-south"));
    assert!(said.starts_with(&format!("ap-south peaked at {top}%")), "{said}");
    assert!(said.contains(&format!(", no other series went above {rest}%")), "{said}");
    let ends: Vec<f64> = rows.iter().filter(|r| r.0 == 95).map(|r| r.2).collect();
    let low = ends.iter().copied().fold(f64::INFINITY, f64::min);
    let high = ends.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(low < high);
    // With no mark to say when, the sentence does.
    let said = sentence("errors", &csv, &[&args[..], &["--mark", "none"]].concat());
    assert!(said.starts_with("ap-south peaked at 7.3% on Mar 4, 05:00, no other"), "{said}");
}

#[test]
fn a_low_far_below_is_told_as_a_peak_is_and_two_series_name_the_other() {
    let steady = [50.0, 51.0, 52.0, 51.0, 50.0, 52.0];
    let dips = [51.0, 50.0, 2.0, 51.0, 52.0, 51.0];
    let all = named(&[("a", &steady), ("b", &dips)]);
    assert_eq!(
        told(&all, true),
        "b dropped to 2.0 at @2, a stayed at or over 50.0; both end between 51.0 and 52.0"
    );
    let jumps = [51.0, 50.0, 90.0, 51.0, 52.0, 52.0];
    let all = named(&[("a", &steady), ("b", &jumps)]);
    assert_eq!(told(&all, true), "b peaked at 90.0 at @2, a stayed at or under 52.0; both end at 52.0");
}

#[test]
fn without_such_an_event_the_sentence_is_the_ranking() {
    // A series that climbs away from the others has no peak of its own.
    let all = named(&[
        ("a", &[5.0, 6.0, 5.0, 6.0, 5.0]),
        ("b", &[5.0, 15.0, 25.0, 35.0, 45.0]),
        ("c", &[6.0, 5.0, 6.0, 5.0, 6.0]),
    ]);
    assert!(told(&all, true).starts_with("b ends highest at 45.0, a lowest at 5.0"));
    // Nor does one value that the others come near.
    let all = named(&[("a", &[5.0, 6.0, 9.0, 6.0]), ("b", &[4.0, 8.0, 5.0, 7.0])]);
    assert!(told(&all, true).starts_with("b ends 1.0 above a"), "{}", told(&all, true));
}

#[test]
fn a_planted_spike_is_named_with_both_numbers_on_200_charts() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let (count, n) = (rng.between(2, 6), rng.between(8, 60));
        let mut all: Vec<(String, Vec<f64>)> = (0..count)
            .map(|k| {
                let values = (0..n).map(|_| rng.between(10000, 10100) as f64 / 10.0).collect();
                (format!("s{k}"), values)
            })
            .collect();
        let (who, at) = (rng.between(0, count - 1), rng.between(0, n - 1));
        let up = seed % 2 == 0;
        let by = rng.between(300, 900) as f64;
        all[who].1[at] = if up { 1010.0 + by } else { 1000.0 - by };
        let pick = |a: f64, b: f64| if up { a.max(b) } else { a.min(b) };
        let rest = all
            .iter()
            .enumerate()
            .filter(|s| s.0 != who)
            .flat_map(|s| s.1 .1.iter().copied())
            .reduce(pick)
            .unwrap();
        let said = told(&all, true);
        let (went, never, held) = if up {
            ("peaked at", "went above", "stayed at or under")
        } else {
            ("dropped to", "went below", "stayed at or over")
        };
        let head = format!("s{who} {went} {:?} at @{at}, ", all[who].1[at]);
        let other = if count == 2 {
            format!("s{} {held} {rest:?}", 1 - who)
        } else {
            format!("no other series {never} {rest:?}")
        };
        assert!(said.starts_with(&(head + &other)), "seed {seed}: {said}");
    }
}
