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
fn an_array_of_numbers() {
    for kind in ["line", "hist", "spark"] {
        let (code, out, err) = trend(&[kind], "[3, 1, null, 4.5, 1, 5, 9, 2, 6]");
        assert_eq!(code, 0, "{kind}: {err}");
        assert!(!out.trim().is_empty(), "{kind}");
    }
    let (_, json, _) = trend(&["line"], "[3, 1, 4, 1, 5]");
    let (_, csv, _) = trend(&["line"], "value\n3\n1\n4\n1\n5\n");
    assert_eq!(json, csv);
}
#[test]
fn other_arrays_as_before() {
    for input in ["[]", "[\"a\",\"b\"]", "[1,\"b\"]", "[true,false]", "[null,null]", "[7]"] {
        let (code, _, err) = trend(&["line"], input);
        assert_eq!(code, 2, "{input}");
        assert!(!err.contains("panicked"), "{err}");
    }
}
#[test]
fn a_lone_column_is_drawn_by_row() {
    let (code, out, err) = trend(&["line", "--auto", "--stats"], "[3, 1, 4, 1, 5]");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("value by row") && out.contains("n=5 first=3") && out.contains("last=5"), "{out}");
}
