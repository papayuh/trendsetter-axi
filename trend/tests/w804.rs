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
fn medians_over_8x_apart_split_into_panels_even_with_unit_and_overlay_keeps_one() {
    let mut csv = String::from("date,revenue_usd,refund_usd,avg_ticket_usd\n");
    for i in 1..=30 {
        csv.push_str(&format!("2025-01-{i:02},{},{},{}\n", 4000 + i * 30, 100 + (i % 5) * 8, 65 + (i % 4)));
    }
    let out = trend(
        &["line", "-x", "date", "-y", "revenue_usd,refund_usd,avg_ticket_usd", "--unit", "$", "-w", "90"],
        &csv,
    );
    assert!(out.lines().any(|l| l.starts_with("revenue usd")), "expected panel header for revenue usd:\n{out}");
    assert!(out.lines().any(|l| l.starts_with("refund usd")), "expected panel header for refund usd:\n{out}");
    assert!(flat(&out).contains("own scale"), "expected own-scale note:\n{out}");

    let over = trend(
        &["line", "-x", "date", "-y", "revenue_usd,refund_usd,avg_ticket_usd", "--unit", "$", "--overlay", "-w", "90"],
        &csv,
    );
    assert!(!over.lines().any(|l| l == "refund usd"), "--overlay should keep one plot:\n{over}");
}

#[test]
fn percent_and_non_percent_split_even_within_8x() {
    let mut csv = String::from("month,avg_riders,on_time_pct\n");
    for m in 1..=12 {
        csv.push_str(&format!("2024-{m:02},{},{:.1}\n", 300 + m * 3, 82.0 + (m % 4) as f64));
    }
    let out = trend(&["line", "-x", "month", "-y", "avg_riders,on_time_pct", "-w", "90"], &csv);
    assert!(out.lines().any(|l| l.starts_with("avg riders")), "expected separate panel for avg riders:\n{out}");
    assert!(out.lines().any(|l| l.starts_with("on time pct")), "expected separate panel for on time pct:\n{out}");
    assert!(flat(&out).contains("own scale"), "expected own-scale note:\n{out}");

    let over = trend(&["line", "-x", "month", "-y", "avg_riders,on_time_pct", "--overlay", "-w", "90"], &csv);
    assert!(!over.lines().any(|l| l == "on time pct"), "--overlay should keep one plot:\n{over}");
}

#[test]
fn similar_scale_same_unit_stays_one_plot() {
    let mut csv = String::from("date,in_usd,out_usd\n");
    for i in 1..=20 {
        csv.push_str(&format!("2025-01-{i:02},{},{}\n", 500 + i * 5, 200 + i * 3));
    }
    let out = trend(&["line", "-x", "date", "-y", "in_usd,out_usd", "--unit", "$", "-w", "90"], &csv);
    assert!(!out.lines().any(|l| l == "out usd"), "similar scale should stay one plot:\n{out}");
}

#[test]
fn mixed_unit_suffixes_split_even_with_combined_unit_flag() {
    let mut csv = String::from("date,solar_kwh,temp_c\n");
    for i in 1..=25 {
        csv.push_str(&format!("2025-01-{i:02},{:.1},{:.1}\n", 12.0 + (i % 5) as f64, 18.0 + (i % 4) as f64));
    }
    let out = trend(&["line", "-x", "date", "-y", "solar_kwh,temp_c", "--unit", "kWh / C", "-w", "90"], &csv);
    assert!(out.lines().any(|l| l.starts_with("solar kwh")), "expected separate panel for solar_kwh:\n{out}");
    assert!(out.lines().any(|l| l.starts_with("temp c")), "expected separate panel for temp_c:\n{out}");
}
