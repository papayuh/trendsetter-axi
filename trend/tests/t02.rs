use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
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
fn iso_week_bound_covers_all_seven_days() {
    // 2026-W14 is Monday 2026-03-30 through Sunday 2026-04-05.
    let csv = "date,v\n\
        2026-03-29,1\n\
        2026-03-30,2\n\
        2026-04-02,3\n\
        2026-04-05,4\n\
        2026-04-06,5\n";
    let (code, out, err) = run_csv(&["line", "--from", "2026-W14", "--to", "2026-W14"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=3"), "{out}");
    assert!(out.contains("first=2") && out.contains("last=4"), "{out}");
}

#[test]
fn lowercase_quarter_bound_covers_all_three_months() {
    let csv = "date,v\n\
        2025-12-31,1\n\
        2026-01-15,2\n\
        2026-02-15,3\n\
        2026-03-31,4\n\
        2026-04-01,5\n";
    let (code, out, err) = run_csv(&["line", "--from", "q1 2026", "--to", "q1 2026"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=3"), "{out}");
    assert!(out.contains("first=2") && out.contains("last=4"), "{out}");
}
