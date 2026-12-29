//! What a reader sees first: one strong bar among quiet ones, time that runs
//! from left to right, numbers said once, lines that can be followed and
//! columns without stripes.

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], csv: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn plain(args: &[&str], csv: &str) -> String {
    run(&[args, &["--color", "never"]].concat(), csv)
}

fn colour(args: &[&str], csv: &str) -> String {
    run(&[args, &["--color", "always", "--theme", "ember", "-w", "76"]].concat(), csv)
}

const BOATS: &str = "route,late\nHarbour,98\nAirport,91\nLighthouse,87\nMarina,9\n";
const HOURS: &str = "hour,calls\n08:00,12\n09:00,31\n10:00,45\n11:00,38\n12:00,20\n";

#[test]
fn the_bars_beside_the_lit_one_are_quiet() {
    let out = colour(&["bar"], BOATS);
    assert!(out.contains("5;214;"), "the leader keeps the first hue: {out}");
    assert!(out.contains("5;137;") && !out.contains("5;179"), "{out}");
    // Where none leads, none is dimmed.
    let level = colour(&["bar"], "route,late\nHarbour,9\nAirport,9\nMarina,9\n");
    assert!(!level.contains("5;137"), "{level}");
}

#[test]
fn hours_and_months_by_name_run_from_left_to_right() {
    let row = |out: &str, all: &[&str]| {
        out.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == all)
    };
    let out = plain(&["bar", "-w", "80"], HOURS);
    assert!(row(&out, &["08", "09", "10", "11", "12"]), "{out}");
    let months = "month,spread\n2024-01,1.8\n2024-02,2.6\n2024-03,2.3\n2024-04 (to 20th),2.1\n";
    let out = plain(&["bar", "-w", "80"], months);
    assert!(row(&out, &["Jan", "Feb", "Mar", "Apr"]), "{out}");
    assert!(out.contains("2024-04 (to 20th)"), "what the name adds is kept: {out}");
}

#[test]
fn hours_with_a_hole_between_them_stay_rows() {
    let out = plain(&["bar", "-w", "80"], "hour,calls\n08:00,12\n09:00,31\n13:00,45\n14:00,38\n");
    assert!(out.lines().any(|l| l.trim_start().starts_with("13:00")), "{out}");
}

#[test]
fn a_mark_does_not_repeat_the_value_over_its_column() {
    let csv = "year,loans\n2019,128\n2020,64\n2021,79\n2022,112\n2023,126\n";
    let args = ["line", "--auto", "--unit", "loans", "--mark", "last", "-w", "80"];
    let out = plain(&args, csv);
    assert!(out.lines().any(|l| l.trim() == "last"), "{out}");
    assert_eq!(out.matches("last 126").count(), 0, "{out}");
    // What the column cannot say stays: that its value came more than once.
    let twice = plain(&["line", "--auto", "--unit", "loans", "--mark", "min", "-w", "80"], &csv.replace(",79", ",64"));
    assert!(twice.contains("min 64 loans (2 times)"), "{twice}");
}

#[test]
fn a_long_unit_is_not_written_on_every_row() {
    let csv = "person,first,last\nAna,41,58\nBen,52,60\nEdda,70,61\n";
    let long = plain(&["change", "--unit", "words per minute", "--no-summary"], csv);
    assert!(long.contains("change in words per minute"), "{long}");
    assert!(!long.contains("+17 words"), "{long}");
    let short = plain(&["change", "--unit", "kg", "--no-summary"], csv);
    assert!(short.contains("+17 kg"), "{short}");
}

#[test]
fn a_line_is_nowhere_one_dot_thin() {
    const SIDES: [u32; 2] = [0x01 | 0x02 | 0x04 | 0x40, 0x08 | 0x10 | 0x20 | 0x80];
    let csv: String = (0..30).map(|i| format!("{},{}\n", 1990 + i, 900 - i * 7 + i * i % 5)).collect();
    let out = colour(&["line", "--auto"], &format!("year,length\n{csv}"));
    let cells: Vec<u32> = out
        .chars()
        .filter_map(|c| u32::from(c).checked_sub(0x2800).filter(|m| (1..256).contains(m)))
        .collect();
    assert!(cells.len() > 30, "{out}");
    for mask in cells {
        for side in SIDES {
            assert_ne!((mask & side).count_ones(), 1, "{mask:#x} in {out}");
        }
    }
}

