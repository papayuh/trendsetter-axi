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
fn from_and_to_handle_lowercase_t_and_z_with_seconds_and_minutes() {
    let csv = "\
t,v
2026-01-01T10:00:00Z,1
2026-01-01T10:00:30Z,2
2026-01-01T10:00:45Z,3
2026-01-01T10:01:15Z,4
";
    let (code, lower, err) = run_csv(
        &["line", "--from", "2026-01-01t10:00:00z", "--to", "2026-01-01t10:00:30z"],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    assert!(lower.contains("n=2 "), "should exclude 10:00:45Z: {lower}");
    assert!(lower.contains("max=2 "), "{lower}");

    // Lowercase t with offset (+02:00) also respects second precision.
    let (code, off, err) = run_csv(
        &["line", "--from", "2026-01-01t12:00:00+02:00", "--to", "2026-01-01t12:00:30+02:00"],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    assert!(off.contains("n=2 "), "{off}");

    // Minute precision with lowercase t/z still spans the full minute (60s).
    let (code, mins, err) = run_csv(
        &["line", "--from", "2026-01-01t10:00z", "--to", "2026-01-01t10:00z"],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    assert!(mins.contains("n=3 "), "10:00 should cover 10:00:00..10:00:45: {mins}");

    // Existing uppercase T/Z and date-only bounds still work identically.
    let (code, upper, err) = run_csv(
        &["line", "--from", "2026-01-01T10:00:00Z", "--to", "2026-01-01T10:00:30Z"],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    assert!(upper.contains("n=2 "), "{upper}");
}
