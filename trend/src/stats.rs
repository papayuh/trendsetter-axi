//! The exact numbers `--stats` adds, so that a reader never has to take one
//! off the drawing.

use std::collections::BTreeMap;

use crate::chart::bar::stat;
use crate::num::{derived, full, full_grouped, group_thousands, tidy};
use crate::time::{DateTime, Zone, MONTHS as MONTH_NAMES};

/// Gaps listed for one series before the rest are only counted.
const GAPS_LISTED: usize = 5;
/// Equal-width bands of x in a scatter's `Y by X` lines.
const BANDS: usize = 5;

/// The fewest values that can show a series to be noisy, or to have a step.
const NOISY_LEAST: usize = 20;

/// See [`noisy`]: one step in this many has to turn back.
const TURNS: usize = 4;

/// Whether the single values of a series say little about the ones beside
/// them: a step up is followed by a step down more often than chance has it,
/// and the steps are large enough to see. Told from the ranks of the steps,
/// each against the next (about -0.5 for values scattered around a level, 0 for
/// a walk, above 0 for a curve), so that one spike in a smooth line does not
/// make it noisy. It also turns back often: at least a quarter of the steps go
/// the other way from the one before, which a climb by uneven steps does not.
/// The usual step is at least a fortieth of `range`, the lowest
/// and highest value of all that is drawn with it: less cannot be seen. Fewer
/// than 20 values cannot tell.
pub(crate) fn noisy(values: &[f64], range: (f64, f64)) -> bool {
    values.len() >= NOISY_LEAST && swings(values, range)
}

/// [`noisy`] judged from `least` values on, as the means of blocks of values
/// are: by their logs where `log`, all of them above zero.
pub(crate) fn noisy_from(
    values: &[f64],
    (low, high): (f64, f64),
    log: bool,
    least: usize,
) -> bool {
    let logs: Vec<f64>;
    let (values, range) = if log && low > 0.0 {
        logs = values.iter().map(|v| v.ln()).collect();
        (&logs[..], (low.ln(), high.ln()))
    } else {
        (values, (low, high))
    };
    values.len() >= least.max(3) && swings(values, range)
}

fn swings(values: &[f64], (low, high): (f64, f64)) -> bool {
    // Halved, so that the steps of huge values stay finite.
    let steps: Vec<f64> = values.windows(2).map(|w| w[1] / 2.0 - w[0] / 2.0).collect();
    if !turns_back(&steps) {
        return false;
    }
    let mut sizes: Vec<f64> = steps.iter().map(|s| s.abs()).collect();
    sizes.sort_by(f64::total_cmp);
    if sizes[sizes.len() / 2] < (high / 2.0 - low / 2.0) / 40.0 {
        return false;
    }
    let mut order: Vec<usize> = (0..steps.len()).collect();
    order.sort_by(|&a, &b| steps[a].total_cmp(&steps[b]));
    // Equal steps share the middle of their ranks.
    let mut rank = vec![0.0; steps.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i;
        while j + 1 < order.len() && steps[order[j + 1]] == steps[order[i]] {
            j += 1;
        }
        for &k in &order[i..=j] {
            rank[k] = (i + j) as f64 / 2.0;
        }
        i = j + 1;
    }
    let middle = (rank.len() - 1) as f64 / 2.0;
    let square: f64 = rank.iter().map(|r| (r - middle).powi(2)).sum();
    let cross: f64 = rank.windows(2).map(|w| (w[0] - middle) * (w[1] - middle)).sum();
    square > 0.0 && cross / square <= -0.25
}

/// Whether at least one in [`TURNS`] of the steps, those of no size left out,
/// goes the other way from the one before it.
fn turns_back(steps: &[f64]) -> bool {
    let moved: Vec<bool> = steps.iter().filter(|&&s| s != 0.0).map(|&s| s > 0.0).collect();
    let back = moved.windows(2).filter(|w| w[0] != w[1]).count();
    back * TURNS >= moved.len().saturating_sub(1).max(1)
}

/// The lowest and highest of some values, the range [`noisy`] is seen against.
pub(crate) fn range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |r, v| (r.0.min(v), r.1.max(v)))
}

/// How sure a change of level has to be: the least t between the means of the
/// two parts, and more for few values, where chance alone reaches further.
/// Calibrated by the simulation in this file's tests.
const STEP_T: f64 = 4.4;
const STEP_T_FEW: f64 = 5.0;
const FEW: usize = 50;
/// How much worse than a smooth curve two levels may fit and still be a step.
const STEP_SLACK: f64 = 1.1;

/// The squared misfit left by the best curve of the third degree through the
/// values, each at its place: a wave of up to about one turn, a climb or a bend.
fn cubic_misfit(values: &[f64]) -> f64 {
    let half = (values.len() - 1) as f64 / 2.0;
    let mut left = values.to_vec();
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    for degree in 0..=3 {
        let at = |i: usize| ((i as f64 - half) / half).powi(degree);
        let mut curve: Vec<f64> = (0..values.len()).map(at).collect();
        for other in &basis {
            let along = dot(&curve, other);
            curve.iter_mut().zip(other).for_each(|(c, o)| *c -= along * o);
        }
        let norm = dot(&curve, &curve).sqrt();
        curve.iter_mut().for_each(|c| *c /= norm);
        let along = dot(&left, &curve);
        left.iter_mut().zip(&curve).for_each(|(l, c)| *l -= along * c);
        basis.push(curve);
    }
    dot(&left, &left)
}

