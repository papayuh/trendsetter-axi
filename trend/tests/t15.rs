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
fn derived_and_yes_no_match_case_insensitively_and_preserve_exact_and_ambiguous_rules() {
    let csv = "date,revenue,cost\n2026-01-01,10,5\n2026-01-02,30,10\n";
    let (code, out, err) = run_csv(&["line", "-y", "Revenue/Cost"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("first=2 ") && out.contains("last=3 "), "{out}");

    let (code, out, err) = run_csv(&["line", "-y", "100*Revenue/Cost"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("first=200 ") && out.contains("last=300 "), "{out}");

    // Literal column name still wins over expression.
    let lit = "date,a/b,a,b\n2026-01-01,99,10,5\n2026-01-02,88,30,10\n";
    let (code, out, err) = run_csv(&["line", "-y", "a/b"], lit);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("first=99 "), "{out}");

    // Ambiguous case collision is rejected.
    let amb = "date,ca,CA,b\n2026-01-01,1,2,4\n2026-01-02,2,4,4\n";
    let (code, _, _) = run_csv(&["line", "-y", "Ca/b"], amb);
    assert_eq!(code, 2);

    // yes_no matches column and text value case-insensitively, and numbers still work.
    let yn = "team,status,code\na,passed,200\na,failed,500\nb,Passed,200\nb,passed,200\n";
    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "Status=PASSED"], yn);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("100.0%") && out.contains("50.0%"), "{out}");

    let (code, out, err) = run_csv(&["bar", "-x", "team", "-y", "code=200"], yn);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("100.0%") && out.contains("50.0%"), "{out}");
}
