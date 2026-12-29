//! The choices of a line chart for what was asked: a line through every value,
//! an axis that fits, and a sentence that answers.

use std::process::Command;

/// The chart of `csv`, plain text.
fn line(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/lines-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "never"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The chart with its lines joined, to read a sentence that wraps.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn csv(header: &str, rows: usize, row: &dyn Fn(usize) -> String) -> String {
    let body: String = (0..rows).map(|i| format!("{i},{}\n", row(i))).collect();
    format!("{header}\n{body}")
}

/// Straight runs between the corners, `(x, value)`.
fn legs(corners: &[(usize, f64)]) -> impl Fn(usize) -> String + '_ {
    move |i| {
        let k = corners.iter().position(|c| c.0 >= i).unwrap().max(1);
        let (a, b) = (corners[k - 1], corners[k]);
        format!("{}", (a.1 + (b.1 - a.1) * (i - a.0) as f64 / (b.0 - a.0) as f64).round())
    }
}

#[test]
fn a_calm_series_of_many_values_is_on_its_line() {
    let data = csv("x,v", 600, &legs(&[(0, 100.0), (300, 500.0), (599, 200.0)]));
    for width in ["40", "76", "200"] {
        let out = line("calm", &data, &["-w", width]);
        assert!(flat(&out).contains("600 points"), "{out}");
        assert!(flat(&out).contains("every one on the line"), "{out}");
        assert!(!out.contains("column means") && !out.contains("mean of its"), "{out}");
    }
}

#[test]
fn several_turns_are_told_as_a_path_and_marked() {
    let data = csv("x,v", 101, &legs(&[(0, 100.0), (20, 20.0), (60, 180.0), (80, 90.0), (100, 140.0)]));
    let out = line("path", &data, &["--auto", "-w", "116"]);
    let said = flat(&out);
    assert!(said.contains("fell from 100 at 0 to 20 at 20, rose to 180 at 60 and ended at 140"), "{out}");
    for label in ["20", "180", "90"] {
        assert!(out.lines().any(|l| l.split_whitespace().any(|w| w == label)), "{label}\n{out}");
    }
}

#[test]
fn small_swings_and_one_rise_are_no_path() {
    // Swings of a tenth of the range on a long rise.
    let wiggle = csv("x,v", 100, &|i| format!("{}", i * 2 + if i % 20 < 10 { 0 } else { 8 }));
    let out = line("wiggle", &wiggle, &["-w", "116"]);
    assert!(!flat(&out).contains(" and ended at"), "{out}");
    let rise = csv("x,v", 100, &|i| format!("{}", 10 + i));
    let out = line("rise", &rise, &["-w", "80"]);
    assert!(flat(&out).contains("v rose"), "{out}");
}

#[test]
fn past_two_turns_the_largest_are_named() {
    // Uneven legs, so that no cycle is found.
    let corners = [
        (0, 10.0), (13, 100.0), (50, 20.0), (61, 130.0), (104, 15.0), (112, 90.0), (140, 30.0),
        (180, 125.0), (196, 40.0), (230, 120.0),
    ];
    let value = legs(&corners);
    // A break in x, so that no cycle is looked for.
    let body: String =
        (0..231).map(|i| format!("{},{}\n", i + 7 * usize::from(i > 70), value(i))).collect();
    let data = format!("x,v\n{body}");
    let out = line("many", &data, &["--auto", "-w", "200"]);
    assert!(flat(&out).contains("fell to 15 at 111 and ended at 120"), "{out}");
}

#[test]
fn an_axis_starts_close_under_the_lowest_value() {
    let data = csv("year,level", 40, &|i| format!("{}", 575.96 + (i % 13) as f64 / 2.0));
    let out = line("floor", &data, &["-w", "76"]);
    assert!(!out.lines().any(|l| l.starts_with("574")), "{out}");
}

#[test]
fn a_log_axis_starts_at_the_tick_under_the_data() {
    let data = csv("x,v", 30, &|i| format!("{}", 7 + i * i / 3));
    let out = line("log", &data, &["-w", "76", "--log"]);
    let labels: Vec<&str> = out.lines().filter_map(|l| l.split_whitespace().next()).collect();
    assert!(labels.contains(&"5"), "{out}");
    assert!(!labels.contains(&"1") && !labels.contains(&"2"), "{out}");
}

#[test]
fn two_that_cross_are_told_by_their_relation() {
    let data = "week,opened,closed\n2026-09-07,68,66\n2026-09-14,69,64\n2026-09-21,58,68\n\
                2026-09-28,65,63\n2026-10-05,61,65\n2026-10-12,95,58\n";
    let out = line("tickets", data, &["-w", "116", "-y", "opened,closed"]);
    let want = "closed was 92% of opened over the 6 weeks: 384 against 416";
    assert!(flat(&out).contains(want), "{out}");
}

#[test]
fn two_far_apart_or_of_unlike_things_are_not() {
    // A price beside a wage: no whole numbers, no unit in common.
    let data = csv("x,price,wage", 12, &|i| format!("{}.5,{}.5", 10 + i, 21 - i));
    let out = line("unlike", &data, &["-w", "116", "-y", "price,wage"]);
    assert!(!flat(&out).contains("was above"), "{out}");
    let data = csv("x,a,b", 12, &|i| format!("{},{}", 10 + i, 900 + i));
    let out = line("far", &data, &["-w", "116", "-y", "a,b"]);
    assert!(!flat(&out).contains("was above"), "{out}");
}

#[test]
fn a_dip_on_the_way_is_not_added_to_the_ends() {
    let data = csv("x,a,b,c", 30, &|i| {
        let dip = if i < 15 { 100 - 2 * i } else { 72 + i - 14 };
        format!("{},{dip},{}", 200 + i, 300 + i)
    });
    let out = line("dip", &data, &["--auto", "-w", "116", "-y", "a,b,c", "--unit", "people"]);
    let said = flat(&out);
    assert!(said.contains("c ends highest at 329, b lowest at 87") && !said.contains("on the way"), "{out}");
}

#[test]
fn a_word_for_the_unit_follows_the_value_and_the_name_is_left_out() {
    let data = csv("x,open_tickets", 12, &|i| format!("{}", 50 + i));
    let out = line("unit", &data, &["--auto", "-w", "116", "--unit", "tickets"]);
    let said = flat(&out);
    assert!(said.contains("rose 22% from 50 to 61"), "{out}");
    assert!(!said.contains("open_tickets rose"), "{out}");
}

#[test]
fn an_index_tells_who_rose_most_in_real_values() {
    let data = csv("x,a,b,c", 21, &|i| {
        let dip = if i <= 10 { 200 - 8 * i } else { 120 + 6 * (i - 10) };
        format!("{},{},{dip}", 10 + 2 * i, 100 - i)
    });
    let out = line("index", &data, &["-w", "116", "-y", "a,b,c", "--index", "--unit", "$", "--stats"]);
    let said = flat(&out);
    assert!(said.contains("a rose most, 400% ($10 to $50)") && !said.contains("fell furthest"), "{out}");
    assert!(said.contains("a $50 +400%") && said.contains("b $80 -20%"), "{out}");
    assert!(said.contains("index c: first $200 at 0, last $180, change -10%"), "{out}");
    let out = line("index-rose", &data, &["-w", "116", "-y", "a,b", "--since", "10"]);
    assert!(flat(&out).contains("change since 10"), "{out}");
    assert!(flat(&out).contains("a rose most, 66.7% (30 to 50)"), "{out}");
}

#[test]
fn an_index_needs_several_series_that_start_above_zero() {
    let path = format!("{}/lines-zero.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, "x,a,b\n1,0,2\n2,1,3\n").unwrap();
    for (args, want) in [
        (&["-y", "a,b", "--index"][..], "a starts at 0"),
        (&["-y", "b", "--index"], "compares several series"),
        (&["-y", "a,b", "--lead", "top"], "highest or lowest"),
        (&["-y", "a,b", "--better", "up"], "higher or lower"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["line", &path]).args(args).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains(want), "{args:?}: {said}");
    }
}

#[test]
fn one_series_has_no_leader_to_pick_and_draws_as_it_would_without() {
    let data = csv("x,a", 12, &|i| format!("{}", 10 + i));
    let plain = line("one", &data, &["-w", "116"]);
    assert_eq!(line("one", &data, &["-w", "116", "--lead", "highest"]), plain);
}

#[test]
fn the_leader_asked_for_is_told_first() {
    let data = csv("x,a,b,c", 12, &|i| format!("{},{},{}", 10 + i, 50 - i, 100 + 2 * i));
    for (args, want) in [
        (["--lead", "lowest"], "a ends lowest at 21, c highest at 122"),
        (["--lead", "highest"], "c ends highest at 122, a lowest at 21"),
        (["--better", "lower"], "a rose from 10 to 21: worse"),
    ] {
        let args = [&["--auto", "-w", "116", "-y", "a,b,c"][..], &args[..]].concat();
        let out = line("lead", &data, &args);
        assert!(flat(&out).contains(want), "{args:?}\n{out}");
    }
}

#[test]
fn a_target_is_told_with_the_rate_and_when_it_is_reached() {
    // 2 a day from 300: the last is 418, and 500 is 41 days on.
    let body: String = (1..=30)
        .map(|d| format!("2026-09-{d:02},{}\n", 300 + 2 * (d - 1)))
        .chain((1..=30).map(|d| format!("2026-10-{d:02},{}\n", 360 + 2 * (d - 1))))
        .collect();
    let data = format!("day,used\n{body}");
    let out = line("target", &data, &["-w", "116", "--unit", "GB", "--target", "500"]);
    let want = "at 418 of 500 GB (84%), reached around Dec 10, 2026 at this rate";
    assert!(flat(&out).contains(want), "{out}");
    assert!(out.contains("500 GB") && !out.contains("target 500") && out.contains('╌'), "{out}");
    // Falling, or there already: no date.
    for target in ["400", "200"] {
        let out = line("past", &data, &["-w", "116", "--target", target]);
        assert!(!flat(&out).contains("at this rate"), "{out}");
    }
}

#[test]
fn better_is_said_only_of_a_change_that_exceeds_the_noise() {
    let noise = |i: usize| ((i * 7919 + 13) % 101) as f64 / 10.0;
    let flat_ = csv("week,score", 40, &|i| format!("{}", 40.0 + noise(i)));
    let out = line("nochange", &flat_, &["-w", "116", "--better", "higher"]);
    assert!(flat(&out).contains("no clear change: "), "{out}");
    assert!(!flat(&out).contains(": better") && !flat(&out).contains(": worse"), "{out}");
    let up = csv("week,score", 40, &|i| format!("{}", 40.0 + noise(i) + i as f64 / 2.0));
    for (way, verdict) in [("higher", ": better"), ("lower", ": worse")] {
        let out = line("change", &up, &["-w", "116", "--better", way]);
        assert!(flat(&out).contains(verdict) && flat(&out).contains("in the first 8 weeks"), "{out}");
    }
}

#[test]
fn a_named_mark_is_told_by_the_means_before_and_after() {
    let data = csv("x,latency", 20, &|i| format!("{}", if i < 10 { 400 } else { 300 }));
    let out = line("mark", &data, &["-w", "116", "--unit", "ms", "--mark", "10=new checkout"]);
    let want = "averaged 400 ms before 10 (new checkout) and 300 from then on: 25% less";
    assert!(flat(&out).contains(want), "{out}");
}

