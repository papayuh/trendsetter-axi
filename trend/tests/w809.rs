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

#[test]
fn annotated_years_keep_chronological_order_in_bar() {
    let csv = "year,rate\n2021,34.2\n2022,30.6\n2023,33.0\n2024 (to Nov),37.2\n";
    let out = trend(&["bar", "-x", "year", "-y", "rate", "--unit", "%", "-w", "80"], csv);
    let pos = |k: &str| out.lines().position(|l| l.contains(k) && l.contains('█')).unwrap_or_else(|| panic!("missing bar {k} in:\n{out}"));
    // Must stay in chronological order 2021 -> 2022 -> 2023 -> 2024 (to Nov), NOT sorted by value!
    assert!(!out.contains("largest first"), "years should not be sorted by size:\n{out}");
    assert!(pos("2021") < pos("2022") && pos("2022") < pos("2023") && pos("2023") < pos("2024 (to Nov)"), "lost chronological order:\n{out}");
}

#[test]
fn annotated_month_day_weeks_keep_chronological_order_in_bar() {
    let csv = "week,net\nApr 22,4100\nApr 29,4300\nMay 6,4200\nMay 13,4500\nMay 20 PROMO,7300\nMay 27 PROMO,7200\nJun 3,2600\nJun 10,2900\n";
    let out = trend(&["bar", "-x", "week", "-y", "net", "--unit", "$", "-w", "90"], csv);
    assert!(!out.contains("largest first"), "month-day weeks should not be sorted by size:\n{out}");
    let p = |k: &str| out.lines().position(|l| l.contains(k) && l.contains('█')).unwrap_or_else(|| panic!("missing bar {k}:\n{out}"));
    assert!(p("Apr 22") < p("May 20 PROMO") && p("May 20 PROMO") < p("Jun 3"), "lost week order:\n{out}");
}

#[test]
fn plain_categories_still_sort_largest_first() {
    let csv = "city,sales\nAustin,120\nBoston,450\nChicago,280\n";
    let out = trend(&["bar", "-x", "city", "-y", "sales", "-w", "80"], csv);
    assert!(out.contains("largest first"), "categories should still sort largest first:\n{out}");
    let p = |k: &str| out.lines().position(|l| l.contains(k) && l.contains('█')).unwrap();
    assert!(p("Boston") < p("Chicago") && p("Chicago") < p("Austin"), "{out}");
}
