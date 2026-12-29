//! Which end, and which line, a question is about. `--better` says which way
//! is good, not what was asked: "did it get slower?" is about the line that
//! got worse. The title holds the words of the question or its answer; where
//! they do not say, the line that moved most is the one to look at.

use super::{Better, End};

/// Words for one end of a ranking: the good one, the bad one, or by size.
const GOOD_END: [&str; 5] = ["best", "fastest", "quickest", "safest", "healthiest"];
const BAD_END: [&str; 4] = ["worst", "slowest", "weakest", "riskiest"];
const HIGH_END: [&str; 9] =
    ["highest", "longest", "largest", "biggest", "dearest", "costliest", "busiest", "hottest", "warmest"];
const LOW_END: [&str; 7] = ["lowest", "shortest", "smallest", "cheapest", "fewest", "coldest", "quietest"];

/// Words for a change: for the worse, for the better, up or down.
const WORSE: [&str; 11] = [
    "worse", "worsen", "worsened", "worsening", "slower", "slowed", "regressed", "regression", "degraded",
    "degrading", "deteriorated",
];
const IMPROVED: [&str; 7] = ["better", "improve", "improved", "improving", "faster", "quicker", "recovered"];
const UP: [&str; 18] = [
    "rise", "rises", "rose", "rising", "risen", "grow", "grows", "grew", "growing", "growth", "climb", "climbs",
    "climbed", "climbing", "increase", "increased", "increasing", "up",
];
const DOWN: [&str; 18] = [
    "fall", "falls", "fell", "falling", "fallen", "drop", "drops", "dropped", "dropping", "decline", "declined",
    "declining", "decrease", "decreased", "shrank", "shrinking", "sank", "down",
];
/// A title with one of these may say the opposite of the words after it.
const TURNED: [&str; 8] = ["not", "no", "never", "nor", "isn't", "didn't", "doesn't", "without"];

fn words(title: &str) -> Vec<String> {
    title
        .to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The one of two readings that the words of `title` give; none where they give
/// both, or turn one round.
fn one_of(title: Option<&str>, yes: &[&[&str]], no: &[&[&str]]) -> Option<bool> {
    let words = words(title?);
    let any = |lists: &[&[&str]]| words.iter().any(|w| lists.iter().any(|l| l.contains(&w.as_str())));
    match (any(yes), any(no), any(&[&TURNED])) {
        (true, false, false) => Some(true),
        (false, true, false) => Some(false),
        _ => None,
    }
}

/// The end a ranking is asked for by its title: `Which clinic is slowest?` is
/// about the highest wait, though lower is better.
pub(super) fn end(title: Option<&str>, better: Better) -> Option<End> {
    let high_is_good = better == Better::Higher;
    let (high, low): (&[&str], &[&str]) = match high_is_good {
        true => (&GOOD_END, &BAD_END),
        false => (&BAD_END, &GOOD_END),
    };
    one_of(title, &[&HIGH_END, high], &[&LOW_END, low]).map(|high| if high { End::Highest } else { End::Lowest })
}

/// Whether a title speaks of a rise or of a fall.
pub(super) fn way(title: Option<&str>, better: Option<Better>) -> Option<bool> {
    match better {
        Some(Better::Higher) => one_of(title, &[&UP, &IMPROVED], &[&DOWN, &WORSE]),
        Some(Better::Lower) => one_of(title, &[&UP, &WORSE], &[&DOWN, &IMPROVED]),
        None => one_of(title, &[&UP], &[&DOWN]),
    }
}

/// The one of `names` that the title speaks of, as whole words.
pub(super) fn named(title: Option<&str>, names: &[&str]) -> Option<usize> {
    let title = words(title?);
    let found = |name: &str| {
        let name = words(name);
        !name.is_empty() && title.windows(name.len()).any(|w| w == name)
    };
    let mut held = (0..names.len()).filter(|&i| found(names[i]));
    held.next().filter(|_| held.next().is_none())
}

/// How far a series came, from where it began to where it ended. Values that
/// jump are read by the means of their first and last quarter.
pub(super) fn moved(values: &[f64], noisy: bool, log: bool) -> f64 {
    let (n, k) = (values.len(), if noisy { (values.len() / 4).max(1) } else { 1 });
    if n < 2 {
        return 0.0;
    }
    let mean = |part: &[f64]| part.iter().map(|v| v / part.len() as f64).sum::<f64>();
    let (from, to) = (mean(&values[..k]), mean(&values[n - k..]));
    match log && from > 0.0 && to > 0.0 {
        true => (to / from).ln(),
        false => to - from,
    }
}

/// The place of the change the question is about: the largest one the way the
/// title says, else the largest of all.
pub(super) fn mover(title: Option<&str>, better: Option<Better>, moved: &[f64]) -> Option<usize> {
    let most = |up: Option<bool>| {
        let all = moved.iter().enumerate().filter(|m| up.is_none_or(|up| *m.1 != 0.0 && (*m.1 > 0.0) == up));
        // The first of equals.
        all.rev().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|m| m.0)
    };
    way(title, better).and_then(|up| most(Some(up))).or_else(|| most(None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_says_which_end_is_asked() {
        for (title, better, want) in [
            ("Which clinic is slowest?", Better::Lower, Some(End::Highest)),
            ("Hull patients wait longest", Better::Lower, Some(End::Highest)),
            ("C works best", Better::Lower, Some(End::Lowest)),
            ("Which subject am I weakest on", Better::Higher, Some(End::Lowest)),
            // Nothing said, both said, or turned round.
            ("Waits by clinic", Better::Lower, None),
            ("Hull is slowest, York fastest", Better::Lower, None),
            ("Hull is not the slowest", Better::Lower, None),
        ] {
            assert_eq!(end(Some(title), better), want, "{title}");
        }
        assert_eq!(end(None, Better::Lower), None);
    }

    #[test]
    fn the_line_that_moved_as_the_title_says_is_the_one() {
        let moved = [2.0, -9.0, 5.0];
        assert_eq!(mover(None, Some(Better::Lower), &moved), Some(1));
        assert_eq!(mover(Some("Did it get slower?"), Some(Better::Lower), &moved), Some(2));
        assert_eq!(mover(Some("Did it get faster?"), Some(Better::Lower), &moved), Some(1));
        assert_eq!(mover(Some("What is rising?"), Some(Better::Higher), &moved), Some(2));
        // None went that way: the one that moved most.
        assert_eq!(mover(Some("What fell?"), None, &[1.0, 3.0]), Some(1));
    }

    #[test]
    fn one_name_in_the_title_is_the_subject() {
        let names = ["stable", "canary-2", "main"];
        assert_eq!(named(Some("Canary-2 got slower"), &names), Some(1));
        assert_eq!(named(Some("canary-2 against stable"), &names), None);
        assert_eq!(named(Some("The maintenance bill"), &names), None);
    }
}
