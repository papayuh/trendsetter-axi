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
fn column_list_caps_wide_tables_at_20_columns() {
    let mut csv = String::from("day");
    for i in 0..50 {
        csv.push_str(&format!(",col{i}"));
    }
    csv.push_str("\n2026-01-01");
    for i in 0..50 {
        csv.push_str(&format!(",{i}"));
    }
    csv.push('\n');

    let (code, _, err) = run_csv(&["line", "-y", "nonexistent"], &csv);
    assert_eq!(code, 2);
    assert!(err.contains("and 31 more"), "expected capped column list:\n{err}");
    assert!(!err.contains("col49"), "should not dump all 51 columns:\n{err}");

    // Small tables (<= 20 columns) remain uncapped.
    let small = "a,b,c\n1,2,3\n";
    let (code, _, err) = run_csv(&["line", "-y", "nope"], small);
    assert_eq!(code, 2);
    assert!(err.contains("columns: a (number), b (number), c (number)"), "{err}");
    assert!(!err.contains("more"), "{err}");
}
