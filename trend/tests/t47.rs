use trend::num::{parse_number, Unit};

#[test]
fn nbsp_and_narrow_nbsp_thousands_separators_parse_with_three_digit_grouping() {
    assert_eq!(parse_number("1\u{00a0}200"), Some((1200.0, None)));
    assert_eq!(parse_number("1\u{00a0}234\u{00a0}567.8"), Some((1234567.8, None)));
    assert_eq!(parse_number("2\u{202f}500"), Some((2500.0, None)));
    assert_eq!(parse_number("€2\u{202f}500.50"), Some((2500.5, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("-10\u{00a0}000"), Some((-10000.0, None)));

    // Invalid groupings, plain ASCII spaces, and mixed separators are still rejected.
    for bad in [
        "1 200",
        "1\u{00a0}23",
        "1234\u{00a0}567",
        "1\u{00a0}2345",
        "1,200\u{00a0}000",
        "1\u{00a0}200\u{202f}000",
        "\u{00a0}123",
        "123\u{00a0}",
    ] {
        assert_eq!(parse_number(bad), None, "should reject {bad:?}");
    }

    // Existing comma and underscore forms still work.
    assert_eq!(parse_number("1,234,567.8"), Some((1234567.8, None)));
    assert_eq!(parse_number("1_000"), Some((1000.0, None)));
}
