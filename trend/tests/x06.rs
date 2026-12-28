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
fn everything_is_ascii_and_as_wide() {
    let bars = "k,v\na,-12\nb,30\nc,7.5\n";
    let days: String = std::iter::once("date,v\n".to_string()).chain((1..=28).map(|d| format!("2026-01-{d:02},{}\n", (d * 7) % 11))).collect();
    for (kind, data) in [("bar", bars), ("line", days.as_str()), ("spark", days.as_str())] {
        let (_, plain, _) = trend(&[kind, "--width", "80"], data);
        let (code, out, err) = trend(&[kind, "--width", "80", "--ascii"], data);
        assert_eq!(code, 0, "{err}");
        assert!(out.is_ascii(), "{out}");
        assert!(!plain.is_ascii());
        let widths = |s: &str| s.lines().map(|l| l.trim_end().chars().count()).collect::<Vec<_>>();
        assert_eq!(widths(&plain).len(), widths(&out).len());
        assert!(out.contains('#') || out.contains('-') || out.contains('*'), "{out}");
    }
}
#[test]
fn the_users_letters_stay() {
    let (code, out, _) = trend(&["bar", "--ascii"], "k,v\ncafé,3\n東京,5\n");
    assert_eq!(code, 0);
    assert!(out.contains("café") && out.contains("東京") && !out.contains('█'), "{out}");
}
#[test]
fn not_with_coloured_or_run_output() {
    for f in ["ansi", "runs"] {
        let (code, _, err) = trend(&["bar", "--ascii", "--format", f], "k,v\na,1\n");
        assert_eq!(code, 2);
        assert!(err.contains("--ascii works with text output only"), "{err}");
    }
    let (code, out, _) = trend(&["--help"], "");
    assert_eq!(code, 0);
    assert!(out.contains("--ascii") && out.lines().all(|l| l.chars().count() <= 80), "{out}");
}
#[test]
fn colour_cannot_be_asked_with_it() {
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["bar", "--ascii", "--color", "always", "Cargo.toml"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--ascii has no colour"));
}
