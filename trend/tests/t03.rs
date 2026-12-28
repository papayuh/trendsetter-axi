use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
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
fn huge_and_tiny_stats_use_scientific_notation() {
    let huge = "date,v\n2026-01-01,1e299\n2026-01-02,2e299\n2026-01-03,3e299\n";
    for kind in ["line", "spark"] {
        let (code, out, err) = run_csv(&[kind], huge);
        assert_eq!(code, 0, "{kind}: {err}");
        let stat = out.lines().find(|l| l.starts_with("v: n=")).unwrap_or("");
        assert!(stat.contains("first=1e299"), "{kind}: {stat}");
        assert!(stat.contains("mean=2e299"), "{kind}: {stat}");
        assert!(stat.contains("last=3e299"), "{kind}: {stat}");
        assert!(!stat.contains("00000000000000000000"), "{kind}: {stat}");
    }

    let tiny = "date,v\n2026-01-01,1e-35\n2026-01-02,2e-35\n2026-01-03,3e-35\n";
    let (code, out, err) = run_csv(&["line"], tiny);
    assert_eq!(code, 0, "{err}");
    let stat = out.lines().find(|l| l.starts_with("v: n=")).unwrap_or("");
    assert!(stat.contains("first=1e-35"), "{stat}");
    assert!(stat.contains("mean=2e-35"), "{stat}");
    assert!(stat.contains("last=3e-35"), "{stat}");
}
