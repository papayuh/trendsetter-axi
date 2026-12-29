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
fn huge_times_ratios_format_compactly_in_summaries_and_change_charts() {
    assert_eq!(trend::chart::words::times(2.3), "2.3×");
    assert_eq!(trend::chart::words::times(15.0), "15×");
    assert_eq!(trend::chart::words::times(1234.0), "1,234×");
    assert_eq!(trend::chart::words::times(1e6), "1M×");
    assert_eq!(trend::chart::words::times(1e50), "1e50×");

    let chg = "k,before,after\na,1,1e50\nb,10,20\n";
    let (code, out, err) = run_csv(&["change", "-w", "60"], chg);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("1e50×"), "change column dropped or uncompacted:\n{out}");
    assert!(out.contains("before → after"), "columns dropped:\n{out}");

    let line_csv = "d,v\n2026-01-01,1\n2026-01-02,1e50\n2026-01-03,1e100\n";
    let (code, out, err) = run_csv(&["line", "--auto", "--log", "-w", "60"], line_csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("rose 1e100× from 1 to 1e100"), "summary dropped or uncompacted:\n{out}");

    // Existing < 1e6 ratios stay unchanged.
    let mid = "d,v\n2026-01-01,5\n2026-01-02,71\n";
    let (code, out, err) = run_csv(&["line", "--auto", "--style", "stroke", "-w", "60"], mid);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("14.2×"), "{out}");
}
