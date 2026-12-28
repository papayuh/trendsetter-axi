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
fn lowest_on_the_way_respects_zeros_and_scale_ratio() {
    let mut csv = String::from("day,sales,marketing,refunds,ticket\n");
    for i in 0..30 {
        let rev = if i == 15 { 0.0 } else { 4000.0 + i as f64 * 20.0 };
        let mkt = if i == 20 { 120.0 } else { 270.0 + (i as f64) * 1.5 };
        let refd = if i == 15 { 0.0 } else { 110.0 + (i % 4) as f64 * 2.0 };
        let tkt = 70.0 + (i % 3) as f64;
        csv.push_str(&format!("{i},{rev},{mkt},{refd},{tkt}\n"));
    }
    let out = trend(
        &["line", "-x", "day", "-y", "sales,marketing,refunds,ticket", "--unit", "$", "-w", "110"],
        &csv,
    );
    assert!(!flat(&out).contains("was lowest on the way"), "false on-the-way claim:\n{out}");
}

#[test]
fn lowest_on_the_way_must_be_lowest_across_all_series() {
    let mut csv = String::from("step,alpha,beta,gamma,delta\n");
    for i in 0..25 {
        let a = if i == 8 { 3.0 } else { 9.0 + (i % 3) as f64 * 0.2 };
        let b = 15.0 + (i as f64) * 0.1;
        let g = if i < 12 { 20.0 - i as f64 * 1.2 } else { 6.0 + (i - 12) as f64 * 0.5 };
        let d = 18.0 + (i as f64) * 0.2;
        csv.push_str(&format!("{i},{a:.1},{b:.1},{g:.1},{d:.1}\n"));
    }
    let out = trend(
        &["line", "-x", "step", "-y", "alpha,beta,gamma,delta", "--better", "lower", "--unit", "ms", "-w", "110"],
        &csv,
    );
    assert!(!flat(&out).contains("gamma was lowest on the way"), "gamma (low 6) was not lowest (alpha hit 3):\n{out}");
}

#[test]
fn zero_drop_beats_smaller_positive_dip_at_same_scale() {
    let mut csv = String::from("x,a,b,c\n");
    for i in 0..24 {
        let a = if i == 10 { 0.0 } else { 150.0 + i as f64 };
        let b = if i == 12 { 60.0 } else { 100.0 + i as f64 * 0.5 };
        let c = 180.0 + i as f64;
        csv.push_str(&format!("{i},{a},{b},{c}\n"));
    }
    let out = trend(&["line", "-x", "x", "-y", "a,b,c", "--unit", "pts", "-w", "110"], &csv);
    assert!(!flat(&out).contains("b was lowest on the way"), "b cannot be lowest when a hit 0:\n{out}");
}

#[test]
fn noisy_series_low_prevents_false_lowest_on_the_way() {
    // Three similar-scale series; a oscillates down to 20, while b dips smoothly from 100 to 60.
    let mut csv = String::from("x,a,b,c\n");
    for i in 0..24 {
        let a = if i % 2 == 0 { 110.0 } else { 20.0 + (i % 3) as f64 };
        let b = if i < 12 { 100.0 - i as f64 * 3.5 } else { 58.0 + (i - 12) as f64 * 2.5 };
        let c = 150.0 + i as f64;
        csv.push_str(&format!("{i},{a:.1},{b:.1},{c:.1}\n"));
    }
    let out = trend(&["line", "-x", "x", "-y", "a,b,c", "--unit", "pts", "-w", "110"], &csv);
    assert!(!flat(&out).contains("b was lowest on the way"), "b (low 58) is not lowest when a hit 20:\n{out}");
}
