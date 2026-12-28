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

#[test]
fn spark_tight_range_distinguishes_min_max_and_last() {
    let csv = "d,a\n1,1.000001\n2,1.000002\n3,1.0000015\n4,1.000003\n";
    let (code, out, err) = trend(&["spark", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains(" 1 – 1"), "collapsed tight range to 1 – 1:\n{out}");
    assert!(out.contains("1.000001 – 1.000003"), "expected plain-spaced range:\n{out}");
    assert!(!out.contains('\u{a0}'), "must use plain spaces, not NBSP:\n{out}");
}

#[test]
fn spark_odd_cells_and_non_ascii() {
    // Constant series stays 5 – 5; negative tight series with missing cell distinguishes values; Japanese name + € unit.
    let csv = "d,東京電圧,定数\n\
        1,-1.000001,5\n\
        2,,5\n\
        3,-1.000003,5\n\
        4,-1.000002,5\n";
    let (code, out, err) = trend(&["spark", "--unit", "€", "-w", "60"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("東京電圧") && out.contains("定数"), "{out}");
    assert!(out.contains("€5 – €5"), "constant row should stay €5 – €5:\n{out}");
    assert!(out.contains("1.000003") && out.contains("1.000001"), "tight negative row collapsed:\n{out}");
}
