use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn tiny_hist_uses_scientific_notation_consistently() {
    let csv = "v\n1e-9\n1.2e-9\n1.5e-9\n1.8e-9\n2e-9\n2.1e-9\n";
    let (code, out, err) = trend(&["hist", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("0.0000000"), "long decimal zeros leaked:\n{out}");
    assert!(out.contains("e-9"), "{out}");
}

#[test]
fn tight_hist_summary_distinguishes_lowest_and_highest() {
    let csv = "v\n1.000001\n1.0000015\n1.000002\n1.0000025\n1.000003\n1.000004\n";
    let (code, out, err) = trend(&["hist", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    let flat: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(!flat.contains("lowest 1, highest 1"), "collapsed min/max to 1:\n{out}");
    assert!(flat.contains("1.000001") && flat.contains("1.000004"), "{out}");
}

#[test]
fn tiny_hist_odd_cell_and_non_ascii() {
    // Includes exact 0, missing blank cell, and Japanese header.
    let csv = "微小誤差\n0\n1e-9\n\n2e-9\n3e-9\n4e-9\n5e-9\n";
    let (code, out, err) = trend(&["hist", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("微小誤差"), "{out}");
    assert!(!out.contains("0.0000000"), "long decimal zeros leaked:\n{out}");
}
