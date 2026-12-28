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
fn check_numeric_hints_the_failing_flag_for_x_y_and_z() {
    let csv = "date,a,b,ms\n2026-01-01,x1,y1,10\n2026-01-02,x2,y2,20\n";

    let (code, _, err) = run_csv(&["scatter", "-x", "date", "-y", "ms"], csv);
    assert_eq!(code, 2);
    assert!(err.contains("holds times, not numbers"), "{err}");
    assert!(err.contains("pass a number column to -x"), "wrong flag in hint: {err}");

    let (code, _, err) = run_csv(&["heat", "-x", "a", "-y", "b", "-z", "date"], csv);
    assert_eq!(code, 2);
    assert!(err.contains("holds times, not numbers"), "{err}");
    assert!(err.contains("pass a number column to -z"), "wrong flag in hint: {err}");

    // Existing behavior: -y still hints -y.
    let (code, _, err) = run_csv(&["line", "-y", "date"], csv);
    assert_eq!(code, 2);
    assert!(err.contains("holds times, not numbers"), "{err}");
    assert!(err.contains("pass a number column to -y"), "{err}");
}
