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
fn mysql_output() {
    let t = "+-------+----+\n| name  | n  |\n+-------+----+\n| a b   |  5 |\n| c     |  9 |\n| d     | NULL |\n+-------+----+\n3 rows in set (0.00 sec)\n";
    let (code, out, err) = trend(&["bar"], t);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("n by name") && out.contains("a b") && out.contains('9'), "{out}");
    assert!(!out.contains("+--") && !out.contains("rows in set"), "{out}");
}
#[test]
fn other_tables_and_plus_signs() {
    let (_, out, _) = trend(&["bar"], "| k | v |\n|---|---|\n| a | 1 |\n| b | 2 |\n");
    assert!(out.contains("v by k"), "{out}");
    let (_, out, _) = trend(&["bar"], " name  | count \n-------+-------\n a     |     5\n b     |     9\n(2 rows)\n");
    assert!(out.contains("count by name"), "{out}");
    let (_, out, err) = trend(&["bar"], "+---+\nhello\nworld\n");
    assert!(!format!("{out}{err}").contains("panicked"));
}
