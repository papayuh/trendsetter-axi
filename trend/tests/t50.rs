use trend::data::load::parse_str;
use trend::data::{Kind, Value};

#[test]
fn columnar_json_ignores_metadata_fields() {
    let json = r#"{
        "source": "open-meteo",
        "latitude": 52.5,
        "units": {"temp": "C"},
        "day": ["2026-01-01", "2026-01-02", "2026-01-03"],
        "temp": [4.0, 5.5, 6.0]
    }"#;
    let table = parse_str(json, "weather.json").expect("columnar JSON with metadata should load");
    assert_eq!(table.row_count, 3);
    assert_eq!(table.columns.len(), 2);
    assert_eq!(table.columns[0].name, "day");
    assert_eq!(table.columns[0].kind, Kind::Time);
    assert_eq!(table.columns[1].name, "temp");
    assert_eq!(table.columns[1].values[1], Value::Num(5.5));
}

#[test]
fn columnar_json_existing_rules_preserved() {
    // Single-column array-only object still loads.
    let one = parse_str(r#"{"v":[1,2,3]}"#, "one.json").expect("single array object loads");
    assert_eq!(one.row_count, 3);
    assert_eq!(one.columns.len(), 1);

    // Mismatched array lengths with metadata still report length mismatch.
    let err = parse_str(r#"{"meta":"x","a":[1],"b":[1,2]}"#, "bad.json").unwrap_err();
    assert!(err.message.contains("length"), "got: {}", err.message);

    // Empty arrays with metadata still report no data rows.
    let err = parse_str(r#"{"meta":"x","a":[],"b":[]}"#, "empty.json").unwrap_err();
    assert!(err.message.contains("no data rows"), "got: {}", err.message);

    // Single array plus metadata is still rejected as not a table.
    assert!(parse_str(r#"{"status":"ok","tags":["a","b"]}"#, "single.json").is_err());

    // Array of records still wins over metadata.
    let recs = parse_str(
        r#"{"meta":"x","rows":[{"k":"a","v":1},{"k":"b","v":2}]}"#,
        "recs.json",
    )
    .expect("array of records still loads");
    assert_eq!(recs.row_count, 2);
}