#[test]
fn a_weekly_cycle_says_the_day_it_peaks() {
    // Sep 7, 2026 is a Monday.
    let body: String = (0..49)
        .map(|i| {
            let (month, day) = if i < 24 { (9, 7 + i) } else { (10, i - 23) };
            format!("2026-{month:02}-{day:02},{}\n", [90, 70, 65, 60, 55, 30, 25][i % 7])
        })
        .collect();
    let out = line("cycle", &format!("day,signups\n{body}"), &["-w", "116", "--stats"]);
    assert!(flat(&out).contains("repeats about every 7 days, highest on Mondays"), "{out}");
    assert!(out.contains("mean by weekday: Sunday 25, Monday 90"), "{out}");
}

/// The month, its name and the day `i` days after Jun 1.
fn date(i: usize) -> (usize, &'static str, usize) {
    let mut left = i;
    for (month, name, days) in [(6, "Jun", 30), (7, "Jul", 31), (8, "Aug", 31), (9, "Sep", 30), (10, "Oct", 31)] {
        if left < days {
            return (month, name, left + 1);
        }
        left -= days;
    }
    unreachable!()
}

/// Daily signups from Mon, Jun 1, 2026: a weekly pattern, noise of spread
/// `SPREAD`, and from day `at` on a level lower by `drop`.
fn weekly_days(seed: u64, at: usize, drop: f64) -> String {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut normal = move || {
        let (a, b): (f64, f64) = (uniform().max(1e-12), uniform());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    };
    let mut body = String::from("date,signups\n");
    for i in 0..126 {
        let (month, _, day) = date(i);
        let week = [40.0, 45.0, 35.0, 30.0, 10.0, -40.0, -35.0][i % 7];
        let level = 200.0 - if i >= at { drop } else { 0.0 };
        body.push_str(&format!("2026-{month:02}-{day:02},{:.0}\n", level + week + SPREAD * normal()));
    }
    body
}

const SPREAD: f64 = 12.0;

#[test]
fn a_step_under_a_weekly_pattern_is_found_and_dated() {
    let (mut found, mut near) = (0, 0);
    for seed in 0..100 {
        let at = 50 + (seed as usize * 7) % 30;
        let out = line("step", &weekly_days(seed, at, 1.5 * SPREAD), &["--auto", "-w", "116"]);
        let said = flat(&out);
        if said.contains("signups dropped from about ") {
            found += 1;
            // The day stated is within three of the true one.
            let (_, month, day) = date(at);
            let want = [-3i64, -2, -1, 0, 1, 2, 3]
                .iter()
                .any(|d| said.contains(&format!(" on {month} {}, ", day as i64 + d)));
            near += usize::from(want);
        }
    }
    assert!(found >= 90, "found {found}");
    assert!(near * 10 >= found * 8, "near {near} of {found}");
}

#[test]
fn a_weekly_pattern_with_noise_is_no_step() {
    let claimed = (0..100)
        .filter(|&seed| {
            let out = line("nostep", &weekly_days(seed, 0, 0.0), &["-w", "116"]);
            flat(&out).contains(" from about ")
        })
        .count();
    assert!(claimed <= 2, "claimed {claimed}");
}

#[test]
fn a_jumpy_series_is_drawn_as_period_means_over_its_values() {
    let data = weekly_days(3, 60, 40.0);
    let out = line("means", &data, &["--auto", "-w", "76"]);
    assert!(flat(&out).contains("mean of each week · dots are the single days"), "{out}");
    assert!(out.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "{out}");
    let out = line("raw", &data, &["--auto", "-w", "76", "--raw"]);
    assert!(!flat(&out).contains("mean of each"), "{out}");
}

#[test]
fn a_mark_on_a_jumpy_series_compares_the_means_and_the_noise() {
    let out = line("launch", &weekly_days(5, 60, 30.0), &["-w", "116", "--mark", "2026-07-31=launch"]);
    let said = flat(&out);
    assert!(said.contains("before Jul 31 (launch) and ") && said.contains("% less"), "{out}");
    assert!(!said.contains("day-to-day noise"), "{out}");
    let out = line("noise", &weekly_days(5, 0, 0.0), &["-w", "116", "--mark", "2026-07-31=launch"]);
    assert!(flat(&out).contains("no clear change at Jul 31 (launch): averaged "), "{out}");
}

#[test]
fn a_few_notes_of_a_mostly_empty_column_are_marks() {
    let data: String = weekly_days(1, 60, 40.0)
        .lines()
        .enumerate()
        .map(|(i, l)| match i {
            0 => format!("{l},notes\n"),
            61 => format!("{l},new page\n"),
            _ => format!("{l},\n"),
        })
        .collect();
    let out = line("notes", &data, &["--auto", "-w", "116"]);
    assert!(out.contains("new page") && out.contains("marks: the notes column"), "{out}");
    let out = line("nonotes", &data, &["--auto", "-w", "116", "--mark", "none"]);
    assert!(!out.contains("new page"), "{out}");
}

/// 330 days of 2026 of a level with noise of spread `SPREAD`, a weekly
/// pattern where `weekly`, and a change of `drift` over the whole span.
fn drifting(seed: u64, drift: f64, weekly: bool) -> String {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x0BAD_5EED;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut body = String::from("date,signups\n");
    let months = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30];
    let days = months.iter().enumerate().flat_map(|(m, &n)| (1..=n).map(move |d| (m + 1, d)));
    for (i, (month, day)) in days.take(330).enumerate() {
        let (a, b): (f64, f64) = (uniform().max(1e-12), uniform());
        let noise = SPREAD * (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos();
        let week = [40.0, 45.0, 35.0, 30.0, 10.0, -40.0, -35.0][i % 7];
        let kept = if weekly { week } else { 0.0 };
        let value = 500.0 + kept + noise + drift * i as f64 / 329.0;
        body.push_str(&format!("2026-{month:02}-{day:02},{value:.1}\n"));
    }
    body
}

#[test]
fn a_drift_of_one_spread_is_told_and_named_in_time() {
    let told = (0..100)
        .filter(|&seed| {
            let out = line("drift", &drifting(seed, -SPREAD, false), &["-w", "116", "--better", "lower"]);
            let said = flat(&out);
            assert!(!said.contains(" rows"), "{out}");
            !said.contains("no clear change")
                && (said.contains("signups fell ") || said.contains("signups dropped "))
        })
        .count();
    assert!(told >= 95, "told {told}");
}

#[test]
fn noise_is_told_as_no_change() {
    for weekly in [false, true] {
        let claimed = (0..100)
            .filter(|&seed| {
                let out = line("no-change", &drifting(seed, 0.0, weekly), &["-w", "116"]);
                let said = flat(&out);
                [" rose ", " fell ", " dropped "].iter().any(|w| said.contains(w))
            })
            .count();
        assert!(claimed <= 5, "claimed {claimed}, weekly {weekly}");
    }
}

#[test]
fn a_fall_that_was_won_back_leads_with_its_depth() {
    let data = "year,jobs,industry\n2019,100,Arts\n2020,67,Arts\n2021,99,Arts\n\
                2019,100,Food\n2020,70,Food\n2021,119,Food\n\
                2019,100,Tech\n2020,104,Tech\n2021,131,Tech\n";
    let args = ["-x", "year", "-y", "jobs", "--by", "industry", "--index", "--since", "2019", "--lead", "lowest"];
    let out = line("depth", data, &[&args[..], &["-w", "100", "--stats"]].concat());
    let said = flat(&out);
    assert!(said.contains("Arts fell furthest: 33% by 2020 (100 to 67), ends 1% down"), "{out}");
    assert!(out.contains("lowest 67 at 2020"), "{out}");
}

/// Readings every five minutes, warm from row 100 to 130.
fn freezer() -> String {
    let body: String = (0..600)
        .map(|i| {
            let v = if (100..130).contains(&i) { -50.0 } else { -82.0 + (i % 3) as f64 / 10.0 };
            let (day, hour, minute) = (1 + i / 288, i % 288 / 12, i % 12 * 5);
            format!("2026-03-{day:02}T{hour:02}:{minute:02}:00,{v}\n")
        })
        .collect();
    format!("time,temp\n{body}")
}

#[test]
fn a_target_nothing_climbs_to_is_a_limit() {
    let data = freezer();
    let out = line("limit", &data, &["-w", "116", "--target=-80"]);
    let said = flat(&out);
    assert!(said.contains("above -80 for 2 h 30 min"), "{out}");
    let out = line("never", &data, &["-w", "116", "--target=-20"]);
    assert!(flat(&out).contains("never above -20"), "{out}");
}

#[test]
fn a_short_event_of_a_long_series_is_told_first_and_shown_again() {
    let out = line("event", &freezer(), &["-w", "116"]);
    assert!(out.contains("the event, ") && out.contains('└'), "{out}");
    // A calm series of the same length with no event has one plot.
    let calm = csv("x,v", 600, &|i| format!("{}", 20 + i % 3));
    assert!(!line("short-event", &calm, &["-w", "116"]).contains("the event, "));
}

#[test]
fn a_running_total_is_set_against_its_goal_and_the_year() {
    // 10 km every other day from Jan 1 to Apr 9, two rows on the first day.
    let mut data = String::from("date,Distance (km)\n2026-01-01,5\n2026-01-01,5\n");
    for day in (3..=99).step_by(2) {
        let (month, day) = match day {
            1..=31 => (1, day),
            32..=59 => (2, day - 31),
            60..=90 => (3, day - 59),
            _ => (4, day - 90),
        };
        data.push_str(&format!("2026-{month:02}-{day:02},10\n"));
    }
    let out = line("total", &data, &["-w", "116", "-x", "date", "--cumulative", "--target", "1200"]);
    let said = flat(&out);
    let want = "at 500 of 1,200 km on Apr 9: 700 km short with 266 days of the year left";
    assert!(said.contains(want), "{out}");
}

/// The cells of a `--format runs` drawing: each row's `(char, fg, bg)`.
fn cells(out: &str) -> Vec<Vec<(char, String, String)>> {
    let mut rows = Vec::new();
    let body = out.split_once("\"lines\":[[").unwrap().1;
    for line in body.split("],[") {
        let mut row = Vec::new();
        for run in line.split("{\"t\":\"").skip(1) {
            let (text, rest) = run.split_once('"').unwrap();
            let run = rest.split('}').next().unwrap();
            let colour = |key: &str| {
                run.split_once(key).map_or(String::new(), |(_, c)| c.chars().take(7).collect())
            };
            let (fg, bg) = (colour("\"fg\":\""), colour("\"bg\":\""));
            row.extend(text.chars().map(|c| (c, fg.clone(), bg.clone())));
        }
        rows.push(row);
    }
    rows
}

#[test]
fn the_rule_of_a_target_runs_across_the_coloured_plot() {
    for n in [20, 400] {
        let data = csv("day,used", n, &|i| format!("{}", 8.0 + i as f64 / n as f64 * 4.0));
        for theme in ["ember", "ink", "paper"] {
            let args = ["-w", "76", "--unit", "TB", "--target", "16", "--format", "runs", "--theme", theme];
            let path = format!("{}/lines-rule.csv", env!("CARGO_TARGET_TMPDIR"));
            std::fs::write(&path, &data).unwrap();
            let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["line", &path]).args(args).output().unwrap();
            let rows = cells(&String::from_utf8(out.stdout).unwrap());
            let dashes = |row: &[(char, String, String)]| row.iter().filter(|c| c.0 == '╌' && c.1 != c.2).count();
            let rule = rows.iter().find(|r| dashes(r) > 40).expect("a row of the rule");
            let text: String = rule.iter().map(|c| c.0).collect();
            assert!(text.contains("16 TB"), "{text}");
        }
    }
}

