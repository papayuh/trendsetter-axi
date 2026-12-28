use trend::data::{load::parse_str, Kind, Value};
use trend::time::parse_time;

#[test]
fn clf_timestamp_and_nginx_apache_access_logs_parse() {
    let stamp = parse_time("25/Dec/2026:10:00:01 +0000", false).expect("CLF time should parse");
    assert_eq!(stamp.offset, Some(0));
    let stamp2 = parse_time("10/Oct/2026:13:55:36 -0700", false).expect("CLF time with offset");
    assert_eq!(stamp2.offset, Some(-7 * 3600));

    let access = "\
10.0.0.1 - - [25/Dec/2026:10:00:01 +0000] \"GET /api/users HTTP/1.1\" 200 1234 \"-\" \"curl/8.0\"\n\
10.0.0.2 - frank [25/Dec/2026:10:00:05 +0000] \"POST /api/login HTTP/1.1\" 401 - \"-\" \"Mozilla/5.0\"\n\
10.0.0.3 - - [25/Dec/2026:10:00:10 +0000] \"GET /api/orders HTTP/1.1\" 500 512 \"http://ex\" \"curl/8.0\"\n";

    for name in ["access.log", "stdin"] {
        let t = parse_str(access, name).expect(name);
        let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(t.row_count, 3, "{name}: {names:?}");
        let col = |n: &str| &t.columns[names.iter().position(|x| *x == n).expect(n)];
        assert_eq!(col("time").kind, Kind::Time);
        assert_eq!(col("method").values[0], Value::Text("GET".into()));
        assert_eq!(col("path").values[1], Value::Text("/api/login".into()));
        assert_eq!(col("status").kind, Kind::Number);
        assert_eq!(col("status").values[2], Value::Num(500.0));
        assert_eq!(col("bytes").kind, Kind::Number);
        assert_eq!(col("bytes").values[0], Value::Num(1234.0));
        assert_eq!(col("bytes").values[1], Value::Null);
    }
}
