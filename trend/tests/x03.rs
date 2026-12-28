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
fn uniq_c() {
    let (code, out, err) = trend(&["bar"], "   12 GET\n    3 POST\n    1 PUT it\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("GET") && out.contains("12") && out.contains("PUT it"), "{out}");
    assert!(!out.contains("every bar is 1"), "{out}");
}
#[test]
fn wc_without_its_total() {
    let (code, out, _) = trend(&["bar"], "  120 a.rs\n   30 b.rs\n  150 total\n");
    assert_eq!(code, 0);
    assert!(out.contains("120") && out.contains("30") && !out.contains("total 1") && !out.contains("every bar is 1") && !out.lines().any(|l| l.starts_with("total")), "{out}");
}
#[test]
fn du_sk() {
    let (code, out, _) = trend(&["bar"], "12345\tsrc\n800\tdocs and more\n4000\ttarget\n");
    assert_eq!(code, 0);
    assert!(out.contains("12,345") && out.contains("docs and more") && out.contains("4,000"), "{out}");
}
#[test]
fn headers_and_uneven_lines_are_left_alone() {
    let (_, out, _) = trend(&["bar"], "name\tcount\nsrc\t5\ndocs\t3\n");
    assert!(out.contains("count by name"), "{out}");
    let (_, out, _) = trend(&["bar", "--as-is"], "2025\tregion\n5\t7\n6\t8\n");
    assert!(!out.contains("name"), "{out}");
}
#[test]
fn a_number_needs_a_space_after_it() {
    for input in ["  12abc\n   3def\n", "  1.5 x\n  2.5 y\n", "  10 0.5\n  20 0.4\n"] {
        let (_, out, err) = trend(&["bar"], input);
        assert!(!out.contains("count by name"), "{input}: {out}{err}");
    }
}