/// Where a noisy series changes its level: the index of the first value of the
/// later part, for the split into two parts whose means explain most of the
/// values. Each part holds a tenth of the values at least, and five. The split
/// counts when the means lie at least the pooled spread around them apart, with
/// a t of [`STEP_T`] or more; the medians of the parts differ the same way by
/// half as much or more, so that a few far values are no change; two levels fit
/// the values better than one straight line, as a steady climb is no step; no
/// worse than [`STEP_SLACK`] times what a smooth curve leaves, as a wave is
/// none; and each part is a level ([`holds`]): a slide is none.
pub(crate) fn step(values: &[f64]) -> Option<usize> {
    let n = values.len();
    let least = (n / 10).max(5);
    if n < NOISY_LEAST || values.iter().any(|v| v.abs() > 1e150) {
        return None;
    }
    let total: f64 = values.iter().sum();
    let centre = total / n as f64;
    let spread: f64 = values.iter().map(|v| (v - centre).powi(2)).sum();
    let (mut before, mut best) = (0.0, None::<(f64, usize, f64)>);
    for k in 1..n {
        before += values[k - 1];
        if k < least || n - k < least {
            continue;
        }
        let change = (total - before) / (n - k) as f64 - before / k as f64;
        let between = change * change * (k * (n - k)) as f64 / n as f64;
        if best.is_none_or(|b| between > b.0) {
            best = Some((between, k, change));
        }
    }
    let (between, k, change) = best?;
    let apart = change.abs();
    let two_levels = (spread - between).max(0.0);
    let within = (two_levels / (n - 2) as f64).sqrt();
    let error = within * (1.0 / k as f64 + 1.0 / (n - k) as f64).sqrt();
    let least_t = if n < FEW { STEP_T_FEW } else { STEP_T };
    if !(apart > 0.0 && apart >= within && apart >= least_t * error) {
        return None;
    }
    let median = |part: &[f64]| {
        let mut part = part.to_vec();
        part.sort_by(f64::total_cmp);
        part[part.len() / 2]
    };
    let medians = (median(&values[k..]) - median(&values[..k])) * change.signum();
    let middle = (n - 1) as f64 / 2.0;
    let (mut xy, mut xx) = (0.0, 0.0);
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 - middle;
        xy += x * (v - centre);
        xx += x * x;
    }
    let one_line = spread - xy * xy / xx;
    let fits = two_levels < one_line && two_levels <= STEP_SLACK * cubic_misfit(values);
    let noise = jitter(values);
    let level = holds(&values[..k], apart, noise) && holds(&values[k..], apart, noise);
    (medians >= apart / 2.0 && fits && level).then_some(k)
}

/// The spread of single values, free of slow wander: told from the differences
/// of each value and the next.
fn jitter(values: &[f64]) -> f64 {
    let squares: f64 = values.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    (squares / (values.len() - 1) as f64 / 2.0).sqrt()
}

/// The fewest values of a window [`holds`] slides along a part, and the spreads
/// of its mean that chance may carry it away.
const HOLD_WINDOW: usize = 8;
const HOLD_SPREADS: f64 = 4.0;

/// Whether a part of a series is a level: no mean of a quarter of it (and of
/// [`HOLD_WINDOW`] values at least) lies further from its mean than both half
/// of the change `apart` and what the `noise` of single values allows.
fn holds(part: &[f64], apart: f64, noise: f64) -> bool {
    let window = (part.len() / 4).max(HOLD_WINDOW);
    if window >= part.len() {
        return true;
    }
    let centre = part.iter().sum::<f64>() / part.len() as f64;
    let most = (0.5 * apart).max(HOLD_SPREADS * noise / (window as f64).sqrt());
    moving(part, window).all(|mean| (mean - centre).abs() <= most)
}

/// The mean of every run of `window` values.
fn moving(values: &[f64], window: usize) -> impl Iterator<Item = f64> + '_ {
    let mut sum: f64 = values[..window - 1].iter().sum();
    (window - 1..values.len()).map(move |i| {
        sum += values[i];
        let mean = sum / window as f64;
        sum -= values[i + 1 - window];
        mean
    })
}

/// The fewest values a series has for a [`stretch`] of it to be told of, the
/// least t of its difference, and the most places searched one by one.
const STRETCH_LEAST: usize = 40;
const STRETCH_T: f64 = 9.0;
const STRETCH_PLACES: usize = 1500;
/// The most a part may rise or fall along its own straight trend, against the
/// change of the stretch; a short part is allowed the errors of that rise.
const STRETCH_TILT: f64 = 0.35;
const STRETCH_TILT_ERRORS: f64 = 3.0;

/// The one stretch `[a, b)` of a series that stands at another level than all
/// the rest: of up to two fifths of its values, with some on each side. Its
/// mean lies two spreads of single values or more from the mean of the others,
/// with a t of [`STRETCH_T`]; the medians differ the same way by half as much
/// or more, while those before and after differ by a third of it at most; the
/// values change that much at each edge at once; and each of the three parts is
/// a level ([`holds`]) that does not climb or slide.
pub(crate) fn stretch(values: &[f64]) -> Option<(usize, usize)> {
    let n = values.len();
    if n < STRETCH_LEAST || values.iter().any(|v| v.abs() > 1e150) {
        return None;
    }
    let mut steps: Vec<f64> = values.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let middle = steps.len() / 2;
    // The spread of single values, told by the middle difference of two.
    let sigma = *steps.select_nth_unstable_by(middle, f64::total_cmp).1 * 1.0483;
    if sigma <= 0.0 {
        return None;
    }
    let mut sums = vec![0.0; n + 1];
    for (i, v) in values.iter().enumerate() {
        sums[i + 1] = sums[i] + v;
    }
    let (shortest, longest) = ((n / 50).max(5), n * 2 / 5);
    let outside = (n / 20).max(5);
    let fits = |a: usize, b: usize| {
        a >= outside && b + outside <= n && b >= a + shortest && b - a <= longest
    };
    // How much of the spread of the values two levels would explain.
    let score = |a: usize, b: usize| {
        let (held, inside) = ((b - a) as f64, sums[b] - sums[a]);
        let rest = n as f64 - held;
        let apart = inside / held - (sums[n] - inside) / rest;
        held * rest / n as f64 * apart * apart
    };
    let block = n.div_ceil(STRETCH_PLACES);
    let mut best = None::<(f64, usize, usize)>;
    for a in (outside.next_multiple_of(block)..n).step_by(block) {
        let first = (a + shortest).next_multiple_of(block);
        for b in (first..=n.min(a + longest)).step_by(block) {
            if fits(a, b) && best.is_none_or(|(most, ..)| score(a, b) > most) {
                best = Some((score(a, b), a, b));
            }
        }
    }
    let (_, mut a, mut b) = best?;
    // Each edge to its best place within a block.
    for _ in 0..2 {
        let near = |at: usize| at.saturating_sub(block - 1)..=(at + block - 1).min(n);
        a = near(a).filter(|&k| k < b && fits(k, b)).max_by(|&i, &j| score(i, b).total_cmp(&score(j, b)))?;
        b = near(b).filter(|&k| k > a && fits(a, k)).max_by(|&i, &j| score(a, i).total_cmp(&score(a, j)))?;
    }
    let held = b - a;
    let inside = sums[b] - sums[a];
    let change = inside / held as f64 - (sums[n] - inside) / (n - held) as f64;
    let apart = change.abs();
    let error = sigma * (1.0 / held as f64 + 1.0 / (n - held) as f64).sqrt();
    if !(apart >= 2.0 * sigma && apart >= STRETCH_T * error) {
        return None;
    }
    let median = |part: &[f64]| {
        let mut part = part.to_vec();
        part.sort_by(f64::total_cmp);
        let half = part.len() / 2;
        if part.len() % 2 == 1 {
            part[half]
        } else {
            (part[half - 1] + part[half]) / 2.0
        }
    };
    let rest = [&values[..a], &values[b..]].concat();
    let between = (median(&values[a..b]) - median(&rest)) * change.signum();
    let ends = (median(&values[..a]) - median(&values[b..])).abs();
    let width = (held / 5).clamp(3, 20);
    let sharp = |at: usize| {
        let w = width.min(at).min(n - at);
        (median(&values[at - w..at]) - median(&values[at..at + w])).abs() >= apart / 2.0
    };
    if !(between >= apart / 2.0 && ends <= apart / 3.0 && sharp(a) && sharp(b)) {
        return None;
    }
    let noise = jitter(values);
    // A wandering series has parts that climb or slide.
    let tilted = |part: &[f64]| {
        let most = STRETCH_TILT * apart;
        let error = sigma * (12.0 / part.len() as f64).sqrt();
        rise(part).abs() > most.max(STRETCH_TILT_ERRORS * error)
    };
    [&values[..a], &values[a..b], &values[b..]]
        .iter()
        .all(|part| holds(part, apart, noise) && !tilted(part))
        .then_some((a, b))
}

