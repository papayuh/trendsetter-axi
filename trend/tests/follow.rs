//! `--follow`: the bytes written, and the command line around the loop.

use std::io::Write;

use trend::cli::{run, Input, Output};
use trend::error::{Error, Result};
use trend::follow::{follow, Rounds};

const ON: &str = "\x1b[?2026h";
const OFF: &str = "\x1b[?2026l";

/// Run the loop over `frames`; the last one ends it.
fn feed(frames: Vec<Result<&str>>, patient: bool) -> (Result<()>, String) {
    let limit = Some(frames.len());
    let mut frames = frames.into_iter();
    let mut out = Vec::new();
    let result = follow(
        &mut || frames.next().expect("a frame").map(str::to_string),
        &mut out,
        &mut || false,
        Rounds { limit, patient },
    );
    (result, String::from_utf8(out).unwrap())
}

fn bad() -> Result<&'static str> {
    Err(Error::new("half written"))
}

#[test]
fn frames_overwrite_each_other() {
    let (result, out) = feed(
        vec![Ok("a\nb\n"), Ok("c\nd\ne\n"), Ok("f\n"), Ok("g\n")],
        false,
    );
    result.unwrap();
    assert_eq!(
        out,
        format!(
            "{ON}a\x1b[K\nb\x1b[K\n{OFF}\
             {ON}\x1b[2Ac\x1b[K\nd\x1b[K\ne\x1b[K\n{OFF}\
             {ON}\x1b[3Af\x1b[K\n\x1b[J{OFF}\
             {ON}\x1b[1Ag\x1b[K\n{OFF}"
        )
    );
}

#[test]
fn the_same_frame_writes_nothing() {
    let (_, out) = feed(vec![Ok("a\n"), Ok("a\n"), Ok("a\n")], false);
    assert_eq!(out, format!("{ON}a\x1b[K\n{OFF}"));
}

#[test]
fn a_later_error_keeps_the_frame() {
    let (result, out) = feed(vec![Ok("a\n"), bad(), bad(), Ok("b\n"), bad()], false);
    result.unwrap();
    assert_eq!(
        out,
        format!("{ON}a\x1b[K\n{OFF}{ON}\x1b[1Ab\x1b[K\n{OFF}")
    );
}

#[test]
fn a_first_error() {
    let (result, out) = feed(vec![bad(), Ok("a\n")], false);
    assert_eq!(result.unwrap_err().message, "half written");
    assert_eq!(out, "");
    // A stream may have sent nothing yet.
    let (result, out) = feed(vec![bad(), bad(), Ok("a\n")], true);
    result.unwrap();
    assert_eq!(out, format!("{ON}a\x1b[K\n{OFF}"));
    let (result, _) = feed(vec![bad(), bad()], true);
    assert!(result.is_err());
}

#[test]
fn the_end_of_input_draws_once_more() {
    let mut n = 0;
    let mut out = Vec::new();
    follow(
        &mut || {
            n += 1;
            Ok(format!("{n}\n"))
        },
        &mut out,
        &mut || true,
        Rounds::default(),
    )
    .unwrap();
    assert_eq!(n, 2);
}

#[test]
fn a_closed_output_ends_the_loop() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    follow(
        &mut || Ok("a\n".to_string()),
        &mut Closed,
        &mut || false,
        Rounds::default(),
    )
    .unwrap();
}

fn trend(args: &[&str], stdin: &str, terminal: bool) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: false,
        },
        Output {
            writer: &mut out,
            is_terminal: terminal,
        },
        &mut err,
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

const CSV: &str = "date,v\n2026-01-01,1\n2026-01-02,2\n";

#[test]
fn without_a_terminal_one_frame() {
    let (code, out, err) = trend(&["--follow"], CSV, false);
    assert_eq!(code, 0);
    assert_eq!(err, "--follow needs a terminal: drew one frame\n");
    assert_eq!(out, trend(&[], CSV, false).1);
}

#[test]
fn a_stream_is_followed_to_its_end() {
    let (code, out, err) = trend(&["--follow", "--color", "never"], CSV, true);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with(ON) && out.ends_with(OFF), "{out:?}");
    assert_eq!(out.matches(ON).count(), 1);
    assert_eq!(err, "");
    let (code, out, err) = trend(&["--follow"], "date,v\n", true);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("trend: stdin has no data rows"), "{err}");
}

#[test]
fn a_file_is_followed() {
    let path = std::env::temp_dir().join(format!("trend-follow-{}.csv", std::process::id()));
    std::fs::write(&path, CSV).unwrap();
    let file = path.to_str().unwrap();
    let args = [file, "--follow", "--every=0.2", "--frames", "2", "--color", "never"];
    let (code, out, err) = trend(&args, "", true);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.matches(ON).count(), 1, "{out:?}");
    // The first round's error is the ordinary one.
    let (code, out, err) = trend(&args, "", true);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("trend: file not found"), "{err}");
}

#[test]
fn bad_options() {
    for (args, want) in [
        (&["--every", "1"][..], "trend: --every works with --follow only"),
        (&["--follow", "--every", "0.1"], "trend: --every needs seconds from 0.2 up"),
        (&["--follow", "--every", "nan"], "trend: --every needs seconds"),
        (&["--follow", "--format", "runs"], "trend: --follow draws text, not runs"),
        (&["--follow=1"], "trend: --follow takes no value"),
    ] {
        let (code, _, err) = trend(args, CSV, true);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.starts_with(want), "{args:?}: {err}");
    }
}
