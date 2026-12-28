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

fn axis_tokens(out: &str) -> Vec<String> {
    let line = out.lines().find(|l| l.contains('│') || l.contains('▏')).expect(out);
    line.split(|c: char| c.is_whitespace() || c == '│' || c == '▏')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn dot_bar_close_axis_has_no_duplicate_tick_labels() {
    let csv = "k,v\na,1.000001\nb,1.000002\nc,1.000003\n";
    let (code, out, err) = trend(&["bar", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    let ticks = axis_tokens(&out);
    assert!(ticks.len() >= 2, "expected axis ticks:\n{out}");
    assert!(ticks.windows(2).all(|w| w[0] != w[1]), "duplicate axis ticks {ticks:?}:\n{out}");
}

#[test]
fn dot_bar_close_axis_odd_cell_and_non_ascii() {
    // Non-ASCII category names + Euro unit + missing cell.
    let csv = "地域,電圧\n東京,1.000001\n大阪,1.000002\n名古屋,1.000003\n欠測,\n";
    let (code, out, err) = trend(&["bar", "--unit", "€", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("東京") && out.contains("大阪"), "{out}");
    let ticks = axis_tokens(&out);
    assert!(ticks.len() >= 2, "{out}");
    assert!(ticks.windows(2).all(|w| w[0] != w[1]), "duplicate ticks {ticks:?}:\n{out}");
}