/// How far the straight line fitted to `values` goes from its first to its last.
fn rise(values: &[f64]) -> f64 {
    let n = values.len();
    let middle = (n - 1) as f64 / 2.0;
    let centre = values.iter().sum::<f64>() / n as f64;
    let (mut xy, mut xx) = (0.0, 0.0);
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 - middle;
        xy += x * (v - centre);
        xx += x * x;
    }
    if xx > 0.0 {
        xy / xx * (n - 1) as f64
    } else {
        0.0
    }
}

#[cfg(test)]
mod step_tests {
    use super::step;

    /// xorshift64*.
    struct Rng(u64);

    impl Rng {
        fn unit(&mut self) -> f64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        }

        fn normal(&mut self) -> f64 {
            let (a, b) = (1.0 - self.unit(), self.unit());
            (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
        }

        /// Normal, uniform, or normal with 3% of the values ten spreads out.
        fn noise(&mut self, kind: usize) -> f64 {
            match kind {
                0 => self.normal(),
                1 => 2.0 * self.unit() - 1.0,
                _ => {
                    let v = self.normal();
                    match self.unit() {
                        u if u < 0.015 => v + 10.0,
                        u if u < 0.03 => v - 10.0,
                        _ => v,
                    }
                }
            }
        }
    }

    #[test]
    fn pure_noise_has_a_step_in_fewer_than_3_series_of_1000() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF1);
        for kind in 0..3 {
            for n in [20, 50, 100, 500] {
                let series = 5000;
                let found = (0..series)
                    .filter(|_| {
                        let values: Vec<f64> = (0..n).map(|_| rng.noise(kind)).collect();
                        step(&values).is_some()
                    })
                    .count();
                let rate = found as f64 / series as f64;
                println!("noise {kind}, {n} values: {:.3}%", 100.0 * rate);
                assert!(rate < 0.003, "noise {kind}, {n} values: {rate}");
            }
        }
    }

    /// The place of a step of 1.5 spreads is itself uncertain: even the split
    /// that fits best is within 3 places only about 89 times in 100, so no rule
    /// can do better. What is asked here is that the step is found, and placed
    /// as well as the data allow.
    #[test]
    fn a_step_of_one_and_a_half_spreads_is_found() {
        let mut rng = Rng(0x0FED_CBA9_8765_4321);
        let series = 20_000;
        let (mut found, mut near, mut wider) = (0, 0, 0);
        for _ in 0..series {
            let at = 20 + (rng.unit() * 61.0) as usize;
            let values: Vec<f64> = (0..100)
                .map(|i| rng.normal() + if i < at { 0.0 } else { 1.5 })
                .collect();
            if let Some(k) = step(&values) {
                found += 1;
                near += usize::from(k.abs_diff(at) <= 3);
                wider += usize::from(k.abs_diff(at) <= 10);
            }
        }
        let rate = |n: usize| n as f64 / series as f64;
        println!("found {}, within 3 {}, within 10 {}", rate(found), rate(near), rate(wider));
        assert!(rate(found) >= 0.98, "{}", rate(found));
        assert!(rate(near) >= 0.86, "{}", rate(near));
        assert!(rate(wider) >= 0.965, "{}", rate(wider));
    }

    #[test]
    fn a_wave_of_one_turn_is_no_step() {
        let mut rng = Rng(0x0A0B_0C0D_0E0F_1011);
        for spreads in [2.0, 3.0] {
            let values: Vec<f64> = (0..365)
                .map(|i| {
                    let turn = f64::from(i) / 365.0 * std::f64::consts::TAU;
                    rng.normal() + spreads * turn.sin()
                })
                .collect();
            assert_eq!(step(&values), None, "{spreads}");
        }
    }

    /// The second column of a file in `tests/data`.
    fn column(name: &str) -> Vec<f64> {
        let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).expect(&path);
        text.lines().skip(1).filter_map(|l| l.split(',').nth(1)?.trim().parse().ok()).collect()
    }

    #[test]
    fn a_slide_and_a_climb_back_are_no_step() {
        let mut rng = Rng(0x5151_7E7E_2323_9999);
        let none = (0..100)
            .filter(|_| {
                let n = 300;
                let values: Vec<f64> = (0..n)
                    .map(|i| {
                        let at = f64::from(i) / f64::from(n);
                        let level = match at {
                            a if a < 0.25 => 10.0,
                            a if a < 0.40 => 10.0 - 8.0 * (a - 0.25) / 0.15,
                            a => 2.0 + 6.0 * (a - 0.40) / 0.60,
                        };
                        level + 0.5 * rng.normal()
                    })
                    .collect();
                step(&values).is_none()
            })
            .count();
        assert!(none >= 98, "{none}");
    }

    #[test]
    fn the_nile_has_its_step_at_1899_and_homebuilding_none() {
        // 1871 is the first year.
        assert_eq!(step(&column("nile.csv")), Some(1899 - 1871));
        let starts = column("starts.csv");
        assert_eq!(starts.len(), 323);
        assert_eq!(step(&starts), None);
        assert_eq!(super::drift(&starts), None);
    }

    #[test]
    fn a_fall_and_a_recovery_is_no_drift() {
        let mut rng = Rng(0x0101_2323_4545_6767);
        let series = |deep: f64, rng: &mut Rng| -> Vec<f64> {
            (0..200)
                .map(|i| {
                    let dip = match i {
                        60..=99 => -deep,
                        100..=139 => deep,
                        _ => 0.0,
                    };
                    rng.normal() + 4.0 * f64::from(i) / 200.0 + dip
                })
                .collect()
        };
        assert!(super::drift(&series(0.0, &mut rng)).is_some());
        assert_eq!(super::drift(&series(12.0, &mut rng)), None);
    }

    #[test]
    fn a_steady_climb_is_no_step() {
        let climb: Vec<f64> = (0..100).map(|i| f64::from(i) + f64::from(i * 7 % 5)).collect();
        assert_eq!(step(&climb), None);
    }
}

