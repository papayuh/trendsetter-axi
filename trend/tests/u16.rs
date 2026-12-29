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
fn spaced_column_hints_are_quoted_and_auto_kind_hint_is_runnable() {
    let spaced = "Order Date,Total Sales,Region Name\n2026-01-01,100,North\n2026-01-02,200,South\n";
    let (code, _, err) = run_csv(&["bar", "-x", "Region"], spaced);
    assert_eq!(code, 2);
    assert!(err.contains("did you mean -x 'Region Name'?"), "expected quoted hint:\n{err}");

    // Plain column names stay unquoted.
    let plain = "date,sales\n2026-01-01,100\n2026-01-02,200\n";
    let (code, _, err) = run_csv(&["line", "-y", "sale"], plain);
    assert_eq!(code, 2);
    assert!(err.contains("did you mean -y sales?"), "plain name should not be quoted:\n{err}");

    // All-text CSV is shown as a whole and suggests a runnable `trend bar ... -x a` command instead of impossible `trend line`.
    let all_text = "team,status\nalpha,ok\nbeta,fail\n";
    let (code, out, err) = run_csv(&[], all_text);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("trend bar -x team"), "expected runnable bar hint:\n{out}");
    assert!(!out.contains("trend line"), "should not suggest impossible line placeholder:\n{out}");

    // Two-text + one-number CSV suggests runnable commands with both columns.
    let two_text = "region,team,sales\nnorth,a,10\nsouth,b,20\n";
    let (code, out, err) = run_csv(&[], two_text);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("trend box -x region -y sales") && out.contains("trend bar -x region"), "{out}");
}
