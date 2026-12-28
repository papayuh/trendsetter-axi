use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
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
fn single_row_sparkline_reserves_room_for_inline_unit_word() {
    let mut csv = String::from("m\n");
    for i in 1..=15 {
        csv.push_str(&format!("{i}\n"));
    }
    let (code, out, err) = run_csv(&["spark", "-w", "40", "--unit", "milliseconds"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("milliseconds"), "unit word clipped:\n{out}");

    // Symbol unit and multi-series footer unit still work.
    let (code, out, err) = run_csv(&["spark", "-w", "40", "--unit", "$"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("$15"), "{out}");

    let multi = "a,b\n1,2\n3,4\n5,6\n";
    let (code, out, err) = run_csv(&["spark", "-w", "40", "--unit", "ms"], multi);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("ms"), "{out}");
}
