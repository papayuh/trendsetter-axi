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
fn due_rejects_ambiguous_slash_dates_and_accepts_unambiguous_and_iso_dates() {
    let csv = "d,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";

    // Ambiguous slash date must be rejected with a hint.
    let (code, _, err) = run_csv(&["line", "-y", "v", "--target", "100", "--due", "03/04/2027"], csv);
    assert_eq!(code, 2, "ambiguous --due should fail");
    assert!(err.contains("--due") && err.lines().count() >= 2, "{err}");

    // Unambiguous slash dates and ISO dates succeed.
    for ok_date in ["2027-03-31", "25/03/2027", "03/25/2027", "05/05/2027"] {
        let (code, out, err) = run_csv(&["line", "-y", "v", "--target", "100", "--due", ok_date], csv);
        assert_eq!(code, 0, "--due {ok_date} failed: {err}");
        assert!(out.contains("even pace to 100"), "--due {ok_date}: {out}");
    }

    // Invalid date still fails.
    let (code, _, err) = run_csv(&["line", "-y", "v", "--target", "100", "--due", "not-a-date"], csv);
    assert_eq!(code, 2);
    assert!(err.contains("--due") && err.lines().count() >= 2, "{err}");
}
