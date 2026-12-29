//! What a chart of several lines leads with: a short stretch far off a line's
//! own level, a line that turned for the worse, and lines of unlike columns,
//! which are told one by one and never ranked.

use crate::chart::hist::percentile;
use crate::chart::HEADLINE;
use crate::summary::Fmt;

/// Fewer points than this have no usual level.
const LEVEL: usize = 20;
/// A stretch off its level holds at most this share of the points,
const SHORT: f64 = 0.15;
/// lies this many spreads off it, and at twice it or at half,
const FAR: f64 = 8.0;
const TIMES: f64 = 2.0;
/// Values beside a stretch that say what level it left.
const BESIDE: usize = 5;

type Points = [(f64, f64)];

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { f64::NAN } else { percentile(&v, 0.5) }
}

/// A run of points off a line's own level.
struct Run {
    line: usize,
    from: usize,
    to: usize,
    usual: f64,
    held: f64,
}

impl Run {
    /// How many times off its level, up or down.
    fn times(&self) -> f64 {
        (self.held / self.usual).max(self.usual / self.held)
    }
}

fn runs(line: usize, points: &Points) -> Vec<Run> {
    let n = points.len();
    if n < LEVEL || points.iter().any(|p| p.1 <= 0.0) {
        return Vec::new();
    }
    let usual = median(points.iter().map(|p| p.1).collect());
    let spread = 1.4826 * median(points.iter().map(|p| (p.1 - usual).abs()).collect());
    let off = |v: f64| (v - usual).abs() > FAR * spread && (v >= TIMES * usual || v * TIMES <= usual);
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !off(points[i].1) {
            i += 1;
            continue;
        }
        let from = i;
        while i < n && off(points[i].1) && (points[i].1 > usual) == (points[from].1 > usual) {
            i += 1;
        }
        let held = median(points[from..i].iter().map(|p| p.1).collect());
        // It left the level at once: a line that climbs there is no break.
        let beside = median(
            points[from.saturating_sub(BESIDE)..from].iter().chain(&points[i..(i + BESIDE).min(n)]).map(|p| p.1).collect(),
        );
        let sudden = (held / beside).max(beside / held) >= TIMES;
        if i - from >= 2 && (i - from) as f64 <= SHORT * n as f64 && sudden {
            out.push(Run { line, from, to: i - 1, usual, held });
        }
    }
    out
}

/// `api ran 6 times its usual 50.2 from Sep 3 to Sep 8`: the largest break of
/// any line from its own level.
pub fn broke(lines: &[Vec<(f64, f64)>], names: &[String], fmt: &Fmt) -> Option<String> {
    let all = lines.iter().enumerate().flat_map(|(i, p)| runs(i, p));
    let run = all.max_by(|a, b| a.times().total_cmp(&b.times()))?;
    let points = &lines[run.line];
    let (from, to) = ((fmt.x)(points[run.from].0), (fmt.x)(points[run.to].0));
    let times = run.times();
    let times = if times >= 9.5 { format!("{times:.0}") } else { format!("{times:.1}").replace(".0", "") };
    let usual = (fmt.value)(run.usual);
    let how = match run.held > run.usual {
        true => format!("ran {times} times its usual {usual}"),
        false => format!("fell to a {} of its usual {usual}", part(run.times())),
    };
    Some(format!("{} {how} from {from} to {to}", names[run.line]))
}

fn part(times: f64) -> String {
    match times.round() as u32 {
        0..=2 => "half".into(),
        3 => "third".into(),
        4 => "quarter".into(),
        n => format!("{n}th"),
    }
}

/// Fewer points than this show no turn, only noise.
const TURN: usize = 30;
/// The windows a line is smoothed by before its turn is looked for.
const WINDOWS: usize = 12;
/// The least rise since the low, against the low itself.
const ROSE: f64 = 0.05;

