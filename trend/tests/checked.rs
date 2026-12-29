//! What two checkers found when they recomputed every statement.

use std::process::Command;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

/// The chart of a file, as `trend line` draws it.
fn said(path: &str, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", path, "--color", "never"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{path} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn written(name: &str, csv: &str) -> String {
    let path = format!("{}/checked-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    path
}

#[test]
fn a_value_that_stands_at_its_height_is_not_said_to_be_hidden() {
    let out = said(&format!("{DATA}/starts.csv"), &["--auto", "-w", "116", "--stats"]);
    assert!(out.contains("rise: ") && out.contains("fall: "), "{out}");
    assert!(!out.contains("does not show 478 apart"), "{out}");
    assert!(!out.contains("does not show 2,273 apart"), "{out}");
}

#[test]
fn a_tie_takes_away_neither_a_statement_nor_a_mark() {
    let out = said(&format!("{DATA}/rates.csv"), &["--auto", "-w", "100"]);
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(out.contains("fed funds ranged from 0.05 to 6.54"), "{out}");
    // One row a date: purchases pooled on a date get no mark.
    let csv: String = (1..=30)
        .map(|d| format!("2026-10-{d:02},{}\n", if d == 1 || d == 19 { 1450 } else { 20 + d % 7 }))
        .collect();
    let out = said(&written("tie", &format!("date,usd\n{csv}")), &["--auto", "-w", "100"]);
    assert!(out.contains("high 1,450 (2 times), first on Oct 1"), "{out}");
    assert!(out.lines().any(|l| l.trim_start().starts_with("high 1,450")), "{out}");
}

#[test]
fn a_name_that_carries_its_unit_stays_as_written() {
    let names = [
        // A sentence of a line writes no underscore.
        ("temp_c", "temp c"),
        ("power_w", "power w"),
        ("rss_gb", "rss gb"),
        ("kb_gzip", "kb gzip"),
        ("flow_1e8_m3", "flow 1e8 m3"),
        ("p99_ms", "p99 ms"),
        ("cpu_pct", "cpu pct"),
        ("open_rate", "open rate"),
        ("body_weight", "body weight"),
    ];
    for (name, shown) in names {
        let csv: String = (0..12).map(|i| format!("{i},{}\n", 10 + i)).collect();
        let path = written(name, &format!("step,{name}\n{csv}"));
        let out = said(&path, &["--auto", "-w", "80"]);
        assert!(out.contains(&format!("\n{shown} rose")), "{name}: {out}");
    }
    // With a unit given the column's name is not repeated after the title.
    let path = written("unit", "step,weight_kg\n1,80\n2,79\n3,78\n");
    let out = said(&path, &["--auto", "--unit", "kg"]);
    assert!(out.contains("\nfell 2.5% from 80 to 78"), "{out}");
}

#[test]
fn days_without_a_row_are_named() {
    let dates = "5 days are missing, drawn straight across: Oct 7, Oct 30, Nov 5, Dec 3, Dec 20";
    let args = ["-x", "date", "-y", "weight_kg", "--unit", "kg", "-w", "100"];
    let out = said(&format!("{DATA}/weight.csv"), &args);
    assert!(out.contains(dates), "{out}");
    // Seven in two series: five named, the others counted.
    let csv: String = (0..90)
        .filter(|i| i % 12 != 5)
        .map(|i| format!("2026-{:02}-{:02},{i},{}\n", i / 30 + 4, i % 30 + 1, 200 - i))
        .collect();
    let path = written("two", &format!("day,a,b\n{csv}"));
    let out = said(&path, &["-w", "116"]);
    let few = "8 days are missing, drawn straight across: Apr 6, Apr 18, Apr 30, May 12, May 24 and 3 more";
    assert!(out.contains(few), "{out}");
}

/// Two figures and their difference, as printed, agree.
#[test]
fn a_difference_is_that_of_the_printed_numbers() {
    let out = said(&format!("{DATA}/solar_home.csv"), &["--auto", "-w", "76", "--unit", "kWh"]);
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(out.contains("on, ends at 20.44 against 7.19"), "{out}");
}

/// A level that was up for 84 minutes and came back is a stretch, not a step:
/// means and ends worked out from the file by hand.
#[test]
fn a_change_that_came_back_is_told_as_a_stretch_and_by_the_clock() {
    let path = format!("{DATA}/sensor.csv");
    let sentence = "temp averages 9.54 from 01:10 to 02:34 on Dec 23 and 4 before and after";
    for width in ["80", "116"] {
        let out = said(&path, &["--auto", "-x", "time", "-y", "temp_c", "--unit", "°C", "-w", width]);
        let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains(sentence), "{out}");
        assert!(out.contains("high 11.27 °C, Dec 23, 02:34"), "{out}");
        assert!(!flat.contains("jumped") && !out.contains("+4.54"), "{out}");
    }
}

/// A change from one row to the next that lasts is dated to the minute where
/// the rows are closer than a day, and by the time alone on a chart of one day.
#[test]
fn a_step_between_rows_closer_than_a_day_says_the_time() {
    let day = |days: u32| -> String {
        (0..days * 24 * 6)
            .map(|i| {
                let (d, h, m) = (i / 144 + 1, i / 6 % 24, i % 6 * 10);
                let v = if i < days * 80 { 10 } else { 30 };
                format!("2026-03-{d:02} {h:02}:{m:02},{v}\n")
            })
            .collect()
    };
    for (days, mark) in [(1, "+20, 13:20"), (3, "+20, Mar 2, 16:00")] {
        let path = written(&format!("step{days}"), &format!("at,v\n{}", day(days)));
        let out = said(&path, &["--auto", "-w", "100"]);
        assert!(out.contains(mark), "{out}");
    }
}
