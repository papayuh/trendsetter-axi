use trend::data::{load::parse_str, Kind, Value};

#[test]
fn word_pair_log_with_kv_metadata_header_keeps_word_pairs() {
    let mut lines = vec![
        "Starting training run".to_string(),
        "device: cuda".to_string(),
    ];
    for i in 0..30 {
        lines.push(format!("step {i} loss {:.3}", 5.0 / (i + 1) as f64));
    }
    let text = lines.join("\n") + "\n";

    let t = parse_str(&text, "mixed_head.log").expect("mixed head log should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"step"), "missing step: {names:?}");
    assert!(names.contains(&"loss"), "missing loss: {names:?}");
    let loss_col = t.columns.iter().find(|c| c.name == "loss").unwrap();
    assert_eq!(loss_col.kind, Kind::Number);
    let non_null = loss_col
        .values
        .iter()
        .filter(|v| matches!(v, Value::Num(_)))
        .count();
    assert_eq!(non_null, 30);
    assert_eq!(t.notes, ["1 line of the log holds no value and is no row"]);
}

#[test]
fn kv_log_still_ignores_trailing_prose_summary_line() {
    let text = "\
64 bytes from 1.1.1.1: icmp_seq=0 ttl=57 time=11.421 ms\n\
64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=12.083 ms\n\
64 bytes from 1.1.1.1: icmp_seq=2 ttl=57 time=11.890 ms\n\
completed 3 probes in 2.5 seconds\n";

    let t = parse_str(text, "ping.log").expect("kv log should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(t.row_count, 3, "prose summary should be skipped: {names:?}");
    assert!(!names.contains(&"completed"), "bogus column: {names:?}");
    assert!(!names.contains(&"in"), "bogus column: {names:?}");
}
