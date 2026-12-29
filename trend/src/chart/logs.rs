//! When an axis of values takes a log scale nobody asked for: one rule for the
//! kinds that show single values. A log scale changes what a distance on the
//! chart means, so it is taken only where a plain one shows next to nothing.

use super::hist::percentile;
use super::share;

/// The largest value is at least this many times the smallest,
const RATIO: f64 = 100.0;
/// and the middle half of the values lies in less than this share of the range.
const SQUEEZED: f64 = 0.04;

/// Whether sorted values are drawn on a log scale unasked.
pub(super) fn unasked(sorted: &[f64]) -> bool {
    let (Some(&min), Some(&max)) = (sorted.first(), sorted.last()) else { return false };
    min > 0.0
        && max >= RATIO * min
        && !share::is(min, max)
        && percentile(sorted, 0.75) - percentile(sorted, 0.25) < SQUEEZED * (max - min)
}

#[cfg(test)]
mod tests {
    use super::unasked;

    #[test]
    fn only_values_a_plain_axis_would_squash() {
        let even: Vec<f64> = (1..=1000).map(f64::from).collect();
        assert!(!unasked(&even));
        let mut far: Vec<f64> = (0..1000).map(|i| 10.0 + f64::from(i) / 50.0).collect();
        far.push(5000.0);
        assert!(unasked(&far));
        // Nothing below or at zero has a log.
        far.insert(0, 0.0);
        assert!(!unasked(&far));
        assert!(!unasked(&[]));
    }
}
