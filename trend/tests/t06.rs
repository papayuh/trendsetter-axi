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
fn where_matches_currency_percent_and_thousands_numbers() {
    let prices = "name,price\na,$100\nb,$200\nc,$100\n";
    let (code, out, err) = run_csv(&["bar", "--where", "price=$100"], prices);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a") && out.contains("c") && !out.contains("\nb "), "{out}");

    let (code, out, err) = run_csv(&["bar", "--where", "price!=$100"], prices);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("b"), "{out}");

    // Wrong unit should not match.
    let (code, _, _) = run_csv(&["bar", "--where", "price=100%"], prices);
    assert_eq!(code, 2);

    let rates = "name,rate\na,50%\nb,80%\n";
    let (code, out, err) = run_csv(&["bar", "--where", "rate=50%"], rates);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a") && !out.contains("80%"), "{out}");

    let sales = "name,sales\na,\"1,000\"\nb,\"2,000\"\n";
    let (code, out, err) = run_csv(&["bar", "--where", "sales=1,000"], sales);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a") && !out.contains("2,000"), "{out}");
}
