use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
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
fn cumulative_and_averaged_do_not_overflow_huge_values() {
    let cum = "date,v\n2026-01-01,1e299\n2026-01-02,1e299\n2026-01-03,1e299\n";
    let (code, out, err) = run_csv(&["line", "--cumulative"], cum);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=3"), "{out}");

    let dup = "date,v\n2026-01-01,4e299\n2026-01-01,6e299\n2026-01-02,4e299\n2026-01-02,6e299\n";
    let (code, out, err) = run_csv(&["line"], dup);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n=2"), "{out}");

    // Decimal dust stays tidy.
    let dec = "date,v\n2026-01-01,0.1\n2026-01-02,0.2\n";
    let (code, out, err) = run_csv(&["line", "--cumulative"], dec);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("last=0.3"), "{out}");
}
