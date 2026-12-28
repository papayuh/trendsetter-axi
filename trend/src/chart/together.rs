//! Several series of single events that jump, drawn as one value per period
//! for all of them, and a change of level that two or more share told once.

use super::line::Axis;
use super::smooth;
use crate::time::{Zone, DAY_MS};

/// How far the mean of skewed values lies over their median.
const SKEWED: f64 = 1.25;
/// A change told: this part of the level before, or more.
const CHANGED: f64 = 0.1;
/// Below this part of it a series did not change.
const STILL: f64 = 0.05;
/// The most series a change is spelled out for.
const SPELLED: usize = 3;

/// The values of every series by one period.
pub(super) struct Periods {
    pub(super) period: &'static str,
    /// Medians, else means.
    pub(super) median: bool,
    pub(super) points: Vec<Vec<(f64, f64)>>,
    /// The mean x from one period to the next.
    step: f64,
    /// The x of the first value and the last that the periods hold.
    held: (f64, f64),
}

/// A change of level that two series or more made at one time.
pub(super) struct Change {
    pub(super) at: f64,
    /// The mean of each series before and from it on.
    pub(super) sides: Vec<Option<(f64, f64)>>,
    /// The series that changed, the largest change first.
    changed: Vec<usize>,
    /// Those that did not, and those that changed little.
    still: Vec<usize>,
    little: Vec<usize>,
}

fn mean(values: &[f64]) -> f64 {
    values.iter().map(|v| v / values.len() as f64).sum()
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.0
}

/// Whether the rows stand at uneven times: single events, not readings.
fn uneven(points: &[(f64, f64)]) -> bool {
    let mut steps: Vec<f64> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    if steps.is_empty() {
        return false;
    }
    steps.sort_by(f64::total_cmp);
    let usual = steps[steps.len() / 2];
    let off = steps.iter().filter(|&&s| (s - usual).abs() > usual * 0.01).count();
    off * 4 > steps.len()
}

/// The periods of `series`, where each is a long run of single events and one
/// of them jumps.
pub(super) fn plan(axis: &Axis, series: &[Vec<(f64, f64)>], noisy: &[bool]) -> Option<Periods> {
    let Axis::Time { zone, .. } = axis else {
        return None;
    };
    let many = series.len() > 1 && series.iter().all(|s| s.len() > smooth::MOST_PLAIN);
    if !many
        || !series.iter().all(|s| uneven(s))
        || !series.iter().zip(noisy).any(|(s, &n)| smooth::jumpy(axis, s, n))
    {
        return None;
    }
    let mut all: Vec<(f64, f64)> = series.iter().flatten().copied().collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (period, centres, kept) = smooth::longest(zone, &all, &["hour", "day", "week", "month", "quarter", "year"])?;
    let skewed = series.iter().any(|s| {
        let values: Vec<f64> = s.iter().map(|p| p.1).collect();
        let middle = median(&values);
        middle > 0.0 && mean(&values) > middle * SKEWED
    });
    let (from, to) = (all[kept.0].0, all[kept.1 - 1].0);
    let points = series
        .iter()
        .map(|s| {
            let inside: Vec<(f64, f64)> = s.iter().copied().filter(|p| p.0 >= from && p.0 <= to).collect();
            let mut found = Vec::new();
            let mut start = 0;
            for i in 1..=inside.len() {
                let k = |i: usize| smooth::key(period, zone, inside[i].0);
                if i == inside.len() || k(i) != k(start) {
                    let values: Vec<f64> = inside[start..i].iter().map(|p| p.1).collect();
                    // Every series stands at the middle of the period.
                    let own = smooth::key(period, zone, inside[start].0);
                    let at = centres.iter().find(|c| smooth::key(period, zone, c.0) == own);
                    if let Some(at) = at {
                        found.push((at.0, if skewed { median(&values) } else { mean(&values) }));
                    }
                    start = i;
                }
            }
            found
        })
        .collect();
    let step = (centres[centres.len() - 1].0 - centres[0].0) / (centres.len() - 1) as f64;
    Some(Periods { period, median: skewed, points, step, held: (from, to) })
}

