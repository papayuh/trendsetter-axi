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
fn ascii_renders_powers_and_microseconds_as_plain_ascii() {
    let mut tiny = String::from("x,y\n");
    for i in 1..=10 {
        tiny.push_str(&format!("{i},{}e-9\n", i));
    }
    let (code, out, err) = trend(&["line", "--ascii", "-w", "60"], &tiny);
    assert_eq!(code, 0, "{err}");
    assert!(out.is_ascii(), "non-ASCII leaked:\n{out}");
    assert!(out.contains("x1e-8"), "expected x1e-8:\n{out}");
    assert!(!out.contains("*10*"), "{out}");

    let mut huge = String::from("x,y\n");
    for i in 1..=10 {
        huge.push_str(&format!("{i},{}e15\n", i));
    }
    let (code, out, err) = trend(&["line", "--ascii", "-w", "60"], &huge);
    assert_eq!(code, 0, "{err}");
    assert!(out.is_ascii(), "non-ASCII leaked:\n{out}");
    assert!(out.contains("x1e16") || out.contains("x1e15"), "{out}");

    let tl = "task,start,duration_us\nfast,0,40\nslow,10,85\n";
    let (code, out, err) = trend(&["timeline", "--ascii", "-w", "60"], tl);
    assert_eq!(code, 0, "{err}");
    assert!(out.is_ascii(), "non-ASCII micro sign leaked:\n{out}");
    assert!(out.contains("40us") && out.contains("85us"), "{out}");
}

#[test]
fn ascii_odd_cell_and_non_ascii_user_names() {
    // Odd cell: missing value in tiny series + Japanese column name preserved.
    let mut csv = String::from("x,東京電流\n");
    for i in 1..=10 {
        if i == 5 {
            csv.push_str(&format!("{i},\n"));
        } else {
            csv.push_str(&format!("{i},{}e-9\n", i));
        }
    }
    let (code, out, err) = trend(&["line", "--ascii", "-w", "60"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("東京電流"), "user CJK name must remain:\n{out}");
    assert!(out.contains("x1e-8"), "{out}");
    assert!(!out.contains('×') && !out.contains('⁻') && !out.contains('⁸'), "{out}");
}
