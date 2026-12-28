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
fn cumulative_works_with_text_x_axis() {
    let csv = "season,sales\n2020/21,10\n2021/22,20\n2022/23,30\n";
    let (code, out, err) = run_csv(&["line", "--cumulative"], csv);
    assert_eq!(code, 0, "{err}");
    let stat = out.lines().find(|l| l.starts_with("sales: n=")).unwrap_or("");
    assert!(stat.contains("n=3"), "{stat}");
    assert!(stat.contains("first=10") && stat.contains("last=60"), "{stat}");

    let grouped = "stage,team,pts\nQ1,a,5\nQ1,b,2\nQ2,a,10\nQ2,b,3\nQ2,a,5\n";
    let (code, out, err) = run_csv(&["line", "-x", "stage", "-y", "pts", "--by", "team", "--cumulative"], grouped);
    assert_eq!(code, 0, "{err}");
    let a = out.lines().find(|l| l.starts_with("a: n=")).unwrap_or("");
    let b = out.lines().find(|l| l.starts_with("b: n=")).unwrap_or("");
    assert!(a.contains("first=5") && a.contains("last=20"), "{a}");
    assert!(b.contains("first=2") && b.contains("last=5"), "{b}");
}
