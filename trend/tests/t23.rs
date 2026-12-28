use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String, f64) {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        start.elapsed().as_secs_f64(),
    )
}

#[test]
fn periodrows_and_yes_no_scale_linearly_with_many_distinct_values() {
    let mut big_pr = String::from("date,g\n");
    for i in 0..80_000 {
        big_pr.push_str(&format!("2026-{:02}-15,g{}\n", (i % 12) + 1, i % 10_000));
    }
    let (code, out, err, secs) = run_csv(&["bar", "--by", "g", "--per", "month"], &big_pr);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("other"), "{out}");
    assert!(secs < 1.2, "periodrows took {secs:.2}s (expected < 1.2s)");

    let mut big_yn = String::from("name,status\n");
    for i in 0..30_000 {
        big_yn.push_str(&format!("n{i},s{i}\n"));
    }
    let (code, _, err, secs) = run_csv(&["bar", "-x", "name", "-y", "status=nope"], &big_yn);
    assert_eq!(code, 2);
    assert!(err.contains("s0") && err.contains("29992 more"), "{err}");
    assert!(secs < 1.0, "yes_no miss took {secs:.2}s (expected < 1.0s)");
}
