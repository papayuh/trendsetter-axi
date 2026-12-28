use std::io::Write;
use std::process::{Command, Stdio};
use trend::num::{parse_number, Unit};

#[test]
fn accounting_parentheses_parse_as_negative_numbers_and_invalid_forms_fail() {
    assert_eq!(parse_number("($1,200)"), Some((-1200.0, Some(Unit::Prefix('$')))));
    assert_eq!(parse_number("(42.5)"), Some((-42.5, None)));
    assert_eq!(parse_number("( 10% )"), Some((-10.0, Some(Unit::Percent))));
    assert_eq!(parse_number("(€3.50)"), Some((-3.5, Some(Unit::Prefix('€')))));

    for bad in ["()", "(-5)", "(+5)", "($-5)", "(10", "10)", "((10))", "($5%)", "(abc)"] {
        assert_eq!(parse_number(bad), None, "should reject {bad:?}");
    }

    // Existing forms still work.
    assert_eq!(parse_number("-$1,200"), Some((-1200.0, Some(Unit::Prefix('$')))));
    assert_eq!(parse_number("42%"), Some((42.0, Some(Unit::Percent))));

    // End-to-end CSV with accounting negatives plots pnl as numbers with $ unit.
    let csv = "item,pnl\na,($100)\nb,$200\nc,($50)\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["bar", "--color", "never", "--stats"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.starts_with("pnl by item\n"), "{stdout}");
    assert!(stdout.contains("total=50"), "{stdout}");
}