/// How sure a drift has to be: the least t between the means of the two ends.
const DRIFT_T: f64 = 6.0;
/// The least a noisy series follows its own order for a drift: the correlation
/// of the values with their places.
const DRIFT_R: f64 = 0.5;

/// Whether a noisy series with no [`step`] moved all the same: how many values
/// at each end to take the mean of, a fifth of them and five at least. The two
/// means lie [`DRIFT_T`] of their error apart or more, the mean of the values
/// between them lies between the two, and the values follow their order with a
/// correlation of [`DRIFT_R`] or more: a slow climb or fall, not two high ends
/// or one wave. No stretch between them, as long as an end, lies further beyond
/// both ends than they lie apart: a fall and a recovery is no drift.
pub(crate) fn drift(values: &[f64]) -> Option<usize> {
    let n = values.len();
    if n < NOISY_LEAST || values.iter().any(|v| v.abs() > 1e150) {
        return None;
    }
    let k = (n / 5).max(5);
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
    let (first, last) = (&values[..k], &values[n - k..]);
    let (a, b, between) = (mean(first), mean(last), mean(&values[k..n - k]));
    let squares = |part: &[f64], m: f64| part.iter().map(|v| (v - m).powi(2)).sum::<f64>();
    let within = ((squares(first, a) + squares(last, b)) / (2 * k - 2) as f64).sqrt();
    let error = within * (2.0 / k as f64).sqrt();
    let centre = mean(values);
    let middle = (n - 1) as f64 / 2.0;
    let (mut xy, mut xx) = (0.0, 0.0);
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 - middle;
        xy += x * (v - centre);
        xx += x * x;
    }
    let spread = squares(values, centre);
    let follows = spread > 0.0 && xy.abs() / (xx * spread).sqrt() >= DRIFT_R;
    let apart = (b - a).abs();
    let inside = (between - a) * (b - between) > 0.0;
    let far = apart.max(HOLD_SPREADS * jitter(values) / (k as f64).sqrt());
    let swung = n >= 3 * k
        && moving(&values[k..n - k], k).any(|m| m < a.min(b) - far || m > a.max(b) + far);
    (apart > 0.0 && apart >= DRIFT_T * error && inside && follows && !swung).then_some(k)
}

/// What a series is judged by: on a log scale the logs of its values, those
/// with one; else the values. With each, its place among all of them.
fn judged(values: &[f64], log: bool) -> (Vec<f64>, Vec<usize>) {
    values
        .iter()
        .enumerate()
        .filter(|&(_, &v)| !log || v > 0.0)
        .map(|(i, &v)| (if log { v.ln() } else { v }, i))
        .unzip()
}

/// [`noisy`] as a chart on this scale sees it: values that differ by orders of
/// magnitude are judged by their logs on a log scale. `all` are the values of
/// everything drawn with them.
pub(crate) fn noisy_on(values: &[f64], all: impl Iterator<Item = f64>, log: bool) -> bool {
    let all: Vec<f64> = all.collect();
    noisy(&judged(values, log).0, range(judged(&all, log).0.into_iter()))
}

/// How the level of a noisy series moved.
pub(crate) enum Level {
    /// One change: the place of the first value of the later part.
    Step(usize),
    /// A [`drift`]: how many values at each end have the two means.
    Drift(usize),
}

/// The [`step`], or else the [`drift`], of a noisy series. On a log scale both
/// are found on the logs, and one counts only when the arithmetic means of the
/// values, which are what gets told, move the same way as the means of the logs.
pub(crate) fn level(values: &[f64], log: bool) -> Option<Level> {
    if !log {
        return step(values)
            .map(Level::Step)
            .or_else(|| drift(values).map(Level::Drift));
    }
    let (logs, places) = judged(values, true);
    let mean = |part: &[f64]| part.iter().map(|v| v / part.len() as f64).sum::<f64>();
    let same = |a: (&[f64], &[f64]), b: (&[f64], &[f64])| {
        (mean(a.1) - mean(a.0)) * (mean(b.1) - mean(b.0)).signum() > 0.0
    };
    if let Some(k) = step(&logs) {
        let at = places[k];
        if same((&values[..at], &values[at..]), (&logs[..k], &logs[k..])) {
            return Some(Level::Step(at));
        }
    }
    let k = drift(&logs)?;
    let (n, m) = (values.len(), logs.len());
    let j = (n / 5).max(5);
    same((&values[..j], &values[n - j..]), (&logs[..k], &logs[m - k..])).then_some(Level::Drift(j))
}

/// Years an x axis of years spans before its decades get a mean each.
const DECADES_FROM: i64 = 40;

/// `name mean by decade: 1900s 499,761, …` for yearly points `(year, value)`
/// spanning [`DECADES_FROM`] years or more. A decade with fewer than its ten
/// years says how many it has.
pub(crate) fn decade_line(
    name: &str,
    points: &[(i64, f64)],
    mean: impl Fn(&[f64]) -> String,
) -> Option<String> {
    let (first, last) = (points.first()?.0, points.last()?.0);
    if last - first + 1 < DECADES_FROM {
        return None;
    }
    let mut decades: BTreeMap<i64, (Vec<f64>, std::collections::BTreeSet<i64>)> = BTreeMap::new();
    for &(year, v) in points {
        let decade = decades.entry(year.div_euclid(10) * 10).or_default();
        decade.0.push(v);
        decade.1.insert(year);
    }
    let listed: Vec<String> = decades
        .iter()
        .map(|(decade, (values, years))| {
            let count = match years.len() {
                10 => String::new(),
                1 => " (1 year)".to_string(),
                n => format!(" ({n} years)"),
            };
            format!("{decade}s{count} {}", mean(values))
        })
        .collect();
    let name = name.replace(char::is_control, " ");
    Some(format!("{name} mean by decade: {}", listed.join(", ")))
}

