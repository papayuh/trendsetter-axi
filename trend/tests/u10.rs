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
fn wide_table_left_out_note_is_capped() {
    let mut csv = String::from("day,val,val2");
    for i in 0..100 {
        csv.push_str(&format!(",c{i}"));
    }
    csv.push('\n');
    for d in 1..=5 {
        csv.push_str(&format!(
            "2026-01-0{d},{},{}",
            d * 10 + (d % 2) * 3,
            50 - d * 4
        ));
        for i in 0..100 {
            csv.push_str(&format!(",{}", d + i));
        }
        csv.push('\n');
    }

    let (code, out, err) = run_csv(&["line"], &csv);
    assert_eq!(code, 0, "line should succeed: {err}");
    assert!(out.contains("and 92 more"), "expected capped note in line output:\n{out}");
    assert!(out.lines().count() < 40, "line output flooded to {} lines", out.lines().count());

    let (code, out_s, err_s) = run_csv(&["spark"], &csv);
    assert_eq!(code, 0, "spark should succeed: {err_s}");
    assert!(out_s.contains("and 92 more"), "expected capped note in spark output:\n{out_s}");
    assert!(out_s.lines().count() < 40, "spark output flooded to {} lines", out_s.lines().count());
}

#[test]
fn small_left_out_note_is_unchanged() {
    let csv = "day,val,seq,zone\n2026-01-01,10,1,5\n2026-01-02,25,2,5\n2026-01-03,15,3,5\n2026-01-04,30,4,5\n";
    let (code, out, err) = run_csv(&["line"], csv);
    assert_eq!(code, 0, "{err}");
    let flat = out.replace('\n', " ");
    assert!(flat.contains("left out: seq (a running number), zone (always 5)"), "{out}");
    assert!(!flat.contains("more"), "{out}");
}
