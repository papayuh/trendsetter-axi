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
fn target_is_rejected_on_unsupported_kinds_and_still_works_on_line_bar_hist() {
    let scat = "x,y\n1,10\n2,20\n3,30\n";
    let heat = "x,y,z\nx1,y1,10\nx2,y1,20\nx1,y2,30\nx2,y2,40\n";
    let chg = "k,before,after\na,10,20\nb,30,15\n";
    let rng = "g,v\na,10\na,20\nb,15\nb,25\n";

    for (args, csv) in [
        (&["heat", "--target", "20"][..], heat),
        (&["spark", "--target", "20"][..], scat),
        (&["change", "--target", "20"][..], chg),
        (&["range", "--target", "20"][..], rng),
    ] {
        let (code, _, err) = run_csv(args, csv);
        assert_eq!(code, 2, "{args:?} should fail");
        assert!(err.contains("--target") && err.lines().count() >= 2, "{args:?}: {err}");
    }

    // On a scatter it is a level, with the points on each side counted.
    let (code, out, err) = run_csv(&["scatter", "--target", "20"], scat);
    assert_eq!(code, 0, "scatter --target: {err}");
    assert!(out.contains("1 point lies above 20, 1 below, 1 on it"), "{out}");

    // Existing valid --target uses on line, bar, hist still work.
    let (code, out, err) = run_csv(&["line", "-x", "x", "-y", "y", "--target", "25"], scat);
    assert_eq!(code, 0, "line --target: {err}");
    assert!(out.contains("25"), "{out}");

    let (code, out, err) = run_csv(&["bar", "-x", "k", "-y", "before", "--target", "after"], chg);
    assert_eq!(code, 0, "bar --target col: {err}");
    assert!(out.contains("against"), "{out}");

    let (code, out, err) = run_csv(&["hist", "-y", "y", "--target", "25"], scat);
    assert_eq!(code, 0, "hist --target: {err}");
    assert!(out.contains("25"), "{out}");
}
