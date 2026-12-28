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
fn yes_no_empty_value_measures_missing_rows() {
    let csv = "team,err\na,\na,ok\na,ok\na,ok\nb,\nb,\nb,ok\nb,ok\n";
    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "err="], csv);
    assert_eq!(code, 0, "expected -y err= to succeed, stderr:\n{err}");
    assert!(out.contains("25.0%"), "expected 25.0% for team a:\n{out}");
    assert!(out.contains("50.0%"), "expected 50.0% for team b:\n{out}");
    assert!(out.contains("missing"), "expected 'missing' label:\n{out}");
}

#[test]
fn yes_no_empty_value_errors_when_nothing_missing() {
    let csv = "team,err\na,ok\nb,ok\n";
    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "err="], csv);
    assert_eq!(code, 2, "expected exit 2 when no rows are missing, stderr:\n{err}");
    assert!(!err.trim().is_empty());
}

#[test]
fn yes_no_non_empty_value_unchanged() {
    let csv = "team,err\na,timeout\na,ok\na,\nb,timeout\nb,timeout\n";
    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "err=timeout"], csv);
    assert_eq!(code, 0, "non-empty still works, stderr:\n{err}");
    assert!(out.contains("50.0%"), "null must not dilute team a:\n{out}");
    assert!(out.contains("100.0%"), "expected 100.0% for team b:\n{out}");
}
