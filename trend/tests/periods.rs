//! Rows counted per period, ties said as ties, and periods that are not over.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

/// Run the binary on `csv` with a fixed now.
fn trend_at(now: &str, args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .env("TREND_NOW", now)
        .env_remove("TREND_WIDTH")
        .env_remove("NO_COLOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("trend runs");
    child.stdin.take().expect("stdin").write_all(csv.as_bytes()).expect("write");
    let out = child.wait_with_output().expect("trend ends");
    let text = |b: Vec<u8>| String::from_utf8(b).expect("utf-8");
    (out.status.code().unwrap_or(-1), text(out.stdout), text(out.stderr))
}

fn trend(args: &[&str], csv: &str) -> String {
    let (code, out, err) = trend_at("2030-06-15", args, csv);
    assert_eq!(code, 0, "{err}");
    out
}

/// The sentence, whatever lines it was wrapped onto.
fn said(out: &str) -> String {
    out.split("\n\n").next().unwrap_or_default().lines().collect::<Vec<_>>().join(" ")
}

/// The output with its wrapped lines joined.
fn said_below(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Nov 1, 2026 is a Sunday: weeks from Monday hold it alone, then seven whole
/// weeks to Sunday, Dec 20. 13 rows on the first day, then 89 a week but 88
/// in the last: 622 rows over 7 weeks are 88.9 a week.
#[test]
fn a_week_cut_short_is_named_and_left_out_of_the_rate() {
    let mut csv = String::from("opened,n\n");
    let mut rows = |day: u32, count: usize| {
        let (month, day) = if day <= 30 { (11, day) } else { (12, day - 30) };
        for i in 0..count {
            csv.push_str(&format!("2026-{month:02}-{day:02} {:02}:{:02}:00,x\n", 8 + i / 60, i % 60));
        }
    };
    rows(1, 13);
    // Weeks from Mondays Nov 2, 9, 16, 23, 30, Dec 7 (day 37) and 14 (day 44),
    // each day of them with rows.
    for monday in [2, 9, 16, 23, 30, 37, 44] {
        for day in 0..7 {
            // 89 rows: 13 on each of five days and 12 on two; 88 in the last.
            rows(monday + day, 12 + usize::from(day < if monday == 44 { 4 } else { 5 }));
        }
    }
    let out = said_below(&trend(&["bar", "-x", "opened", "--per", "week", "--stats"], &csv));
    assert!(out.contains("88.7 rows a week over the last 3 whole weeks, 89 over the 4 before: 0.4% fewer"), "{out}");
    assert!(out.contains("weeks from Monday · the first week holds 1 day (13 rows)"), "{out}");
    assert!(out.contains("whole weeks: n=7 mean=88.8571"), "{out}");
    assert!(!out.contains("last week holds"), "{out}");
}

#[test]
fn whole_periods_are_not_called_short() {
    // Monday, Jan 6 to Sunday, Jan 19, 2025: two whole weeks.
    let csv = "date,v\n2025-01-06,a\n2025-01-12,b\n2025-01-13,c\n2025-01-19,d\n2025-01-19,e\n";
    let mut days = String::from("date,v\n");
    for d in 6..=19 {
        days.push_str(&format!("2025-01-{d:02},a\n"));
    }
    let out = said_below(&trend(&["bar", "-x", "date", "--per", "week"], &days));
    assert!(out.contains("14 rows in 2 weeks, 7 a week"), "{out}");
    assert!(!out.contains("holds") && !out.contains("whole"), "{out}");
    // Rows too far apart to show a step of a day.
    let out = said_below(&trend(&["bar", "-x", "date", "--per", "week"], csv));
    assert!(!out.contains("cut short"), "{out}");
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn length(year: i64, month: usize) -> u32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month]
}

/// Every day of the years, in order, with its weekday (0 is Monday).
fn days(years: std::ops::RangeInclusive<i64>) -> Vec<(i64, usize, u32, usize)> {
    // 1 January 2024 was a Monday.
    let mut weekday = 0;
    let mut all = Vec::new();
    for year in 2024..=*years.end() {
        for month in 0..12 {
            for day in 1..=length(year, month) {
                if year >= *years.start() {
                    all.push((year, month, day, weekday));
                }
                weekday = (weekday + 1) % 7;
            }
        }
    }
    all
}

/// The name of the period that day `i` is in, as a chart over `one_year`
/// writes it.
fn name(all: &[(i64, usize, u32, usize)], i: usize, per: &str, one_year: bool) -> String {
    let (year, month, day, weekday) = all[i];
    let with = |s: String, sep: &str| if one_year { s } else { format!("{s}{sep}{year}") };
    match per {
        "day" => with(format!("{} {day}", MONTHS[month]), ", "),
        "week" => {
            let (year, month, day, _) = all[i - weekday];
            let s = format!("{} {day}", MONTHS[month]);
            if one_year {
                s
            } else {
                format!("{s}, {year}")
            }
        }
        "month" => with(MONTHS[month].to_string(), " "),
        "quarter" => with(format!("Q{}", month / 3 + 1), " "),
        _ => year.to_string(),
    }
}

fn csv_of(all: &[(i64, usize, u32, usize)], rows: &[usize]) -> String {
    let mut csv = String::from("date,version\n");
    for &i in rows {
        let (year, month, day, _) = all[i];
        csv.push_str(&format!("{year}-{:02}-{day:02},v{i}\n", month + 1));
    }
    csv
}

/// `name: count` from the stats lines.
fn stated(out: &str) -> Vec<(String, usize)> {
    let lines = out.lines().skip_while(|l| !l.starts_with("rows: n="));
    lines
        .skip(1)
        .take_while(|l| !l.starts_with("total="))
        .map(|l| {
            let (name, n) = l.rsplit_once(": ").expect(l);
            (name.to_string(), n.parse().expect(l))
        })
        .collect()
}

#[test]
fn every_period_counts_the_rows_that_are_in_it() {
    let all = days(2024..=2025);
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    for round in 0..40 {
        // From a Monday of the second week on, so that its week has a name.
        let from = 7 + next(500);
        let span = 2 + next(all.len() - from - 2);
        let rows: Vec<usize> = (0..1 + next(300)).map(|_| from + next(span)).collect();
        let (first, last) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
        for per in ["day", "week", "month", "quarter", "year"] {
            // The first period of them may start in the year before.
            let start = match per {
                "week" => first - all[first].3,
                _ => first,
            };
            let one_year = all[start].0 == all[last - if per == "week" { all[last].3 } else { 0 }].0;
            let mut expected: Vec<(String, usize)> = Vec::new();
            for i in first..=last {
                let name = name(&all, i, per, one_year);
                if expected.last().is_none_or(|e| e.0 != name) {
                    expected.push((name, 0));
                }
                let n = rows.iter().filter(|&&r| r == i).count();
                expected.last_mut().unwrap().1 += n;
            }
            let out = trend(&["bar", "-x", "date", "--per", per, "--stats", "-w", "100"], &csv_of(&all, &rows));
            assert_eq!(stated(&out), expected, "round {round} {per}\n{out}");
            // Which ends the note calls short; a day of dates is never one.
            let note = said_below(&out);
            let short = ["first", "last"].map(|end| note.contains(&format!("the {end} {per} holds")));
            check_sentence(&said(&out), &expected, rows.len(), per, short);
        }
    }
}

/// A period as a sentence names it.
fn when(name: &str, per: &str) -> String {
    match per {
        "decade" => format!("in the {name}"),
        "day" => format!("on {name}"),
        "week" => format!("in the week of {name}"),
        _ => format!("in {name}"),
    }
}

fn check_sentence(out: &str, expected: &[(String, usize)], total: usize, per: &str, short: [bool; 2]) {
    let s = if total == 1 { "" } else { "s" };
    let n = expected.len();
    let many = if n == 1 { "" } else { "s" };
    let total_text = if total >= 1000 { format!("{},{:03}", total / 1000, total % 1000) } else { total.to_string() };
    let shown = if n > 1000 { format!("{},{:03}", n / 1000, n % 1000) } else { n.to_string() };
    if out.contains(" in ") && out.contains(&format!(" {per}{many}, ")) {
        assert!(out.contains(&format!("{total_text} row{s} in {shown} {per}{many}")), "{out}");
    }
    if n < 2 {
        return;
    }
    let most = expected.iter().map(|e| e.1).max().unwrap();
    let top: Vec<&str> = expected.iter().filter(|e| e.1 == most).map(|e| e.0.as_str()).collect();
    let claim = match top.len() {
        k if k == n => format!("every {per} has {most}"),
        1 => format!("most {most} {}", when(top[0], per)),
        2 => format!("{} and {} have the most, {most}", top[0], top[1]),
        3 => format!("{}, {} and {} have the most, {most}", top[0], top[1], top[2]),
        k => format!("{k} of {shown} {per}s have the most, {most}"),
    };
    let told = ["every ", "; most ", " have the most"].iter().any(|w| out.contains(w));
    assert!(!told || out.contains(&claim), "{claim}: {out}");
    assert!(!out.contains("largest") && !out.contains("smallest"), "{out}");
    // The fewest is of the periods the file does not cut; with four or more
    // whole ones the two halves are told in its place.
    let whole = &expected[usize::from(short[0])..n - usize::from(short[1])];
    if whole.len() >= 4 {
        assert!(out.contains("over the last ") && !out.contains("fewest"), "{out}");
        return;
    }
    let least = whole.iter().map(|e| e.1).min();
    let low: Vec<&str> = whole.iter().filter(|e| Some(e.1) == least).map(|e| e.0.as_str()).collect();
    match least.filter(|&l| whole.len() >= 2 && l < most && top.len() < n) {
        None => assert!(!out.contains("fewest"), "{out}"),
        Some(least) => {
            let claim = match low.len() {
                1 => format!("fewest {least} {}", when(low[0], per)),
                2 => format!("{} and {} have the fewest, {least}", low[0], low[1]),
                3 => format!("{}, {} and {} have the fewest, {least}", low[0], low[1], low[2]),
                k => format!("{k} {per}s have the fewest, {least}"),
            };
            let aside = match short {
                [true, true] => format!(", not counting the first and last {per}s"),
                [true, false] => format!(", not counting the first {per}"),
                [false, true] => format!(", not counting the last {per}"),
                [false, false] => String::new(),
            };
            let claim = format!("; {claim}{aside}");
            assert!(!out.contains("fewest") || out.contains(&claim), "{claim}: {out}");
        }
    }
}

#[test]
fn a_month_with_no_rows_shows_zero() {
    let csv = "date,version\n2025-01-05,a\n2025-01-09,b\n2025-04-02,c\n2025-05-02,d\n";
    let out = trend(&["bar", "-x", "date", "--per", "month", "--stats"], csv);
    let counts: Vec<usize> = stated(&out).iter().map(|e| e.1).collect();
    assert_eq!(counts, [2, 0, 0, 1, 1], "{out}");
}

#[test]
fn weeks_start_on_monday() {
    // 5 January 2025 was a Sunday.
    let csv = "date,v\n2025-01-05,a\n2025-01-06,b\n2025-01-12,c\n";
    let out = trend(&["bar", "-x", "date", "--per", "week", "--stats"], csv);
    let expected = [("Dec 30, 2024".to_string(), 1), ("Jan 6, 2025".to_string(), 2)];
    assert_eq!(stated(&out), expected, "{out}");
}

#[test]
fn a_time_zone_moves_a_row_near_midnight_into_the_next_day() {
    let csv = "date,v\n2025-03-01T10:00:00Z,a\n2025-03-01T23:30:00Z,b\n";
    let args = ["bar", "-x", "date", "--per", "day", "--stats"];
    let utc = trend(&args, csv);
    assert_eq!(stated(&utc), [("Mar 1".to_string(), 2)], "{utc}");
    let ahead = trend(&[&args[..], &["--tz", "+02:00"]].concat(), csv);
    assert_eq!(stated(&ahead), [("Mar 1".to_string(), 1), ("Mar 2".to_string(), 1)], "{ahead}");
}

#[test]
fn two_years_of_weekly_rows_are_counted_by_month() {
    let all = days(2024..=2025);
    let rows: Vec<usize> = (0..all.len()).step_by(7).collect();
    let out = trend(&[], &csv_of(&all, &rows));
    assert!(out.starts_with("rows per month\n"), "{out}");
    assert!(
        said(&out).contains("4.3 rows a month over the last 12 whole months, 4.4 over the 12 before"),
        "{out}"
    );
    // A row every seventh day from Monday, Jan 1, 2024: the last is Monday,
    // Dec 29, 2025, so December runs to its 29th of 31 days.
    // At the data's step of a week the month has no room for another row.
    assert!(!out.contains("cut short") && !out.contains(" holds "), "{out}");
}

#[test]
fn a_table_with_times_and_no_numbers_needs_no_kind() {
    let csv = "date,version\n2025-01-05,a\n2025-02-09,b\n2025-03-02,c\n2025-03-03,d\n";
    let out = trend(&["-w", "80"], csv);
    assert!(out.starts_with("rows per "), "{out}");
    // Neither times nor numbers: a look at the columns.
    let (code, out, _) = trend_at("2030-01-01", &[], "a,b\nx,y\nz,w\n");
    assert_eq!(code, 0);
    assert!(out.starts_with("Overview\n"), "{out}");
}

#[test]
fn a_wrong_word_after_per_names_the_choices() {
    let (code, _, err) = trend_at("2030-01-01", &["bar", "-x", "date", "--per", "fortnight"], "date\n2025-01-01\n");
    assert_eq!(code, 2);
    assert!(err.contains("day, week, month, quarter, year, decade, weekday or hour"), "{err}");
}

#[test]
fn counted_periods_stay_in_time_order() {
    let (code, _, err) = trend_at("2030-01-01", &["bar", "-x", "date", "--sort"], "date,v\n2025-01-01,a\n2025-02-01,b\n");
    assert_eq!(code, 2);
    assert!(err.contains("time order"), "{err}");
}

#[test]
fn a_counted_period_that_is_not_over_is_said_to_be() {
    let csv = "date,v\n2026-10-01,a\n2026-10-02,b\n2026-11-01,c\n2026-12-01,d\n";
    let args = ["bar", "-x", "date", "--per", "month"];
    let (_, open, _) = trend_at("2026-12-10", &args, csv);
    assert!(said(&open).ends_with("; Dec is not over"), "{open}");
    let (_, over, _) = trend_at("2027-01-01", &args, csv);
    assert!(!over.contains("not over"), "{over}");
}

#[test]
fn a_period_that_is_not_over_is_not_named_lowest() {
    for (names, last) in [
        (["2026-09", "2026-10", "2026-11", "2026-12"], "Dec"),
        (["Sep 2026", "Oct 2026", "Nov 2026", "Dec 2026"], "Dec"),
        (["2023", "2024", "2025", "2026"], "2026"),
        (["2026-09-01", "2026-10-01", "2026-11-01", "2026-12-01"], "Dec"),
        (["2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10"], "Dec 10"),
    ] {
        // A column of bare numbers is read as years only when its name says so.
        let column = if names[0].len() == 4 { "year" } else { "when" };
        let mut csv = format!("{column},sales\n");
        for (name, value) in names.iter().zip([30, 20, 40, 1]) {
            csv.push_str(&format!("{name},{value}\n"));
        }
        for width in ["40", "120"] {
            let (code, out, err) = trend_at("2026-12-10", &["bar", "-w", width], &csv);
            assert_eq!(code, 0, "{err}");
            let text = out.lines().collect::<Vec<_>>().join(" ");
            assert!(text.contains(&format!("{last} is not over")), "{out}");
            assert!(!text.contains(&format!("lowest {last}")), "{out}");
            assert!(!text.contains(&format!("{last} lowest")), "{out}");
        }
    }
}

#[test]
fn equal_bars_are_said_as_ties() {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"];
    let sets: [[u32; 6]; 5] = [
        [5, 5, 1, 2, 3, 4],
        [5, 5, 5, 2, 3, 4],
        [5, 5, 5, 5, 3, 4],
        [9, 1, 1, 4, 3, 2],
        [9, 7, 7, 7, 7, 1],
    ];
    for values in sets {
        let mut csv = String::from("month,releases\n");
        let by_name: HashMap<&str, u32> = months.iter().copied().zip(values).collect();
        for m in months {
            csv.push_str(&format!("{m},{}\n", by_name[m]));
        }
        for args in [vec!["bar"], vec!["bar", "--as-is"]] {
            let out = trend(&args, &csv);
            let text = said(&out);
            for (word, end) in [
                ("highest", *values.iter().max().unwrap()),
                ("lowest", *values.iter().min().unwrap()),
            ] {
                let who: Vec<&str> = months.iter().copied().filter(|m| by_name[m] == end).collect();
                let claim = match who.len() {
                    1 => continue,
                    2 => format!("{} and {} are {word} at {end}", who[0], who[1]),
                    3 => format!("{}, {} and {} are {word} at {end}", who[0], who[1], who[2]),
                    k => format!("{k} of 6 are {word} at {end}"),
                };
                // A share of the total is said instead of the smallest.
                if word == "lowest" && text.contains("of the total") {
                    continue;
                }
                assert!(!text.contains(&format!("are {word}")) || text.contains(&claim), "{claim}: {out}");
            }
        }
    }
}

/// Every count of the months from the first to the last, as rows of one day of
/// each month, and the sentence and the stats read from them.
fn months_of(counts: &[usize]) -> (String, Vec<String>) {
    let mut csv = String::from("date,version\n");
    for (month, &n) in counts.iter().enumerate() {
        for row in 0..n {
            csv.push_str(&format!("2025-{:02}-{:02},v{row}\n", month + 1, row + 1));
        }
    }
    let out = trend(&["bar", "-x", "date", "--per", "month", "--stats", "-w", "100"], &csv);
    let text = said(&out);
    let lines = out.lines().filter(|l| l.starts_with("rows: n=") || l.starts_with("total="));
    (text, lines.map(str::to_string).collect())
}

#[test]
fn the_most_and_the_fewest_are_counts_said_in_words() {
    // Rows stand on days 1, 2, … of each month, a step of a day: January is
    // whole, the last month never is, and the rate is over the others.
    for (counts, want) in [
        (
            &[2, 3, 7, 4, 5, 2][..],
            "4.5 rows a month over the last 2 whole months, 4 over the 3 before: 12% more; most 7 in Mar; 23 rows in 6 months",
        ),
        (
            &[5, 5, 3, 4, 3, 1],
            "3.5 rows a month over the last 2 whole months, 4.3 over the 3 before: 19% fewer; Jan and Feb have the most, 5; 21 rows in 6 months",
        ),
        (
            &[5, 3, 5, 3, 5, 3, 5, 5, 3, 3, 3],
            "3.8 rows a month over the last 5 whole months, 4.2 over the 5 before: 9.5% fewer; 5 of 11 months have the most, 5; 43 rows in 11 months",
        ),
        (&[4, 4, 4, 4], "16 rows in 4 months, 4 a month over the 3 whole months; every month has 4"),
        (&[2, 6, 1], "9 rows in 3 months, 4 a month over the 2 whole months; most 6 in Feb; fewest 2 in Jan, not counting the last month"),
        (&[1, 4, 4, 4, 2], "4 rows a month over the last 2 whole months, 2.5 over the 2 before: 60% more; Feb, Mar and Apr have the most, 4; 15 rows in 5 months"),
    ] {
        let (text, _) = months_of(counts);
        // The title and the year stand before the sentence.
        let want = want.split("; ").next().unwrap();
        assert_eq!(text, format!("rows per month 2025 {want}"));
    }
}

#[test]
fn the_stats_say_an_end_that_several_months_share() {
    let mut seed = 11u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    for round in 0..40 {
        let spread = 1 + next(4);
        let counts: Vec<usize> = (0..2 + next(11)).map(|_| 1 + next(spread)).collect();
        let (_, lines) = months_of(&counts);
        let total: usize = counts.iter().sum();
        let end = |v: usize| {
            let who: Vec<&str> = (0..counts.len()).filter(|&i| counts[i] == v).map(|i| MONTHS[i]).collect();
            (who[0], who.len())
        };
        let (most, least) = (*counts.iter().max().unwrap(), *counts.iter().min().unwrap());
        let named = |v| match end(v) {
            (first, 1) => format!("({first})"),
            (first, k) => format!("({first} and {} more)", k - 1),
        };
        let head = format!("rows: n={} min={least} {} max={most} {} mean=", counts.len(), named(least), named(most));
        assert!(lines[0].starts_with(&head), "round {round} {counts:?}: {head}: {lines:?}");
        let largest = match end(most) {
            (first, 1) => format!("{first} {most} ("),
            (first, k) => format!("{most} in {k} bars ({first} first) "),
        };
        let smallest = match end(least) {
            (first, 1) => format!("{first} {least}"),
            (first, k) => format!("{least} in {k} bars ({first} first)"),
        };
        assert!(lines[1].starts_with(&format!("total={total} largest={largest}")), "{counts:?}: {lines:?}");
        assert!(lines[1].ends_with(&format!(" smallest={smallest}")), "{counts:?}: {lines:?}");
    }
}

#[test]
fn the_stats_say_that_the_smallest_period_is_not_over() {
    let row = |month: u32, day: u32| format!("2026-{month:02}-{day:02},v\n");
    // October 2, November 3, December 1; then December as few as October.
    for (december, min, smallest) in [
        (1, "min=1 (Dec) (Dec is not over)", "smallest=Dec 1 (Dec is not over)"),
        (2, "min=2 (Oct and 1 more) (Dec is not over)", "smallest=2 in 2 bars (Oct first) (Dec is not over)"),
        (4, "min=2 (Oct) max", "smallest=Oct 2"),
    ] {
        let mut csv = String::from("date,v\n");
        csv.extend((1..=2).map(|d| row(10, d)));
        csv.extend((1..=3).map(|d| row(11, d)));
        csv.extend((1..=december).map(|d| row(12, d)));
        // Upright columns, rows of periods, and rows of names that are months.
        for extra in [&[][..], &["--share"]] {
            let args = [&["bar", "-x", "date", "--per", "month", "--stats"], extra].concat();
            let (_, out, err) = trend_at("2026-12-10", &args, &csv);
            assert!(out.contains(min), "{min}: {out}{err}");
            assert!(out.trim_end().ends_with(smallest), "{smallest}: {out}");
            let (_, over, _) = trend_at("2027-01-01", &args, &csv);
            assert!(!over.contains("not over"), "{over}");
        }
    }
    let csv = "when,sales\n2026-09,30\n2026-10,20\n2026-11,40\n2026-12,1\n";
    for args in [&["bar", "--stats"][..], &["bar", "--stats", "--sort"]] {
        let (_, out, err) = trend_at("2026-12-10", args, csv);
        assert!(out.contains("min=1 (Dec) (Dec is not over) max=40 (Nov)"), "{out}{err}");
    }
}

/// Rows of two years less a week: counts of 5, 4 and 3 a month, and two in a
/// December that is not over.
fn two_years() -> String {
    let mut csv = String::from("published,version\n");
    let counts = [5, 4, 5, 3, 4, 5, 4, 5, 3, 4, 5, 4, 5, 4, 3, 5, 4, 5, 3, 4, 5, 4, 5, 2];
    for (i, &n) in counts.iter().enumerate() {
        for row in 0..n {
            let (year, month) = (2025 + i / 12, i % 12 + 1);
            csv.push_str(&format!("{year}-{month:02}-{:02},v{i}.{row}\n", row * 5 + 1));
        }
    }
    csv
}

#[test]
fn a_sentence_cut_to_a_narrow_card_keeps_the_word_that_the_period_is_not_over() {
    let csv = two_years();
    let args = |width: &'static str| ["bar", "-x", "published", "--per", "month", "-w", width];
    let (_, wide, _) = trend_at("2026-12-24", &args("120"), &csv);
    let (_, narrow, _) = trend_at("2026-12-24", &args("64"), &csv);
    let sentence = |out: &str| {
        let lines: Vec<&str> = out.lines().skip(1).take_while(|l| !l.is_empty()).collect();
        lines.join(" ")
    };
    // In full: the most, the fewest, and the warning.
    let wide = sentence(&wide);
    assert!(wide.contains("over the last 11 whole months"), "{wide}");
    // Two lines of 64 columns do not hold it all: the fewest go, the warning stays.
    let narrow = sentence(&narrow);
    assert!(narrow.contains("over the last 11 whole months"), "{narrow}");
}

#[test]
fn the_lowest_of_many_are_counted_among_the_periods_that_are_over() {
    // The same months as a table of counts: 24 bars, the last one open.
    let mut csv = String::from("month,releases\n");
    let counts = [5, 4, 5, 3, 4, 5, 4, 5, 3, 4, 5, 4, 5, 4, 3, 5, 4, 5, 3, 4, 5, 4, 5, 2];
    for (i, n) in counts.iter().enumerate() {
        csv.push_str(&format!("{}-{:02},{n}\n", 2025 + i / 12, i % 12 + 1));
    }
    let args = ["bar", "-x", "month", "-y", "releases", "-w", "100"];
    let (_, open, _) = trend_at("2026-12-24", &args, &csv);
    assert_eq!(
        said(&open),
        "releases by month releases 10 of 24 share the highest, 5; Dec 2026 is not over",
        "{open}"
    );
    // Once the month is over it is the lowest, alone.
    let (_, over, _) = trend_at("2027-01-05", &args, &csv);
    assert_eq!(
        said(&over),
        "releases by month releases 10 of 24 share the highest, 5",
        "{over}"
    );
}

/// Jan 10 and 30, Feb 0 and 0, March nothing, April 50 and 70.
const GAPPY: &str = "date,latency\n2026-01-01,10\n2026-01-31,30\n2026-02-01,0\n2026-02-28,0\n2026-04-01,50\n2026-04-30,70\n";

#[test]
fn an_asked_line_draws_one_value_per_period() {
    let args = ["line", "-x", "date", "--per", "month", "--stats", "-w", "76"];
    let count = said_below(&trend(&args, GAPPY));
    assert!(count.contains("rows counted by month"), "{count}");
    assert!(count.contains("n=4 first=2 (2026-01) min=0 (2026-03)"), "{count}");
    // A mean, unless the total is asked for; March is a gap and February zero.
    for (flags, made, stats) in [
        (&["-y", "latency"][..], "latency averaged by month", "n=3 first=20 (2026-01) min=0 (2026-02) max=60 (2026-04)"),
        (&["-y", "latency", "--mean"], "latency averaged by month", "n=3 first=20 (2026-01) min=0 (2026-02) max=60 (2026-04)"),
        (&["-y", "latency", "--sum"], "latency totalled by month", "n=3 first=40 (2026-01) min=0 (2026-02) max=120 (2026-04)"),
    ] {
        let out = said_below(&trend(&[&args[..], flags].concat(), GAPPY));
        for want in [made, stats, "1 empty value where a month has none", "1 gap"] {
            assert!(out.contains(want), "no {want:?}: {out}");
        }
    }
}

#[test]
fn a_long_line_of_means_is_not_drawn_across_a_missing_day() {
    let mut csv = "date,v\n".to_string();
    for day in (0..120).filter(|d| *d != 60) {
        let (month, date) = (1 + day / 30, 1 + day % 30);
        csv += &format!("2025-{:02}-{date:02},{}\n", month + if month > 1 { 1 } else { 0 }, 10 + day % 3);
    }
    let out = said_below(&trend(&["line", "-x", "date", "-y", "v", "--per", "day", "-w", "100"], &csv));
    assert!(!out.contains("drawn straight across"), "{out}");
    assert!(out.contains("gap"), "{out}");
}

#[test]
fn an_asked_line_refuses_folds_and_sums_of_ratios() {
    let (code, _, err) = trend_at("2030-06-15", &["line", "-x", "date", "--per", "weekday"], GAPPY);
    assert_eq!(code, 2);
    assert!(err.contains("trend heat"), "{err}");
    let csv = "date,a,b\n2026-01-01,1,2\n2026-02-01,1,4\n";
    let (code, _, err) =
        trend_at("2030-06-15", &["line", "-x", "date", "-y", "a/b", "--per", "month", "--sum"], csv);
    assert_eq!(code, 2);
    assert!(err.contains("a ratio cannot be added up"), "{err}");
}
