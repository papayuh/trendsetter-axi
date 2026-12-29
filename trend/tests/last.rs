//! Lost pings of a log, rows missing, rows pooled at one x, changes of places,
//! days in the lead and how far a value lies from its column. The files are in
//! `tests/data`; their counts are recounted here from the text.

use std::collections::{BTreeMap, BTreeSet};

use trend::cli::{run, Input, Output};

fn ok(args: &[&str], csv: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let input = Input { reader: &mut reader, is_terminal: false };
    let output = Output { writer: &mut out, is_terminal: false };
    let code = run(&args, input, output, &mut err);
    assert_eq!(code, 0, "{args:?}: {}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

fn data(name: &str) -> String {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_lost_ping_is_a_line_with_no_value() {
    let log = data("ping.log");
    let replies = log.lines().filter(|l| l.contains("time=")).count();
    let lost = log.lines().filter(|l| l.contains("Request timeout")).count();
    assert_eq!((replies, lost), (2096, 64));
    let wide = ok(&["line", "-w", "116", "--stats"], &log);
    let said = flat(&wide);
    assert!(said.contains("averages 189.8 from 20:14:05 to 20:31:55 and 23.79 before and after"), "{wide}");
    for width in ["116", "76"] {
        let out = ok(&["line", "-w", width], &log);
        let said = flat(&out);
        assert!(said.contains("× under the plot: 64 lines with no value (\"Request timeout for icmp_seq …\")"), "{out}");
        assert!(out.lines().any(|l| l.matches('×').count() > 3), "{out}");
        assert!(!said.contains("are no rows") && !said.contains("have no row"), "{out}");
    }
    assert!(wide.contains("time_ms: n=2096 "), "{wide}");
}

#[test]
fn a_line_without_a_time_is_still_no_row() {
    let mut log = String::from("PING host (1.1.1.1)\n");
    for i in 0..12 {
        log.push_str(&format!("2026-01-01 10:00:{:02} time={}.0 ms\n", i * 5, 10 + i));
    }
    log.push_str("--- host ping statistics ---\n");
    let out = ok(&["line"], &log);
    assert!(flat(&out).contains("2 lines of the log hold no value and are no rows"), "{out}");
}

#[test]
fn rows_missing_are_named_by_their_step() {
    let csv = |step: usize| {
        let mut csv = String::from("at,v\n");
        for i in (0..40).filter(|&i| i != 7 && i != 11) {
            let s = i * step;
            let (day, hour) = (1 + s / 86400, s / 3600 % 24);
            csv.push_str(&format!("2026-01-{day:02} {hour:02}:{:02}:{:02},{}\n", s / 60 % 60, s % 60, i % 3));
        }
        csv
    };
    let hours = flat(&ok(&["line"], &csv(3600)));
    assert!(hours.contains("2 hours are missing"), "{hours}");
    let seconds = flat(&ok(&["line"], &csv(5)));
    assert!(seconds.contains("2 times are missing"), "{seconds}");
}

#[test]
fn purchases_of_one_date_are_said_to_be_pooled() {
    let csv = data("spending.csv");
    let dates: BTreeSet<&str> = csv.lines().skip(1).map(|l| l.split(',').next().unwrap()).collect();
    assert_eq!((csv.lines().count() - 1, dates.len()), (159, 61));
    let out = ok(&["--auto", "--stats"], &csv);
    let said = flat(&out);
    assert!(said.contains("159 rows on 61 dates: the line is the mean of each day"), "{out}");
    assert!(!said.contains("--per") && !said.contains("splits them"), "{out}");
    for word in ["ends at", "last=", "first=", "change=", "rise:", "fall:", "last value"] {
        assert!(!out.contains(word), "{word}: {out}");
    }
    // Totals and groups can still be asked for.
    ok(&["bar", "-x", "date", "-y", "usd", "--per", "day", "--sum"], &csv);
    ok(&["line", "--auto", "--by", "category"], &csv);
}

#[test]
fn pooled_lines_give_no_level_up_to_a_date() {
    let out = ok(&["--stats"], &data("al_west.csv"));
    for word in [" up to 2025", "from 2025-08", "stretch:", "last value stands"] {
        assert!(!out.contains(word), "{word}: {out}");
    }
}

/// The wins of each team at every date, a day without a row holding the total.
fn standings() -> (Vec<String>, Vec<BTreeMap<String, u32>>) {
    let csv = data("al_west.csv");
    let mut days: BTreeMap<&str, Vec<(&str, u32)>> = BTreeMap::new();
    for line in csv.lines().skip(1) {
        let cell: Vec<&str> = line.split(',').collect();
        days.entry(cell[0]).or_default().push((cell[1], cell[2].parse().unwrap()));
    }
    let mut now = BTreeMap::new();
    let each = days.values().map(|rows| {
        now.extend(rows.iter().map(|r| (r.0.to_string(), r.1)));
        now.clone()
    });
    let each = each.collect();
    (days.keys().map(|d| d.to_string()).collect(), each)
}

#[test]
fn changes_of_places_and_days_in_the_lead_are_those_counted_by_hand() {
    let (dates, standings) = standings();
    let teams = ["Astros", "Mariners", "Rangers"];
    let mut changes = 0;
    for (i, a) in teams.iter().enumerate() {
        for b in &teams[i + 1..] {
            let mut above = None;
            for s in &standings {
                let (Some(a), Some(b)) = (s.get(*a), s.get(*b)) else { continue };
                if a != b {
                    changes += usize::from(above.is_some_and(|was| was != (a > b)));
                    above = Some(a > b);
                }
            }
        }
    }
    let alone: Vec<Option<&String>> = standings.iter().map(|s| {
        let most = s.values().max().unwrap();
        let mut who = s.iter().filter(|t| t.1 == most);
        who.next().map(|t| t.0).filter(|_| who.next().is_none())
    }).collect();
    let sole: Vec<&String> = alone.iter().flatten().copied().collect();
    let hands = sole.windows(2).filter(|w| w[0] != w[1]).count();
    let astros = sole.iter().filter(|t| **t == "Astros").count();
    let tied = alone.len() - sole.len();
    assert_eq!((changes, hands, astros, tied, dates.len()), (17, 7, 94, 22, 179));
    let out = ok(&["-y", "wins", "--stats"], &data("al_west.csv"));
    let said = flat(&out);
    assert!(said.contains("Mariners ends first at 90, 3 ahead of Astros"), "{out}");
    assert!(said.contains("162 points each in "), "{out}");
    let listed: Vec<&str> = out.lines().filter(|l| l.starts_with("crosses: ") && !l.contains("not listed")).collect();
    assert_eq!(listed.len(), 4, "{out}");
    assert!(out.contains("crosses: 13 more changes of places are not listed"), "{out}");
    // Each held from its date to the last before the order turned, or stands.
    for line in listed {
        let words: Vec<&str> = line.split(' ').collect();
        let (over, under) = (words[1], words[3]);
        let from = dates.iter().position(|d| d == words[5]).unwrap();
        let turned = (from..dates.len()).find(|&k| standings[k][over] < standings[k][under]);
        match turned {
            None => assert!(line.ends_with(" on"), "{line}"),
            Some(k) => {
                let last = (from..k).rev().find(|&j| standings[j][over] > standings[j][under]).unwrap();
                assert!(line.ends_with(&format!(" to {}", dates[last])), "{line}: {}", dates[last]);
            }
        }
    }
}

#[test]
fn no_value_is_said_to_lie_farther_than_the_whole_range() {
    let mut checked = 0;
    for (args, file) in [(&["--stats"][..], "spending.csv"), (&["line", "--stats"], "ping.log")] {
        let out = ok(args, &data(file));
        // A calm series is on its line, and no distance is given of it.
        let Some(line) = out.lines().find(|l| l.contains("lies up to ")) else {
            continue;
        };
        checked += 1;
        let far = line.split_once("lies up to ").unwrap().1.split(' ').next().unwrap();
        let far: f64 = far.replace(',', "").parse().unwrap();
        let y = |l: &str| match file {
            "ping.log" => l.split_once("time=")?.1.split(' ').next()?.parse::<f64>().ok(),
            _ => l.rsplit(',').next()?.parse::<f64>().ok(),
        };
        let values: Vec<f64> = data(file).lines().filter_map(y).collect();
        let most = values.iter().copied().fold(f64::MIN, f64::max);
        let least = values.iter().copied().fold(f64::MAX, f64::min);
        assert!(far <= most - least, "{file}: {line}");
    }
    // A line of daily means gives no distance either.
    assert!(checked <= 2);
}
