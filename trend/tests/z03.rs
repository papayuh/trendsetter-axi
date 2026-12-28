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
fn two_rows_are_a_table() {
    let (code, out, err) = trend(&["bar", "-y", "MEM"], "NAME    CPU    MEM\napi     250m   512Mi\nweb     100m   1.5Gi\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("MEM by NAME") && out.contains("1.5") && out.contains("0.5"), "{out}");
    let (code, out, _) = trend(&["bar"], "name         n\nred plum     5\ngreen fig    7\n");
    assert_eq!(code, 0);
    assert!(out.contains("n by name") && out.contains("red plum"), "{out}");
}
#[test]
fn others_as_before() {
    let (_, out, _) = trend(&["bar"], "all of these\nare words\nand more words\n");
    assert!(!out.contains("panicked") && out.contains("all of these"), "{out}");
    let (_, out, _) = trend(&["bar"], "a  b\nc d\ne  f  g\n");
    assert!(out.contains("a  b"), "{out}");
}
#[test]
fn one_row_is_read_as_before() {
    let (_, out, _) = trend(&["bar"], "started  run\nfinished  run\n");
    assert!(out.contains("started  run"), "{out}");
}