#[test]
fn columns_are_paint_alone_in_colour_and_blocks_in_plain_text() {
    let csv = "year,loans\n2019,128\n2020,64\n2021,79\n2022,112\n2023,126\n";
    let out = colour(&["bar"], csv);
    // The only blocks in ink are the tops, on the ground of the card.
    for part in out.split('\u{1b}').filter(|p| p.contains('█')) {
        assert!(part.contains("48;5;234m"), "a block on paint of its own: {part}");
    }
    assert!(plain(&["bar"], csv).contains('█'));
}

#[test]
fn a_lone_point_is_a_round_dot_that_can_be_seen() {
    // 40 places, and a second point at 12 of them.
    let csv: String = (0..40).chain(0..12).map(|i| format!("{},{}\n", i, i * 13 % 40)).collect();
    let csv = format!("size,rent\n{csv}");
    let braille = |out: &str| out.chars().filter(|c| ('\u{2801}'..='\u{28ff}').contains(c)).count();
    let args = ["scatter", "--height", "36"];
    let out = colour(&args, &csv);
    assert_eq!(braille(&out), 0, "{out}");
    assert!(out.matches('•').count() > 20, "{out}");
    assert!(out.contains("• one, ● two or more"), "{out}");
    assert!(!out.contains("holds more"), "one tone of round dots tells no more: {out}");
    // Plain text keeps the finer dot, and its height within the row.
    assert!(braille(&plain(&[&args[..], &["-w", "76"]].concat(), &csv)) > 20);
}

#[test]
fn amounts_within_their_budget_are_quiet_beside_one_over_it() {
    let args = ["bar", "-x", "team", "-y", "spent", "--target", "budget"];
    let out = colour(&args, "team,spent,budget\nDesign,48,40\nOps,71,80\nData,33,35\n");
    assert!(out.contains("5;137;") && !out.contains("5;179"), "{out}");
    let none = colour(&args, "team,spent,budget\nDesign,38,40\nOps,71,80\nData,33,35\n");
    assert!(!none.contains("5;137"), "{none}");
}

/// Whole numbers and tenths, limits on and off their steps.
#[test]
fn the_lit_bins_hold_the_values_past_a_limit_and_no_others() {
    use trend::chart::hist::{render, HistSpec};
    use trend::chart::{Better, Options};
    use trend::data::load::parse_str;
    use trend::frame::Surface;
    use trend::theme::Tone;
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for case in 0..150 {
        let tenths = case % 2 == 1;
        let (low, wide) = (next(40), 12 + next(60));
        let size = if tenths { 10.0 } else { 1.0 };
        let values: Vec<f64> = (0..150)
            .map(|_| (low * size as u64 + next(wide * size as u64) / 2 + next(wide * size as u64) / 2) as f64 / size)
            .collect();
        let limit = (low + wide / 4 + next(wide / 2)) as f64 + if case % 5 == 4 { 0.5 } else { 0.0 };
        let better = if case % 3 == 0 { Better::Higher } else { Better::Lower };
        let past = |v: f64| if better == Better::Higher { v < limit } else { v > limit };
        let csv: String = values.iter().map(|v| format!("{v}\n")).collect();
        let width = 40 + next(100) as usize;
        let options = Options { surface: Surface::Colour, limit: Some(limit), better: Some(better), width, ..Options::default() };
        let table = parse_str(&format!("v\n{csv}"), "t.csv").unwrap();
        let (frame, meta) = render(&table, &HistSpec { column: 0, bins: None }, &options).unwrap();
        if meta.rows {
            continue;
        }
        // A bin is lit when the foot of its column is; one with no value has none.
        let foot = meta.y + meta.h - 1;
        let lit: usize = (0..meta.counts.len())
            .filter(|i| {
                (0..meta.cells_per_bin).any(|c| {
                    let role = frame.canvas.get(meta.x + i * meta.cells_per_bin + c, foot).role;
                    matches!(role, trend::canvas::Role::Paint { fg, bg } if fg == Tone::Series(0) || bg == Tone::Series(0))
                })
            })
            .map(|i| meta.counts[i])
            .sum();
        let left_out = meta.below + meta.above;
        let want = values.iter().filter(|&&v| past(v)).count();
        assert!(lit <= want && want - lit <= left_out, "case {case}, limit {limit}: {lit} of {want}\n{}", frame.to_plain());
    }
}

