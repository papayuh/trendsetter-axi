use trend::time::{parse_time, DateTime};

#[test]
fn parse_time_accepts_short_offsets_and_utc_gmt_suffixes() {
    let base = DateTime { year: 2026, month: 1, day: 1, hour: 10, minute: 0, second: 0, milli: 0 }.to_ms();

    let s = parse_time("2026-01-01T10:00:00+5:30", false).expect("+5:30");
    assert_eq!((s.naive, s.offset, s.ms), (false, Some(5 * 3600 + 30 * 60), base - (5 * 3600 + 30 * 60) * 1000));

    let s = parse_time("2026-01-01 10:00:00 -6:00", false).expect("-6:00");
    assert_eq!((s.naive, s.offset, s.ms), (false, Some(-6 * 3600), base + 6 * 3600 * 1000));

    let s = parse_time("2026-01-01T10:00:00+2", false).expect("+2");
    assert_eq!((s.naive, s.offset, s.ms), (false, Some(2 * 3600), base - 2 * 3600 * 1000));

    for text in [
        "2026-01-01 10:00:00 UTC",
        "2026-01-01 10:00:00 utc",
        "2026-01-01 10:00:00 GMT",
        "2026-01-01T10:00:00Z",
        "2026-01-01t10:00:00z",
    ] {
        let s = parse_time(text, false).unwrap_or_else(|| panic!("should parse: {text}"));
        assert_eq!((s.naive, s.offset, s.ms), (false, Some(0), base), "{text}");
    }

    // Existing forms still work.
    assert_eq!(parse_time("2026-01-01T10:00:00+0530", false).unwrap().offset, Some(5 * 3600 + 30 * 60));
    assert_eq!(parse_time("2026-01-01T10:00:00-06:00", false).unwrap().offset, Some(-6 * 3600));

    // Invalid offsets and unknown zone words are still rejected.
    for bad in [
        "2026-01-01T10:00:00+5:5",
        "2026-01-01T10:00:00+123",
        "2026-01-01T10:00:00+25:00",
        "2026-01-01T10:00:00+05:60",
        "2026-01-01 10:00:00 EST",
        "2026-01-01 10:00:00 UTCx",
    ] {
        assert!(parse_time(bad, false).is_none(), "should reject: {bad}");
    }
}

#[test]
fn garbage_word_before_offset_is_rejected() {
    assert_eq!(parse_time("2026-01-15 10:30:00 foo+02:00", false), None);
}
