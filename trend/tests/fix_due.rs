//! What is said of a goal with a date when the way to it was broken once.

use std::process::Command;

fn draw(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/due-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args([args[0], &path, "--color", "never"]).args(&args[1..]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The rows between the title's own and the plot.
fn head(out: &str) -> String {
    out.split("\n\n").next().unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_disk_cleared_out_once_is_told_by_its_rate_since() {
    let value = |i: usize| 52.0 + 0.59 * i as f64 - if i >= 52 { 24.0 } else { 0.0 };
    let csv: String = (0..75).map(|i| {
        let (month, day) = match i { 0..18 => (10, 14 + i), 18..48 => (11, i - 17), _ => (12, i - 47) };
        format!("2026-{month}-{day:02},{:.1}\n", value(i))
    }).collect();
    let args = ["line", "-w", "110", "--target", "100", "--due", "2027-02-18", "--unit", "%"];
    let out = draw("disk", &format!("date,used\n{csv}"), &args);
    let said = head(&out);
    // 71.7 on Dec 27, 0.59 a day: 48 days to 100.
    assert!(said.contains("at 71.7% on Dec 27, it reaches 100% about Feb 12, 2027, 6 days before Feb 18"), "{out}");
    // 82.1% to 58.7%.
    assert!(out.contains("23.4 points, Dec 5"), "{out}");
    assert!(!out.contains("has not moved") && !out.contains("even pace"), "{out}");
}

#[test]
fn a_goal_slipping_away_is_told_by_what_stood_before() {
    let csv: String = (1..=30).chain(1..=30).enumerate()
        .map(|(i, day)| format!("2026-{:02}-{day:02},{}\n", if i < 30 { 4 } else { 6 }, 400 + if i < 30 { 10 * i } else { 290 - 3 * (i - 30) }))
        .collect();
    let args = ["line", "-w", "110", "--target", "2000", "--due", "2026-12-31"];
    let out = draw("slip", &format!("date,saved\n{csv}"), &args);
    assert!(head(&out).contains("no closer than on ") && !out.contains("moved toward"), "{out}");
}
