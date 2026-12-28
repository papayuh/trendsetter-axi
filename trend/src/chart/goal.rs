//! Sentences for what was asked of one series: how near a `--target` it is,
//! which way it went with `--better`, and when a cycle peaks.

use crate::time::{civil_from_days, weekday, DateTime, Zone, DAY_MS};

/// The rows the rate is fitted over, and the rows below which a third of them.
const RATE_ROWS: usize = 30;
const RATE_LEAST: usize = 90;

/// The rows at the end a rate is taken from.
pub(super) fn rate_rows(n: usize) -> usize {
    let k = if n < RATE_LEAST { n / 3 } else { RATE_ROWS };
    k.max(2).min(n)
}

/// The least-squares slope of these `(x, y)`, per unit of x.
pub(super) fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let n = points.len() as f64;
    let (mx, my) = points.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n));
    let (xy, xx) = points.iter().fold((0.0, 0.0), |s, p| {
        (s.0 + (p.0 - mx) * (p.1 - my), s.1 + (p.0 - mx) * (p.0 - mx))
    });
    (points.len() > 1 && xx > 0.0).then(|| xy / xx).filter(|s| s.is_finite())
}

const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG_MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];
const WEEKDAYS: [&str; 7] =
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// A date to come, `Mar 7, 2027`, or `Mar 2027` for months.
pub(super) fn date_ahead(ms: f64, zone: &Zone, months: bool) -> Option<String> {
    let wall = zone.wall_ms(ms as i64);
    let (year, month, day) = civil_from_days(wall.div_euclid(DAY_MS));
    let month = MONTHS.get(month as usize - 1)?;
    Some(match months {
        true => format!("{month} {year}"),
        false => format!("{month} {day}, {year}"),
    })
}

/// What a cycle of one week, day or year is read by.
#[derive(Clone, Copy)]
pub(super) enum Phase {
    Weekday,
    Hour,
    Month,
}

impl Phase {
    pub(super) fn of_cycle(length: i64, unit: &str) -> Option<Phase> {
        match (length, unit) {
            (7, "days") => Some(Phase::Weekday),
            (24, "hours") => Some(Phase::Hour),
            (12, "months") => Some(Phase::Month),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Phase::Weekday => "weekday",
            Phase::Hour => "hour",
            Phase::Month => "month",
        }
    }

    /// The mean of the values at each phase that has any, in order.
    fn means(self, points: &[(f64, f64)], zone: &Zone) -> Vec<(usize, f64)> {
        let mut sums = [(0.0, 0usize); 24];
        for &(x, y) in points {
            let wall = zone.wall_ms(x as i64);
            let at = DateTime::from_ms(wall);
            let i = match self {
                Phase::Weekday => weekday(wall.div_euclid(DAY_MS)) as usize,
                Phase::Hour => at.hour as usize,
                Phase::Month => at.month as usize - 1,
            };
            sums[i] = (sums[i].0 + y, sums[i].1 + 1);
        }
        let kept = sums.iter().enumerate().filter(|s| s.1 .1 > 0);
        kept.map(|(i, s)| (i, s.0 / s.1 as f64)).collect()
    }

    fn label(self, i: usize) -> String {
        match self {
            Phase::Weekday => WEEKDAYS[i].to_string(),
            Phase::Hour => format!("{i:02}:00"),
            Phase::Month => LONG_MONTHS[i].to_string(),
        }
    }

    /// `highest on Mondays`, when one phase has the highest mean.
    pub(super) fn peak(self, points: &[(f64, f64)], zone: &Zone) -> Option<String> {
        let means = self.means(points, zone);
        let most = means.iter().map(|m| m.1).fold(f64::NEG_INFINITY, f64::max);
        let mut at = means.iter().filter(|m| m.1 == most);
        let (Some(&(i, _)), None) = (at.next(), at.next()) else {
            return None;
        };
        Some(match self {
            Phase::Weekday => format!("highest on {}s", self.label(i)),
            Phase::Hour => format!("highest around {}", self.label(i)),
            Phase::Month => format!("highest in {}", self.label(i)),
        })
    }

    /// The `--stats` line of those means.
    pub(super) fn line(self, points: &[(f64, f64)], zone: &Zone, value: &dyn Fn(f64) -> String) -> String {
        let listed: Vec<String> = self
            .means(points, zone)
            .into_iter()
            .map(|(i, m)| format!("{} {}", self.label(i), value(m)))
            .collect();
        format!("mean by {}: {}", self.name(), listed.join(", "))
    }
}
