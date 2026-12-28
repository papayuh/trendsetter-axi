use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn long_zone_row_wraps_inside_40_column_margins() {
    let csv = "g,v\na,10\nb,20\nc,30\n";
    let tail = "of total production requests handled today";
    let (code, out, err) = run_csv(
        &["bar", "-w", "40", "--color", "never", "--unit", &format!("%{tail}")],
        csv,
    );
    assert_eq!(code, 0, "{err}");
    let joined = out.replace('\n', " ");
    assert!(joined.contains("handled") && joined.contains("today"), "subtitle tail was clipped:\n{out}");
    for line in out.lines() {
        assert!(line.chars().count() <= 40, "line wider than 40: {line:?}");
    }

    // Also verify --color always preserves the right 1-cell margin on wrapped rows.
    let (code, out_c, err_c) = run_csv(
        &["bar", "-w", "40", "--color", "always", "--unit", &format!("%{tail}")],
        csv,
    );
    assert_eq!(code, 0, "{err_c}");
    // Strip ANSI escapes and verify every line is 40 chars and ends with a space (right card margin).
    let strip = |s: &str| {
        let mut res = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for nc in chars.by_ref() {
                    if nc == 'm' { break; }
                }
            } else {
                res.push(c);
            }
        }
        res
    };
    let plain_lines: Vec<String> = out_c.lines().map(strip).collect();
    let joined_c = plain_lines.join(" ");
    assert!(joined_c.contains("today"), "colour subtitle tail was clipped:\n{joined_c}");
    for line in &plain_lines {
        assert_eq!(line.chars().count(), 40, "card width mismatch: {line:?}");
        assert!(line.ends_with(' '), "right card margin overwritten: {line:?}");
    }
}
