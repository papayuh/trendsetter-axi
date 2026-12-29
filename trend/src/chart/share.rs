//! Values that read as shares, chances or scores from 0 to 1.

/// Whether values from `low` to `high` are such: near 1 the steps matter as
/// much as near 0, so no axis of them is logarithmic unasked. Those that stay
/// low, as p-values under 0.05, are not told apart from other small numbers.
pub(super) fn is(low: f64, high: f64) -> bool {
    low >= 0.0 && high <= 1.0 && high > 0.5
}

#[test]
fn shares_reach_past_a_half_and_end_at_one() {
    assert!(is(1e-12, 1.0) && is(0.0, 0.51));
    assert!(!is(1e-9, 0.04) && !is(0.1, 1.2) && !is(-0.1, 0.9));
}
