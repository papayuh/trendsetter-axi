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
fn derived_sums_and_products_have_no_float_dust() {
    let add = "d,a,b\n2026-01-01,0.1,0.2\n2026-01-02,0.2,0.4\n";
    let (code, out, err) = run_csv(&["line", "-y", "a+b"], add);
    assert_eq!(code, 0, "{err}");
    let stat = out.lines().find(|l| l.starts_with("a + b: n=")).unwrap_or("");
    assert!(stat.contains("first=0.3 "), "{stat}");
    assert!(stat.contains("last=0.6 "), "{stat}");

    let mul = "d,a,b\n2026-01-01,0.1,0.2\n2026-01-02,0.3,3\n";
    let (code, out, err) = run_csv(&["line", "-y", "a*b"], mul);
    assert_eq!(code, 0, "{err}");
    let stat = out.lines().find(|l| l.starts_with("a * b: n=")).unwrap_or("");
    assert!(stat.contains("first=0.02 "), "{stat}");
    assert!(stat.contains("last=0.9 "), "{stat}");
}
