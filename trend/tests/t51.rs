use trend::time::{parse_time, written, Written};

#[test]
fn one_digit_iso_week_and_common_month_year_forms() {
    // 1-digit ISO weeks
    assert_eq!(parse_time("2026-W5", false), parse_time("2026-W05", false));
    assert_eq!(parse_time("2026-w1", false), parse_time("2026-W01", false));
    assert_eq!(written("2026-W5"), Written::Week);
    assert_eq!(written("2026-w1"), Written::Week);

    // Space-separated day-month with 2-digit year
    assert_eq!(
        parse_time("15 Jan 26", false),
        parse_time("15 Jan 2026", false)
    );
    assert_eq!(
        parse_time("1 Nov 99 08:30", false),
        parse_time("1 Nov 1999 08:30", false)
    );

    // Hyphen-separated month and 4-digit year
    assert_eq!(
        parse_time("Jan-2026", false),
        parse_time("January 2026", false)
    );
    assert_eq!(
        parse_time("September-2025", false),
        parse_time("Sep 2025", false)
    );

    // Existing forms still work
    assert!(parse_time("Nov 1, 2026", false).is_some());
    assert!(parse_time("November 2026", false).is_some());
    assert!(parse_time("1-Nov-26", false).is_some());

    // Invalid / ambiguous inputs still rejected
    for bad in [
        "2026-W0",
        "2026-W00",
        "2026-W54",
        "Jan-15",
        "Jan-26",
        "Jan-2026-extra",
        "Jan-2026 10:00",
    ] {
        assert_eq!(parse_time(bad, false), None, "{bad} must not parse");
    }
}
