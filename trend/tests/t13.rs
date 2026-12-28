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
fn timeline_all_backward_vs_missing_vs_mixed() {
    let backward = "job,start,end\na,100,50\nb,200,150\n";
    let (code, _, err) = run_csv(&["timeline"], backward);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("before") && !err.contains("has no starts"), "{err}");
    assert!(err.lines().count() >= 2, "expected hint: {err}");

    let missing = "job,start,end\na,,50\n";
    let (code, _, err) = run_csv(&["timeline", "-y", "start,end"], missing);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("no starts"), "{err}");

    let mixed = "job,start,end\na,100,50\nb,10,40\n";
    let (code, out, err) = run_csv(&["timeline"], mixed);
    assert_eq!(code, 0, "{err}");
    let flat: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(out.contains("b") && flat.contains("ends before it starts"), "{out}");
}
