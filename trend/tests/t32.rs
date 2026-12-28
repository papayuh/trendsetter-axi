use trend::data::load::parse_str;
use trend::data::{Kind, Value};

#[test]
fn slash_dated_log_lines_parse_leading_timestamps() {
    let go_log = "\
2026/01/05 10:00:00 latency=10
2026/01/05 10:01:00 latency=20
2026/01/05 10:02:00 latency=15
";
    for name in ["app.log", "stdin"] {
        let t = parse_str(go_log, name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(t.columns[0].name, "time", "{name}");
        assert_eq!(t.columns[0].kind, Kind::Time, "{name}");
        assert_eq!(t.columns[1].name, "latency", "{name}");
        assert_eq!(t.columns[1].values[1], Value::Num(20.0), "{name}");
    }

    let bracketed = "[2026/01/05 10:00:00] INFO loss=0.5\n[2026/01/05 10:01:00] INFO loss=0.4\n";
    let t = parse_str(bracketed, "stdin").unwrap();
    assert_eq!(t.columns[0].name, "time");
    assert_eq!(t.columns[0].kind, Kind::Time);

    // Mixed separators are not valid leading dates.
    let mixed = "2026-01/05 10:00:00 latency=10\n2026-01/05 10:01:00 latency=20\n";
    let t = parse_str(mixed, "app.log").unwrap();
    assert_eq!(t.columns[0].name, "line");

    // Existing ISO dash timestamps still work.
    let iso = "2026-01-05T10:00:00Z latency=10\n2026-01-05T10:01:00Z latency=20\n";
    let t = parse_str(iso, "stdin").unwrap();
    assert_eq!(t.columns[0].name, "time");
    assert_eq!(t.columns[0].kind, Kind::Time);
}