impl Periods {
    /// The line of each series, broken where `change` is told: the periods of
    /// each side by themselves, straight from one to the next, the level of
    /// each side running to the date.
    pub(super) fn broken(&self, zone: &Zone, series: &[Vec<(f64, f64)>], change: &Change) -> Vec<Vec<(f64, f64)>> {
        let at = change.at;
        series
            .iter()
            .zip(&self.points)
            .enumerate()
            .map(|(i, (values, whole))| {
                if change.still.contains(&i) || change.sides[i].is_none() {
                    return whole.clone();
                }
                let inside: Vec<(f64, f64)> =
                    values.iter().copied().filter(|p| p.0 >= self.held.0 && p.0 <= self.held.1).collect();
                let cut = inside.partition_point(|p| p.0 < at);
                let side = |part: &[(f64, f64)]| -> Vec<(f64, f64)> {
                    let of = |p: &(f64, f64)| smooth::key(self.period, zone, p.0);
                    let runs: Vec<&[(f64, f64)]> = part.chunk_by(|a, b| of(a) == of(b)).collect();
                    let usual = part.len() / runs.len().max(1);
                    runs.iter()
                        // A sliver of a period beside the date tells no level.
                        .filter(|run| run.len() * 4 >= usual || runs.len() == 1)
                        .map(|run| {
                            let xs: Vec<f64> = run.iter().map(|p| p.0).collect();
                            let ys: Vec<f64> = run.iter().map(|p| p.1).collect();
                            (mean(&xs), if self.median { median(&ys) } else { mean(&ys) })
                        })
                        .collect()
                };
                let (before, after) = (side(&inside[..cut]), side(&inside[cut..]));
                let mut line = before.clone();
                line.extend(before.last().map(|p| (at, p.1)));
                line.extend(after.first().map(|p| (at, p.1)));
                line.extend(after);
                line
            })
            .collect()
    }
}

