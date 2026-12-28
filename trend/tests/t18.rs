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
fn share_rejects_mixed_sign_and_zero_total_while_keeping_valid_cases() {
    let mixed = "name,v\na,-10\nb,20\nc,30\n";
    let (code, _, err) = run_csv(&["bar", "--share"], mixed);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("--share") && err.lines().count() >= 2, "{err}");
    // Without --share, mixed sign still renders.
    assert_eq!(run_csv(&["bar"], mixed).0, 0);

    let zeros = "name,v\na,0\nb,0\n";
    let (code, _, err) = run_csv(&["bar", "--share"], zeros);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("--share") && err.lines().count() >= 2, "{err}");
    assert_eq!(run_csv(&["bar"], zeros).0, 0);

    // Positive bars and all-negative spending bars still work with --share.
    let pos = "name,v\na,75\nb,25\n";
    let (code, out, err) = run_csv(&["bar", "--share"], pos);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("75%") && out.contains("25%"), "{out}");

    let spend = "kind,amount\nrent,-100\nfood,-50\n";
    let (code, out, err) = run_csv(&["bar", "--unit", "$", "--share"], spend);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("67%") || out.contains("66.7%"), "{out}");
}
