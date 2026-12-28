use trend::data::{load::parse_str, Kind, Value};

#[test]
fn nested_api_wrapper_array_of_records_is_extracted() {
    let json = r#"{
        "ok": true,
        "response": {
            "total": 3,
            "items": [
                {"day": "2026-12-20", "visits": 120},
                {"day": "2026-12-21", "visits": 145},
                {"day": "2026-12-22", "visits": 132}
            ]
        }
    }"#;
    let t = parse_str(json, "api.json").expect("nested api wrapper should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["day", "visits"]);
    assert_eq!(t.row_count, 3);
    assert_eq!(t.columns[0].kind, Kind::Time);
    assert_eq!(t.columns[1].values[1], Value::Num(145.0));

    // Single-record object with no nested array still parses as 1 row.
    let one = r#"{"ok":true,"meta":{"latency":12.5}}"#;
    let t2 = parse_str(one, "one.json").unwrap();
    assert_eq!(t2.row_count, 1);
    assert_eq!(t2.columns[1].name, "meta.latency");
}
