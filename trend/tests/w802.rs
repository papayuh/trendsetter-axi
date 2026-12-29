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
fn thirty_day_spacing_never_calls_rows_weeks_and_reports_below_axis() {
    let mut csv = String::from("date,rate\n");
    for i in 0..48i64 {
        let day = add_days(18262 + i * 30);
        let noise = ((i * 37) % 11) as f64 - 5.0;
        let v = match i {
            16 => -18.5,
            31 => -2.0,
            _ => 32.0 + (i as f64) * 0.12 + noise,
        };
        csv.push_str(&format!("{day},{v:.2}\n"));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "rate", "--unit", "%", "-w", "110"], &csv);
    let f = flat(&out);
    assert!(!f.contains("week"), "30-day rows falsely called weeks:\n{out}");
    assert!(f.contains("rows"), "expected 'rows' for 30-day spacing:\n{out}");
    assert!(f.contains("below the axis") && f.contains("down to"), "expected below-axis note:\n{out}");
    assert!(!f.contains("highest -2") && !f.contains("highest −2"), "misleading highest for below-axis:\n{out}");
}

#[test]
fn fourteen_day_spacing_uses_rows_not_weeks() {
    let mut csv = String::from("date,val\n");
    for i in 0..50i64 {
        let day = add_days(18628 + i * 14);
        let noise = ((i * 29) % 15) as f64 - 7.0;
        csv.push_str(&format!("{day},{:.1}\n", 50.0 + noise));
    }
    let out = trend(&["line", "-x", "date", "-y", "val", "-w", "110"], &csv);
    let f = flat(&out);
    assert!(!f.contains("single weeks") && !f.contains("first 10 weeks"), "14-day rows falsely called weeks:\n{out}");
}

#[test]
fn true_weekly_spacing_still_says_weeks() {
    let mut csv = String::from("date,val\n");
    for i in 0..60i64 {
        let day = add_days(19358 + i * 7);
        let noise = ((i * 31) % 17) as f64 - 8.0;
        csv.push_str(&format!("{day},{:.1}\n", 100.0 + (i as f64) * 0.4 + noise));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "val", "-w", "110"], &csv);
    assert!(flat(&out).contains("weeks"), "true 7-day spacing should keep 'weeks':\n{out}");
}

#[test]
fn daily_outliers_strictly_above_axis_say_above_not_lowest() {
    let mut csv = String::from("date,bpm\n");
    for i in 0..240i64 {
        let day = add_days(19723 + i);
        let noise = ((i * 23) % 9) as f64 - 4.0;
        let base = 64.0 - (i as f64) * 0.015 + noise * 0.6;
        let v = if i % 30 == 10 { 82.0 + (i % 3) as f64 } else { base };
        csv.push_str(&format!("{day},{v:.1}\n"));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "bpm", "--unit", "bpm", "-w", "110"], &csv);
    let f = flat(&out);
    assert!(f.contains("single days lie above the axis") && f.contains("up to"), "expected above-axis note:\n{out}");
    assert!(!f.contains("lie outside the axis (lowest"), "should not say lowest when all are above:\n{out}");
}

#[test]
fn daily_outliers_both_below_and_above_say_outside_lowest_highest() {
    let mut csv = String::from("date,bpm\n");
    for i in 0..240i64 {
        let day = add_days(19723 + i);
        let noise = ((i * 23) % 9) as f64 - 4.0;
        let base = 62.0 + noise;
        let v = match i {
            25 | 75 | 125 | 175 => 95.0,
            50 | 100 | 150 | 200 => 30.0,
            _ => base,
        };
        csv.push_str(&format!("{day},{v:.1}\n"));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "bpm", "--unit", "bpm", "-w", "110"], &csv);
    let f = flat(&out);
    assert!(f.contains("single days lie outside the axis (lowest") && f.contains("highest"), "{out}");
}
