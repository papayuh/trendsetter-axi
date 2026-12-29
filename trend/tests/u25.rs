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
fn unsupported_raw_no_gap_and_fine_flags_are_rejected() {
    let bars = "k,v\na,10\nb,20\nc,30\n";
    let ts = "date,a,b\n2026-01-01,10,20\n2026-01-02,20,30\n2026-01-03,30,40\n";
    let heat = "x,y,z\nx1,y1,10\nx2,y1,20\nx1,y2,30\nx2,y2,40\n";

    for (args, csv, flag) in [
        (&["bar", "--raw"][..], bars, "--raw"),
        (&["hist", "-y", "a", "--raw"], ts, "--raw"),
        (&["bar", "--no-gap"], bars, "--no-gap"),
        (&["hist", "-y", "a", "--no-gap"], ts, "--no-gap"),
        (&["bar", "--fine"], bars, "--fine"),
        (&["hist", "-y", "a", "--fine"], ts, "--fine"),
        (&["heat", "--fine"], heat, "--fine"),
        (&["spark", "--fine"], ts, "--fine"),
    ] {
        let (code, _, err) = run_csv(args, csv);
        assert_eq!(code, 2, "{args:?} should fail, stderr:\n{err}");
        assert!(err.contains(flag) && err.lines().count() >= 2, "{args:?}: {err}");
    }

    // Supported combinations still succeed.
    assert_eq!(run_csv(&["line", "--raw"], ts).0, 0);
    assert_eq!(run_csv(&["scatter", "-x", "a", "-y", "b", "--raw"], ts).0, 0);
    assert_eq!(run_csv(&["line", "--no-gap"], ts).0, 0);
    assert_eq!(run_csv(&["line", "--fine"], ts).0, 0);
    assert_eq!(run_csv(&["scatter", "-x", "a", "-y", "b", "--fine"], ts).0, 0);
}
