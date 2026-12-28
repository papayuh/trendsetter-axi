use std::io::Write;
use std::process::{Command, Stdio};
use trend::num::format_ticks;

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
fn close_values_near_one_never_use_e0_notation() {
    let ticks = format_ticks(&[1_000_000, 1_000_005, 1_000_010], 5, -6);
    assert_eq!(ticks, ["1.000000", "1.000005", "1.000010"]);
    // Truly tiny values still use scientific notation.
    assert_eq!(format_ticks(&[1, 2], 1, -7), ["1e-7", "2e-7"]);

    let mut csv = String::from("x,y\n");
    for i in 1..=20 {
        csv.push_str(&format!("{i},{:.6}\n", 1.0 + i as f64 * 1e-6));
    }
    let (code, out, err) = trend(&["line", "-w", "60"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("e0"), "e0 leaked on line axis:\n{out}");
    assert!(out.contains("1.00001"), "{out}");

    let rng = "k,min,max\na,1.000001,1.000003\nb,1.000002,1.000004\n";
    let (code, out, err) = trend(&["range", "-w", "60"], rng);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("e0"), "e0 leaked on range axis:\n{out}");
}

#[test]
fn close_negative_odd_cell_and_non_ascii() {
    let mut csv = String::from("x,電圧\n");
    for i in 1..=20 {
        if i == 10 {
            csv.push_str(&format!("{i},\n"));
        } else {
            csv.push_str(&format!("{i},{:.6}\n", -1.0 - i as f64 * 1e-6));
        }
    }
    let (code, out, err) = trend(&["line", "-w", "60"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("電圧"), "{out}");
    assert!(!out.contains("e0"), "e0 leaked on negative axis:\n{out}");
}
