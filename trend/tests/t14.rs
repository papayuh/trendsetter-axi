use trend::data::load::parse_str;

#[test]
fn empty_column_json_records_error_while_valid_json_shapes_still_work() {
    for input in ["[{}]", "[{}, {}]", r#"[{"a":[1,2]}]"#, "{}\n{}\n"] {
        let err = parse_str(input, "empty.json").unwrap_err();
        assert!(
            err.message.contains("holds no table") || err.message.contains("no data"),
            "{input}: unexpected message: {}",
            err.message
        );
        assert!(!err.hints.is_empty(), "{input}: expected hint");
    }

    // Valid JSON shapes must still load.
    for valid in [
        r#"[{"d":"2026-01-01","v":1},{"d":"2026-01-02","v":2}]"#,
        r#"{"d":["2026-01-01","2026-01-02"],"v":[1,2]}"#,
        r#"[{"d":"2026-01-01","items":[{"v":1},{"v":2}]}]"#,
        r#"{"d":"2026-01-01","v":1}"#,
    ] {
        let t = parse_str(valid, "ok.json").unwrap();
        assert!(!t.columns.is_empty() && t.row_count > 0, "{valid}");
    }
}
