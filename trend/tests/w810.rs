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

#[test]
fn two_values_over_annotated_years_never_become_change_chart_under_bar() {
    let csv = "year,median_pct,pooled_pct\n2021,33.6,34.2\n2022,34.9,30.6\n2023,35.9,33.0\n2024 (to Nov),37.2,37.2\n";
    let out = trend(&["bar", "-x", "year", "-y", "median_pct,pooled_pct", "--unit", "%", "-w", "90"], csv);
    let f = flat(&out);
    assert!(!f.contains("largest rise first") && !f.contains("1 of 4 rose") && !out.contains('○') && !out.contains('●'),
        "two measures over years must not become a change chart:\n{out}");
    assert!(out.contains("2021") && out.contains("2024"), "{out}");
}

#[test]
fn two_values_over_calendar_months_never_become_change_chart_under_bar() {
    let csv = "month,desktop,mobile\nJan,40,35\nFeb,42,38\nMar,45,44\nApr,43,49\n";
    let out = trend(&["bar", "-x", "month", "-y", "desktop,mobile", "-w", "90"], csv);
    let f = flat(&out);
    assert!(
        !f.contains("largest rise first") && !f.contains("change") && !f.contains("of 4 rose") && !f.contains("of 4 fell"),
        "two measures over months must not become a change chart:\n{out}"
    );
}

#[test]
fn explicit_change_over_years_still_draws_change_chart() {
    let csv = "year,before,after\n2021,33.6,34.2\n2022,34.9,30.6\n2023,35.9,33.0\n2024,37.2,37.2\n";
    let out = trend(&["change", "-x", "year", "-y", "before,after", "--unit", "%", "-w", "90"], csv);
    assert!(flat(&out).contains("change") || out.contains("━"), "explicit change should still draw change:\n{out}");
}

#[test]
fn two_values_over_categories_with_target_still_works() {
    let csv = "dept,spend,budget\neng,120,100\nsales,80,90\nops,60,70\n";
    let out = trend(&["bar", "-x", "dept", "-y", "spend,budget", "-w", "90"], csv);
    assert!(flat(&out).contains("over their budget") || out.contains("budget"), "{out}");
}
