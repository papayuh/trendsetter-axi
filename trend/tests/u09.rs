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
fn negative_and_zero_height_top_bins_and_last_are_rejected() {
    let csv = "day,sales,region\n2026-01-01,100,north\n2026-01-02,200,south\n2026-01-03,150,north\n";
    for (args, flag) in [
        (&["line", "--height", "0"][..], "--height"),
        (&["line", "--height", "-3"][..], "--height"),
        (&["bar", "--top", "0"][..], "--top"),
        (&["bar", "--top", "-2"][..], "--top"),
        (&["hist", "-y", "sales", "--bins", "0"][..], "--bins"),
        (&["hist", "-y", "sales", "--bins", "-4"][..], "--bins"),
        (&["line", "--last", "-1"][..], "--last"),
        (&["line", "--last", "0"][..], "--last"),
    ] {
        let (code, _, err) = run_csv(args, csv);
        assert_eq!(code, 2, "{args:?} should fail, stderr:\n{err}");
        assert!(err.contains(flag) && err.lines().count() >= 2, "{args:?}: {err}");
    }

    // Valid positive values still work, and -w clamping stays unchanged.
    let (code, _, err) = run_csv(&["bar", "--top", "1"], csv);
    assert_eq!(code, 0, "valid --top 1 should succeed: {err}");
    let (code, _, err) = run_csv(&["line", "-w", "40", "--height", "6"], csv);
    assert_eq!(code, 0, "valid -w 40 --height 6 should succeed: {err}");
}
