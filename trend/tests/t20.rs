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
fn where_matches_iso_timestamps_and_keeps_existing_time_and_missing_forms() {
    let csv = "time,v\n2026-01-01T10:00:00Z,10\n2026-01-01T11:00:00Z,20\n2026-01-01T12:00:00Z,30\n";
    let (code, out, err) = run_csv(&["line", "--where", "time=2026-01-01T10:00:00Z"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=1") && out.contains("first=10"), "{out}");

    let (code, out, err) = run_csv(&["line", "--where", "time!=2026-01-01 10:00:00"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=2") && out.contains("first=20"), "{out}");

    // Existing HH:MM label form and date-only form still work.
    let (code, out, err) = run_csv(&["line", "--where", "time=2026-01-01 11:00"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=1") && out.contains("first=20"), "{out}");

    let dates = "date,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";
    let (code, out, err) = run_csv(&["line", "--where", "date=2026-01-02"], dates);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=1") && out.contains("first=20"), "{out}");
}
