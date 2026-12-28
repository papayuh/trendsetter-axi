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
fn sort_is_rejected_on_non_bar_and_with_as_is_and_still_works_on_bar() {
    let timed = "date,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";
    let scat = "x,y\n1,10\n2,20\n3,30\n";
    let heat = "x,y,z\nx1,y1,10\nx2,y1,20\nx1,y2,30\nx2,y2,40\n";
    for (args, csv) in [
        (&["line", "--sort"][..], timed),
        (&["hist", "-y", "v", "--sort"], timed),
        (&["scatter", "--sort"], scat),
        (&["heat", "--sort"], heat),
        (&["spark", "--sort"], timed),
    ] {
        let (code, _, err) = run_csv(args, csv);
        assert_eq!(code, 2, "{args:?} should fail");
        assert!(err.contains("--sort") && err.lines().count() >= 2, "{args:?}: {err}");
    }

    let bars = "k,v\na,10\nb,30\nc,20\n";
    let (code, _, err) = run_csv(&["bar", "--sort", "--as-is"], bars);
    assert_eq!(code, 2, "--sort --as-is should fail");
    assert!(err.contains("--sort") && err.contains("--as-is") && err.lines().count() >= 2, "{err}");

    // Existing bar --sort still works.
    let (code, out, err) = run_csv(&["bar", "--sort"], bars);
    assert_eq!(code, 0, "{err}");
    assert!(out.find("b ").unwrap() < out.find("c ").unwrap(), "{out}");
}
