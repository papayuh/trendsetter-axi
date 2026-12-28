use trend::data::{load::parse_str, Kind, Value};

#[test]
fn json_array_of_arrays_table_parses() {
    let text = r#"[["day","sales","region"],["2026-01-01",100,"north"],["2026-01-02",null,"south"]]"#;
    let t = parse_str(text, "sheet.json").expect("2D JSON array should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["day", "sales", "region"]);
    assert_eq!(t.row_count, 2);
    assert_eq!(t.columns[0].kind, Kind::Time);
    assert_eq!(t.columns[1].values, vec![Value::Num(100.0), Value::Null]);
    assert_eq!(t.columns[2].values[1], Value::Text("south".into()));

    // Header-only 2D array errors with no data rows.
    let err = parse_str(r#"[["a","b"]]"#, "empty.json").unwrap_err();
    assert!(err.message.contains("no data rows") || err.message.contains("holds no table"), "{err}");

    // Non-table arrays still rejected.
    assert!(parse_str("[1, \"b\", 3]", "mixed.json").is_err());
    assert!(parse_str("[[1, 2], [3, 4]]", "nohdr.json").is_err());
}
