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
fn where_error_hint_truncates_huge_cell_values() {
    let big = "a".repeat(20_000);
    let csv = format!("blob,v\n{big},1\nshort,2\n");
    let (code, _, err) = run_csv(&["bar", "--where", "blob=nope"], &csv);
    assert_eq!(code, 2);
    assert!(err.len() < 300, "stderr dumped huge value ({} bytes):\n{}", err.len(), &err[..200.min(err.len())]);
    assert!(err.contains('…') && err.contains("short"), "expected truncated value and short value:\n{err}");

    // Short values remain untouched.
    let small = "region,v\nnorth,1\nsouth,2\n";
    let (code, _, err) = run_csv(&["bar", "--where", "region=west"], small);
    assert_eq!(code, 2);
    assert!(err.contains("region holds: north, south"), "{err}");
}
