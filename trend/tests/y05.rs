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
fn du_h() {
    let (code, out, err) = trend(&["bar"], "1.5G\tsrc\n512M\tdocs and more\n  0B\tempty\n2.0G\t.\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("size (G) by name") && out.contains("1.5") && out.contains("0.5") && out.contains("docs and more") && out.contains("empty"), "{out}");
    assert!(!out.contains("every bar is 1") && !out.lines().any(|l| l.starts_with(". ") || l.trim_start().starts_with(". ")), "{out}");
}
#[test]
fn small_files_are_not_lost() {
    let (_, out, _) = trend(&["bar", "--stats"], "1.0M\ta\n4.0K\tb\n");
    assert!(out.contains("0.0039"), "{out}");
}
#[test]
fn not_these() {
    for input in ["name\tsize\na\t5M\nb\t6M\n", "5M a\n6M b\n", "5M\ta\nsix\tb\n", "0B\ta\n0B\tb\n", "5M\ta\tx\n6M\tb\ty\n"] {
        let (_, out, _) = trend(&["bar"], input);
        assert!(!out.contains("by name\n") || input.starts_with("name"), "{input}: {out}");
        assert!(!out.contains("size ("), "{input}: {out}");
    }
}
#[test]
fn terabytes() {
    let (_, out, _) = trend(&["bar"], "2.0T\tfilms\n512G\tphotos\n");
    assert!(out.contains("size (T) by name") && out.contains("films") && out.contains("0.5"), "{out}");
}
