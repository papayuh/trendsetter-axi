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
fn share_is_rejected_where_not_supported_and_still_works_on_bars() {
    let line_csv = "date,v\n2026-01-01,10\n2026-01-02,20\n2026-01-03,30\n";
    for args in [
        &["line", "--share"][..],
        &["hist", "-y", "v", "--share"],
        &["spark", "--share"],
    ] {
        let (code, _, err) = run_csv(args, line_csv);
        assert_eq!(code, 2, "{args:?} should fail");
        assert!(err.contains("--share") && err.lines().count() >= 2, "{args:?}: {err}");
    }

    let pair_csv = "team,actual,budget\neng,100,120\nsales,150,130\n";
    for args in [
        &["bar", "-x", "team", "-y", "actual,budget", "--share"][..],
        &["bar", "-x", "team", "-y", "actual", "--target", "budget", "--share"],
        &["change", "--share"],
    ] {
        let (code, _, err) = run_csv(args, pair_csv);
        assert_eq!(code, 2, "{args:?} should fail");
        assert!(err.contains("--share") && err.lines().count() >= 2, "{args:?}: {err}");
    }

    // bar --vs --share is rejected.
    let dir = format!("{}/t33", env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let before = format!("{dir}/before.csv");
    std::fs::write(&before, "k,v\na,10\nb,20\n").unwrap();
    let (code, _, err) = run_csv(&["bar", "-", "--vs", &before, "--share"], "k,v\na,15\nb,25\n");
    assert_eq!(code, 2, "bar --vs --share should fail");
    assert!(err.contains("--share") && err.lines().count() >= 2, "{err}");

    // Existing valid --share uses still work.
    let (code, out, err) = run_csv(&["bar", "--share"], "k,v\na,75\nb,25\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("75%") && out.contains("25%"), "{out}");

    let (code, out, err) = run_csv(&["bar", "--per", "month", "--share"], "d,v\n2026-01-05,1\n2026-02-05,1\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("50%"), "{out}");

    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "actual", "--target", "100", "--share"], pair_csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("60%") && out.contains("40%"), "{out}");
}
