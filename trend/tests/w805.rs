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
fn daily_series_with_weekly_swing_and_sale_spike_draws_period_mean_over_faint_days() {
    // 180 days with weekday swing + upward trend + 13-day sale spike.
    let mut csv = String::from("date,visits\n");
    for i in 0..180i64 {
        let wd = i % 7;
        let swing = if wd == 5 || wd == 6 { -200.0 } else { 80.0 };
        let noise = (((i * 37) % 41) - 20) as f64 * 10.0;
        let sale = if (110..=122).contains(&i) { 1500.0 } else { 0.0 };
        let val = 1200.0 + (i as f64) * 8.0 + swing + noise + sale;
        csv.push_str(&format!("{},{:.0}\n", add_days(19723 + i), val));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "visits", "-w", "100"], &csv);
    let f = flat(&out);
    assert!(
        (f.contains("mean of each week") || f.contains("mean of each month")) && f.contains("single days"),
        "expected period mean over faint days:\n{out}"
    );
    // --raw must bypass smoothing.
    let raw = trend(&["line", "--auto", "-x", "date", "-y", "visits", "--raw", "-w", "100"], &csv);
    assert!(!flat(&raw).contains("mean of each"), "--raw should not smooth:\n{raw}");
}

#[test]
fn midweek_start_45_day_weekly_swing_still_smooths_by_week() {
    // Starts 2024-01-03 (Wednesday), 45 days: only 5 full Mon-Sun weeks.
    let mut csv = String::from("date,checkins\n");
    for i in 0..45i64 {
        let day_num = 19725 + i;
        let wd = (day_num + 3).rem_euclid(7); // 0=Mon..6=Sun
        let swing = if wd >= 5 { -40.0 } else { 16.0 };
        let noise = ((i * 19) % 13) as f64 - 6.0;
        csv.push_str(&format!("{},{:.1}\n", add_days(day_num), 200.0 + (i as f64) * 1.5 + swing + noise));
    }
    let out = trend(&["line", "--auto", "-x", "date", "-y", "checkins", "-w", "100"], &csv);
    let f = flat(&out);
    assert!(f.contains("mean of each week") && f.contains("single days"), "expected weekly mean:\n{out}");
}

#[test]
fn calm_daily_series_without_weekly_swing_stays_unsmoothed() {
    let mut csv = String::from("date,temp\n");
    for i in 0..90i64 {
        csv.push_str(&format!("{},{:.1}\n", add_days(19723 + i), 10.0 + (i as f64) * 0.15));
    }
    let out = trend(&["line", "-x", "date", "-y", "temp", "-w", "100"], &csv);
    assert!(!flat(&out).contains("mean of each"), "calm series should not smooth:\n{out}");
}