/// `last - first`, to the data's own decimals, so that 0.3 - 0.1 reads 0.2.
pub(crate) fn difference(first: f64, last: f64) -> f64 {
    let decimals = |v: f64| {
        let s = v.to_string();
        s.find('.').map_or(0, |i| s.len() - i - 1)
    };
    let places = decimals(first).max(decimals(last));
    let diff = last - first;
    format!("{diff:.places$}").parse().unwrap_or(diff)
}

/// `+290 (+70.4%)`, last minus first. No percentage of a zero start. Values
/// that are percents themselves (`points`) change in points, `+1.97 points`.
pub(crate) fn change(first: f64, last: f64, points: bool) -> String {
    let diff = difference(first, last);
    let sign = |v: f64| if v < 0.0 { "" } else { "+" };
    let mut text = format!("{}{}", sign(diff), full(tidy(diff)));
    if points {
        let s = if diff.abs() == 1.0 { "" } else { "s" };
        return format!("{text} point{s}");
    }
    let p = derived(diff / first.abs() * 100.0);
    // A percent of a start at or below zero, or of a change across zero,
    // says nothing.
    if first > 0.0 && last >= 0.0 && p.is_finite() {
        text.push_str(&format!(" ({}{}%)", sign(diff), full(p)));
    }
    text
}

/// The x on each side of every gap: the last point drawn before it and the
/// first drawn after it. `points` are in x order, each with whether the data
/// had a value there.
pub(crate) fn gap_spans(points: &[(f64, Option<f64>, bool)]) -> Vec<(f64, f64)> {
    let (mut spans, mut last, mut open) = (Vec::new(), None, false);
    for &(x, y, present) in points {
        if y.is_some() {
            if let (true, Some(from)) = (open, last) {
                spans.push((from, x));
            }
            last = Some(x);
            open = false;
        } else if !present {
            open = true;
        }
    }
    spans
}

/// `name gaps: a..b, c..d, +2 more`, or nothing without a gap.
pub(crate) fn gap_line(
    name: &str,
    spans: &[(f64, f64)],
    at: impl Fn(f64) -> String,
) -> Option<String> {
    if spans.is_empty() {
        return None;
    }
    let mut listed: Vec<String> = spans
        .iter()
        .take(GAPS_LISTED)
        .map(|&(a, b)| format!("{}..{}", at(a), at(b)))
        .collect();
    if spans.len() > GAPS_LISTED {
        listed.push(format!("+{} more", spans.len() - GAPS_LISTED));
    }
    let name = name.replace(char::is_control, " ");
    Some(format!("{name} gaps: {}", listed.join(", ")))
}

/// The fewest values a period is looked for in.
pub(crate) const CYCLE_LEAST: usize = 24;
/// More values than this are not searched: the search grows with their square.
const CYCLE_MOST: usize = 20_000;
/// The longest lag tried.
const CYCLE_LAG: usize = 1000;
/// The least autocorrelation at the period, and how far below zero it has to
/// have been before. Calibrated by the simulations in `tests/cycles.rs`.
const CYCLE_R: f64 = 0.47;
const CYCLE_TROUGH: f64 = -0.3;
/// How much closer a whole number of periods has to match, for it to be the
/// period and the shorter one only a part of it.
const CYCLE_BETTER: f64 = 0.2;
/// The least autocorrelation left when the farthest twentieth of the values at
/// each end are held at the edge of the rest.
const CYCLE_HELD: f64 = 0.4;
/// The least fall and rise within a period, as a part of the usual swing, and
/// the least the smaller of the two ways makes of the larger.
const CYCLE_TURN: f64 = 0.3;
const CYCLE_BALANCE: f64 = 0.35;

/// A series that repeats: after how many values, how like itself it is that far
/// on, and how unlike it is at the lag where it is most so.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Period {
    pub lag: usize,
    pub at: f64,
    pub trough_lag: usize,
    pub trough: f64,
    /// The correlations are of the logs of the values.
    pub logs: bool,
}

/// The correlation of the values with those `lag` places on.
fn lagged(values: &[f64], lag: usize) -> f64 {
    let (a, b) = (&values[..values.len() - lag], &values[lag..]);
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    if aa > 0.0 && bb > 0.0 {
        ab / (aa * bb).sqrt()
    } else {
        0.0
    }
}

/// What is left of the values after the straight line that fits them best.
fn off_line(values: &[f64]) -> Vec<f64> {
    let n = values.len() as f64;
    let centre = values.iter().sum::<f64>() / n;
    let middle = (n - 1.0) / 2.0;
    let (mut xy, mut xx) = (0.0, 0.0);
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 - middle;
        xy += x * (v - centre);
        xx += x * x;
    }
    let slope = xy / xx;
    values.iter().enumerate().map(|(i, v)| v - centre - slope * (i as f64 - middle)).collect()
}

/// What is left after the centred mean of `window` values (for an even window,
/// of one more, the two ends at half weight). The ends, which have no such
/// mean, are left out.
fn off_moving(values: &[f64], window: usize) -> Vec<f64> {
    let half = window / 2;
    let mut sum: f64 = values[..2 * half + 1].iter().sum();
    let mut left = Vec::with_capacity(values.len() - 2 * half);
    for i in half..values.len() - half {
        if i > half {
            sum += values[i + half] - values[i - half - 1];
        }
        let ends = if window.is_multiple_of(2) { (values[i - half] + values[i + half]) / 2.0 } else { 0.0 };
        left.push(values[i] - (sum - ends) / window as f64);
    }
    left
}

/// The first peak of the autocorrelation that reaches [`CYCLE_R`] after it has
/// been [`CYCLE_TROUGH`] or lower, up to the lag `most`.
fn first_peak(left: &[f64], most: usize) -> Option<usize> {
    let mut r = vec![1.0];
    let mut low = false;
    let start = (1..=most).find(|&k| {
        r.push(lagged(left, k));
        low |= r[k] <= CYCLE_TROUGH;
        low && r[k] >= CYCLE_R
    })?;
    // The highest of the stretch above zero that starts there.
    let mut best = start;
    let mut k = start;
    while r[k] > 0.0 && k <= most {
        k += 1;
        r.push(lagged(left, k));
        if r[k] > r[best] {
            best = k;
        }
    }
    // Still rising where the search ends is no peak.
    (best <= most).then_some(best)
}

