use trend::data::{load::parse_str, Kind, Value};

#[test]
fn european_bank_space_and_nbsp_thousands_with_decimal_comma_parse() {
    let csv = "Date;Montant;Solde\n\
2026-12-01;3 500,00;5\u{00a0}200,00\n\
2026-12-02;-142,35;5\u{202f}057,65\n\
2026-12-03;-1 200,50;3\u{00a0}857,15\n";
    let t = parse_str(csv, "bank.csv").expect("EU bank csv should parse");
    assert_eq!(t.columns[1].kind, Kind::Number);
    assert_eq!(t.columns[1].values[0], Value::Num(3500.0));
    assert_eq!(t.columns[1].values[2], Value::Num(-1200.5));
    assert_eq!(t.columns[2].kind, Kind::Number);
    assert_eq!(t.columns[2].values[0], Value::Num(5200.0));
    assert_eq!(t.columns[2].values[1], Value::Num(5057.65));

    // Malformed space grouping stays text.
    let bad = "Date;Val\n2026-12-01;12 34,5\n2026-12-02;56 78,9\n";
    let t2 = parse_str(bad, "bad.csv").unwrap();
    assert_eq!(t2.columns[1].kind, Kind::Text);
}
