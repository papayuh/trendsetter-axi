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
fn a_word_that_is_neither() {
    let (code, _, err) = trend(&["pie"], "");
    assert_eq!(code, 2);
    assert!(err.contains("no chart kind or file called 'pie'") && err.contains("kinds: line, bar") && err.contains("trend bar --share"), "{err}");
    let (code, _, err) = trend(&["scater"], "");
    assert_eq!(code, 2);
    assert!(err.contains("did you mean trend scatter?") && !err.contains("--share"), "{err}");
    let (code, _, err) = trend(&["pie", "data.csv"], "");
    assert_eq!(code, 2);
    assert!(err.contains("no chart kind or file called 'pie'"), "{err}");
}
#[test]
fn files_as_before() {
    for args in [&["nofile.csv"][..], &["bar", "nofile"], &["dir/nofile"]] {
        let (code, _, err) = trend(args, "");
        assert_eq!(code, 2);
        assert!(err.contains("file not found"), "{args:?}: {err}");
    }
}
#[test]
fn a_short_file_name_is_no_typo() {
    let (_, _, err) = trend(&["data"], "");
    assert!(err.contains("no chart kind or file called 'data'") && !err.contains("did you mean"), "{err}");
}
