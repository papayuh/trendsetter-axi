use std::io::Write;
use std::process::{Command, Stdio};

fn run_stdin(args: &[&str], text: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn pipe_delimited_tables_parse_without_breaking_comma_tab_or_semicolon() {
    assert_eq!(trend::data::csv::sniff("date|requests\n2026-01-01|10\n2026-01-02|20\n"), '|');

    let psv = "date|requests\n2026-01-01|10\n2026-01-02|25\n2026-01-03|40\n";
    let (code, out, err) = run_stdin(&["line"], psv);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("requests\n"), "{out}");
    assert!(out.contains("n=3 first=10 (2026-01-01)") && out.contains("last=40 (2026-01-03)"), "{out}");

    // Quoted pipe inside a comma CSV must still sniff as comma.
    let quoted_pipe = "name,val\n\"a|b\",10\n\"c|d\",20\n";
    assert_eq!(trend::data::csv::sniff(quoted_pipe), ',');
    let (code, out, err) = run_stdin(&["bar"], quoted_pipe);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a|b") && out.contains("c|d"), "{out}");

    // Existing sniffers still work.
    assert_eq!(trend::data::csv::sniff("a\tb\n1\t2\n"), '\t');
    assert_eq!(trend::data::csv::sniff("a;b\n1,5;2\n2,5;3\n"), ';');
    assert_eq!(trend::data::csv::sniff("a,b\n1,2\n"), ',');
}
