use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn add_days(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719468;
    let era = z.div_euclid(146097);
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[test]
fn few_impossible_dates_stay_time_column_and_note_which() {
    let mut csv = String::from("day,visits\n");
    for i in 0..100i64 {
        csv.push_str(&format!("{},{}\n", add_days(19723 + i), 1000 + i * 5));
    }
    csv.push_str("2024-13-01,1500\n2024-02-30,1510\n2024-13-05,1520\n");

    let out = trend(&["-x", "day", "-y", "visits", "-w", "100"], &csv);
    let f = flat(&out);
    assert!(!f.contains("bars"), "bad dates turned daily series into bars:\n{out}");
    assert!(
        f.contains("3 bad dates") && f.contains("2024-13-01") && f.contains("2024-02-30") && f.contains("2024-13-05"),
        "note must name count and bad dates:\n{out}"
    );
}

#[test]
fn over_five_percent_bad_dates_stays_text() {
    let mut csv = String::from("label,val\n");
    for i in 0..10i64 {
        csv.push_str(&format!("{},{}\n", add_days(19723 + i), 10 + i));
    }
    csv.push_str("not-a-date,25\nalso-bad,30\n");
    let out = trend(&["bar", "-x", "label", "-y", "val", "-w", "80"], &csv);
    assert!(out.contains("not-a-date") && out.contains("also-bad"), "{out}");
}

#[test]
fn explicit_bar_on_long_daily_series_draws_line_instead_of_bar_wall() {
    let mut csv = String::from("date,users\n");
    for i in 0..60i64 {
        csv.push_str(&format!("{},{}\n", add_days(19723 + i), 500 + i * 3));
    }
    let out = trend(&["bar", "-x", "date", "-y", "users", "-w", "100"], &csv);
    let f = flat(&out);
    assert!(!f.contains("showing 40 of 60 bars") && !out.contains("████████"), "should draw line for >40 date rows:\n{out}");
}

#[test]
fn per_month_bars_on_long_daily_series_still_work() {
    let mut csv = String::from("date,users\n");
    for i in 0..60i64 {
        csv.push_str(&format!("{},{}\n", add_days(19723 + i), 500 + i * 3));
    }
    let out = trend(&["bar", "-x", "date", "-y", "users", "--per", "month", "-w", "80"], &csv);
    assert!(out.contains("Jan") && out.contains("Feb"), "{out}");
}
