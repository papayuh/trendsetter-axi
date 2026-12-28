use trend::data::load::parse_str;
use trend::data::Value;

#[test]
fn log_parser_handles_escaped_quotes_in_quoted_values() {
    let text = "\
2026-01-01 10:00:00 msg=\"say \\\"hi\\\"\" ms=10
2026-01-01 10:01:00 msg=\"path C:\\\\tmp\" ms=20
2026-01-01 10:02:00 msg='it\\'s ok' ms=30
";
    let t = parse_str(text, "app.log").unwrap();
    let col = |name: &str| t.columns.iter().find(|c| c.name == name).expect(name);
    assert_eq!(
        col("msg").values,
        vec![
            Value::Text("say \"hi\"".into()),
            Value::Text("path C:\\tmp".into()),
            Value::Text("it's ok".into()),
        ]
    );
    assert_eq!(
        col("ms").values,
        vec![Value::Num(10.0), Value::Num(20.0), Value::Num(30.0)]
    );

    // Existing plain quoted and unquoted values still work.
    let plain = "2026-01-01 10:00:00 name='run a' tag=\"b\" loss=0.5\n";
    let t = parse_str(plain, "app.log").unwrap();
    assert_eq!(t.columns.iter().find(|c| c.name == "name").unwrap().values[0], Value::Text("run a".into()));
    assert_eq!(t.columns.iter().find(|c| c.name == "tag").unwrap().values[0], Value::Text("b".into()));
}

#[test]
fn non_quote_backslash_is_preserved_in_quoted_log_values() {
    let t = trend::data::log::parse("2026-01-01 10:00:00 msg=\"C:\\Users\\bob\" ms=1\n", "a.log").unwrap();
    let col = t.columns.iter().find(|c| c.name == "msg").unwrap();
    assert_eq!(col.values, vec![trend::data::Value::Text("C:\\Users\\bob".into())]);
}
