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
fn units_in_records_and_json_lines() {
    let (code, out, err) = trend(&["bar"], "[{\"pod\":\"a\",\"mem\":\"256Mi\"},{\"pod\":\"b\",\"mem\":\"1Gi\"},{\"pod\":\"c\",\"mem\":null}]");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("0.25") && !out.contains("every bar is 1"), "{out}");
    assert!(format!("{out}{err}").contains("mem in Gi"), "{out}{err}");
    let (_, out, _) = trend(&["bar"], "{\"k\":\"a\",\"t\":\"250ms\"}\n{\"k\":\"b\",\"t\":\"1.5s\"}\n{\"k\":\"c\",\"t\":\"1s\"}\n");
    assert!(out.contains("0.25") && out.contains("1.5"), "{out}");
}
#[test]
fn text_and_labels_stay() {
    for input in ["[{\"k\":\"a\",\"t\":\"5ms\"},{\"k\":\"b\",\"t\":\"6ms\"},{\"k\":\"c\",\"t\":\"soon\"}]", "[{\"k\":\"a\",\"t\":\"5ms\"},{\"k\":\"b\",\"t\":\"6ms\"},{\"k\":\"c\",\"t\":7}]"] {
        let (_, out, _) = trend(&["bar", "-x", "k"], input);
        assert!(out.contains("every bar is 1"), "{input}: {out}");
    }
    let (_, out, _) = trend(&["bar"], "[{\"size\":\"64KB\",\"ms\":3},{\"size\":\"1MB\",\"ms\":5}]");
    assert!(out.contains("64KB") && out.contains("1MB"), "{out}");
}
