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
    let all = [out.stdout, out.stderr].concat();
    String::from_utf8_lossy(&all).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_yes_or_no_column_is_offered_as_a_share_of_rows() {
    let out = trend(&["bar", "-x", "gym", "-y", "renewed"], "gym,renewed\nA,yes\nA,no\nB,yes\n");
    assert!(out.contains("-y renewed=yes"), "{out}");
}

#[test]
fn rows_with_a_bad_date_are_told_once() {
    let mut csv = String::from("day,v\nsoon,1\n");
    for i in 0..60 {
        csv.push_str(&format!("2025-{:02}-{:02},{}\n", 1 + i / 28, 1 + i % 28, 10 + i % 5));
    }
    let out = trend(&["line", "-x", "day", "-y", "v"], &csv);
    assert!(out.contains("1 bad date in day left out") && !out.contains("no x value"), "{out}");
}

#[test]
fn one_dropped_week_is_named_when_period_means_would_hide_it() {
    let mut csv = String::from("week,depot,profit\n");
    let mut seed = 7u64;
    for w in 0..26 {
        for (depot, base) in [("North", 900.0), ("South", 2600.0), ("West", 100.0), ("East", 1700.0)] {
            seed = (seed * 1103515245 + 12345) % (1 << 31);
            let noise = ((seed >> 8) % 2000) as f64 - 1000.0;
            let drop = if depot == "South" && w == 17 { 4000.0 } else { 0.0 };
            let day = 5 + w * 7;
            let (m, d) = [31, 28, 31, 30, 31, 30, 31]
                .iter()
                .enumerate()
                .scan(day, |left: &mut usize, (m, &len): (usize, &usize)| {
                    let here = *left;
                    *left = (*left).saturating_sub(len);
                    Some((m + 1, here, len))
                })
                .find(|&(_, here, len)| here <= len)
                .map(|(m, here, _)| (m, here))
                .unwrap();
            csv.push_str(&format!("2026-{m:02}-{d:02},{depot},{}\n", base + noise - drop));
        }
    }
    let out = trend(&["line", "--auto", "-x", "week", "-y", "profit", "--by", "depot", "-w", "100"], &csv);
    assert!(out.contains("lowest single week") && out.contains(" of South: "), "{out}");
}
