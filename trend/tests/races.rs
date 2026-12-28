//! `--gap`: distances behind the leader, checked against the data.

mod readback;

use readback::Rng;
use trend::chart::line::{render, render_gap, LineSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};

fn race(csv: &str, options: &Options) -> Result<Frame, String> {
    let table = parse_str(csv, "race.csv").expect("parses");
    let ys = (1..table.columns.len()).collect();
    let spec = LineSpec { x: 0, ys, by: None, auto_ys: false };
    render_gap(&table, &spec, options).map_err(|e| e.to_string())
}

/// The fewest changes of hands a race can be told with: the lead is with
/// those who have been level in front since it was last taken, and it changes
/// hands when none of them is in front any more.
#[derive(Default)]
struct Lead {
    /// The last one alone in front.
    held: Option<usize>,
    changes: usize,
    tied: usize,
}

impl Lead {
    fn step(&mut self, front: Vec<usize>) {
        let [only] = front[..] else {
            self.tied += 1;
            return;
        };
        self.changes += usize::from(self.held.is_some_and(|held| held != only));
        self.held = Some(only);
    }

    fn words(&self) -> String {
        match (self.held, self.changes, self.tied) {
            (None, ..) => "the lead was always shared".to_string(),
            (_, 0, 0) => "led throughout".to_string(),
            (_, 0, _) => "ever led alone".to_string(),
            (_, 1, _) => "changed hands once".to_string(),
            (_, n, _) => format!("changed hands {n} times"),
        }
    }
}

fn text(frame: &Frame) -> String {
    frame.to_plain().split_whitespace().collect::<Vec<_>>().join(" ")
}

const FIGHT: &str = "round,ann,bob,cy,dan\n1,25,18,15,1\n2,40,43,20,2\n3,60,61,35,3\n\
                     4,85,80,60,4\n5,100,95,90,5\n";

#[test]
fn a_race_says_who_won_and_how_the_lead_went() {
    let frame = race(FIGHT, &Options { width: 100, ..Options::default() }).unwrap();
    let said = text(&frame);
    assert!(said.contains("ann ends first at 100, 5 ahead of bob"), "{said}");
    assert!(said.contains("behind the leader"), "{said}");
    // The leader has its total, the others their distance to it.
    for label in ["ann 100", "bob -5", "cy -10"] {
        assert!(said.contains(label), "{label}: {said}");
    }
    // One far behind is named and left out, until it is asked for.
    assert!(said.contains("not shown, 95 or more behind: dan"), "{said}");
    let all = race(FIGHT, &Options { width: 100, top: Some(4), ..Options::default() }).unwrap();
    assert!(text(&all).contains("dan -95"), "{}", all.to_plain());
    assert_eq!(all.meta.plots[0].series.len(), 4);
}

#[test]
fn ties_and_missing_values() {
    // A tie leaves the lead where it was.
    let level = race("x,a,b\n1,5,4\n2,6,6\n3,7,7\n", &Options::default()).unwrap();
    let said = text(&level);
    assert!(said.contains("a and b end level at 7"), "{said}");
    // An x with a value of one series only has no distance to show.
    let holes = race("x,a,b\n1,5,4\n2,90,\n3,7,8\n", &Options::default()).unwrap();
    let said = text(&holes);
    assert!(said.contains("b ends first at 8, 1 ahead of a"), "{said}");
    assert!(race("x,a\n1,5\n2,6\n", &Options::default()).is_err());
    assert!(race("x,a,b\n1,5,\n2,,6\n", &Options::default()).is_err());
}

#[test]
fn stats_stay_those_of_the_data() {
    let options = Options { stats: true, ..Options::default() };
    let frame = race(FIGHT, &options).unwrap();
    assert!(frame.meta.stats[0].starts_with("ann: n=5 first=25"), "{:?}", frame.meta.stats);
    assert!(frame.meta.stats.iter().any(|s| s.starts_with("dan: n=5")), "{:?}", frame.meta.stats);
}

#[test]
fn random_races_against_a_plain_count() {
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let (runners, laps) = (rng.between(2, 7), rng.between(2, 40));
        let mut total = vec![0usize; runners];
        let mut csv = format!("x{}\n", (0..runners).map(|i| format!(",r{i}")).collect::<String>());
        let mut lead = Lead::default();
        for lap in 0..laps {
            for t in &mut total {
                *t += rng.below(if seed % 3 == 0 { 3 } else { 26 });
            }
            let row: String = total.iter().map(|t| format!(",{t}")).collect();
            csv.push_str(&format!("{lap}{row}\n"));
            let high = *total.iter().max().unwrap();
            lead.step((0..runners).filter(|&i| total[i] == high).collect());
        }
        let lead = lead.words();
        let surface = if seed % 2 == 0 { Surface::Plain } else { Surface::Colour };
        let options = Options { width: 120, surface, top: Some(runners), ..Options::default() };
        let frame = race(&csv, &options).unwrap();
        let said = text(&frame);
        let mut sorted = total.clone();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        let end = match sorted[0] - sorted[1] {
            0 => format!("end level at {}", sorted[0]),
            gap => format!("ends first at {}, {gap} ahead of", sorted[0]),
        };
        assert!(said.replace(',', "").contains(&end.replace(',', "")), "{end}: {said}");
        assert!(!said.contains("the lead ") || said.contains(&lead), "{lead}: {said}\n{csv}");
        // Nobody is ahead of the leader.
        assert_eq!(frame.meta.plots[0].y_scale.hi, 0.0, "{said}");
    }
}

