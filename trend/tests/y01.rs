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
fn an_object_of_numbers_is_a_list() {
    let (code, out, err) = trend(&["bar"], "{\"apples\": 3, \"red pears\": 5.5, \"figs\": -1}");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("value by name") && out.contains("red pears") && out.contains("5.5") && out.contains("figs"), "{out}");
}
#[test]
fn rows_and_columns_stay() {
    let (_, out, _) = trend(&["line"], "{\"t\":1,\"v\":3}\n{\"t\":2,\"v\":5}\n{\"t\":3,\"v\":4}\n");
    assert!(!out.contains("value"), "{out}");
    let (_, out, _) = trend(&["bar"], "{\"name\":[\"a\",\"b\"],\"n\":[1,2]}");
    assert!(out.contains("n by name"), "{out}");
    let (_, out, _) = trend(&["bar"], "{\"city\":\"Rome\",\"n\":2}");
    assert!(!out.contains("value by name"), "{out}");
}