#[test]
fn round_bins_stay_round_beside_a_round_limit() {
    let csv: String = (0..240).map(|i| format!("{}\n", 1 + (i * 7 % 27) + (i * 11 % 28))).collect();
    let out = plain(&["hist", "--target", "30", "--better", "lower", "-w", "80"], &format!("minutes\n{csv}"));
    assert!(out.contains("bins of 5"), "{out}");
    assert!(out.contains("each bin includes its upper edge: 30 is in 25–30"), "{out}");
}

const LOANS: &str = "year,loans\n2016,99\n2017,121\n2018,128\n2019,64\n2020,79\n2021,131\n2022,90\n";

#[test]
fn a_mark_is_not_called_a_peak_where_a_later_value_is_higher() {
    let marked = |mark: &str| plain(&["line", "--mark", mark, "-w", "80"], LOANS);
    let out = marked("2018=peak");
    assert!(out.contains("highest until 2021") && !out.contains("peak"), "{out}");
    // Neither the highest nor the highest so far: its year alone.
    let out = marked("2020=Peak: 79");
    assert!(!out.to_lowercase().contains("peak") && !out.contains("highest until"), "{out}");
    let out = marked("2017=lowest");
    assert!(!out.contains("lowest until") && !out.contains("(lowest)"), "{out}");
    // True ones, and words that claim nothing of the sort, stay.
    for (mark, said) in [("2021=peak", "peak"), ("2019=low", "low"), ("2018=peak season", "peak season")] {
        assert!(marked(mark).contains(said), "{mark}: {}", marked(mark));
    }
    // On a line of many values too.
    let many: String = (0..90).map(|i| format!("{},{}\n", i, if i == 70 { 500 } else { 100 + i * 7 % 60 })).collect();
    let out = plain(&["line", "--mark", "20=peak", "-w", "80"], &format!("x,v\n{many}"));
    assert!(!out.contains("peak"), "{out}");
}

#[test]
fn a_level_that_moves_little_is_a_line_on_a_close_axis() {
    let level = "year,m\n2018,42.1\n2019,41.9\n2020,41.8\n2021,41.5\n2022,41.2\n2023,40.9\n";
    let out = plain(&["line", "--auto", "-w", "80"], level);
    assert!(!out.contains('█') && out.contains("41.0"), "{out}");
    assert!(!out.lines().any(|l| l.trim_start().starts_with("0 ")), "no axis from zero: {out}");
    // One that moves a good part of its height, few values, and equal ones
    // stand as columns.
    for csv in [LOANS, "year,m\n2020,43\n2021,42\n2022,41\n2023,40\n", "year,m\n2018,4\n2019,4\n2020,4\n2021,4\n2022,4\n"] {
        assert!(plain(&["line", "--auto", "-w", "80"], csv).contains('█'), "{csv}");
    }
    // `bar` is asked for bars.
    assert!(plain(&["bar", "-w", "80"], level).contains('█'));
}

#[test]
fn a_projection_is_quiet_and_the_end_of_the_data_is_named() {
    let csv: String = (0..24).map(|i| format!("2026-{:02}-{:02},{}\n", 1 + i / 4, 1 + i % 4 * 7, 400 + i * 300)).collect();
    let csv = format!("date,raised\n{csv}");
    let args = ["line", "--target", "12000", "--due", "2026-10-01"];
    let out = colour(&args, &csv);
    assert!(out.contains("data ends Jun 22"), "{out}");
    // Dots of the first hue up to the end of the data, quiet ones after it.
    let braille = |s: &str| s.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c));
    let dots = |tone: &str| out.split('\u{1b}').filter(|p| p.contains(tone) && braille(p)).count();
    assert!(dots("5;214;") > 3 && dots("5;137;") > 3, "{out}");
    assert!(!out.contains("12,000.00"), "{out}");
    assert!(plain(&args, &csv).contains("data ends Jun 22"));
    assert!(out.contains("11,200 is expected at the pace of"), "{out}");
    // Nothing is projected without a date.
    assert!(!plain(&["line", "--target", "12000"], &csv).contains("data ends"));
}