/// The chart of two series, with its `--stats`.
fn plain_render(csv: &str, options: &Options) -> Frame {
    let table = parse_str(csv, "race.csv").expect("parses");
    let spec = LineSpec { x: 0, ys: vec![1, 2], by: None, auto_ys: false };
    let options = Options { stats: true, ..options.clone() };
    render(&table, &spec, &options).unwrap()
}

/// `x,a,b` over 20 rounds: `a` climbs by 20 a round, or wanders about 200, and
/// `b` is `f` away.
fn pair(climbs: bool, f: &dyn Fn(i32) -> i32) -> String {
    let base = |i: i32| if climbs { i * 20 + 200 } else { 200 + (i % 3) * 30 };
    let rows: String = (0..20).map(|i| format!("{i},{},{}\n", base(i), base(i) + f(i))).collect();
    format!("x,a,b\n{rows}")
}

fn swaps(i: i32) -> i32 {
    if i / 5 % 2 == 0 {
        4
    } else {
        -4
    }
}

fn drawn_as_gaps(frame: &Frame) -> bool {
    frame.to_plain().lines().nth(1).unwrap().ends_with("· behind the leader")
}

fn hinted(frame: &Frame, lead: &str) -> bool {
    frame.meta.stats.iter().any(|s| s.starts_with(lead))
}

#[test]
fn a_close_race_of_running_totals_is_drawn_as_gaps() {
    let csv = pair(true, &swaps);
    let frame = plain_render(&csv, &Options::default());
    assert!(drawn_as_gaps(&frame), "{}", frame.to_plain());
    assert!(hinted(&frame, "hint: --no-gap draws the plain lines"), "{:?}", frame.meta.stats);
    assert!(!frame.to_plain().contains("--"), "{}", frame.to_plain());
    // The numbers are the totals: `a` from 200 to 580, `b` from 204 to 576.
    assert!(frame.meta.stats[0].starts_with("a: n=20 first=200 (0) min=200 (0) max=580 (19)"));
    assert!(frame.meta.stats.iter().any(|s| s.starts_with("b: n=20 first=204 (0)") && s.contains(" last=576 (19)")));

    // Asked for: the same chart, with nothing to undo.
    let table = parse_str(&csv, "race.csv").unwrap();
    let spec = LineSpec { x: 0, ys: vec![1, 2], by: None, auto_ys: false };
    let asked = render_gap(&table, &spec, &Options { stats: true, ..Options::default() }).unwrap();
    assert_eq!(asked.to_plain(), frame.to_plain());
    assert!(!hinted(&asked, "hint: --no-gap"));

    let kept = plain_render(&csv, &Options { no_gap: true, ..Options::default() });
    assert!(!drawn_as_gaps(&kept), "{}", kept.to_plain());
    assert!(hinted(&kept, "hint: --gap draws the distances behind the leader"));
    // A mark names a place on the plain lines.
    let marks = vec!["max".to_string()];
    let marked = plain_render(&csv, &Options { annotations: marks, ..Options::default() });
    assert!(!drawn_as_gaps(&marked), "{}", marked.to_plain());
}

#[test]
fn other_close_pairs_stay_as_lines() {
    // Not running totals: only offered.
    let wander = plain_render(&pair(false, &swaps), &Options { raw: true, ..Options::default() });
    assert!(!drawn_as_gaps(&wander), "{}", wander.to_plain());
    assert!(hinted(&wander, "hint: --gap"), "{:?}", wander.meta.stats);
    // Running totals where one leads all along, or that are far apart.
    let far = |i: i32| if i / 5 % 2 == 0 { 150 } else { -150 };
    for csv in [pair(true, &|_| 4), pair(true, &far)] {
        let frame = plain_render(&csv, &Options::default());
        assert!(!drawn_as_gaps(&frame), "{}", frame.to_plain());
        assert!(!hinted(&frame, "hint: --gap"));
    }
}

/// A table of `x,team,total` drawn as the distances behind the leader.
fn race_by(csv: &str, options: &Options) -> Result<Frame, String> {
    let table = parse_str(csv, "race.csv").expect("parses");
    let spec = LineSpec { x: 0, ys: vec![2], by: Some(1), auto_ys: false };
    render_gap(&table, &spec, options).map_err(|e| e.to_string())
}