#[test]
fn means_jump_at_a_dated_step_and_never_ramp_across_it() {
    // A clean fall from 140 to 100 on day 60 under a weekly pattern.
    let data: String = weekly_days(1, 0, 0.0)
        .lines()
        .enumerate()
        .map(|(i, l)| match l.split_once(',') {
            Some((day, _)) if i > 0 => {
                let week = [20.0, 22.0, 18.0, 15.0, 5.0, -20.0, -18.0][(i - 1) % 7];
                format!("{day},{}\n", if i > 60 { 100.0 } else { 140.0 } + week)
            }
            _ => format!("{l}\n"),
        })
        .collect();
    for width in ["76", "116"] {
        let out = line("jump", &data, &["--auto", "-w", width]);
        assert!(out.contains("mean of each week"), "{out}");
        // Between the two levels the line stands in one column only.
        let mut columns = std::collections::BTreeSet::new();
        // The rows strictly between the two levels of the means.
        let lines: Vec<&str> = out.lines().collect();
        let stroke = |l: &str| l.chars().filter(|c| "╭╮╰╯─".contains(*c)).count() > 5;
        let levels: Vec<usize> = (0..lines.len()).filter(|&i| stroke(lines[i])).collect();
        let (first, last) = (levels[0], levels[levels.len() - 1]);
        assert!(last > first + 1, "{out}");
        for row in &lines[first + 1..last] {
            columns.extend(row.chars().enumerate().filter(|c| "╭╮╰╯│─".contains(c.1)).map(|c| c.0));
        }
        assert!(columns.len() <= 1, "{columns:?}\n{out}");
    }
}

#[test]
fn notes_come_from_a_column_of_notes_and_three_are_drawn() {
    let with = |name: &str, note: &str| -> String {
        weekly_days(1, 60, 40.0)
            .lines()
            .enumerate()
            .map(|(i, l)| match i {
                0 => format!("{l},{name}\n"),
                _ if i % 21 == 5 => format!("{l},{note} {}\n", i / 21),
                _ => format!("{l},\n"),
            })
            .collect()
    };
    let out = line("five", &with("Notes", "campaign"), &["--auto", "-w", "116"]);
    assert_eq!(out.matches("campaign ").count(), 3, "{out}");
    assert!(out.contains("3 more in the Notes column"), "{out}");
    // Flags, codes and one letter are no notes.
    for (name, note) in [("flag", "campaign"), ("status", "campaign"), ("notes", "p")] {
        let data = with(name, note).replace("p 0\n", "p\n").replace("p 1\n", "p\n").replace("p 2\n", "p\n")
            .replace("p 3\n", "p\n").replace("p 4\n", "p\n").replace("p 5\n", "p\n");
        let out = line("flags", &data, &["--auto", "-w", "116"]);
        assert!(!out.contains("column"), "{out}");
    }
}

#[test]
fn every_series_a_sentence_of_changes_names_has_a_colour_of_its_own() {
    let mut data = String::from("year,jobs,industry\n");
    for (name, values) in [("Tech", [100, 104, 131]), ("Arts", [100, 67, 99]), ("Food", [100, 70, 119]), ("Shops", [100, 98, 102])] {
        for (year, v) in (2019..).zip(values) {
            data.push_str(&format!("{year},{v},{name}\n"));
        }
    }
    let args = ["-x", "year", "-y", "jobs", "--by", "industry", "--index", "--lead", "lowest", "-w", "76", "--format", "runs"];
    let path = format!("{}/lines-named.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, data).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["line", &path]).args(args).output().unwrap();
    let rows = cells(&String::from_utf8(out.stdout).unwrap());
    let colour = |name: &str| {
        let label = |r: &Vec<(char, String, String)>| {
            let text: String = r.iter().map(|c| c.0).collect();
            // The label, at the right of the plot and not in the sentence.
            text.rfind(name).filter(|&at| at > 30).map(|at| r[text[..at].chars().count()].1.clone())
        };
        rows.iter().find_map(label).unwrap_or_else(|| panic!("{name}"))
    };
    assert_ne!(colour("Arts"), colour("Food"));
    assert_ne!(colour("Food"), colour("Tech"));
    // The unnamed, up to six series in all, are each a fainter hue of their own.
    assert_ne!(colour("Tech"), colour("Shops"));
}

#[test]
fn a_rate_is_said_once_and_a_total_has_no_period() {
    let out = line("rate", &weekly_days(1, 60, 60.0), &["--auto", "-w", "116", "--unit", "signups a day"]);
    let said = flat(&out);
    assert_eq!(said.matches("signups a day").count(), 1, "{out}");
    assert!(said.contains(" to about ") && !said.contains("a day a day"), "{out}");
    let mut data = String::from("week,Produced (kWh),Consumed (kWh)\n");
    let days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut month, mut day) = (0, 5);
    for i in 0..48 {
        data.push_str(&format!("2026-{:02}-{day:02},{},{}\n", month + 1, 60 + i * 37 % 41 * 3, 70 + i * 23 % 43 * 3));
        day += 7;
        if day > days[month] {
            day -= days[month];
            month += 1;
        }
    }
    let out = line("flows", &data, &["--auto", "-w", "116", "--unit", "kWh per week"]);
    let said = flat(&out);
    assert!(said.contains("ends at 118 against 117 (2-week means)"), "{out}");
    assert!(!said.contains("of Consumed (kWh)") && said.contains("Consumed is above Produced"), "{out}");
}

#[test]
fn two_flows_over_years_are_told_by_their_years() {
    let mut data = String::from("week,produced,consumed\n");
    let days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut year, mut month, mut day) = (2025, 0, 6);
    for i in 0..104 {
        let used = if i < 52 { 100 } else { 150 };
        data.push_str(&format!("{year}-{:02}-{day:02},{},{used}\n", month + 1, 110 + i % 3 - 1));
        day += 7;
        if day > days[month] {
            day -= days[month];
            month += 1;
            if month == 12 {
                (month, year) = (0, year + 1);
            }
        }
    }
    let bracketed = data.replacen("produced,consumed", "produced (kWh),consumed (kWh)", 1);
    assert!(flat(&line("bracketed", &bracketed, &["--auto", "-w", "116"])).contains("% of consumed in 2025"), "{bracketed}");
    let out = line("years", &data, &["--auto", "-w", "116", "--unit", "kWh"]);
    let said = flat(&out);
    assert!(said.contains("produced was 110% of consumed in 2025, 73% in 2026"), "{out}");
    assert!(out.contains("mean of each month") || out.contains("mean of each quarter"), "{out}");
}

#[test]
fn a_total_of_the_other_series_is_told_as_one_series() {
    let data = "year,total,loans,digital\n2017,110,100,10\n2018,112,100,12\n2019,115,101,14\n\
                2020,60,40,20\n2021,90,66,24\n2022,120,92,28\n";
    let out = line("sum", data, &["-w", "100", "-x", "year", "-y", "total,loans,digital"]);
    let said = flat(&out);
    assert!(said.contains("total fell 48% in 2020, from 115 to 60, and is back at 120 in 2022"), "{out}");
}

#[test]
fn a_level_crossed_time_and_again_is_no_limit() {
    let data = csv("x,v", 600, &|i| format!("{}", if i % 20 < 10 { 9 } else { 11 }));
    let out = line("keeps", &data, &["-w", "116", "--target", "10"]);
    let said = flat(&out);
    assert!(!said.contains("stretches") && !said.contains("above 10"), "{out}");
}

#[test]
fn a_years_goal_has_its_pace_drawn_and_the_months_listed() {
    let mut data = String::from("date,km\n");
    for month in 1..=6 {
        for day in [2, 16] {
            data.push_str(&format!("2026-{month:02}-{day:02},{}\n", if month < 4 { 60 } else { 20 }));
        }
    }
    let args = ["-w", "116", "-x", "date", "--cumulative", "--target", "1200", "--stats"];
    let out = line("pace", &data, &args);
    let said = flat(&out);
    assert!(said.contains("at 480 of 1,200 on Jun 16: 720 short with 198 days of the year left"), "{out}");
    assert!(out.contains("⠤⠤ even pace to 1,200 by Dec 31"), "{out}");
    assert!(said.contains("total km Jan 2026: 120") && said.contains("total km Apr 2026: 40"), "{out}");
}

/// A table of `days` rows of a running balance, each with a remark, where
/// every `twice`th day has a second row.
fn ledger(seed: u64, days: usize, twice: usize) -> String {
    let words = ["payroll", "interest", "gift", "sale", "bonus"];
    let mut data = String::from("date,what,balance\n");
    let (mut state, mut balance) = (seed, 100u64);
    for day in 0..days {
        for k in 0..1 + usize::from(day % twice == 0) {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            balance += 1 + (state >> 40) % 90;
            let word = words[((state >> 20) as usize + k) % words.len()];
            data.push_str(&format!("2026-{:02}-{:02},{word} {k},{balance}\n", 1 + day / 28, 1 + day % 28));
        }
    }
    data
}

#[test]
fn a_remark_beside_a_balance_is_no_series() {
    for seed in 1..12 {
        let data = ledger(seed, 30 + seed as usize, 5 + seed as usize);
        let out = line("ledger", &data, &["-w", "100", "-x", "date", "-y", "balance", "--target", "100000"]);
        assert!(!out.contains("one line per") && !out.contains("balance by what"), "{out}");
        assert!(flat(&out).contains("100,000") && !out.contains("several rows share"), "{out}");
    }
}

#[test]
fn a_long_table_is_still_a_line_per_group() {
    for seed in 1..8u64 {
        let mut data = String::from("date,host,load\n");
        for day in 0..20 + seed {
            for (k, host) in ["east", "west", "north"].iter().enumerate() {
                if k == 0 || day % 3 != 0 {
                    data.push_str(&format!("2026-01-{:02},{host},{}\n", 1 + day, 10 * (k as u64 + 1) + day));
                }
            }
        }
        let out = line("long", &data, &["--auto", "-w", "100", "-x", "date", "-y", "load"]);
        assert!(out.contains("east") && out.contains("north") && out.contains("by host"), "{out}");
    }
}

/// `days` values from Jan 1, 2026, that jump by `jump` about 100.
fn noisy_days(seed: u64, days: usize, jump: u64) -> String {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut data = String::from("date,v\n");
    let (mut year, mut month, mut day, mut state) = (2026, 0, 1, seed);
    for _ in 0..days {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        data.push_str(&format!("{year}-{:02}-{day:02},{}\n", month + 1, 100 - jump / 2 + (state >> 33) % (jump + 1)));
        day += 1;
        if day > lengths[month] {
            (month, day) = (month + 1, 1);
            if month == 12 {
                (month, year) = (0, year + 1);
            }
        }
    }
    data
}

#[test]
fn a_line_of_means_takes_the_longest_period_with_six_points() {
    for (seed, days, period) in [(1, 126, "week"), (2, 190, "month"), (3, 260, "month"), (4, 700, "quarter")] {
        let out = line("periods", &noisy_days(seed, days, 60), &["--auto", "-w", "116"]);
        assert!(out.contains(&format!("mean of each {period}")), "{days}: {out}");
    }
}

