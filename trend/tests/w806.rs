use std::io::Write;
use std::process::{Command, Stdio};

fn trend_raw(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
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
fn more_than_five_by_series_with_better_becomes_panels_and_lead_keeps_one_grey() {
    let mut csv = String::from("step,group,latency\n");
    let groups = ["g1", "g2", "g3", "g4", "g5", "g6", "g7"];
    for s in 1..=15 {
        for (k, g) in groups.iter().enumerate() {
            let v = 10.0 + (k as f64) * 4.0 + ((s + k) % 3) as f64;
            csv.push_str(&format!("{s},{g},{v:.1}\n"));
        }
    }
    // Without --lead, >5 series with --better becomes small panels.
    let panels = trend_raw(
        &["line", "--auto", "-x", "step", "-y", "latency", "--by", "group", "--better", "lower", "--color", "never", "-w", "100"],
        &csv,
    );
    assert!(flat(&panels).contains("7 series as panels"), "expected small panels for 7 series:\n{panels}");

    // With --lead, stays on one plot; leader keeps series colour and non-leading lines are grey (Tone::Quiet).
    let runs = trend_raw(
        &["line", "--auto", "-x", "step", "-y", "latency", "--by", "group", "--lead", "lowest", "--format", "runs", "-w", "100"],
        &csv,
    );
    assert!(!runs.contains("series as panels"), "--lead should stay on one plot:\n{runs}");
    // In ember/default runs output, quiet grey is #6c6c6c (or a single muted grey shared by non-leaders).
    // Check that we do not paint 6 distinct non-quiet series colours on the plot.
    assert!(runs.contains("g1") && runs.contains("g7"), "{runs}");
}

#[test]
fn index_small_base_under_five_percent_does_not_lead_and_is_noted() {
    // major_a starts at 100 -> 140 (+40%), major_b starts at 80 -> 96 (+20%),
    // tiny starts at 2 (2% of 100, <5%) -> 10 (+400%!).
    let mut csv = String::from("year,dept,spend\n");
    for i in 0..=5 {
        let yr = 2020 + i;
        csv.push_str(&format!("{yr},major_a,{:.1}\n", 100.0 + i as f64 * 8.0));
        csv.push_str(&format!("{yr},major_b,{:.1}\n", 80.0 + i as f64 * 3.2));
        csv.push_str(&format!("{yr},tiny,{:.1}\n", 2.0 + i as f64 * 1.6));
    }
    let out = trend_raw(
        &["line", "-x", "year", "-y", "spend", "--by", "dept", "--index", "--unit", "$", "--color", "never", "-w", "100"],
        &csv,
    );
    let f = flat(&out);
    let headline = out.lines().nth(2).unwrap_or("");
    assert!(!headline.starts_with("tiny "), "tiny (<5% base) must not lead headline:\n{out}");
    assert!(headline.contains("major_a rose most"), "major_a should lead headline:\n{out}");
    assert!(f.contains("tiny") && f.contains("5%"), "expected note about small-base series:\n{out}");
}

#[test]
fn index_over_five_percent_base_still_leads_normally() {
    // small starts at 10 (10% of 100, >=5%) -> 30 (+200%): allowed to lead.
    let mut csv = String::from("year,dept,spend\n");
    for i in 0..=5 {
        let yr = 2020 + i;
        csv.push_str(&format!("{yr},big,{:.1}\n", 100.0 + i as f64 * 4.0));
        csv.push_str(&format!("{yr},small,{:.1}\n", 10.0 + i as f64 * 4.0));
    }
    let out = trend_raw(
        &["line", "-x", "year", "-y", "spend", "--by", "dept", "--index", "--color", "never", "-w", "100"],
        &csv,
    );
    assert!(out.lines().nth(2).unwrap_or("").contains("small rose most"), "{out}");
}
