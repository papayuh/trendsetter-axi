use std::io::Write;
use std::process::{Command, Stdio};
use trend::data::{load::parse_str, Kind, Value};

#[test]
fn syslog_rfc3164_leading_timestamps_parse_as_time() {
    let syslog = "\
Dec  5 09:00:01 web01 app[1234]: latency_ms=14 status=200\n\
Dec  5 09:01:01 web01 app[1234]: latency_ms=28 status=200\n\
Dec  5 09:02:01 web01 app[1234]: latency_ms=195 status=503\n";

    let t = parse_str(syslog, "syslog.log").expect("syslog should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names[0], "time", "expected time column, got {names:?}");
    assert_eq!(t.columns[0].kind, Kind::Time);
    assert_eq!(t.row_count, 3);
    assert!(!names.contains(&"line"), "should not fall back to line: {names:?}");
    let lat = &t.columns[names.iter().position(|n| *n == "latency_ms").unwrap()];
    assert_eq!(lat.values[2], Value::Num(195.0));

    // Works via CLI with TREND_NOW too.
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", "-y", "latency_ms", "--color", "never"])
        .env("TREND_NOW", "2026-12-25T12:00:00Z")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(syslog.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Dec 5, 2026") || stdout.contains("09:00"), "expected time axis:\n{stdout}");
}