/// The period of evenly spaced values that repeat, or `None`. The slow part is
/// taken out first, as a straight line, and once a period is in view as the
/// mean of that many values around each; values all positive that differ more
/// than tenfold are taken by their logs. The data holds four periods or more,
/// the series goes down and up again in them ([`turns`]), and it matches itself
/// after one period and after two.
pub(crate) fn period(values: &[f64]) -> Option<Period> {
    let n = values.len();
    if !(CYCLE_LEAST..=CYCLE_MOST).contains(&n) || values.iter().any(|v| v.is_nan() || v.abs() > 1e150) {
        return None;
    }
    let (low, high) = range(values.iter().copied());
    let logs: Vec<f64>;
    let logged = low > 0.0 && high / low > 10.0;
    let values = if logged {
        logs = values.iter().map(|v| v.ln()).collect();
        &logs[..]
    } else {
        values
    };
    let most = (n / 4).min(CYCLE_LAG);
    // One lag past the longest, as noise can carry the peak there.
    let found = first_peak(&off_line(values), most + 1)?.min(most);
    if found < 2 {
        return None;
    }
    let left = off_moving(values, found);
    // Again on what the moving mean leaves, a step either way.
    let (mut lag, mut at) = (0, f64::NEG_INFINITY);
    for k in found.saturating_sub(1).max(2)..=(found + 1).min(most) {
        let r = lagged(&left, k);
        if r > at {
            (lag, at) = (k, r);
        }
    }
    let (mut trough_lag, mut trough) = (1, f64::INFINITY);
    for k in 1..lag {
        let r = lagged(&left, k);
        if r < trough {
            (trough_lag, trough) = (k, r);
        }
    }
    let again = (2 * lag - 1..=2 * lag + 1).map(|k| lagged(&left, k)).fold(f64::NEG_INFINITY, f64::max);
    if !(at >= CYCLE_R && trough <= CYCLE_TROUGH && again > 0.0) {
        return None;
    }
    // A part of a longer period is not told as the period.
    let part = (2..=4).map(|k| k * lag).filter(|&m| m <= most).any(|m| {
        (m - 1..=(m + 1).min(most)).any(|k| lagged(&left, k) > at + CYCLE_BETTER)
    });
    // Its few farthest values do not make the likeness by themselves.
    let mut sorted = left.clone();
    sorted.sort_by(f64::total_cmp);
    let edge = sorted.len() / 20;
    let (floor, roof) = (sorted[edge], sorted[sorted.len() - 1 - edge]);
    let held: Vec<f64> = left.iter().map(|v| v.clamp(floor, roof)).collect();
    let sound = !part && lagged(&held, lag) >= CYCLE_HELD && turns(values, &left, lag);
    sound.then_some(Period { lag, at, trough_lag, trough, logs: logged })
}

/// Whether the values themselves go down and up again in three of four
/// periods, so that stairs, whose only way back is their noise, are not taken
/// for a cycle. In such a period the values fall from a high to a later low,
/// and rise, by [`CYCLE_TURN`] of the usual swing about the slow part (`left`)
/// or more; and their changes over half a period add up downwards to
/// [`CYCLE_BALANCE`] of what they add up to upwards, or more, and the other way
/// round.
fn turns(values: &[f64], left: &[f64], lag: usize) -> bool {
    let mut swings: Vec<f64> = left
        .chunks_exact(lag)
        .map(|c| {
            let (low, high) = range(c.iter().copied());
            high - low
        })
        .collect();
    swings.sort_by(f64::total_cmp);
    let least = CYCLE_TURN * swings[swings.len() / 2];
    let half = (lag / 2).max(1);
    let changes: Vec<f64> = values.windows(half + 1).map(|w| w[half] - w[0]).collect();
    let (mut periods, mut turned) = (0, 0);
    for (k, period) in changes.chunks_exact(lag).enumerate() {
        let up: f64 = period.iter().map(|v| v.max(0.0)).sum();
        let down: f64 = period.iter().map(|v| (-v).max(0.0)).sum();
        // The values those changes run over.
        let within = &values[k * lag..k * lag + lag + half];
        let (mut top, mut bottom, mut fall, mut rise) = (within[0], within[0], 0.0f64, 0.0f64);
        for &v in within {
            top = top.max(v);
            bottom = bottom.min(v);
            fall = fall.max(top - v);
            rise = rise.max(v - bottom);
        }
        periods += 1;
        let both = fall >= least && rise >= least && up.min(down) >= CYCLE_BALANCE * up.max(down);
        turned += usize::from(both);
    }
    periods > 0 && turned * 4 >= periods * 3
}

/// Fewer values than this in a month or a year, on average, and a mean of it
/// says little.
const A_PERIOD: usize = 4;
/// Calendar months that get a mean each, and the fewest years.
const MONTHS: std::ops::RangeInclusive<usize> = 3..=24;
const YEARS: usize = 3;
/// The most years listed. Every year is, up to these: of every fourth year
/// nobody can tell whether a cycle is rising or falling now.
const MOST_YEARS: usize = 60;

/// `name mean by month: Jan 17.3, …` and `name mean by year: 1958 315.2, …`
/// for points on a time axis in `zone`, each where the data cover enough months
/// or years with enough values. `mean` writes the mean of some of the points.
pub(crate) fn period_lines(
    name: &str,
    points: &[(f64, f64)],
    zone: &Zone,
    mean: impl Fn(&[(f64, f64)]) -> String,
) -> Vec<String> {
    let mut months: BTreeMap<(i64, u32), Vec<(f64, f64)>> = BTreeMap::new();
    let mut years: BTreeMap<i64, Vec<(f64, f64)>> = BTreeMap::new();
    for &p in points {
        let day = DateTime::from_ms(zone.wall_ms(p.0 as i64));
        months.entry((day.year, day.month)).or_default().push(p);
        years.entry(day.year).or_default().push(p);
    }
    let name = name.replace(char::is_control, " ");
    let enough = |periods: usize| points.len() >= A_PERIOD * periods;
    let mut lines = Vec::new();
    if MONTHS.contains(&months.len()) && enough(months.len()) {
        let of = |m: &(i64, u32)| m.0 * 12 + i64::from(m.1);
        let first = months.keys().next().map_or(0, of);
        let span = months.keys().next_back().map_or(0, of) - first + 1;
        let listed: Vec<String> = months
            .iter()
            .map(|(&(year, month), inside)| {
                // A month named twice needs its year.
                let month = MONTH_NAMES[month as usize - 1];
                let year = if span > 12 { format!(" {year}") } else { String::new() };
                format!("{month}{year} {}", mean(inside))
            })
            .collect();
        lines.push(format!("{name} mean by month: {}", listed.join(", ")));
    }
    if years.len() >= YEARS && enough(years.len()) {
        // Every `step`th year, so that the first and the last are in.
        let last = years.len() - 1;
        let step = last.div_ceil(MOST_YEARS - 1).max(1);
        let listed: Vec<String> = years
            .iter()
            .enumerate()
            .filter(|(i, _)| i % step == 0 || *i == last)
            .map(|(_, (year, inside))| format!("{year} {}", mean(inside)))
            .collect();
        lines.push(format!("{name} mean by year: {}", listed.join(", ")));
    }
    lines
}

