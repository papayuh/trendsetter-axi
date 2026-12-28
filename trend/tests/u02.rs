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
fn sort_and_as_is_rejected_on_auto_and_explicit_non_bar() {
    let timed = "date,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";
    let nums = "v\n10\n20\n30\n40\n50\n";
    let scat = "x,y\n1,10\n2,20\n3,30\n";
    for (args, csv, flag) in [
        (&["--sort"][..], timed, "--sort"),
        (&["--sort"][..], nums, "--sort"),
        (&["--sort"][..], scat, "--sort"),
        (&["--as-is"][..], timed, "--as-is"),
        (&["line", "--as-is"][..], timed, "--as-is"),
        (&["hist", "-y", "v", "--as-is"][..], timed, "--as-is"),
        (&["scatter", "--as-is"][..], scat, "--as-is"),
    ] {
        let (code, _, err) = run_csv(args, csv);
        assert_eq!(code, 2, "{args:?} should fail, stderr:\n{err}");
        assert!(err.contains(flag) && err.lines().count() >= 2, "{args:?}: {err}");
    }

    // Auto-inferred bar charts still accept --sort and --as-is.
    let bars = "k,v\na,10\nb,30\nc,20\n";
    let (code, out, err) = run_csv(&["--sort"], bars);
    assert_eq!(code, 0, "auto bar --sort should succeed: {err}");
    let pos = |k: &str| out.lines().position(|l| l.trim_start().starts_with(k) && l.contains('█')).unwrap();
    assert!(pos("b ") < pos("c "), "{out}");

    let (code, out, err) = run_csv(&["--as-is"], bars);
    assert_eq!(code, 0, "auto bar --as-is should succeed: {err}");
    let pos = |k: &str| out.lines().position(|l| l.trim_start().starts_with(k) && l.contains('█')).unwrap();
    assert!(pos("a ") < pos("b "), "{out}");
}