/// `val loss lowest at 0.61 at step 2,500, up to 0.676 since`: a line that
/// fell all the way to one low, and rose all the way since.
pub fn turned(lines: &[Vec<(f64, f64)>], names: &[String], fmt: &Fmt) -> Option<String> {
    let turn = |points: &Points| -> Option<(usize, f64)> {
        let n = points.len();
        if n < TURN || points.iter().any(|p| p.1 <= 0.0) {
            return None;
        }
        let means: Vec<f64> = (0..WINDOWS)
            .map(|w| {
                let part = &points[n * w / WINDOWS..n * (w + 1) / WINDOWS];
                part.iter().map(|p| p.1).sum::<f64>() / part.len() as f64
            })
            .collect();
        let low = means.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1))?.0;
        if !(2..=WINDOWS - 3).contains(&low) {
            return None;
        }
        let steps = |v: &[f64], down: bool| {
            v.windows(2).filter(|w| (w[1] < w[0]) == down).count() * 10 >= (v.len() - 1) * 8
        };
        let (fell, rose) = (means[0] - means[low], means[WINDOWS - 1] - means[low]);
        let real = rose >= ROSE * means[low] && fell >= 2.0 * rose;
        if !(real && steps(&means[..=low], true) && steps(&means[low..], false)) {
            return None;
        }
        let at = points.iter().enumerate().min_by(|a, b| a.1 .1.total_cmp(&b.1 .1))?.0;
        Some((at, rose / means[low]))
    };
    let found = lines.iter().enumerate().filter_map(|(i, p)| Some((i, turn(p)?)));
    let (i, (at, _)) = found.max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))?;
    let (x, v) = lines[i][at];
    let last = lines[i].last()?.1;
    Some(format!("{} was lowest, {}, {} {}, and has risen to {} since", names[i], (fmt.value)(v), fmt.before(&(fmt.x)(x)), (fmt.x)(x), (fmt.value)(last)))
}

/// `avg wait went from 40 to 57.3, cost usd from 40 to 64`: where each line
/// went, for columns nothing says share a unit; the one that moved most first,
/// and as many as a headline holds.
pub fn each(lines: &[Vec<(f64, f64)>], names: &[String], fmt: &Fmt) -> String {
    let mut told: Vec<(f64, String)> = lines
        .iter()
        .zip(names)
        .filter_map(|(points, name)| {
            let (first, last) = (points.first()?.1, points.last()?.1);
            let moved = (last - first).abs() / first.abs().max(last.abs()).max(f64::MIN_POSITIVE);
            Some((moved, format!("{name} went from {} to {}", (fmt.value)(first), (fmt.value)(last))))
        })
        .collect();
    told.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut said = String::new();
    for (_, one) in told {
        if said.is_empty() {
            said = one;
            continue;
        }
        let one = format!(", {}", one.replacen(" went from ", " from ", 1));
        if said.chars().count() + one.chars().count() <= HEADLINE {
            said += &one;
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(f: impl Fn(&Fmt) -> String) -> String {
        let value = |v: f64| crate::num::format_value(v);
        let x = |x: f64| format!("day {x}");
        f(&Fmt { value: &value, x: &x, year: false })
    }

    fn line(f: impl Fn(usize) -> f64) -> Vec<(f64, f64)> {
        (0..100).map(|i| (i as f64, f(i))).collect()
    }

    #[test]
    fn a_short_stretch_far_off_is_a_break_and_a_climb_is_none() {
        let wobble = |i: usize| 50.0 + (i * 7 % 5) as f64;
        let names = ["api".to_string(), "web".to_string()];
        let lines = [line(|i| if (40..46).contains(&i) { 300.0 } else { wobble(i) }), line(wobble)];
        let said = say(|f| broke(&lines, &names, f).unwrap());
        assert_eq!(said, "api ran 5.8 times its usual 52 from day 40 to day 45");
        let climbs = [line(|i| 1.1f64.powi(i as i32)), line(wobble)];
        assert!(say(|f| broke(&climbs, &names, f).unwrap_or_default()).is_empty());
    }

    #[test]
    fn a_line_that_rises_after_its_low_is_told() {
        let names = ["loss".to_string(), "val loss".to_string()];
        let down = |i: usize| 3.0 * 0.95f64.powi(i as i32) + 0.3;
        let lines = [line(down), line(|i| if i < 60 { down(i) + 0.3 } else { down(60) + 0.3 + (i - 60) as f64 * 0.004 })];
        let said = say(|f| turned(&lines, &names, f).unwrap());
        assert!(said.starts_with("val loss was lowest, "), "{said}");
        assert!(said.contains("at day 60"), "{said}");
        assert!(say(|f| turned(&lines[..1], &names, f).unwrap_or_default()).is_empty());
    }

    #[test]
    fn unlike_lines_are_told_one_by_one() {
        let names: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let lines = [line(|i| i as f64), line(|_| 2.0), line(|i| 1.0 + i as f64), line(|i| i as f64)];
        assert_eq!(
            say(|f| each(&lines, &names, f)),
            "a went from 0 to 99, d from 0 to 99, c from 1 to 100, b from 2 to 2"
        );
    }
}