#[test]
fn a_part_period_is_no_point_and_days_outside_the_axis_are_counted() {
    let mut counted = 0;
    for seed in 1..8 {
        // Seven months and two days: the two days of August are no point. Two
        // days lie far from the rest.
        let data = noisy_days(seed, 214, 60);
        let far: Vec<String> = data
            .lines()
            .enumerate()
            .map(|(i, l)| match (i, l.split_once(',')) {
                (40 | 90, Some((day, _))) => format!("{day},400"),
                _ => l.to_string(),
            })
            .collect();
        let out = line("part", &(far.join("\n") + "\n"), &["--auto", "-w", "116", "--unit", "points"]);
        assert!(out.contains(" Jul\n"), "{out}");
        counted += usize::from(flat(&out).contains("single days lie above the axis (up to "));
        assert!(!flat(&out).contains(" points in the last"), "{out}");
    }
    assert!(counted > 0);
}

/// Requests at uneven times over 24 days on four routes; from the 13th day the
/// first three take `factor` times as long.
fn requests(seed: u64, factor: f64) -> String {
    let routes = [("search", 180.0), ("cart", 100.0), ("items", 70.0), ("health", 4.0)];
    let mut data = String::from("ts,route,ms\n");
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as f64 / (1u64 << 31) as f64
    };
    for day in 1..=24 {
        for k in 0..60 {
            let (route, base) = routes[k % 4];
            let slow = if day >= 13 && k % 4 < 3 { factor } else { 1.0 };
            let value = base * slow * (0.6 + 0.8 * next());
            let second = (next() * 55.0) as u32;
            data.push_str(&format!("2026-12-{day:02}T{:02}:{:02}:{second:02}Z,{route},{value:.1}\n", k / 3, k % 60));
        }
    }
    data
}

#[test]
fn a_change_that_series_of_single_events_share_is_told_once() {
    for seed in 1..6 {
        let data = requests(seed, 2.3);
        let args = ["--auto", "-w", "116", "-x", "ts", "-y", "ms", "--by", "route", "--better", "lower"];
        let out = line("events", &data, &args);
        let said = flat(&out);
        assert!(said.contains("3 of 4 rose on Dec 13, search most, from about "), "{out}");
        assert!(said.contains(": worse"), "{out}");
        assert!(said.contains(" of each day") && !said.contains("peak"), "{out}");
        assert!(!said.contains("log scale") && !said.contains("last values"), "{out}");
        let calm = line("steady", &requests(seed, 1.0), &args);
        assert!(!flat(&calm).contains(" rose on ") && calm.contains("of each day"), "{calm}");
    }
}

#[test]
fn a_goal_with_a_date_says_where_the_rate_lands() {
    let mut data = String::from("date,balance\n");
    for day in 1..=30 {
        data.push_str(&format!("2026-04-{day:02},{}\n", 100 + 10 * day));
    }
    let args = ["-w", "116", "--target", "2000", "--due", "2026-06-29"];
    let out = line("due", &data, &args);
    let said = flat(&out);
    assert!(said.contains("at 400 of 2,000 on Apr 30: 1,000 short by Jun 29, 2026 at "), "{out}");
    assert!(said.contains("70 a week"), "{out}");
    assert!(out.contains("⠤⠤ even pace to 2,000 by Jun 29, 2026"), "{out}");
    let out = line("due", &data, &["-w", "116", "--target", "500", "--due", "2026-06-29"]);
    assert!(flat(&out).contains("on track"), "{out}");
    assert!(flat(&out).contains("reached around May 10, 2026"), "{out}");
}

#[test]
fn a_change_since_a_date_is_measured_week_to_week_where_days_jump() {
    for seed in 1..6u64 {
        let mut data = String::from("date,value,group\n");
        let mut state = seed;
        for day in 1..=59 {
            for (name, base) in [("a", 1000.0), ("b", 500.0)] {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let value = base * (0.85 + 0.3 * (state >> 33) as f64 / (1u64 << 31) as f64);
                let (month, date) = if day <= 31 { (1, day) } else { (2, day - 31) };
                data.push_str(&format!("2026-{month:02}-{date:02},{value:.0},{name}\n"));
            }
        }
        let args = ["-w", "116", "-x", "date", "-y", "value", "--by", "group", "--index", "--since", "2026-01-23"];
        let out = line("since", &data, &args);
        assert!(flat(&out).contains("change from the week before Jan 23 to the last week"), "{out}");
    }
}

#[test]
fn two_flows_of_a_long_table_are_told_by_what_one_covered() {
    let mut data = String::from("date,flow,tickets\n");
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut month, mut day) = (0, 5);
    for i in 0..40 {
        let closed = if i < 20 { 120 } else { 80 };
        for (flow, n) in [("opened", 100), ("closed", closed)] {
            data.push_str(&format!("2026-{:02}-{day:02},{flow},{n}\n", month + 1));
        }
        day += 7;
        if day > lengths[month] {
            day -= lengths[month];
            month += 1;
        }
    }
    let out = line("flowlong", &data, &["-w", "116", "-x", "date", "-y", "tickets", "--by", "flow"]);
    let said = flat(&out);
    assert!(said.contains("closed was 100% of opened: 4,000 against 4,000"), "{out}");
}

#[test]
fn a_running_total_without_a_goal_says_what_it_came_to() {
    let mut data = String::from("date,amount\n");
    for day in 1..=30 {
        data.push_str(&format!("2026-11-{day:02},{}\n", if day == 27 { 400 } else { 100 }));
    }
    let out = line("sumup", &data, &["-w", "116", "-x", "date", "--cumulative"]);
    assert!(flat(&out).contains("3,300 in all by Nov 30"), "{out}");
}

/// A number below `n` for case `i`, unlike from case to case.
fn pick(i: u64, n: u64) -> u64 {
    let mut z = i.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) % n
}

fn runs(name: &str, csv: &str, args: &[&str]) -> Vec<Vec<(char, String, String)>> {
    let mut all = vec!["--format", "runs", "--color", "always"];
    all.extend(args);
    cells(&line(name, csv, &all[..]))
}

#[test]
fn the_rule_of_a_target_stands_where_the_axis_puts_it_and_spans_the_plot() {
    let mut checked = 0;
    for case in 0..60 {
        let n = [8, 40, 300, 2000][pick(case, 4) as usize];
        let level = 20 + pick(case * 3, 400);
        let spread = 2 + pick(case * 5, 60);
        // Within the values, at their edge or far outside them.
        let target = (level + pick(case * 7, 3 * spread)).saturating_sub(spread) + 1;
        let target = if case % 7 == 0 { target * 3 } else { target };
        let two = case % 5 == 4;
        let value = |i: usize| level + pick(case * 1000 + i as u64, spread);
        let data = if two {
            csv("x,a,b", n, &|i| format!("{},{}", value(i), value(i + n) + spread))
        } else {
            csv("x,v", n, &|i| value(i).to_string())
        };
        let width = [40, 76, 116, 200][pick(case * 11, 4) as usize].to_string();
        let height = [8, 16, 30][pick(case * 13, 3) as usize].to_string();
        let target_text = target.to_string();
        let mut args = vec!["--auto", "-w", &width, "--height", &height, "--target", &target_text];
        if case % 9 == 3 {
            args.extend(["--style", "stroke"]);
        }
        let rows = runs("target-at", &data, &args);
        let text: Vec<Vec<char>> = rows.iter().map(|r| r.iter().map(|c| c.0).collect()).collect();
        // The tick labels: a number that opens a row.
        let ticks: Vec<(usize, f64)> = (0..text.len())
            .filter_map(|r| {
                let row: String = text[r].iter().take(7).collect();
                let word = row.split_whitespace().next()?;
                // Tick labels stand beside the panel of the plot.
                if rows[r][8].2 == rows[1][8].2 {
                    return None;
                }
                let value = word.strip_suffix('k').map_or((word, 1.0), |w| (w, 1000.0));
                Some((r, value.0.replace(',', "").parse::<f64>().ok()? * value.1))
            })
            // The target's own label is set on the rule's row, checked below.
            .filter(|t| t.1 != target as f64)
            .collect();
        if ticks.len() < 2 {
            continue;
        }
        let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
        // A tick is at the foot of its row under an area, about its middle beside a line.
        let area = text.iter().any(|row| row.iter().any(|c| ('▂'..='█').contains(c)));
        let foot = if area { 1.0 } else { 0.59 };
        let at = a.0 as f64 + foot + (a.1 - target as f64) / (a.1 - b.1) * (b.0 - a.0) as f64;
        let dashed: Vec<usize> = (0..text.len()).filter(|&r| text[r].contains(&'╌')).collect();
        // Where a line of the data runs along the rule's row, it hides it.
        let data_char = |c: char| matches!(c, '╱' | '╲' | '⎺'..='⎽' | '╴'..='╷' | '│' | '╭' | '╮' | '╯' | '╰' | '─' | '\u{2801}'..='\u{28ff}');
        let near = |r: usize| (r as f64 + 0.5 - at).abs() <= 0.55;
        let rule = match dashed.as_slice() {
            &[rule] => rule,
            _ => {
                assert!(dashed.is_empty(), "case {case}: {dashed:?}");
                let hidden = |r: &usize| near(*r) && text[*r].iter().filter(|&&c| data_char(c)).count() > 20;
                assert!((0..text.len()).any(|r| hidden(&r)), "case {case}: no rule, {target} at {at}");
                continue;
            }
        };
        assert!(near(rule), "case {case}: {target} at {at}, rule on {rule}");
        // From the gutter to the labels, only the rule and data lines.
        let plot = text[rule].iter().position(|&c| c == '╌').unwrap();
        let end = text[rule].iter().rposition(|&c| c == '╌').unwrap();
        let gap = text[rule][plot..=end].iter().filter(|&&c| c != '╌' && !data_char(c)).count();
        assert_eq!(gap, 0, "case {case}: {:?}", text[rule].iter().collect::<String>());
        checked += 1;
    }
    assert!(checked >= 40, "{checked}");
}

