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
fn target_resolves_case_insensitively_and_errors_include_hints() {
    let csv = "team,actual,budget,note\na,100,120,ok\nb,150,140,hi\n";
    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "Budget"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("budget") && out.contains("120") && out.contains("140"), "{out}");

    // Numeric targets (including 0) and exact column names still work.
    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "120"], csv);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "0"], csv);
    assert_eq!(code, 0, "{err}");

    // Non-number column and negative target both include hints.
    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "note"], csv);
    assert_eq!(code, 2, "{err}");
    assert!(err.lines().count() >= 2 && err.contains("actual"), "{err}");

    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "-5"], csv);
    assert_eq!(code, 2, "{err}");
    assert!(err.lines().count() >= 2, "{err}");

    // Ambiguous case collision is rejected.
    let amb = "team,actual,goal,GOAL\na,100,120,130\n";
    let (code, _, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "Goal"], amb);
    assert_eq!(code, 2, "{err}");
}
