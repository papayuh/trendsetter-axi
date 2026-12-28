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

const OUT: &str = "....\n==== slowest durations ====\n1.20s call     tests/a.py::test_one\n0.40s setup    tests/a.py::test_two\n0.10s call     tests/a.py::test_two\n(3 durations < 0.005s hidden.  Use -vv to show these durations.)\n==== 2 passed in 1.90s ====\n";
#[test]
fn seconds_per_test() {
    let (code, out, err) = trend(&["bar"], OUT);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("seconds by test"), "{out}");
    assert!(out.contains("test_one") && out.contains("1.2") && out.contains("test_two") && out.contains("0.5"), "{out}");
    assert!(!out.contains("hidden") && !out.contains("passed"), "{out}");
}
#[test]
fn a_log_that_mentions_one_is_still_a_log() {
    let (_, out, _) = trend(&["line"], "step 1 loss=0.5\n1.20s call a::b\nstep 2 loss=0.4\nstep 3 loss=0.3\n");
    assert!(out.contains("loss") && !out.contains("seconds"), "{out}");
}
#[test]
fn names_with_spaces_and_sums_stay_whole() {
    let (_, out, _) = trend(&["bar", "--width", "120"], "0.10s setup    a.py::t[red plum]\n0.20s call     a.py::t[red plum]\n0.90s call     a.py::u\n");
    assert!(out.contains("a.py::t[red plum]") && out.contains("0.3") && !out.contains("0.3000"), "{out}");
}
