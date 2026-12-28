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
use std::time::{Duration, Instant};

fn ends(args: &[&str], first: &str) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args).args(["--color", "never"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(first.as_bytes()).unwrap();
    pipe.flush().unwrap();
    let start = Instant::now();
    let mut code = None;
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(s) = child.try_wait().unwrap() { code = s.code(); break; }
        std::thread::sleep(Duration::from_millis(30));
    }
    if code.is_none() { let _ = child.kill(); }
    drop(pipe);
    let out = child.wait_with_output().unwrap();
    (code, String::from_utf8_lossy(&out.stdout).into_owned())
}
#[test]
fn an_open_pipe_does_not_hold_the_program() {
    let (code, out) = ends(&["bar", "--follow", "--every", "0.2", "--frames", "2"], "k,v\na,1\nb,2\n");
    assert_eq!(code, Some(0), "still running after 8 s, or failed: {out}");
    assert!(out.contains('b') && out.contains('2'), "{out}");
}
#[test]
fn a_pipe_that_ends_is_drawn_whole() {
    let (code, out, err) = trend(&["bar", "--follow", "--every", "0.2", "--frames", "3"], "k,v\na,1\nlast,2\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("last"), "{out}");
}
