use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String, f64) {
    let start = Instant::now();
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
        start.elapsed().as_secs_f64(),
    )
}

#[test]
fn change_scales_linearly_on_many_rows_and_preserves_missing_sides() {
    let small = "name,a,b\nx,10,25\ny,,30\nz,40,\n";
    let (code, out, err, _) = run_csv(&["change"], small);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("10 → 25") && out.contains("– → 30") && out.contains("40 → –"), "{out}");

    let mut big = String::from("name,a,b\n");
    for i in 0..12_000 {
        big.push_str(&format!("item_{i},{},{}\n", i + 1, i + 2));
    }
    let (code, out, err, secs) = run_csv(&["change"], &big);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("item_0"), "{out}");
    assert!(secs < 0.8, "change took {secs:.2}s on 12,000 rows (expected < 0.8s)");
}
