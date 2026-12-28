use trend::data::{load::parse_str, Kind, Value};

#[test]
fn postgres_and_excel_null_sentinels_keep_column_numeric() {
    let csv = "day,p95_ms\n2026-01-01,42.5\n2026-01-02,\\N\n2026-01-03,#N/A\n2026-01-04,n/a\n2026-01-05,61.0\n";
    let t = parse_str(csv, "dump.csv").unwrap();
    assert_eq!(t.columns[1].kind, Kind::Number);
    assert_eq!(
        t.columns[1].values,
        vec![
            Value::Num(42.5),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Num(61.0),
        ]
    );

    // Ordinary text codes like "N" or "na" are not turned into missing.
    let codes = "code,v\nN,1\nna,2\n";
    let t2 = parse_str(codes, "codes.csv").unwrap();
    assert_eq!(t2.columns[0].values[0], Value::Text("N".to_string()));
    assert_eq!(t2.columns[0].values[1], Value::Text("na".to_string()));
}