#[test]
fn a_running_total_ends_at_its_label_over_one_dashed_pace() {
    for case in 0..24u64 {
        let days = [20, 72, 140][pick(case, 3) as usize];
        let mut data = String::from("date,words\n");
        let mut total = 0;
        for i in 0..days {
            let (month, day) = (1 + i / 28, 1 + i % 28);
            let words = if pick(case * 77 + i, 4) == 0 { 0 } else { pick(case * 1000 + i, 900) };
            total += words;
            data.push_str(&format!("2026-{month:02}-{day:02},{words}\n"));
        }
        let goal = (total * (2 + pick(case, 3))).to_string();
        let width = [40, 76, 116, 200][pick(case * 11, 4) as usize].to_string();
        let args = ["-w", &width, "--cumulative", "--target", &goal, "--due", "2026-12-31"];
        let mut rows = runs("total-end", &data, &args);
        // Down to the x axis: the note has dots of its own.
        let axis = rows.iter().position(|r| r.iter().any(|c| c.0 == '▏')).unwrap();
        rows.truncate(axis);
        let dots = |c: char| ('\u{2801}'..='\u{28ff}').contains(&c);
        // The line has a series' hue up to the end of the data and a quiet one
        // of its own from there to the date; the pace and the rules have neither.
        let hue = |fg: &str| fg == "#ffaf00" || fg == "#af875f";
        let columns = |of: &str| -> Vec<usize> {
            (0..rows[0].len()).filter(|&c| rows.iter().any(|r| r.get(c).is_some_and(|x| dots(x.0) && x.1 == of))).collect()
        };
        let (measured, expected) = (columns("#ffaf00"), columns("#af875f"));
        assert!(!measured.is_empty() && !expected.is_empty(), "case {case}");
        assert!(measured.last() <= expected.first(), "case {case}: {measured:?} {expected:?}");
        let cell = |r: usize, c: usize| rows[r].get(c).map(|c| (c.0, c.1.as_str()));
        let width = rows[0].len();
        let at = |c: usize| -> Vec<usize> {
            (0..rows.len()).filter(|&r| cell(r, c).is_some_and(|x| dots(x.0) && hue(x.1))).collect()
        };
        let last = (0..width).rfind(|&c| !at(c).is_empty()).expect("a line");
        // With a date the line is carried on to it, and the label on the row it
        // ends on is where that comes to: the total is in the sentence.
        let row = |r: usize| rows[r].iter().skip(last + 1).map(|c| c.0).collect::<String>();
        let number = |r: usize| row(r).trim().replace(',', "").parse::<f64>().ok();
        let labelled = at(last).into_iter().find(|&r| number(r).is_some()).unwrap_or_else(|| panic!("case {case}"));
        assert!(number(labelled).unwrap() >= total as f64 * 0.99, "case {case}");
        let ends = at(last);
        assert!(ends.iter().any(|&r| r.abs_diff(labelled) == 0), "case {case}: {ends:?} {labelled}");
        // The pace: a dot in every column from its first to its last, save
        // where the data line has the cell.
        let paced = |c: usize| {
            (0..rows.len()).any(|r| cell(r, c).is_some_and(|x| dots(x.0) && !hue(x.1)))
        };
        let lined = |c: usize| !at(c).is_empty();
        let first = (0..width).find(|&c| paced(c)).unwrap_or_else(|| panic!("case {case}: no pace"));
        let end = (0..width).rfind(|&c| paced(c)).unwrap();
        assert!(end + 2 >= last, "case {case}");
        // Where the pace comes to the goal's rule, the rule has the cells.
        let goal = (0..rows.len()).find(|&r| rows[r].iter().filter(|c| c.0 == '╌').count() > 10).unwrap();
        let near = (0..width).find(|&c| (0..=goal + 1).any(|r| cell(r, c).is_some_and(|x| dots(x.0) && !hue(x.1))));
        for c in first..near.unwrap_or(end) {
            assert!(paced(c) || lined(c), "case {case}: broken at {c}");
        }
    }
}

/// Daily values from Jan 1, 2026.
fn daily(n: u64, value: &dyn Fn(u64) -> u64) -> String {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut data = String::from("date,flow\n");
    let (mut month, mut day) = (0, 1);
    for i in 0..n {
        data.push_str(&format!("2026-{:02}-{day:02},{}\n", month + 1, value(i)));
        day += 1;
        if day > lengths[month] {
            (month, day) = (month + 1, 1);
        }
    }
    data
}

#[test]
fn a_drift_under_quantised_noise_is_drawn_by_periods_and_told_by_them() {
    for (seed, noise) in [(1, 6), (2, 9), (3, 14), (4, 20), (5, 30)] {
        // Readings in steps of five that drift up by about a tenth.
        let data = daily(200, &|i| 5 * ((400 + i / 5 + 5 * pick(seed * 1000 + i, noise) - 5 * noise / 2) / 5));
        let out = line("quantised", &data, &["--auto", "-w", "116"]);
        assert!(out.contains("mean of each month"), "{noise}: {out}");
        let said = flat(&out);
        assert!(said.contains(" in Jan") && said.contains(" in Jul"), "{noise}: {out}");
        assert!(!said.contains(" from 380 to") && said.contains("flow rose "), "{noise}: {out}");
    }
}

#[test]
fn a_smooth_walk_keeps_every_value_and_its_change_is_told_by_periods() {
    for seed in 0..6 {
        let mut level = 400;
        let values: Vec<u64> = (0..200)
            .map(|i| {
                level += pick(seed * 1000 + i, 4);
                level
            })
            .collect();
        let data = daily(200, &|i| values[i as usize]);
        let out = line("walk", &data, &["--auto", "-w", "116"]);
        assert!(!out.contains("mean of each"), "{out}");
        let said = flat(&out);
        assert!(said.contains(" in Jan to ") && said.contains(" in Jul"), "{out}");
        // Not the two single rows.
        assert!(!said.contains(&format!("from {} to {}", values[0], values[199])), "{out}");
    }
}

#[test]
fn an_index_since_a_date_draws_what_was_usual_before_it() {
    for seed in 1..5u64 {
        // Forty days at about 1,000 and 400, then half as much.
        let mut data = String::from("date,place,visitors\n");
        for i in 0..80u64 {
            let (month, day) = (1 + i / 28, 1 + i % 28);
            for (k, (name, level)) in [("east", 1000), ("west", 400)].iter().enumerate() {
                let noisy = level * (90 + pick(seed * 1000 + i * 2 + k as u64, 21)) / 100;
                let value = if i < 40 { noisy } else { noisy / 2 };
                data.push_str(&format!("2026-{month:02}-{day:02},{name},{value}\n"));
            }
        }
        for (width, format) in [("76", "text"), ("160", "text")] {
            let args = ["-w", width, "-x", "date", "-y", "visitors", "--by", "place", "--index", "--since", "2026-02-13", "--format", format];
            let out = line("index-since", &data, &args);
            let said = flat(&out);
            assert!(said.contains("Jan 1 – Mar 24, 2026"), "{out}");
            assert!(said.contains("the week before Feb 13"), "{out}");
            assert!(out.contains('┊'), "{out}");
            // The plot starts with data: something is left of the rule in its first columns.
            let zero = out.lines().find(|l| l.trim_start().starts_with("0% ")).unwrap();
            let rule = zero.chars().position(|c| c == '┊');
            let rows: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
            let start = zero.chars().position(|c| c == '%').unwrap() + 2;
            let drawn = rows.iter().any(|r| r.get(start).is_some_and(|c| "─│╭╮╯╰├┤┬┴╷╵━╹╻┳┏┓┗┛═╔╗╚╝┄".contains(*c)));
            assert!(drawn && rule.is_none_or(|r| r > start + 5), "{out}");
        }
    }
}

#[test]
fn up_to_six_series_keep_hues_of_their_own_beside_the_named_ones() {
    for count in 2..=6usize {
        for theme in ["ember", "ink", "paper"] {
            // Each at its own level.
            let names: Vec<String> = (0..count).map(|k| format!("s{k}")).collect();
            let data = csv(&format!("x,{}", names.join(",")), 40, &|i| {
                (0..count).map(|k| (100 * (k + 1) + i % 3 + k * i).to_string()).collect::<Vec<_>>().join(",")
            });
            let rows = runs("hues", &data, &["--auto", "-w", "116", "--lead", "highest", "--theme", theme]);
            let ink: std::collections::BTreeSet<&str> = rows
                .iter()
                .flatten()
                .filter(|c| ('\u{2801}'..='\u{28ff}').contains(&c.0))
                .map(|c| c.1.as_str())
                .collect();
            assert_eq!(ink.len(), count, "{theme} {count}: {ink:?}");
        }
    }
}

#[test]
fn period_lines_of_several_series_jump_at_the_shared_step_and_never_ramp() {
    for seed in 1..6 {
        let data = requests(seed, 2.3);
        for width in ["80", "116"] {
            let rows = runs("jump-shared", &data, &["--auto", "-w", width, "-x", "ts", "-y", "ms", "--by", "route"]);
            // search, the first hue: its cells by column.
            let columns: Vec<Vec<usize>> = (0..rows[0].len())
                .map(|c| {
                    (0..rows.len())
                        .filter(|&r| {
                            rows[r].get(c).is_some_and(|x| ('\u{2801}'..='\u{28ff}').contains(&x.0) && x.1 == "#ffaf00")
                        })
                        .collect()
                })
                .filter(|found: &Vec<usize>| !found.is_empty())
                .collect();
            // One column holds the jump; none other is part of a slope up to it.
            let tall = columns.iter().filter(|c| c.len() > 2).count();
            assert!(tall <= 1, "{seed} {width}: {columns:?}");
            // Before the jump every column is at the low level, after it at the
            // high one, with rows between that no other column enters.
            let jump = columns.iter().position(|c| c.len() > 2).unwrap_or_else(|| panic!("{columns:?}"));
            let highest_before = columns[..jump].iter().flatten().min().unwrap();
            let lowest_after = columns[jump + 1..].iter().flatten().max().unwrap();
            assert!(lowest_after + 2 < *highest_before, "{seed} {width}: {columns:?}");
        }
    }
}

#[test]
fn a_line_of_means_in_colour_is_straight_from_period_to_period() {
    for seed in 1..5 {
        let data = noisy_days(seed, 190, 60);
        let rows = runs("straight", &data, &["--auto", "-w", "80"]);
        // A line of dots, none of the box pieces that hold a level for a cell.
        let line = rows.iter().flatten().filter(|c| c.1 == "#ffaf00").map(|c| c.0).collect::<String>();
        assert!(line.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "{line}");
        assert!(!line.contains(['⎺', '⎻', '⎼', '⎽', '╭', '╮', '╯', '╰']), "{line}");
    }
}

#[test]
fn a_goal_with_a_date_says_both_rates_where_they_land_well_apart() {
    for (seed, late) in [(1u64, 200), (2, 300), (3, 100), (4, 40)] {
        // Every week 100 (a little more or less), and `late` over the last five.
        let mut total = 0;
        let mut rows = Vec::new();
        for i in 0..36u64 {
            let (month, day) = (1 + i / 4, 1 + (i % 4) * 7);
            total += if i >= 31 { late } else { 100 } + pick(seed * 100 + i, 5);
            rows.push(format!("2026-{month:02}-{day:02},{total}\n"));
        }
        let data = format!("date,saved\n{}", rows.concat());
        let out = line("tworates", &data, &["-w", "160", "--target", "12000", "--due", "2027-03-31"]);
        let said = flat(&out);
        if late == 100 {
            assert!(said.contains(" short by Mar 31, 2027 at ") && !said.contains("since Jan 1"), "{out}");
        } else if late > 100 {
            // At one rate it gets there, at the other it does not, or both fall short.
            let split = said.contains("on track at the recent rate, not at that since Jan 1");
            assert!(split || said.contains(" short by Mar 31, 2027") || said.contains("on track either way"), "{out}");
        } else {
            assert!(said.contains(": heading for ") && said.contains(" short by Mar 31, 2027"), "{out}");
        }
    }
}

#[test]
fn what_ends_a_thing_is_told_as_a_share_of_what_began_it() {
    for (opened, closed) in [(110, 100), (100, 120), (90, 90)] {
        let data = csv("day,opened,closed", 40, &|i| format!("{},{}", opened + i % 3, closed + i % 2));
        let out = line("ends", &data, &["-w", "116"]);
        let said = flat(&out);
        let sum = |base: usize, turn: usize| (0..40).map(|i| base + i % turn).sum::<usize>();
        let (a, b) = (sum(opened, 3), sum(closed, 2));
        let share = (b as f64 / a as f64 * 100.0).round();
        assert!(!said.contains("closed ("), "{out}");
        assert!(!said.contains(" in all, ") && (!said.contains(" of opened") || said.contains(&format!("closed was {share}% of opened"))), "{out}");
    }
}

