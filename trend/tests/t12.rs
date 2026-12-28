use trend::time::{parse_time, written, Written};

#[test]
fn lowercase_and_uppercase_rfc3339_quarters_and_weeks() {
    let upper = parse_time("2026-01-15T10:30:00Z", false).unwrap();
    assert_eq!(parse_time("2026-01-15t10:30:00z", false), Some(upper));
    assert_eq!(
        parse_time("2026-01-15t10:30:00+02:00", false),
        parse_time("2026-01-15T10:30:00+02:00", false)
    );

    for (lo, hi) in [
        ("2026-q1", "2026-Q1"),
        ("2026 q2", "2026 Q2"),
        ("2026q3", "2026Q3"),
        ("q4 2026", "Q4 2026"),
    ] {
        assert!(parse_time(hi, false).is_some(), "{hi}");
        assert_eq!(parse_time(lo, false), parse_time(hi, false), "{lo}");
        assert_eq!(written(lo), Written::Quarter, "{lo}");
        assert_eq!(written(hi), Written::Quarter, "{hi}");
    }
    assert_eq!(parse_time("2026-w14", false), parse_time("2026-W14", false));
    assert_eq!(written("2026-w14"), Written::Week);
    assert_eq!(written("2026-W14"), Written::Week);

    // Invalid inputs must still be rejected.
    for bad in [
        "2026-w00",
        "2026-w54",
        "2026-q0",
        "2026-q5",
        "2026-01-15x10:00:00Z",
        "2026-01-15T10:00:00y",
    ] {
        assert_eq!(parse_time(bad, false), None, "{bad} should not parse");
    }
}
