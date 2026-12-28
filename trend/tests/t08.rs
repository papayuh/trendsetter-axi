use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

#[test]
fn range_handles_many_overlapping_groups_quickly() {
    let mut csv = String::from("g,v\n");
    for i in 0..5000 {
        csv.push_str(&format!("g{},{}\n", i % 1000, 10 + (i / 1000)));
    }
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["range", "--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let elapsed = start.elapsed();

    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let flat: String = stdout.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("not clearly apart"), "{stdout}");
    assert!(
        elapsed.as_secs_f64() < 1.5,
        "range took {:.2}s on 1000 overlapping groups (expected < 1.5s)",
        elapsed.as_secs_f64()
    );
}
