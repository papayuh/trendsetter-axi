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
fn single_row_numeric_x_line_chart_does_not_panic() {
    for csv in [
        "x,y\n10,20\n",
        "x,y\n10,-5\n",
        "x,y\n10,0\n",
    ] {
        let (code, out, err) = run_csv(&["line"], csv);
        assert_eq!(code, 0, "1-row line panicked or failed for {csv:?}:\n{err}");
        assert!(!out.trim().is_empty(), "expected chart output for {csv:?}");
    }

    // Uneven multi-row numeric x still works cleanly.
    let uneven = "x,y\n1,10\n2,20\n100,30\n";
    let (code, out, err) = run_csv(&["line"], uneven);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("steps of x") || out.contains("evenly spaced") || out.contains("100"), "{out}");
}
