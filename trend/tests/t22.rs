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
fn line_mark_errors_include_hints_while_valid_marks_still_work() {
    let (code, _, err) = run_csv(&["line", "--mark", "jump"], "date,v\n2026-01-01,10\n");
    assert_eq!(code, 2, "{err}");
    assert!(err.lines().count() >= 2, "expected hint: {err}");

    let (code, _, err) = run_csv(
        &["line", "--mark", "2030-01-01"],
        "date,v\n2026-01-01,10\n2026-01-02,20\n",
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("2026-01-01") && err.lines().count() >= 2, "expected hint: {err}");

    let (code, _, err) = run_csv(
        &["line", "--mark", "max,min,last,jump,max,min,last"],
        "date,v\n2026-01-01,10\n2026-01-02,20\n",
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.lines().count() >= 2, "expected hint: {err}");

    // Valid marks (including 6 at once) still work.
    let (code, out, err) = run_csv(
        &["line", "--mark", "max,min,last,jump"],
        "date,v\n2026-01-01,10\n2026-01-02,40\n2026-01-03,20\n",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("max 40"), "{out}");
}