/// Shorter series get no `rise` or `fall`.
pub(crate) const SWING_POINTS: usize = 20;

/// The largest climb from a point to a later one, as their indices: of equal
/// ones the first to be reached, from the earliest such low. `sign` -1 gives
/// the largest fall.
pub(crate) fn swing(points: &[(f64, f64)], sign: f64) -> Option<(usize, usize)> {
    let mut low = 0;
    let mut best: Option<(f64, usize, usize)> = None;
    for (j, p) in points.iter().enumerate() {
        let size = sign * p.1 - sign * points[low].1;
        if size > best.map_or(0.0, |b| b.0) {
            best = Some((size, low, j));
        }
        if sign * p.1 < sign * points[low].1 {
            low = j;
        }
    }
    best.map(|b| (b.1, b.2))
}

/// `rise: +S from A (x) to B (x)` and `fall: …`, each when it is a quarter of
/// the range or more and is not just the change from first to last.
pub(crate) fn swing_lines(
    name: &str,
    points: &[(f64, f64)],
    at: impl Fn(f64) -> String,
) -> Vec<String> {
    if points.len() < SWING_POINTS {
        return Vec::new();
    }
    let (low, high) = points
        .iter()
        .fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p.1), r.1.max(p.1)));
    [("rise", "+", 1.0), ("fall", "−", -1.0)]
        .into_iter()
        .filter_map(|(word, mark, sign)| {
            let (i, j) = swing(points, sign)?;
            let (a, b) = (points[i], points[j]);
            let size = difference(a.1, b.1).abs();
            let whole = i == 0 && j == points.len() - 1;
            (size.is_finite() && size >= 0.25 * (high - low) && !whole).then(|| {
                format!(
                    "{name}{word}: {mark}{} from {} ({}) to {} ({})",
                    full_grouped(tidy(size)),
                    full_grouped(a.1),
                    at(a.0),
                    full_grouped(b.1),
                    at(b.0)
                )
            })
        })
        .collect()
}

/// The extremes of both columns, each with the other value at that point, then
/// y summed up over equal-width bands of x.
pub(crate) fn scatter(x_name: &str, y_name: &str, points: &[(f64, f64)]) -> Vec<String> {
    let x_name = x_name.replace(char::is_control, " ");
    let y_name = y_name.replace(char::is_control, " ");
    let mut lines = Vec::new();
    let (xs, ys) = (
        |p: (f64, f64)| (p.0, p.1),
        |p: (f64, f64)| (p.1, p.0),
    );
    type Pick = fn((f64, f64)) -> (f64, f64);
    for (name, other, pick) in [
        (&y_name, &x_name, ys as Pick),
        (&x_name, &y_name, xs as Pick),
    ] {
        for (word, sign) in [("max", 1.0), ("min", -1.0)] {
            // The first of equal extremes.
            let found = points.iter().map(|&p| pick(p)).reduce(|best, p| {
                if p.0 * sign > best.0 * sign {
                    p
                } else {
                    best
                }
            });
            if let Some((v, w)) = found {
                // The point named is one of all that hold the extreme.
                let tied = points.iter().filter(|&&p| pick(p).0 == v).count();
                let tied = match tied {
                    1 => String::new(),
                    k => format!(" (first of {})", group_thousands(&k.to_string())),
                };
                let (v, w) = (full_grouped(v), full_grouped(w));
                lines.push(format!("{word} {name}={v} at {other}={w}{tied}"));
            }
        }
    }

    lines.push(format!("{y_name} by {x_name}:"));
    let bands = bands(points);
    // The outer edges and a median that is one of the values are data; the
    // edges between, the means and other medians are worked out.
    let (lo, hi) = range(points.iter().map(|p| p.0));
    let edge = |v: f64| full_grouped(if v == lo || v == hi { v } else { derived(v) });
    lines.extend(bands.into_iter().map(|b| {
        let median = if points.iter().any(|p| p.1 == b.median) {
            b.median
        } else {
            derived(b.median)
        };
        format!(
            "  {}–{}: mean {} median {} n={}",
            edge(b.from),
            edge(b.to),
            full_grouped(derived(b.mean)),
            full_grouped(median),
            b.n
        )
    }));
    lines
}

/// What y does in one band of x.
pub(crate) struct Band {
    pub from: f64,
    pub to: f64,
    pub mean: f64,
    pub median: f64,
    pub n: usize,
}

/// The decimals every mean and median of the bands is written with: one, or
/// more where they are all so small that one would show nothing.
pub(crate) fn band_places(bands: &[Band]) -> usize {
    let most = bands.iter().fold(0.0f64, |m, b| m.max(b.mean.abs()));
    if most > 0.0 && most < 1.0 {
        (1 - most.log10().floor() as i64).min(30) as usize
    } else {
        1
    }
}

/// A band's mean or median. Very large ones are written as other stats are.
pub(crate) fn band_value(v: f64, places: usize) -> String {
    if v.abs() >= 1e5 {
        return stat(v);
    }
    let text = format!("{v:.places$}");
    // Never "-0.0".
    let zero = text.bytes().all(|b| matches!(b, b'-' | b'0' | b'.'));
    group_thousands(if zero { text.trim_start_matches('-') } else { &text })
}

/// Equal-width bands of x over its range, the empty ones left out.
pub(crate) fn bands(points: &[(f64, f64)]) -> Vec<Band> {
    let (lo, hi) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.0), hi.max(p.0))
        });
    let count = if hi > lo { BANDS } else { 1 };
    let width = (hi - lo) / count as f64;
    let mut bands = vec![Vec::new(); count];
    for &(x, y) in points {
        // A band holds its lower edge; the last holds both.
        let i = if width > 0.0 {
            (((x - lo) / width) as usize).min(count - 1)
        } else {
            0
        };
        bands[i].push(y);
    }
    let edge = |i: usize| {
        if i == count {
            hi
        } else {
            lo + width * i as f64
        }
    };
    bands
        .into_iter()
        .enumerate()
        .filter(|(_, band)| !band.is_empty())
        .map(|(i, mut band)| {
            let n = band.len();
            band.sort_by(f64::total_cmp);
            Band {
                from: edge(i),
                to: edge(i + 1),
                mean: band.iter().map(|v| v / n as f64).sum(),
                median: band[(n - 1) / 2] / 2.0 + band[n / 2] / 2.0,
                n,
            }
        })
        .collect()
}

