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
fn bins_is_rejected_on_non_hist_charts_and_still_works_on_hist() {
    let timed = "date,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";
    for args in [
        &["line", "--bins", "5"][..],
        &["bar", "--bins", "5"],
        &["spark", "--bins", "5"],
    ] {
        let (code, _, err) = run_csv(args, timed);
        assert_eq!(code, 2, "{args:?} should fail");
        assert!(err.contains("--bins") && err.lines().count() >= 2, "{args:?}: {err}");
    }

    let pairs = "a,b\n1,10\n2,20\n3,30\n";
    let (code, _, err) = run_csv(&["scatter", "--bins", "5"], pairs);
    assert_eq!(code, 2);
    assert!(err.contains("--bins") && err.lines().count() >= 2, "{err}");

    // Existing hist --bins and auto-hist --bins still work.
    let one = "v\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let (code, out, err) = run_csv(&["hist", "-y", "v", "--bins", "5"], one);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("10 values"), "{out}");

    let (code, out, err) = run_csv(&["--bins", "5"], one);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("10 values"), "{out}");
}
