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
fn periodrows_preserves_tiny_and_huge_totals_and_tidies_decimal_dust() {
    let tiny = "\
date,svc,val
2026-01-01,a,1e-10
2026-01-01,b,2e-10
2026-01-02,a,3e-10
2026-01-02,b,4e-10
";
    let (code, out, err) = run_csv(&["bar", "--by", "svc", "--per", "day", "-y", "val", "--sum"], tiny);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("first=0 "), "tiny values rounded to 0: {out}");
    assert!(out.contains("last=3e-10") && out.contains("last=4e-10"), "{out}");

    let huge = "\
date,svc,val
2026-01-01,a,1e295
2026-01-01,b,2e295
2026-01-02,a,3e295
2026-01-02,b,4e295
";
    let (code, out, err) = run_csv(&["bar", "--by", "svc", "--per", "day", "-y", "val", "--sum"], huge);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("last=3e295") && out.contains("last=4e295"), "{out}");

    // Existing behavior: normal decimal sums still tidy float dust.
    let dec = "\
date,svc,val
2026-01-01,a,0.1
2026-01-01,a,0.2
2026-01-01,b,1.0
2026-01-02,a,0.5
2026-01-02,b,2.0
";
    let (code, out, err) = run_csv(&["bar", "--by", "svc", "--per", "day", "-y", "val", "--sum"], dec);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("first=0.3 "), "{out}");
}
