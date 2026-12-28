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
fn timeline_recognizes_nanosecond_duration_columns_and_units() {
    let ns_csv = "\
task,start,duration_ns
a,2026-01-01 10:00:00,5000000
b,2026-01-01 10:00:00.005,12000000
";
    let (code, out, err) = run_csv(&["timeline"], ns_csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("57d"), "duration_ns misread as seconds:\n{out}");
    assert!(out.contains("5ms") && out.contains("12ms"), "{out}");

    // Column literally named `ns` is also detected as a length column.
    let short_col = "\
task,start,ns
a,2026-01-01 10:00:00,500
b,2026-01-01 10:00:00,2000000
";
    let (code, out, err) = run_csv(&["timeline"], short_col);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("500ns") && out.contains("2ms"), "{out}");

    // Existing duration_ms still works identically.
    let ms_csv = "\
task,start,duration_ms
build,2026-01-01 10:00:00,5000
test,2026-01-01 10:00:05,12000
";
    let (code, out, err) = run_csv(&["timeline"], ms_csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("5s") && out.contains("12s"), "{out}");
}