#[test]
fn a_short_series_with_one_deep_low_is_told_by_it() {
    for case in 0..12u64 {
        let n = 8 + pick(case, 20) as usize;
        let at = 2 + pick(case * 3, n as u64 - 4) as usize;
        let value = |i: usize| if i == at { 900 } else { 2000 + pick(case * 100 + i as u64, 400) };
        let rows: String = (0..n).map(|i| format!("{}/{:02},{}\n", 2000 + i, (i + 1) % 100, value(i))).collect();
        let data = format!("season,crowd\n{rows}");
        let out = line("deep-low", &data, &["-w", "116"]);
        let said = flat(&out);
        let when = format!("{}/{:02}", 2000 + at, (at + 1) % 100);
        assert!(said.contains(&format!("in {when}, from ")) && said.contains("crowd fell "), "{out}");
        assert!(said.contains(" to 900, and "), "{out}");
        assert!(!said.contains(&format!(" at {}/", 2000 + at)) && !said.contains(" at 20"), "{out}");
    }
    // Two lows, or one that is not deep, are told as before.
    for low in [1500, 1900] {
        let data = csv("year,crowd", 12, &|i| format!("{}", if i == 5 { low } else { 2000 + i }));
        let out = line("nodip", &data, &["-w", "116"]);
        assert!(!flat(&out).contains("and is"), "{out}");
    }
}

/// Single readings, `each` of them on every one of `days` days from Jan 1,
/// about `levels.0` before the day `at` and about `levels.1` from it on.
fn readings(seed: u64, days: u64, each: u64, at: u64, levels: (u64, u64)) -> (String, Vec<(u64, u64)>) {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut data = String::from("date,speed\n");
    let mut rows = Vec::new();
    let (mut month, mut day) = (0, 1);
    for d in 0..days {
        for k in 0..each {
            let level = if d < at { levels.0 } else { levels.1 };
            let value = level + pick(seed * 100_000 + d * 100 + k, 17) - 8;
            data.push_str(&format!("2026-{:02}-{day:02},{value}\n", month + 1));
            rows.push((d, value));
        }
        day += 1;
        if day > lengths[month] {
            (month, day) = (month + 1, 1);
        }
    }
    (data, rows)
}

#[test]
fn many_rows_a_day_are_a_line_of_daily_means_told_from_every_row() {
    for seed in 1..5u64 {
        let (days, at) = (50 + seed * 8, 30);
        let (data, rows) = readings(seed, days, 20 + seed, at, (38, 30));
        let mark = "2026-01-31=speed bump";
        for width in ["40", "76", "160"] {
            let args = ["--auto", "-w", width, "--mark", mark, "--target", "31", "--unit", "km/h", "--better", "lower"];
            let out = line("manyrows", &data, &args);
            let said = flat(&out);
            let side = |before: bool| {
                let part: Vec<u64> = rows.iter().filter(|r| (r.0 < at) == before).map(|r| r.1).collect();
                let mean = part.iter().sum::<u64>() as f64 / part.len() as f64;
                let over = part.iter().filter(|&&v| v > 31).count() as f64 / part.len() as f64;
                ((mean * 10.0).round() / 10.0, (over * 100.0).round())
            };
            let ((before, past), (after, since)) = (side(true), side(false));
            assert!(said.contains("mean of each day"), "{out}");
            assert!(said.contains(&format!("averaged {before} km/h before the speed bump (Jan 31) and {after} since, ")), "{before} {after}\n{out}");
            assert!(said.contains("lower: better") && since < past, "{out}");
            assert!(said.contains(&format!("rows on {days} dates: the line is the mean of each day")), "{out}");
            assert!(!said.contains("--") && !said.contains("bar "), "{out}");
        }
        // Without a mark, a change told from whole periods.
        let out = line("manyrows-plain", &data, &["--auto", "-w", "116"]);
        let said = flat(&out);
        assert!(said.contains("speed fell ") && said.contains(" in "), "{out}");
    }
    // Too many days for a point each: a longer period.
    let (data, _) = readings(9, 300, 3, 150, (38, 30));
    let out = line("manydays", &data, &["--auto", "-w", "116"]);
    assert!(flat(&out).contains("mean of each week"), "{out}");
}

#[test]
fn a_note_that_comes_three_times_is_a_tag_and_never_a_mark() {
    for seed in 1..6u64 {
        let often = 3 + pick(seed, 6);
        let notes = |i: u64| match i {
            _ if i < often * 3 && i.is_multiple_of(3) => "dialogue",
            40 => "found the ending",
            55 | 70 => "laptop broke",
            _ => "",
        };
        let data = daily(100, &|i| 100 + i % 7).replace("date,flow", "date,flow,note");
        let data: String = data
            .lines()
            .enumerate()
            .map(|(i, row)| match i {
                0 => format!("{row}\n"),
                _ => format!("{row},{}\n", notes(i as u64 - 1)),
            })
            .collect();
        for width in ["76", "160"] {
            let out = line("tags", &data, &["--auto", "-w", width, "-y", "flow"]);
            assert!(!out.contains("dialogue"), "{out}");
            assert!(out.contains("found the ending") && out.contains("laptop broke"), "{out}");
        }
    }
}

/// A tank from 2026-01-01 that loses `slow` a day, is refilled by 900 on day
/// 40, and loses `fast` a day from day `turn` on. `up` mirrors it to a filling.
fn tank(slow: f64, fast: f64, turn: usize, rows: usize, up: bool) -> String {
    let mut level = 1500.0;
    let body: String = (0..rows)
        .map(|i| {
            if i > 0 {
                level += if i == 40 { 900.0 } else { -if i > turn { fast } else { slow } };
            }
            let (month, _, day) = date(i);
            let v = if up { 4000.0 - level } else { level };
            format!("2026-{month:02}-{day:02},{v}\n")
        })
        .collect();
    format!("day,level\n{body}")
}

#[test]
fn a_refilled_level_is_told_by_where_it_lands() {
    for width in ["60", "76", "160"] {
        // 1,500 - 40×10 + 900 - 59×10 = 1,420 on day 99; 117 days to 250.
        let out = line("tank", &tank(10.0, 10.0, 999, 100, false), &["--target", "1000", "-w", width]);
        let said = flat(&out);
        assert!(said.contains("at 10 a day since the refill on Jul 11"), "{out}");
        assert!(said.contains("it reaches 1,000 about Oct 20, 2026, in 42 days"), "{out}");
        assert!(said.contains("carried on at that rate"), "{out}");
        // Filling up to a limit reads the same way round.
        let out = line("tank-up", &tank(10.0, 10.0, 999, 100, true), &["--target", "3000", "-w", width]);
        let said = flat(&out);
        assert!(said.contains("at 10 a day since the drop on Jul 11"), "{out}");
        assert!(said.contains("it reaches 3,000 about Oct 20, 2026, in 42 days"), "{out}");
    }
    // Faster lately: 30 days at 15 against a stretch at less.
    let out = line("tank-fast", &tank(8.0, 15.0, 69, 100, false), &["--target", "250", "-w", "90"]);
    let said = flat(&out);
    assert!(said.contains("it reaches 250 between ") && said.contains(", at 15 a day or "), "{out}");
}

#[test]
fn rows_of_events_are_counted_by_group_and_period_as_lines() {
    // Eight kinds over six months: kind k has 8-k rows a month, and kind 0 more
    // each month. The first month starts late; the last is whole.
    let mut body = String::new();
    for month in 1..=6 {
        for kind in 0..8 {
            let n = 8 - kind + usize::from(kind == 0) * month;
            for i in 0..n {
                let day = if month == 1 { 20 + i % 8 } else { 1 + (i * 27) / n.max(1) };
                body += &format!("{month}/{day}/2025,k{kind},{}\n", 10);
            }
        }
        body += &format!("{month}/28/2025,k1,10\n");
    }
    let data = format!("when,kind,weight\n{body}");
    let args = ["-x", "when", "--by", "kind", "--per", "month", "-w", "100"];
    let out = line("counted", &data, &args);
    let said = flat(&out);
    assert!(said.contains("Feb 2025 – Jun 2025"), "{out}");
    assert!(said.contains("rows counted by month; other is 3 groups together"), "{out}");
    assert!(said.contains("the first month is not whole"), "{out}");
    assert!(said.contains("other"), "{out}");
    // With a value and --sum, the totals.
    let out = line("counted-sum", &data, &[&args[..], &["-y", "weight", "--sum"]].concat());
    assert!(flat(&out).contains("weight totalled by month"), "{out}");
}

#[test]
fn two_flows_per_period_are_told_by_their_balance() {
    // Twelve months: 100 in and 90 out, the last three 100 and 50.
    let data = csv("n,month,Intake,Adoption", 12, &|i| {
        let out = if i < 9 { 90 } else { 50 };
        format!("2025-{:02},100,{out}", i + 1)
    });
    for width in ["60", "100", "160"] {
        let out = line("balance", &data, &["-x", "month", "-y", "Intake", "-y", "Adoption", "-w", width]);
        let said = flat(&out);
        assert!(said.contains("Adoption was 80% of Intake over the 12 months: 960 against 1,200"), "{out}");
    }
    // Names that say nothing of direction: the smaller as a share of the larger.
    let data = csv("n,month,created,spent", 12, &|i| format!("2025-{:02},40,{}", i + 1, 50 + i % 2));
    let out = line("balance-any", &data, &["-x", "month", "-y", "created", "-y", "spent", "-w", "100"]);
    assert!(flat(&out).contains("created was 79% of spent over the 12 months: 480 against 606"), "{out}");
}

#[test]
fn an_index_with_one_far_ahead_goes_by_ratios_and_keeps_the_sizes() {
    // Small one grows fourfold; the big one and two others move little.
    let data = csv("n,month,small,big,other,third", 12, &|i| {
        format!("2025-{:02},{},{},{},{}", i + 1, 100 + i * 30, 9000 + i * 100, 500 - i * 5, 300 + i * 2)
    });
    let args = ["-x", "month", "-y", "small,big,other,third", "--index"];
    let out = line("ratio", &data, &[&args[..], &["-w", "100"]].concat());
    let said = flat(&out);
    assert!(said.contains("ratio scale") && said.contains("+100%") && said.contains("+300%"), "{out}");
    assert!(said.contains("small 430 +330%") && said.contains("big 10,100 +12.2%"), "{out}");
    // A number without a unit is no size: the largest is not said of it, and
    // is of a count that is twice the next.
    assert!(!said.contains("largest"), "{out}");
    let counted = line("ratio-count", &data, &[&args[..], &["-w", "100", "--unit", "boxes"]].concat());
    assert!(flat(&counted).contains("small rose most, 330% (100 to 430)"), "{counted}");
    // Changes of one size keep equal steps for equal differences.
    let data = csv("n,month,a,b,c", 12, &|i| {
        format!("2025-{:02},{},{},{}", i + 1, 100 + i * 3, 200 + i * 5, 300 - i * 4)
    });
    let out = line("even-index", &data, &["-x", "month", "-y", "a,b,c", "--index", "-w", "100"]);
    assert!(!flat(&out).contains("ratio scale"), "{out}");
}

#[test]
fn a_fall_is_the_story_only_of_a_series_that_ends_near_its_level() {
    let rose = csv("season,v", 6, &|i| [3, 4, 2, 5, 6, 9][i].to_string());
    let out = line("rose-after-low", &rose, &["--auto", "-w", "76"]);
    let said = flat(&out);
    assert!(said.contains("rose 200% from 3 to 9"), "{out}");
    assert!(!said.contains("back at"), "{out}");
    let dip = csv("season,v", 6, &|i| [3, 4, 2, 4, 5, 5][i].to_string());
    let out = line("low-in-level", &dip, &["--auto", "-w", "76"]);
    assert!(flat(&out).contains("fell 50%"), "{out}");
}

