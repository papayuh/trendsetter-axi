use trend::data::{load::parse_str, Kind, Value};

#[test]
fn txt_files_sniff_csv_tsv_json_and_logs() {
    let csv = parse_str("day,sales\n2026-01-01,10\n2026-01-02,20\n", "report.txt").unwrap();
    assert_eq!(csv.row_count, 2);
    assert_eq!(csv.columns[0].kind, Kind::Time);
    assert_eq!(csv.columns[1].values[1], Value::Num(20.0));

    let tsv = parse_str("region\tsales\nnorth\t10\nsouth\t20\n", "out.txt").unwrap();
    assert_eq!(tsv.row_count, 2);
    assert_eq!(tsv.columns[0].name, "region");

    let json = parse_str(
        r#"[{"day":"2026-01-01","sales":10},{"day":"2026-01-02","sales":20}]"#,
        "dump.txt",
    )
    .unwrap();
    assert_eq!(json.row_count, 2);
    assert_eq!(json.columns[1].values[0], Value::Num(10.0));
    assert_eq!(json.columns[1].values[1], Value::Num(20.0));

    // Actual log files saved as .txt still parse as logs.
    let log = parse_str(
        "2026-01-01T10:00:00Z loss=0.5\n2026-01-01T10:01:00Z loss=0.3\n",
        "train.txt",
    )
    .unwrap();
    assert_eq!(log.row_count, 2);
    assert!(log.log_x.is_some());
}