/// The change that two series or more made within one period of each other.
pub(super) fn change(axis: &Axis, series: &[Vec<(f64, f64)>], periods: &Periods, log: bool) -> Option<Change> {
    let Axis::Time { zone, .. } = axis else {
        return None;
    };
    let steps: Vec<(usize, f64)> = series
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s[smooth::step(axis, s, log)?].0)))
        .collect();
    let near = |t: f64| -> Vec<f64> {
        steps.iter().map(|s| s.1).filter(|&u| (u - t).abs() <= periods.step).collect()
    };
    let cluster = steps.iter().map(|s| near(s.1)).max_by_key(Vec::len)?;
    if cluster.len() < 2 {
        return None;
    }
    let mut middle = median(&cluster);
    // A change within hours of midnight is one of that day.
    let midnight = {
        let wall = zone.wall_ms(middle as i64);
        middle - wall.rem_euclid(DAY_MS) as f64 + if wall.rem_euclid(DAY_MS) > DAY_MS / 2 { DAY_MS as f64 } else { 0.0 }
    };
    if (midnight - middle).abs() <= DAY_MS as f64 / 6.0 {
        middle = midnight;
    }
    let sides: Vec<Option<(f64, f64)>> = series
        .iter()
        .map(|s| {
            let cut = s.partition_point(|p| p.0 < middle);
            let values: Vec<f64> = s.iter().map(|p| p.1).collect();
            (cut > 1 && cut + 1 < s.len()).then(|| (mean(&values[..cut]), mean(&values[cut..])))
        })
        .collect();
    let part = |i: usize| sides[i].map_or(0.0, |(b, a)| (a - b).abs() / b.abs().max(f64::MIN_POSITIVE));
    let lasting = |i: usize| {
        let cut = series[i].partition_point(|p| p.0 < middle);
        let flat = smooth::level_values(axis, &series[i]);
        smooth::apart(&flat[..cut], &flat[cut..])
    };
    let (mut changed, mut still, mut little) = (Vec::new(), Vec::new(), Vec::new());
    for (i, side) in sides.iter().enumerate() {
        match side {
            Some(_) if part(i) >= CHANGED && lasting(i) => changed.push(i),
            Some(_) if part(i) < STILL => still.push(i),
            Some(_) => little.push(i),
            None => {}
        }
    }
    if changed.len() < 2 {
        return None;
    }
    let size = |i: usize| sides[i].map_or(0.0, |(b, a)| (a - b).abs());
    changed.sort_by(|&a, &b| size(b).total_cmp(&size(a)));
    Some(Change { at: middle, sides, changed, still, little })
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Change {
    /// `rose`, `dropped` or, where they went both ways, `changed`.
    fn verb(&self) -> (&'static str, Option<bool>) {
        let up = |i: &usize| self.sides[*i].is_some_and(|(b, a)| a > b);
        if self.changed.iter().all(up) {
            ("rose", Some(true))
        } else if !self.changed.iter().any(up) {
            ("dropped", Some(false))
        } else {
            ("changed", None)
        }
    }

    /// `3 of 4 rose`
    pub(super) fn head(&self) -> String {
        let total = self.changed.len() + self.still.len() + self.little.len();
        match total == self.changed.len() {
            true => format!("all {total} {}", self.verb().0),
            false => format!("{} of {total} {}", self.changed.len(), self.verb().0),
        }
    }

    /// The change in words. `value` writes a level, `unit` follows the first
    /// one, `day` names the time and `better` is what `--better` asked.
    pub(super) fn sentence(
        &self,
        names: &[String],
        value: &dyn Fn(f64) -> String,
        unit: &str,
        day: &str,
        better: Option<bool>,
    ) -> String {
        let about = |v: f64| {
            value(if v.abs() >= 20.0 { v.round() } else { (v * 10.0).round() / 10.0 })
        };
        let spelled: Vec<String> = self
            .changed
            .iter()
            .take(SPELLED)
            .enumerate()
            .filter_map(|(k, &i)| {
                let (b, a) = self.sides[i]?;
                let unit = if k == 0 { unit } else { "" };
                Some(format!("{} from about {} to about {}{unit}", names[i], about(b), about(a)))
            })
            .collect();
        let mut said = format!(
            "{} {} {day}: {}",
            self.head(),
            crate::summary::on_day(day),
            spelled.join(", ")
        );
        let size = |&&i: &&usize| self.sides[i].map_or(0.0, |(b, a)| (a - b).abs());
        let most = self.changed.iter().max_by(|a, b| size(a).total_cmp(&size(b)));
        if let Some((i, (b, a))) = most.and_then(|&i| Some((i, self.sides[i]?))) {
            // Too long to name them all: the one that moved furthest.
            if said.chars().count() + ": better".len() > super::HEADLINE {
                said = format!(
                    "{} {} {day}, {} most, from about {} to about {}{unit}",
                    self.head(),
                    crate::summary::on_day(day),
                    names[i],
                    about(b),
                    about(a)
                );
            }
        }
        if self.changed.len() > SPELLED && !said.contains(" most, from about ") {
            said += &format!(" and {} more", self.changed.len() - SPELLED);
        }
        if let (Some(higher), Some(up)) = (better, self.verb().1) {
            said += if higher == up { ": better" } else { ": worse" };
        }
        let named = |places: &[usize]| places.iter().map(|&i| names[i].as_str()).collect::<Vec<_>>();
        if !self.still.is_empty() {
            said += &format!("; {} did not change", list(&named(&self.still)));
        }
        if !self.little.is_empty() {
            said += &format!("; {} changed little or not for certain", list(&named(&self.little)));
        }
        said
    }
}