#[test]
fn the_row_of_a_target_rule_holds_no_other_value_of_the_axis() {
    for seed in 0..60u64 {
        let base = 2 + pick(seed, 900);
        let spread = 1 + pick(seed + 100, base);
        let data = csv("x,v", 40, &|i| format!("{}", base + pick(seed * 41 + i as u64 + 7000, spread)));
        let target = (base + pick(seed + 200, 2 * spread)).to_string();
        let height = (12 + pick(seed + 300, 30)).to_string();
        let width = (40 + pick(seed + 400, 161)).to_string();
        let args = ["-y", "v", "--target", &target, "--height", &height, "-w", &width];
        let rows: Vec<String> = runs("target-row", &data, &args)
            .iter()
            .map(|row| row.iter().map(|cell| cell.0).collect())
            .collect();
        let Some(at) = rows.iter().position(|r| r.contains('╌')) else {
            continue;
        };
        let want: f64 = target.parse().unwrap();
        // The tick label of a row, where it has one.
        let label = |r: &str| {
            let word = r.split_whitespace().next().unwrap_or_default();
            let near = r.find(word).is_some_and(|k| k < 7);
            let number = !word.is_empty() && word.starts_with(|c: char| c.is_ascii_digit());
            (near && number).then(|| word.to_string())
        };
        let value = |word: String| {
            let plain = word.replace(',', "");
            match plain.strip_suffix('k') {
                Some(k) => k.parse::<f64>().map(|v| v * 1000.0).ok(),
                None => plain.parse().ok(),
            }
        };
        assert_eq!(label(&rows[at]).and_then(value), Some(want), "{args:?}\n{}", rows.join("\n"));
        for next in [at - 1, at + 1] {
            assert_eq!(label(&rows[next]), None, "{args:?}\n{}", rows.join("\n"));
        }
    }
}

#[test]
fn a_change_the_months_bear_out_is_clear_and_a_late_dip_is_not() {
    const DAYS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let dates: Vec<(usize, usize)> =
        (0..12).flat_map(|m| (1..=DAYS[m]).map(move |d| (m, d))).collect();
    let file = |values: &[u64]| {
        let body: String = dates
            .iter()
            .zip(values)
            .map(|((m, d), v)| format!("2025-{:02}-{d:02},{v}\n", m + 1))
            .collect();
        format!("date,pulse\n{body}")
    };
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
    let mut told = [0, 0];
    for seed in 0..6u64 {
        // The spread of the noise is 5.5; two months of it, 1.39.
        for errors in [0.0, 1.0, 2.0, 4.0] {
            let values: Vec<u64> = (0..365)
                .map(|i| {
                    let noise: u64 = (0..3).map(|k| pick(seed * 4000 + i * 3 + k, 11)).sum();
                    (85.0 + noise as f64 + errors * 1.39 * i as f64 / 334.0).round() as u64
                })
                .collect();
            let months: Vec<Vec<f64>> = (0..12)
                .map(|m| {
                    let part = dates.iter().zip(&values).filter(|(d, _)| d.0 == m);
                    part.map(|(_, &v)| v as f64).collect()
                })
                .collect();
            let variance = |p: &[f64]| {
                let m = mean(p);
                p.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (p.len() - 1) as f64 / p.len() as f64
            };
            let change = mean(&months[11]) - mean(&months[0]);
            let apart = change.abs() / (variance(&months[0]) + variance(&months[11])).sqrt();
            let means: Vec<f64> = months.iter().map(|m| mean(m)).collect();
            // The ten months between.
            let between = &means[1..11];
            let rank = |v: f64| between.iter().filter(|&&o| o < v).count() as f64;
            let squares: f64 = between.iter().enumerate().map(|(k, &v)| (rank(v) - k as f64).powi(2)).sum();
            let rho = (1.0 - 6.0 * squares / (10.0 * 99.0)) * change.signum();
            let out = line("drift-months", &file(&values), &["--better", "lower", "-w", "100"]);
            let said = flat(&out);
            // The line through the days of `part`, in its standard errors.
            let line_of = |part: &[u64]| {
                let days = part.len() as f64;
                let (mx, my) = ((days - 1.0) / 2.0, part.iter().sum::<u64>() as f64 / days);
                let each = || part.iter().enumerate().map(|(i, &v)| (i as f64 - mx, v as f64 - my));
                let xx: f64 = each().map(|p| p.0 * p.0).sum();
                let slope = each().map(|p| p.0 * p.1).sum::<f64>() / xx;
                let off: f64 = each().map(|p| (p.1 - slope * p.0).powi(2)).sum();
                slope * change.signum() / (off / (days - 2.0) / xx).sqrt()
            };
            // Over all of them, and with either end month left out.
            let (whole, inner) = (line_of(&values), line_of(&values[31..]).min(line_of(&values[..334])));
            // Only cases well clear of the thresholds are asserted.
            if apart > 2.3 && rho > 0.6 || whole > 3.3 && inner > 2.3 && apart > 0.3 {
                assert!(said.contains(" in Jan to ") && !said.contains("no clear change"), "{apart} {rho}\n{out}");
                told[1] += 1;
            } else if (apart < 1.7 || rho < 0.4) && (whole < 2.7 || inner < 1.7) {
                assert!(said.contains("no clear change"), "{apart} {rho}\n{out}");
                told[0] += 1;
            }
        }
    }
    assert!(told[0] >= 6 && told[1] >= 6, "{told:?}");
    // Flat all year but for a dip in its last weeks.
    let values: Vec<u64> = (0..365)
        .map(|i| {
            let noise: u64 = (0..3).map(|k| pick(77_000 + i * 3 + k, 11)).sum();
            85 + noise - if i >= 344 { 9 } else { 0 }
        })
        .collect();
    let out = line("late-dip", &file(&values), &["--better", "lower", "-w", "100"]);
    assert!(!flat(&out).contains(": better"), "{out}");
}

#[test]
fn a_step_in_one_of_two_flows_is_a_jump_in_its_means() {
    // Three years of weeks from Monday 2023-01-02; consumption steps up by 80 in
    // the middle of a quarter.
    let days = [31usize, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut year, mut month, mut day) = (2023, 0, 2);
    let mut data = String::from("week,produced,consumed\n");
    for i in 0..156 {
        let consumed = 170 + pick(i, 7) + if i >= 89 { 80 } else { 0 };
        data += &format!("{year}-{:02}-{day:02},{},{consumed}\n", month + 1, 200 + pick(i + 500, 7));
        day += 7;
        let length = days[month] + usize::from(month == 1 && year == 2024);
        if day > length {
            day -= length;
            month += 1;
            if month == 12 {
                (year, month) = (year + 1, 0);
            }
        }
    }
    let args = ["--auto", "-x", "week", "-y", "produced", "-y", "consumed", "--unit", "kWh per week", "-w", "90"];
    let out = line("flow-step", &data, &args);
    let said = flat(&out);
    assert!(said.contains(" in 2023, "), "{out}");
    assert!(said.contains("mean of each quarter"), "{out}");
    // No mean between the two levels: the jump takes one column.
    let rows = runs("flow-step-runs", &data, &args);
    let text: Vec<String> = rows.iter().map(|r| r.iter().map(|c| c.0).collect()).collect();
    let dots = |c: char| ('\u{2801}'..='\u{28ff}').contains(&c);
    let at = |label: &str| text.iter().position(|r| r.trim_start().starts_with(label));
    let (Some(high), Some(low)) = (at("240"), at("200")) else {
        panic!("{}", text.join("\n"));
    };
    // The columns with ink midway between the levels.
    let held = text[(high + low) / 2].chars().filter(|&c| dots(c)).count();
    assert!(held <= 2, "{held}\n{}", text.join("\n"));
}

#[test]
fn a_slow_drift_the_end_months_miss_is_told_and_noise_or_one_dip_is_not() {
    // Weekdays of a year: over 300 rows. The noise spreads 8.9 either way.
    const DAYS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let dates: Vec<(usize, usize)> = (0..12)
        .flat_map(|m| (1..=DAYS[m]).map(move |d| (m, d)))
        .enumerate()
        .filter(|(i, _)| i % 8 != 0)
        .map(|(_, d)| d)
        .collect();
    let n = dates.len();
    assert!(n > 300);
    let noise = |seed: u64, i: usize| (0..3).map(|k| pick(seed * 4000 + (i * 3) as u64 + k, 18)).sum::<u64>();
    let told = |name: &str, value: &dyn Fn(usize) -> u64| {
        let body: String = dates
            .iter()
            .enumerate()
            .map(|(i, (m, d))| format!("2025-{:02}-{d:02},{}\n", m + 1, value(i)))
            .collect();
        let out = line(name, &format!("date,pulse\n{body}"), &["--better", "lower", "-w", "100"]);
        !flat(&out).contains("no clear change")
    };
    let mut drifted = 0;
    let mut missed_by_ends = 0;
    for seed in 0..12u64 {
        // Down by 7 over the year, less than the spread.
        let value = |i: usize| (100.0 + noise(seed, i) as f64 - 7.0 * i as f64 / n as f64).round() as u64;
        let month = |m: usize| {
            let part: Vec<f64> = (0..n).filter(|&i| dates[i].0 == m).map(|i| value(i) as f64).collect();
            let mean = part.iter().sum::<f64>() / part.len() as f64;
            let square: f64 = part.iter().map(|v| (v - mean).powi(2)).sum();
            (mean, square / (part.len() - 1) as f64 / part.len() as f64)
        };
        let (first, last) = (month(0), month(11));
        let ends_miss = (last.0 - first.0).abs() < 2.0 * (first.1 + last.1).sqrt();
        if told("slow-drift", &value) {
            drifted += 1;
            missed_by_ends += usize::from(ends_miss);
        }
        assert!(!told("white-noise", &|i| 100 + noise(seed + 50, i)), "noise {seed}");
    }
    assert!(drifted >= 10 && missed_by_ends >= 1, "{drifted} {missed_by_ends}");
    assert!(!told("one-late-dip", &|i| 100 + noise(91, i) - if i + 25 >= n && i + 11 < n { 12 } else { 0 }));
}

/// Weekly takings of three shops: jumpy about a level, down in the weeks from
/// the 14th to the 25th by a share each, then back, save the last shop.
fn shops(seed: u64) -> (String, [f64; 3]) {
    let mut data = String::from("week,takings,shop\n");
    let cuts = [50, 25, 30];
    let (mut before, mut during) = ([0.0; 3], [0.0; 3]);
    for i in 0..42u64 {
        let (month, day) = date_of(i * 7);
        for (k, name) in ["Cafe", "Vale", "Posy"].iter().enumerate() {
            let level = 4000 + 1000 * k as u64;
            let mut value = level * (92 + pick(seed * 997 + i * 3 + k as u64, 17)) / 100;
            if (14..26).contains(&i) || (k == 2 && i >= 26) {
                value = value * (100 - cuts[k]) / 100;
            }
            if (2..14).contains(&i) {
                before[k] += value as f64 / 12.0;
            }
            if (14..26).contains(&i) {
                during[k] += value as f64 / 12.0;
            }
            data.push_str(&format!("2026-{month:02}-{day:02},{value},{name}\n"));
        }
    }
    let fell = [0, 1, 2].map(|k| ((1.0 - during[k] / before[k]) * 100.0).round());
    (data, fell)
}

