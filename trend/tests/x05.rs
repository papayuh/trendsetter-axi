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
fn a_list_of_names_and_numbers() {
    let (code, out, err) = trend(&["bar"], "apples: 4\npears: 9\nred plums: 2.5\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("value by name") && out.contains("red plums") && out.contains("2.5"), "{out}");
}
#[test]
fn a_repeated_name_is_a_log() {
    let (code, out, _) = trend(&["line"], "loss: 0.5\nloss: 0.4\nloss: 0.3\n");
    assert_eq!(code, 0);
    assert!(out.contains("loss") && !out.contains("value"), "{out}");
}
#[test]
fn a_line_with_more_words_is_a_log() {
    let (_, out, err) = trend(&["line"], "epoch: 1\nloss: 0.5 lr: 3\nepoch: 2\nloss: 0.4 lr: 3\n");
    assert!(!out.contains("value by name"), "{out}{err}");
}
