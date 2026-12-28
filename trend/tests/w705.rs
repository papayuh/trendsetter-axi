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
fn sparse_hist_count_axis_uses_whole_integers() {
    let csv = "v\n5\n8\n12\n14\n18\n22\n30\n";
    let (code, out, err) = trend(&["hist", "--target", "15", "-w", "40"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.lines().any(|l| l.trim_start().starts_with("1.0")), "fractional count tick:\n{out}");
    assert!(out.lines().any(|l| l.trim_start().starts_with("1 ") || l.trim_start().starts_with("1\u{2581}")), "{out}");
}

#[test]
fn sparse_hist_odd_cells_and_non_ascii() {
    // Negative values + empty missing cell + Japanese header.
    let csv = "応答差\n-30\n-10\n\n10\n30\n50\n";
    let (code, out, err) = trend(&["hist", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("応答差"), "{out}");
    assert!(!out.lines().any(|l| l.trim_start().starts_with("1.0")), "fractional count tick:\n{out}");
}
