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
fn cargo_test() {
    let (code, out, err) = trend(&["checks"], "running 3 tests\ntest a::one ... ok\ntest a::two ... FAILED\ntest b::three ... ignored, slow\n\ntest result: FAILED. 1 passed; 1 failed\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a::two") && !out.contains("running") && !out.contains("result:"), "{out}");
}
#[test]
fn tap() {
    let (code, out, err) = trend(&["checks"], "TAP version 13\n1..4\nok 1 - parses é\nnot ok 2 - draws two\nok 3 - ends # SKIP slow\nok 4\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("draws two") && !out.contains("SKIP") && !out.contains("TAP"), "{out}");
}
#[test]
fn others_as_before() {
    let (_, a, _) = trend(&["bar"], "status,n\nok,3\nfailed,1\n");
    assert!(a.contains("n by status"), "{a}");
    let (_, b, _) = trend(&["line"], "step=1 loss=0.5 ok\nstep=2 loss=0.4 ok\nstep=3 loss=0.3 ok\n");
    assert!(b.contains("loss"), "{b}");
}
#[test]
fn a_tab_in_a_name_and_a_test_run_twice() {
    let (code, out, err) = trend(&["checks"], "ok 1 - a\tb\nnot ok 2 - c\nok 3 - c\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a b") && out.contains('c'), "{out}");
}
