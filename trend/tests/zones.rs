//! With no --tz, times that all carry one offset are shown in it and the
//! subtitle names it; times that carry different ones are in UTC, and said to
//! be.

use trend::cli::{run, Input, Output};

fn drawn(args: &[&str], csv: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap_or_default()
}

/// Two days of hours from midnight on the file's clock, highest at 15:00 of
/// the second day. `zone` gives each row's offset as written.
fn hours(zone: impl Fn(usize) -> &'static str) -> String {
    let rows: String = (0..48)
        .map(|i| {
            let v = if i == 39 { 100 } else { 10 + i % 5 };
            format!("2026-01-{:02}T{:02}:00:00{},{v}\n", 18 + i / 24, i % 24, zone(i))
        })
        .collect();
    format!("time,v\n{rows}")
}

const LINE: [&str; 6] = ["line", "-w", "80", "--color", "never", "--stats"];

fn subtitle(out: &str) -> &str {
    out.lines().nth(1).unwrap_or_default()
}

#[test]
fn one_offset_is_the_zone_of_the_chart_and_is_named() {
    let out = drawn(&LINE, &hours(|_| "-06:00"));
    assert_eq!(subtitle(&out), "Jan 18 – Jan 19, 2026 · UTC−06:00", "{out}");
    assert!(out.contains("max=100 (2026-01-19T15:00-06:00)"), "{out}");
    assert!(out.contains("first=10 (2026-01-18T00:00-06:00)"), "{out}");
    assert!(out.contains("Jan 19, 15:00"), "{out}");
    assert!(!out.contains("21:00"), "{out}");

    let ahead = drawn(&LINE, &hours(|_| "+05:30"));
    assert!(subtitle(&ahead).ends_with(" · UTC+05:30"), "{ahead}");
    assert!(ahead.contains("max=100 (2026-01-19T15:00+05:30)"), "{ahead}");
}

#[test]
fn the_name_is_on_every_kind_over_those_times() {
    let csv = hours(|_| "-06:00");
    for args in [
        vec!["line", "--color", "always", "--format", "text"],
        vec!["bar", "--per", "day", "--color", "never"],
        vec!["bar", "-y", "v", "--per", "day", "--color", "never"],
        vec!["heat", "-x", "time", "--color", "never"],
    ] {
        let out = drawn(&args, &csv);
        assert_eq!(out.matches("UTC−06:00").count(), 1, "{args:?}\n{out}");
    }
}

#[test]
fn a_narrow_chart_still_names_it() {
    let out = drawn(&["line", "-w", "40", "--color", "never", "--unit", "requests per second"], &hours(|_| "-06:00"));
    assert_eq!(out.matches("UTC−06:00").count(), 1, "{out}");
}

#[test]
fn a_chart_that_is_not_over_the_times_says_nothing() {
    let csv = "name,time,v\na,2026-01-18T00:00:00-06:00,3\nb,2026-01-19T00:00:00-06:00,4\n";
    for args in [vec!["bar", "-x", "name", "-y", "v"], vec!["hist", "-x", "v"]] {
        let out = drawn(&args, csv);
        assert!(!out.contains("UTC"), "{args:?}\n{out}");
    }
}

#[test]
fn mixed_offsets_are_shown_in_utc_and_said_to_be() {
    // Moving west, so that no two rows name one instant: those would be pooled.
    let out = drawn(&LINE, &hours(|i| if i < 24 { "-06:00" } else { "-07:00" }));
    assert!(subtitle(&out).ends_with(" · UTC"), "{out}");
    assert!(out.contains("first=10 (2026-01-18T06:00)"), "{out}");
    assert!(out.contains("max=100 (2026-01-19T22:00)"), "{out}");
}

#[test]
fn z_alone_says_nothing_new() {
    for zone in ["Z", "+00:00", ""] {
        let out = drawn(&LINE, &hours(|_| zone));
        assert!(!out.contains("UTC"), "{out}");
        assert!(out.contains("max=100 (2026-01-19T15:00)"), "{out}");
    }
}

#[test]
fn tz_wins() {
    let csv = hours(|_| "-06:00");
    let utc = drawn(&[&LINE[..], &["--tz", "utc"]].concat(), &csv);
    assert!(!utc.contains("UTC") && utc.contains("max=100 (2026-01-19T21:00)"), "{utc}");
    let other = drawn(&[&LINE[..], &["--tz", "+01:00"]].concat(), &csv);
    assert!(!other.contains("UTC"), "{other}");
    assert!(other.contains("max=100 (2026-01-19T22:00+01:00)"), "{other}");
}

#[test]
fn a_range_is_read_on_the_files_clock() {
    let out = drawn(&[&LINE[..], &["--from", "2026-01-19"]].concat(), &hours(|_| "-06:00"));
    assert!(out.contains("n=24 first=14 (2026-01-19T00:00-06:00)"), "{out}");
}

#[test]
fn no_percent_of_a_start_at_or_below_zero_or_across_it() {
    let change = |a: &str, b: &str| {
        let csv = format!("i,v\n1,{a}\n2,{b}\n");
        let out = drawn(&LINE, &csv);
        let line = out.lines().find(|l| l.starts_with("v: n=")).unwrap_or_default();
        line.split_once("change=").map(|c| c.1.to_string()).unwrap_or_default()
    };
    assert_eq!(change("-0.2", "4.5"), "+4.7");
    assert_eq!(change("0", "5"), "+5");
    assert_eq!(change("-8", "-2"), "+6");
    assert_eq!(change("5", "-5"), "-10");
    assert_eq!(change("5", "0"), "-5 (-100%)");
    let out = drawn(&LINE, "i,v\n1,-0.2\n2,4.5\n");
    assert!(!out.contains('%'), "{out}");
}

#[test]
fn a_row_empty_in_every_series_is_one_gap() {
    // `empty` names the cells left blank: a column and a row.
    let note = |names: &str, empty: &[(&str, usize)]| {
        let body: String = (0..30)
            .map(|i| {
                let cell = |name| {
                    if empty.contains(&(name, i)) {
                        String::new()
                    } else {
                        (i % 7).to_string()
                    }
                };
                format!("{i},{},{},{}\n", cell("a"), cell("b"), cell("c"))
            })
            .collect();
        let args = ["line", "-x", "i", "-y", names, "-w", "80", "--color", "never"];
        let out = drawn(&args, &format!("i,a,b,c\n{body}"));
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let both = note("a,b", &[("a", 9), ("b", 9)]);
    assert!(both.contains("1 gap, in both series"), "{both}");
    let three = note("a,b,c", &[("a", 9), ("b", 9), ("c", 9)]);
    assert!(three.contains("1 gap, in each of 3 series"), "{three}");
    let differ = note("a,b", &[("a", 9), ("b", 9), ("a", 20)]);
    assert!(differ.contains("3 gaps in 2 series"), "{differ}");
    let one = note("a", &[("a", 9)]);
    assert!(one.contains("1 gap") && !one.contains("series"), "{one}");
}
