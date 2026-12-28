use trend::num::{parse_number, Unit};

#[test]
fn nbsp_before_percent_and_trailing_currency_parse() {
    assert_eq!(parse_number("42\u{00a0}%"), Some((42.0, Some(Unit::Percent))));
    assert_eq!(parse_number("0.5\u{202f}%"), Some((0.5, Some(Unit::Percent))));
    assert_eq!(parse_number("1\u{00a0}200\u{00a0}%"), Some((1200.0, Some(Unit::Percent))));
    assert_eq!(parse_number("€\u{00a0}1\u{00a0}200.50"), Some((1200.5, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("42 €"), Some((42.0, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("42\u{00a0}€"), Some((42.0, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("-142.35 €"), Some((-142.35, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("(50.25 €)"), Some((-50.25, Some(Unit::Prefix('€')))));
    assert_eq!(parse_number("100$"), Some((100.0, Some(Unit::Prefix('$')))));
    assert_eq!(parse_number("25\u{202f}£"), Some((25.0, Some(Unit::Prefix('£')))));

    // Still reject bare NBSP padding, double units, and ASCII space thousands.
    for bad in [
        "\u{00a0}123",
        "123\u{00a0}",
        "$5%",
        "$5€",
        "€5€",
        "5%€",
        "1 200 €",
        "%",
        "€",
    ] {
        assert_eq!(parse_number(bad), None, "should reject {bad:?}");
    }
}
