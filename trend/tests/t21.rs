use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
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
    )
}

#[test]
fn period_bar_mark_validates_ambiguous_dates_and_adds_hints_while_keeping_valid_marks() {
    let csv = "date\n2026-01-05\n2026-02-05\n2026-03-05\n";

    let (code, _, err) = run_csv(&["bar", "--per", "month", "--mark", "01/02/2026=a"], csv);
    assert_eq!(code, 2, "ambiguous slash date should fail: {err}");
    assert!(err.lines().count() >= 2, "expected ISO hint: {err}");

    let (code, _, err) = run_csv(&["bar", "--per", "month", "--mark", "2020-01-01=old"], csv);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("2026") && err.lines().count() >= 2, "expected range+hint: {err}");

    let (code, _, err) = run_csv(
        &["bar", "--per", "month", "--mark", "2026-01-05=a", "--mark", "2026-02-05=b"],
        csv,
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.lines().count() >= 2, "expected hint: {err}");

    // Valid ISO mark and --mark none still work.
    let (code, out, err) = run_csv(&["bar", "--per", "month", "--mark", "2026-02-05=launch"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("launch"), "{out}");

    let (code, _, err) = run_csv(&["bar", "--per", "month", "--mark", "none"], csv);
    assert_eq!(code, 0, "{err}");
}