/// `total=… largest=NAME v (p%) smallest=NAME v` for the bars shown. An end
/// that several bars have is `v in K bars (NAME first)`, and the smallest says
/// when `open`, a period that is not over, is one of its bars.
pub(crate) fn bar_totals(
    names: &[String],
    values: &[f64],
    (low, high): (usize, usize),
    open: Option<&str>,
    // Whether the values add up to a total worth saying.
    adds: bool,
) -> String {
    let total: f64 = values.iter().sum();
    // A share of a total means nothing beside negative values.
    let share = if adds && total > 0.0 && values.iter().all(|&v| v >= 0.0) {
        format!(" ({}%)", full(derived(values[high] / total * 100.0)))
    } else {
        String::new()
    };
    let end = |at: usize, share: &str| {
        let (v, said) = (values[at], full_grouped(values[at]));
        match values.iter().filter(|&&x| x == v).count() {
            1 => format!("{} {said}{share}", names[at]),
            k => {
                let k = crate::num::group_thousands(&k.to_string());
                format!("{said} in {k} bars ({} first)", names[at])
            }
        }
    };
    let not_over = open
        .filter(|&o| names.iter().zip(values).any(|(n, &v)| n == o && v == values[low]))
        .map_or(String::new(), |o| format!(" ({} is not over)", o.replace(char::is_control, " ")));
    let total = if adds { format!("total={} ", full_grouped(tidy(total))) } else { String::new() };
    format!(
        "{total}largest={} smallest={}{not_over}",
        end(high, &share),
        end(low, "")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pair, the first of equal ones by later point, then earlier.
    fn brute(points: &[(f64, f64)], sign: f64) -> Option<(usize, usize)> {
        let mut best: Option<(f64, usize, usize)> = None;
        for j in 0..points.len() {
            for i in 0..j {
                let size = sign * (points[j].1 - points[i].1);
                if size > best.map_or(0.0, |b| b.0) {
                    best = Some((size, i, j));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    #[test]
    fn swings_match_a_search_of_every_pair() {
        let mut seed = 1u64;
        let mut next = move |m: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        for _ in 0..2000 {
            let n = next(60) as usize;
            let spread = 1 + next(50);
            let points: Vec<(f64, f64)> = (0..n)
                .map(|i| (i as f64, next(spread) as f64 - 10.0))
                .collect();
            for sign in [1.0, -1.0] {
                assert_eq!(swing(&points, sign), brute(&points, sign), "{points:?} {sign}");
            }
        }
    }
}

#[cfg(test)]
mod stretch_tests {
    use super::stretch;

    /// xorshift64*.
    struct Rng(u64);

    impl Rng {
        fn unit(&mut self) -> f64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        }

        fn normal(&mut self) -> f64 {
            let (a, b) = (1.0 - self.unit(), self.unit());
            (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
        }

        /// Normal, uniform, or normal with 3% of the values ten spreads out.
        fn noise(&mut self, kind: usize) -> f64 {
            match kind {
                0 => self.normal(),
                1 => 2.0 * self.unit() - 1.0,
                _ => {
                    let v = self.normal();
                    match self.unit() {
                        u if u < 0.015 => v + 10.0,
                        u if u < 0.03 => v - 10.0,
                        _ => v,
                    }
                }
            }
        }
    }

    /// How often one is found in `series` series of `n` values.
    fn rate(series: usize, mut values: impl FnMut() -> Vec<f64>) -> f64 {
        let found = (0..series).filter(|_| stretch(&values()).is_some()).count();
        found as f64 / series as f64
    }

    #[test]
    fn pure_noise_and_a_random_walk_have_none() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF1);
        for n in [60, 200, 600] {
            for kind in 0..3 {
                let found = rate(5000, || (0..n).map(|_| rng.noise(kind)).collect());
                println!("noise {kind}, {n} values: {:.2}%", 100.0 * found);
                assert!(found < 0.005, "noise {kind}, {n} values: {found}");
            }
            let found = rate(1000, || {
                let mut at = 0.0;
                (0..n)
                    .map(|_| {
                        at += rng.normal();
                        at
                    })
                    .collect()
            });
            println!("walk, {n} values: {:.2}%", 100.0 * found);
            assert!(found < 0.02, "walk, {n} values: {found}");
        }
    }

    #[test]
    fn a_lasting_step_or_one_wave_is_none() {
        let mut rng = Rng(0x0A0B_0C0D_0E0F_1011);
        for n in [60, 200, 600] {
            let step = rate(1000, || {
                let at = n / 5 + (rng.unit() * (n * 3 / 5) as f64) as usize;
                (0..n).map(|i| rng.normal() + if i < at { 0.0 } else { 3.0 }).collect()
            });
            let wave = rate(1000, || {
                let turn = |i: usize| i as f64 / n as f64 * std::f64::consts::TAU;
                (0..n).map(|i| rng.normal() + 3.0 * turn(i).sin()).collect()
            });
            println!("step {:.2}%, wave {:.2}%, {n} values", 100.0 * step, 100.0 * wave);
            assert!(step < 0.01 && wave < 0.01, "{n}: step {step}, wave {wave}");
        }
    }

    /// Of 60 values a tenth are six, too few to reach a t of 8 at 3 spreads.
    #[test]
    fn a_stretch_three_spreads_off_is_found_where_it_lies() {
        let mut rng = Rng(0x0FED_CBA9_8765_4321);
        for n in [200, 600, 2400] {
            let (series, mut found, mut near) = (1000, 0, 0);
            for _ in 0..series {
                let at = n / 10 + (rng.unit() * (n * 7 / 10) as f64) as usize;
                let to = at + n / 10;
                let values: Vec<f64> = (0..n)
                    .map(|i| rng.normal() + if (at..to).contains(&i) { 3.0 } else { 0.0 })
                    .collect();
                if let Some((a, b)) = stretch(&values) {
                    found += 1;
                    near += usize::from(a.abs_diff(at) <= 2 && b.abs_diff(to) <= 2);
                }
            }
            println!("{n} values: found {found}, both edges within 2 places {near}");
            assert!(found >= series * 95 / 100, "{n}: {found}");
            assert!(near >= series * 85 / 100, "{n}: {near}");
        }
    }
}
