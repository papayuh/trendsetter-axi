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
fn cumulative_summary_and_month_totals_preserve_tiny_and_huge_values() {
    let tiny = "\
date,v
2026-01-01,1e-11
2026-01-02,2e-11
2026-02-01,3e-11
";
    let (code, out, err) = run_csv(&["line", "-y", "v", "--cumulative"], tiny);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("6e-11 in all by Feb 1"), "summary rounded to 0: {out}");
    assert!(out.contains("total v Jan 2026: 3e-11"), "Jan total rounded to 0: {out}");
    assert!(out.contains("total v Feb 2026: 3e-11"), "Feb total rounded to 0: {out}");

    let huge = "\
date,v
2026-01-01,1e298
2026-01-02,2e298
2026-02-01,3e298
";
    let (code, out, err) = run_csv(&["line", "-y", "v", "--cumulative"], huge);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("total v Jan 2026: 3e298"), "Jan total overflowed: {out}");
    assert!(out.contains("total v Feb 2026: 3e298"), "Feb total overflowed: {out}");

    // Existing behavior: normal values >= 1 keep clean decimals.
    let normal = "\
date,v
2026-01-01,10.1
2026-01-02,20.2
2026-02-01,15.3
";
    let (code, out, err) = run_csv(&["line", "-y", "v", "--cumulative"], normal);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("45.6 in all by Feb 1"), "{out}");
    assert!(out.contains("total v Jan 2026: 30.3"), "{out}");
    assert!(out.contains("total v Feb 2026: 15.3"), "{out}");
}