/// The month and day `n` days after 1 March.
fn date_of(n: u64) -> (u64, u64) {
    let (mut month, mut left) = (3, n);
    for days in [31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if left < days {
            break;
        }
        (month, left) = (month + 1, left - days);
    }
    (month, left + 1)
}

#[test]
fn an_event_with_an_end_is_told_against_the_level_before_it() {
    let (m, d) = date_of(14 * 7);
    let (start, stop) = (format!("2026-{m:02}-{d:02}"), date_of(26 * 7));
    let (begin, end) = (format!("{start}=works start"), format!("2026-{:02}-{:02}=works end", stop.0, stop.1));
    for seed in 1..5u64 {
        let (data, fell) = shops(seed);
        let base = ["-x", "week", "-y", "takings", "--by", "shop", "--index", "--since", &start, "--unit", "£"];
        for width in ["76", "100", "200"] {
            let args = [&base[..], &["--lead", "lowest", "--mark", &begin, "--mark", &end, "-w", width]].concat();
            let out = line("shops", &data, &args);
            let said = flat(&out);
            let want = format!("Cafe fell furthest: {}% below ", fell[0]);
            assert!(said.contains(&want), "{want}\n{out}");
            assert!(said.contains("during the works"), "{out}");
            assert!((said.contains("12 weeks before") || said.contains("from before")) && !said.contains('…'), "{out}");
            assert!(!said.contains("largest") && !said.contains("ratio scale"), "{out}");
        }
        // The value on an end label is the one its percent is of.
        let out = line("shops-labels", &data, &[&base[..], &["--stats", "--mark", &begin, "-w", "200"]].concat());
        let number = |t: &str| t.trim_start_matches('£').replace(',', "").parse::<f64>().unwrap();
        let mut labels = 0;
        for stat in out.lines().filter_map(|l| l.strip_prefix("index ")) {
            let (name, rest) = stat.split_once(": first ").unwrap();
            let level = number(rest.split(" at ").next().unwrap());
            let label = out.lines().find_map(|l| l.split_once(&format!("{name} £")).map(|p| p.1));
            let mut words = label.unwrap_or_else(|| panic!("{name}\n{out}")).split_whitespace();
            let (value, change) = (number(words.next().unwrap()), words.next().unwrap());
            let change: f64 = change.trim_end_matches('%').parse().unwrap();
            assert!(((value / level - 1.0) * 100.0 - change).abs() < 0.11, "{name} {value} {change}\n{out}");
            labels += 1;
        }
        assert_eq!(labels, 3, "{out}");
        // With no end the lowest point is told, and no event is said to be over.
        let out = line("shops-open", &data, &[&base[..], &["--mark", &begin, "-w", "100"]].concat());
        let said = flat(&out);
        assert!(said.contains("12 weeks before") && said.contains("to that of the last 4"), "{out}");
        assert!(!said.contains("during the") && !said.contains("largest"), "{out}");
    }
}

#[test]
fn the_low_a_sentence_names_is_where_the_line_is_lowest() {
    for seed in 1..7u64 {
        // Daily counts of two routes: one loses most of them for some days.
        let mut data = String::from("day,boardings,route\n");
        let cut = 55 + pick(seed, 30);
        for i in 0..75u64 {
            let (month, day) = date_of(i);
            for (k, name) in ["hill", "river"].iter().enumerate() {
                let mut value = 3000 * (95 + pick(seed * 31 + i * 2 + k as u64, 11)) / 100;
                if k == 0 && (30..30 + 1 + pick(seed, 4)).contains(&i) {
                    value = value * (100 - cut) / 100;
                }
                data.push_str(&format!("2026-{month:02}-{day:02},{value},{name}\n"));
            }
        }
        let width = ["76", "100", "160"][pick(seed, 3) as usize];
        let args = ["-w", width, "-x", "day", "-y", "boardings", "--by", "route", "--index", "--since", "2026-03-31", "--lead", "lowest"];
        let said = flat(&line("low", &data, &args));
        let at = said.find("hill fell furthest: ").unwrap_or_else(|| panic!("seed {seed}: {said}")) + "hill fell furthest: ".len();
        let low: f64 = said[at..].split('%').next().unwrap().parse().unwrap();
        let rows = runs("low-runs", &data, &args);
        // The rows of two ticks give the row of any percent.
        let ticks: Vec<(usize, f64)> = rows
            .iter()
            .enumerate()
            .filter_map(|(r, row)| {
                let text: String = row.iter().take(6).map(|c| c.0).collect();
                text.trim().split('%').next().filter(|_| text.contains('%'))?.parse().ok().map(|v| (r, v))
            })
            .collect();
        let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
        let row = a.0 as f64 + (-low - a.1) / (b.1 - a.1) * (b.0 - a.0) as f64;
        let axis = rows.iter().position(|r| r.iter().any(|c| c.0 == '▏')).unwrap();
        let lowest = (0..axis).rfind(|&r| rows[r].iter().skip(6).any(|c| c.1 == "#ffaf00")).unwrap();
        assert!((lowest as f64 - row).abs() <= 1.0, "seed {seed}: {lowest} {row}\n{said}");
    }
}

#[test]
fn every_dashed_line_reaches_the_goal_it_runs_to() {
    let dots = |c: char| ('\u{2801}'..='\u{28ff}').contains(&c);
    let mut landed = 0;
    for case in 0..24u64 {
        // Forty days: a store that empties after a fill on the tenth, or
        // amounts that add up towards a date.
        let filled = case % 2 == 0;
        let step = 40 + pick(case, 20);
        let mut data = String::from("date,amount\n");
        for i in 0..40u64 {
            let (month, day) = date_of(i);
            let value = match filled {
                true if i < 10 => 1500 - step * i - pick(case * 100 + i, 5),
                true => 2500 - step * (i - 10) - pick(case * 100 + i, 5),
                false => step + pick(case * 100 + i, 5),
            };
            data.push_str(&format!("2026-{month:02}-{day:02},{value}\n"));
        }
        let goal = if filled { "250".to_string() } else { (step * 40 * (2 + case % 3)).to_string() };
        let width = ["40", "61", "76", "100", "133", "200"][pick(case * 7, 6) as usize];
        let mut args = vec!["-w", width, "--target", &goal];
        if !filled {
            args.extend(["--cumulative", "--due", "2026-07-31"]);
        }
        let rows = runs("reaches", &data, &args);
        // The row of the goal's rule.
        let rule = (0..rows.len()).max_by_key(|&r| rows[r].iter().filter(|c| c.0 == '╌').count()).unwrap();
        // A continuation is drawn where the sentence says when it is reached.
        let said = flat(&line("reaches-said", &data, &args));
        if filled && !said.contains("it reaches") {
            continue;
        }
        landed += usize::from(filled);
        let arrived = rows[rule].iter().any(|c| dots(c.0));
        assert!(arrived, "case {case}: {goal} {args:?}\n{said}");
    }
    assert!(landed > 3, "{landed}");
}

#[test]
fn measures_in_their_own_units_are_drawn_as_panels() {
    for seed in 1..5u64 {
        // Minutes that fall by a quarter, a score and minutes awake that hold.
        let data = csv("n,day,asleep_min,score,awake_min,physical,digital", 120, &|i| {
            let i = i as u64;
            let (month, day) = date_of(i);
            let noise = |k: u64| pick(seed * 1000 + i * 7 + k, 9);
            let asleep = 440 - i * 110 / 120 + noise(0);
            let (held, awake) = (76 + noise(1), 20 + noise(2));
            let (physical, digital) = (300 + noise(3) * 5, 200 + noise(4) * 5);
            format!("2026-{month:02}-{day:02},{asleep},{held},{awake},{physical},{digital}")
        });
        for width in ["40", "76", "100", "200"] {
            let args = ["-w", width, "-x", "day", "-y", "score,asleep_min,awake_min", "--better", "higher"];
            let out = line("panels", &data, &args);
            let said = flat(&out);
            let names: Vec<usize> = ["score", "asleep min", "awake min"]
                .iter()
                .map(|n| out.lines().position(|l| l == *n || l.starts_with(&format!("{n} · "))).expect(n))
                .collect();
            assert!(names.windows(2).all(|w| w[1] - w[0] >= 6), "{out}");
            assert!(said.contains("score: no clear change") && !said.contains("averages highest"), "{out}");
            let clear = said.find("asleep min fell").expect("the clear one");
            assert!(clear < said.find("score: no clear").unwrap(), "{out}");
            assert!(out.lines().all(|l| l.chars().count() <= width.parse().unwrap()), "{out}");
        }
        // Columns of one scale stay on one axis.
        let one = line("one-axis", &data, &["-w", "100", "-x", "day", "-y", "physical,digital"]);
        assert!(!one.lines().any(|l| l == "physical" || l == "digital"), "{one}");
        let unit = ["-w", "100", "-x", "day", "-y", "asleep_min,awake_min", "--unit", "min", "--overlay"];
        let one = line("one-unit", &data, &unit);
        assert!(!one.lines().any(|l| l == "awake min"), "{one}");
    }
}

#[test]
fn more_than_four_unlike_measures_are_refused() {
    let data = csv("n,load_kg,speed_kmh,heat_c,rows_read,rate_hz", 10, &|i| format!("{},{},{},{},{}", i, 100 + i, 1000 + i, 9000 + i, 90000 + i));
    let path = format!("{}/lines-five-measures.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, data).unwrap();
    let args = ["line", &path, "-x", "n", "-y", "load_kg,speed_kmh,heat_c,rows_read,rate_hz"];
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("name at most 4"), "{said}");
}

#[test]
fn single_readings_near_the_line_are_on_the_axis() {
    for seed in 1..6u64 {
        // Readings that jump about 250 to 290: the outer tenths are still near.
        let data = csv("n,day,mbps", 200, &|i| {
            let (month, day) = date_of(i as u64);
            let value = 250 + pick(seed * 1000 + i as u64, 41);
            format!("2026-{month:02}-{day:02},{value}")
        });
        for width in ["76", "116"] {
            let out = line("near", &data, &["-w", width, "-x", "day", "-y", "mbps"]);
            assert!(!flat(&out).contains("outside the axis"), "{out}");
        }
    }
}

#[test]
fn a_step_the_tool_finds_has_one_label() {
    for seed in 1..5u64 {
        // A store run down below nothing, filled on the 21st, run down again.
        let data = csv("n,day,weight", 50, &|i| {
            let (month, day) = date_of(i as u64);
            let noise = pick(seed * 100 + i as u64, 20) as i64;
            let value = match i {
                0..19 => 3000 - 150 * i as i64 - noise,
                19 => -300,
                _ => 9000 - 120 * (i as i64 - 20) - noise,
            };
            format!("2026-{month:02}-{day:02},{value}")
        });
        for width in ["76", "100", "160"] {
            let out = line("step-label", &data, &["--auto", "-w", width, "-x", "day", "-y", "weight", "--target", "1500", "--unit", "kg"]);
            assert!(flat(&out).contains("it reaches"), "{out}");
            let labels = out.lines().filter(|l| l.contains(" kg, Mar 21")).count();
            assert_eq!(labels, 1, "{out}");
            assert!(!out.lines().any(|l| l.trim().trim_start_matches('┊').trim() == "-300"), "{out}");
        }
    }
}
