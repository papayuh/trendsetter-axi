use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn dst_fall_csv(col: &str, blank_idx: Option<usize>) -> String {
    let times = [
        "2025-11-02T04:00:00Z", "2025-11-02T04:30:00Z",
        "2025-11-02T05:00:00Z", "2025-11-02T05:30:00Z",
        "2025-11-02T06:00:00Z", "2025-11-02T06:30:00Z",
        "2025-11-02T07:00:00Z", "2025-11-02T07:30:00Z",
        "2025-11-02T08:00:00Z", "2025-11-02T08:30:00Z",
    ];
    let mut s = format!("t,{col}\n");
    for (i, t) in times.iter().enumerate() {
        if blank_idx == Some(i) {
            s.push_str(&format!("{t},\n"));
        } else {
            s.push_str(&format!("{t},{}\n", 10 + i * 2));
        }
    }
    s
}

#[test]
fn dst_fallback_does_not_sum_distinct_instants() {
    let csv = dst_fall_csv("v", None);
    let (code, out, err) = trend(&["line", "--tz", "America/New_York", "-w", "60"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("each bar is the total"), "collapsed DST fold into bars:\n{out}");
    assert!(!out.contains("32") && !out.contains("36"), "summed DST fold values:\n{out}");
    assert!(out.contains("28"), "{out}");
}

#[test]
fn dst_fallback_with_odd_missing_cell_and_non_ascii() {
    let csv = dst_fall_csv("気温", Some(3));
    let (code, out, err) = trend(&["line", "--tz", "America/New_York", "-w", "60"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("気温"), "{out}");
    assert!(!out.contains("each bar is the total"), "{out}");
    assert!(!out.contains("32"), "{out}");
}

#[test]
fn regular_non_dst_duplicates_still_work() {
    let csv = "t,v\n\
        2025-06-01T10:00:00Z,10\n\
        2025-06-01T10:00:00Z,5\n\
        2025-06-01T11:00:00Z,12\n\
        2025-06-01T12:00:00Z,14\n\
        2025-06-01T13:00:00Z,16\n";
    let (code, out, err) = trend(&["line", "--tz", "America/New_York", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("16"), "{out}");
}