#[test]
fn a_leader_with_a_day_off_still_leads() {
    // `a` has twice the wins of the others and no row on every fourth day,
    // the last day among them.
    let mut csv = String::from("day,team,wins\n");
    for day in 1..=40 {
        if day % 4 != 0 {
            csv.push_str(&format!("{day},a,{}\n", 2 * day + 5));
        }
        csv.push_str(&format!("{day},b,{}\n{day},c,{day}\n", day + 2));
    }
    let frame = race_by(&csv, &Options { width: 100, ..Options::default() }).unwrap();
    let said = text(&frame);
    assert!(said.contains("a ends first at 83, 41 ahead of b"), "{said}");
    assert!(said.contains("where a line has no row, its last total stands"), "{said}");
    for label in ["a 83", "b -41", "c -43"] {
        assert!(said.contains(label), "{label}: {said}");
    }
    // Every row there is: nothing is carried and nothing is said of it.
    let whole = race(FIGHT, &Options { width: 100, ..Options::default() }).unwrap();
    assert!(!text(&whole).contains("its last total stands"), "{}", text(&whole));
}

#[test]
fn random_races_with_days_off_against_a_plain_count() {
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let (runners, laps) = (rng.between(2, 6), rng.between(4, 60));
        let off = [0.0, 0.1, 0.3, 0.6][rng.below(4)];
        let mut total = vec![0usize; runners];
        // What each one stands at: nothing before its first row.
        let mut stands: Vec<Option<usize>> = vec![None; runners];
        let mut rows = vec![0usize; runners];
        let mut csv = String::from("lap,runner,total\n");
        let (mut lead, mut xs) = (Lead::default(), 0);
        let mut carried = false;
        for lap in 0..laps {
            let mut any = false;
            for i in 0..runners {
                // The last lap of all has a row of the first two, so that each
                // has two rows or more and a place at the end.
                let must = lap + 2 >= laps && i < 2;
                if !must && rng.chance(off) {
                    carried |= stands[i].is_some();
                    continue;
                }
                total[i] += rng.below(4);
                stands[i] = Some(total[i]);
                rows[i] += 1;
                any = true;
                csv.push_str(&format!("{lap},r{i},{}\n", total[i]));
            }
            if !any || stands.iter().flatten().count() < 2 {
                continue;
            }
            xs += 1;
            let high = stands.iter().flatten().copied().max().unwrap();
            lead.step((0..runners).filter(|&i| stands[i] == Some(high)).collect());
        }
        let lead = lead.words();
        if rows.iter().any(|&n| n < 2) || xs == 0 {
            continue;
        }
        let surface = if seed % 2 == 0 { Surface::Plain } else { Surface::Colour };
        let options = Options { width: 120, surface, top: Some(runners), ..Options::default() };
        let frame = race_by(&csv, &options).unwrap();
        let said = text(&frame);
        let mut ends: Vec<(usize, usize)> =
            stands.iter().enumerate().map(|(i, t)| (t.unwrap(), i)).collect();
        ends.sort_by_key(|a| std::cmp::Reverse(a.0));
        let end = match ends[0].0 - ends[1].0 {
            0 => format!("end level at {}", ends[0].0),
            gap => format!("r{} ends first at {}, {gap} ahead of", ends[0].1, ends[0].0),
        };
        assert!(said.contains(&end), "seed {seed} {end}: {said}\n{csv}");
        assert!(!said.contains("the lead ") || said.contains(&lead), "seed {seed} {lead}: {said}\n{csv}");
        assert_eq!(said.contains("its last total stands"), carried, "seed {seed}: {said}\n{csv}");
        // Each one ends at its distance behind the first, off on the last lap or not.
        for &(total, i) in &ends[1..] {
            if total < ends[0].0 {
                let label = format!("r{i} -{}", ends[0].0 - total);
                assert!(said.contains(&label), "seed {seed} {label}: {said}\n{csv}");
            }
        }
        assert_eq!(frame.meta.plots[0].y_scale.hi, 0.0, "{said}");
    }
}

#[test]
fn a_line_that_is_no_total_is_not_guessed_at() {
    // `a` leads by far and has no row at 3 and 6. Nothing says where it was
    // there, so those xs are left out and `b` never leads.
    let mut csv = String::from("x,name,v\n");
    for x in 1..=9 {
        let wave = [0, 3, 1][x % 3];
        if x != 3 && x != 6 {
            csv.push_str(&format!("{x},a,{}\n", 50 + wave));
        }
        csv.push_str(&format!("{x},b,{}\n{x},c,{}\n", 20 + wave, 10 - wave));
    }
    let frame = race_by(&csv, &Options { width: 100, top: Some(3), ..Options::default() }).unwrap();
    let said = text(&frame);
    assert!(said.contains("a ends first at 50, 30 ahead of b"), "{said}");
    assert!(said.contains("2 of 9 x values left out: a line has no value there"), "{said}");
    assert!(!said.contains("its last total stands"), "{said}");
}
