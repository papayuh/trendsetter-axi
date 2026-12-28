use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args).args(["--color", "never"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn spans_in_one_unit() {
    let (code, out, err) = trend(&["bar"], "run,took\na,5m30s\nb,1h 2m\nc,45s\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("62") && out.contains("5.5") && out.contains("0.75") && !out.contains("every bar is 1"), "{out}");
    assert!(format!("{out}{err}").contains("took in min"), "{out}{err}");
}
#[test]
fn seconds_with_a_fraction() {
    let (_, out, err) = trend(&["bar"], "run,took\na,1m2.5s\nb,30s\n");
    assert!(out.contains("62.5") && out.contains("30"), "{out}");
    assert!(format!("{out}{err}").contains("took in s"), "{out}{err}");
}
#[test]
fn these_stay_text() {
    for input in ["r,t\na,5m\nb,2h\n", "r,t\na,5m30s\nb,soon\n", "r,t\na,30s5m\nb,1m2s\n", "r,t\na,5M30S\nb,1M2S\n", "r,t\na,1m2s\nb,\n", "r,t\na,1.5m2s\nb,1m2s\n", "r,t\na,1m1m\nb,1m2s\n"] {
        let (_, out, _) = trend(&["bar", "-x", "r"], input);
        assert!(out.contains("every bar is 1"), "{input}: {out}");
    }
    let (_, out, _) = trend(&["bar"], "took,n\n1m30s,3\n5m,4\n1h2m,5\n");
    assert!(out.contains("1m30s"), "{out}");
}
#[test]
fn one_odd_cell_keeps_the_column_text() {
    for odd in ["soon", "1.5µs", "3é", "5", "1.2.3s", "."] {
        let (code, out, err) = trend(&["bar", "-x", "r"], &format!("r,t\na,5m30s\nb,1m2s\nc,{odd}\n"));
        assert_eq!(code, 0, "{odd}: {err}");
        assert!(out.contains("every bar is 1"), "{odd}: {out}");
    }
}
