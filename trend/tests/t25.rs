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
fn since_before_all_rows_does_not_format_infinity_in_subtitle() {
    let timed = "date,a,b\n2026-01-01,100,200\n2026-01-02,110,190\n2026-01-03,120,220\n";
    let (code, out, err) = run_csv(&["line", "--since", "2025-01-01"], timed);
    assert_eq!(code, 0, "{err}");
    let subtitle = out.lines().nth(1).unwrap_or("");
    assert!(!subtitle.contains("Aug 17"), "bogus date in subtitle: {subtitle}");
    assert!(subtitle.contains("change since the first value"), "{subtitle}");

    let numeric = "x,a,b\n10,100,200\n20,120,180\n30,150,210\n";
    let (code, out, err) = run_csv(&["line", "-x", "x", "--since", "1"], numeric);
    assert_eq!(code, 0, "{err}");
    let subtitle = out.lines().nth(1).unwrap_or("");
    assert!(!subtitle.contains("change since 0"), "bogus 0 in subtitle: {subtitle}");
    assert!(subtitle.contains("change since the first value"), "{subtitle}");

    // Existing behavior: --since within range still names that date.
    let (code, out, err) = run_csv(&["line", "--since", "2026-01-02"], timed);
    assert_eq!(code, 0, "{err}");
    let subtitle = out.lines().nth(1).unwrap_or("");
    assert!(subtitle.contains("change since Jan 2"), "{subtitle}");

    // Existing behavior: --index without --since still works.
    let (code, out, err) = run_csv(&["line", "--index"], timed);
    assert_eq!(code, 0, "{err}");
    let subtitle = out.lines().nth(1).unwrap_or("");
    assert!(subtitle.contains("change since the first value"), "{subtitle}");
}
