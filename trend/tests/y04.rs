use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args).args(["--color", "never"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn one_date_a_line() {
    let (code, out, err) = trend(&["bar", "--per", "day"], "2026-01-01\n2026-01-01\n2026-01-02\n2026-01-04\n");
    assert_eq!(code, 0, "{err}");
    let (_, headed, _) = trend(&["bar", "--per", "day"], "date\n2026-01-01\n2026-01-01\n2026-01-02\n2026-01-04\n");
    assert_eq!(out, headed);
}
#[test]
fn times_too() {
    let (code, _, err) = trend(&["bar", "--per", "hour"], "2026-01-01T10:00:00Z\n2026-01-01T10:30:00Z\n2026-01-01T12:00:00Z\n");
    assert_eq!(code, 0, "{err}");
}
#[test]
fn numbers_and_wider_rows_still_need_a_header() {
    for input in ["2026-01-01,5\n2026-01-02,7\n", "2026-01-01\n", "2026-01-01\n7\n"] {
        let (code, _, err) = trend(&["bar", "--per", "day"], input);
        assert_eq!(code, 2, "{input} {err}");
    }
}
