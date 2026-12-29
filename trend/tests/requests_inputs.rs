//! The tool reads what people export: dates, logs, nested JSON, money.

mod blocks;

use blocks::Rng;
use trend::cli::{run, Input, Output};

fn trend(args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let input = Input {
        reader: &mut reader,
        is_terminal: false,
    };
    let output = Output {
        writer: &mut out,
        is_terminal: false,
    };
    let code = run(&args, input, output, &mut err);
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

#[track_caller]
fn ok(args: &[&str], stdin: &str) -> String {
    let (code, out, err) = trend(args, stdin);
    assert_eq!(code, 0, "{args:?}: {err}");
    out
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Rising random days of 2026 and 2027, the first past the 12th of its month.
fn days(rng: &mut Rng) -> Vec<(u32, u32, u32)> {
    let mut days = vec![(2026, 1, 13 + rng.below(16) as u32)];
    for i in 1..40u32 {
        let (year, month) = (2026 + i / 20, i % 20 / 2 + 1);
        let day = 1 + (i % 2) * 14 + rng.below(13) as u32;
        days.push((year, month, day));
    }
    days
}

fn table(header: &str, cells: &[String]) -> String {
    let rows: String = cells
        .iter()
        .enumerate()
        .map(|(i, c)| format!("\"{c}\",{}\n", 10 + i * 7 % 13))
        .collect();
    format!("{header},v\n{rows}")
}

#[test]
fn every_written_form_of_a_date_reads_as_the_iso_one() {
    type Form = fn(u32, u32, u32) -> String;
    let forms: [Form; 9] = [
        |y, m, d| format!("{m:02}/{d:02}/{:02}", y % 100),
        |y, m, d| format!("{m}/{d}/{y}"),
        |y, m, d| format!("{d:02}/{m:02}/{y}"),
        |y, m, d| format!("{d}/{m}/{:02}", y % 100),
        |y, m, d| format!("{d:02}.{m:02}.{y}"),
        |y, m, d| format!("{d}.{m}.{:02}", y % 100),
        |y, m, d| format!("{d} {} {y}", MONTHS[m as usize - 1]),
        |y, m, d| format!("{d}-{}-{y}", MONTHS[m as usize - 1]),
        |y, m, d| format!("{} {d}, {y}", MONTHS[m as usize - 1]),
    ];
    let mut rng = Rng::new(7);
    for _ in 0..5 {
        let days = days(&mut rng);
        let iso: Vec<String> = days
            .iter()
            .map(|(y, m, d)| format!("{y}-{m:02}-{d:02}"))
            .collect();
        let args = ["line", "-x", "day", "-y", "v", "--stats"];
        let wanted = ok(&args, &table("day", &iso));
        for form in forms {
            let cells: Vec<String> = days.iter().map(|&(y, m, d)| form(y, m, d)).collect();
            assert_eq!(ok(&args, &table("day", &cells)), wanted, "{}", cells[0]);
        }
    }
}

#[test]
fn weeks_and_quarters_read_as_their_first_day() {
    let args = ["line", "--auto", "-x", "d", "-y", "v", "--stats"];
    let same = |written: [&str; 3], iso: [&str; 3]| {
        let cells = |c: [&str; 3]| table("d", &c.map(str::to_string));
        assert_eq!(ok(&args, &cells(written)), ok(&args, &cells(iso)), "{written:?}");
    };
    // Quarters and weeks are placed as their first day and named as written,
    // so the range and the sentence under the title differ from the dates'.
    let placed = |written: [&str; 3], iso: [&str; 3], named: &str| {
        let cells = |c: [&str; 3]| table("d", &c.map(str::to_string));
        let (out, dates) = (ok(&args, &cells(written)), ok(&args, &cells(iso)));
        let rest = |s: &str| s.lines().skip(3).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(rest(&out), rest(&dates), "{written:?}");
        assert!(out.lines().nth(2).is_some_and(|l| l.contains(named)), "{out}");
    };
    let quarters = ["2026-01-01", "2026-07-01", "2027-01-01"];
    placed(["Q1 2026", "Q3 2026", "Q1 2027"], quarters, "in Q3 2026");
    placed(["2026 Q1", "2026 Q3", "2027 Q1"], quarters, "in Q3 2026");
    // ISO week 1 of 2026 starts in 2025.
    placed(
        ["2026-W01", "2026-W14", "2026-W53"],
        ["2025-12-29", "2026-03-30", "2026-12-28"],
        "W14 2026",
    );
    same(
        ["May 2026", "Jun 2026", "Aug 2026"],
        ["2026-05-01", "2026-06-01", "2026-08-01"],
    );
}

#[test]
fn seasons_and_fiscal_years_are_ordered_periods_as_written() {
    type Form = fn(u32) -> String;
    let forms: [Form; 3] = [
        |y| format!("{y}/{:02}", (y + 1) % 100),
        |y| format!("{y}-{:02}", (y + 1) % 100),
        |y| format!("FY{y}"),
    ];
    for form in forms {
        // Shuffled in the file.
        let cells: Vec<String> = [2014, 2011, 2016, 2012, 2015, 2013].map(form).to_vec();
        let out = ok(&["bar", "-x", "Season", "-y", "v", "-w", "70"], &table("Season", &cells));
        let at: Vec<usize> = (2011..=2016)
            .map(|y| out.rfind(&form(y)).expect("written as the file has it"))
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{out}");
        // With no kind named the periods still stand in their order.
        let auto = ok(&["-y", "v", "-w", "70"], &table("Season", &cells));
        let first = auto.rfind(&form(2011)).expect("the first period");
        let last = auto.rfind(&form(2016)).expect("the last period");
        assert!(first < last, "{auto}");
    }
}

#[test]
fn a_column_of_versions_is_no_date() {
    let csv = "version,v\n1.2.10,3\n1.3.11,4\n2.1.12,5\n";
    let out = ok(&["bar", "-x", "version", "-y", "v"], csv);
    assert!(out.contains("1.3.11"), "{out}");
}

#[test]
fn unreadable_dates_are_named_with_two_examples() {
    let csv = "day,words\n13/02/26,5\n02/14/26,6\n15/02/26,7\n";
    for args in [
        &["line", "-x", "day", "-y", "words", "--from", "2026-02-01"][..],
        &["bar", "-x", "day", "-y", "words", "--per", "week"],
        &["line", "-x", "day", "-y", "words", "--mark", "2026-02-14"],
        &["heat", "-x", "day"],
    ] {
        let (code, _, err) = trend(args, csv);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("cannot read day as dates: 13/02/26, 02/14/26"), "{err}");
    }
}

#[test]
fn flags_and_errors_about_x_are_in_iso_dates() {
    let cells: Vec<String> = (1..=20).map(|d| format!("{d:02}.04.2026")).collect();
    let csv = table("datum", &cells);
    let (_, _, err) = trend(&["line", "-x", "datum", "-y", "v", "--mark", "2030-01-01"], &csv);
    assert!(err.contains("2026-04-01 to 2026-04-20"), "{err}");
    ok(&["line", "-x", "datum", "-y", "v", "--mark", "2026-04-05"], &csv);
    ok(&["line", "-x", "datum", "-y", "v", "--from", "2026-04-05"], &csv);
}

#[test]
fn a_date_and_the_clock_beside_it_are_one_moment() {
    let mut rng = Rng::new(11);
    for name in ["time", "Clock", "hour", "uhrzeit"] {
        let (mut split, mut joined) = (format!("datum;{name};v\n"), "datum,v\n".to_string());
        for i in 0..200 {
            let (day, hour, minute) = (10 + i / 20, 6 + rng.below(12), rng.below(60));
            split.push_str(&format!("{day}.04.2026;{hour:02}:{minute:02};1\n"));
            joined.push_str(&format!("2026-04-{day} {hour:02}:{minute:02},1\n"));
        }
        for args in [&["heat"][..], &["bar", "--per", "hour"]] {
            let (a, b) = (ok(args, &split), ok(args, &joined));
            assert!(a.contains("read as one moment"), "{a}");
            let words = |s: &str| {
                let kept = s.split_whitespace().filter(|w| *w != "·");
                kept.collect::<Vec<_>>().join(" ")
            };
            // The note may wrap, so it is taken out of the joined words.
            let a = words(&a).replace(&format!(" datum and {name} read as one moment"), "");
            assert_eq!(a, words(&b), "{args:?}");
        }
    }
}

#[test]
fn a_key_value_log_is_a_table_and_a_bare_heat_map_counts_it() {
    let mut rng = Rng::new(3);
    let mut log = String::new();
    let mut starts = 0;
    for i in 0..400 {
        let (day, hour) = (5 + i / 20, 7 + rng.below(12));
        let word = if rng.below(4) == 0 { "STOP" } else { "START" };
        starts += usize::from(word == "START");
        log.push_str(&format!(
            "2026-10-{day:02} {hour:02}:{:02}:00 bay={} {word} prog=basic token={} water_l={}\n",
            rng.below(60),
            1 + rng.below(3),
            40000 + i,
            80 + rng.below(90),
        ));
    }
    let (code, _, err) = trend(&["bar", "-x", "nosuch"], &log);
    assert_eq!(code, 2);
    for name in ["time (time)", "bay (number)", "prog (text)", "water_l (number)", "event (text)"] {
        assert!(err.contains(name), "{err}");
    }
    let out = ok(&["bar", "-x", "event", "-w", "60"], &log);
    assert!(out.contains(&starts.to_string()), "{out}");
    // START and STOP lines: none of the count is washes until filtered.
    let out = ok(&["heat", "--unit", "washes", "-w", "76"], &log);
    assert!(out.contains("lines by weekday and hour") && !out.contains("washes"), "{out}");
    let said = out.replace('\n', " ");
    assert!(said.contains(&format!("{starts} START, {} other", 400 - starts)), "{out}");
    let one = ok(&["heat", "--unit", "washes", "-w", "76", "--where", "event=START"], &log);
    assert!(one.contains("washes by weekday and hour") && !one.contains("other"), "{one}");
    let total: usize = out
        .lines()
        .filter(|l| ["Mon ", "Tue ", "Wed ", "Thu ", "Fri ", "Sat ", "Sun "].iter().any(|d| l.starts_with(d)) && !l.contains(":"))
        // The hours 7 to 18 that have rows, without the total.
        .flat_map(|l| l.split_whitespace().skip(1).take(12))
        .filter_map(|w| w.parse::<usize>().ok())
        .sum();
    assert_eq!(total, 400, "{out}");
    assert!(!out.contains("water_l"), "{out}");
}

#[test]
fn a_bare_heat_map_takes_no_number_unasked() {
    let mut csv = String::from("when,litres\n");
    for i in 0..300 {
        csv.push_str(&format!("2026-03-{:02} {:02}:00,{}\n", 1 + i / 12, i % 12 + 6, 900 + i));
    }
    let out = ok(&["heat", "-w", "76"], &csv);
    assert!(out.contains("rows by weekday and hour") && !out.contains("litres"), "{out}");
    let out = ok(&["heat", "--sum", "-w", "76"], &csv);
    assert!(out.contains("litres by weekday and hour"), "{out}");
}

#[test]
fn quartiles_of_money_are_written_as_money() {
    for seed in 1..8 {
        let mut rng = Rng::new(seed);
        let scale = [1, 40][seed as usize % 2];
        let mut csv = String::from("amount\n");
        for _ in 0..301 {
            let v = (rng.below(30_000) + 100) * scale;
            csv.push_str(&format!("{}.{:02}\n", v / 100, v % 100));
        }
        let out = ok(&["hist", "--unit", "$", "-w", "90"], &csv);
        let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
        let (_, tail) = said.split_once("between ").or_else(|| said.split_once("runs from ")).unwrap();
        for word in tail.split_whitespace().take(3).filter(|w| w.starts_with('$')) {
            let number = word.trim_start_matches('$').trim_end_matches([';', ',']);
            let cents = number.split_once('.').map_or(0, |(_, c)| c.len());
            let value: f64 = number.replace(',', "").parse().unwrap();
            assert!(cents == 0 || cents == 2 && value < 1000.0, "{word}: {out}");
        }
    }
}

#[test]
fn codes_do_not_name_the_points_of_a_scatter() {
    let table = |name: &dyn Fn(usize) -> String| {
        let mut csv = String::from("lot,height,score\n");
        for i in 0..60 {
            let off = if i == 17 { 400 } else { i * 7 % 11 };
            csv.push_str(&format!("{},{},{}\n", name(i), 100 + i * 3, 50 + i * 3 + off));
        }
        csv
    };
    let args = ["scatter", "-x", "height", "-y", "score", "-w", "76"];
    for code in [
        &|i: usize| format!("L{}", 300 + i),
        &|i: usize| format!("AB{i:04}"),
        &|i: usize| format!("WI-{}", 1000 + i),
    ] as [&dyn Fn(usize) -> String; 3]
    {
        let out = ok(&args, &table(code));
        assert!(!out.contains(&code(17)), "{out}");
    }
    let farm = |i: usize| format!("farm {}", ["a", "b", "c"][i % 3].repeat(1 + i / 3));
    let out = ok(&args, &table(&|i| if i == 17 { "Kiambu".into() } else { farm(i) }));
    assert!(out.contains("Kiambu"), "{out}");
}

#[test]
fn words_after_a_percent_unit_go_in_the_subtitle() {
    let csv = "printer,failed\nA,20.21\nB,11.5\nC,7\n";
    let out = ok(&["bar", "--unit", "% of prints failed", "-w", "76"], csv);
    assert!(out.contains("20.21%") && out.contains("of prints failed"), "{out}");
    assert!(!out.contains("% of"), "{out}");
}

#[test]
fn decimal_commas_beside_a_semicolon_or_a_tab() {
    let mut rng = Rng::new(5);
    for sep in [";", "\t"] {
        for thousands in [false, true] {
            let (mut comma, mut dot) = (format!("n{sep}v\n"), "n,v\n".to_string());
            for i in 0..30 {
                let v = rng.below(if thousands { 4_000_000 } else { 90_000 }) + 100;
                let (whole, cents) = (v / 100, v % 100);
                let grouped = match whole >= 1000 {
                    true => format!("{}.{:03}", whole / 1000, whole % 1000),
                    false => whole.to_string(),
                };
                comma.push_str(&format!("r{i}a{sep}{grouped},{cents:02}\n"));
                dot.push_str(&format!("r{i}a,{whole}.{cents:02}\n"));
            }
            let args = ["bar", "-x", "n", "-y", "v", "-w", "80"];
            assert_eq!(ok(&args, &comma), ok(&args, &dot), "{sep:?}");
        }
    }
    // Three digits after a comma beside a tab still group thousands.
    let out = ok(&["bar", "-w", "60"], "n\tv\na\t1,234\nb\t2,500\n");
    assert!(out.contains("2,500"), "{out}");
}

#[test]
fn records_within_records_repeat_their_parents_fields() {
    let mut rng = Rng::new(9);
    let mut departments = Vec::new();
    let mut spent = Vec::new();
    for (d, name) in ["Camera", "Sound", "Props", "Wardrobe"].iter().enumerate() {
        let mut invoices = Vec::new();
        let mut total = 0;
        for i in 0..3 + rng.below(5) {
            let amount = 100 + rng.below(900);
            total += amount;
            invoices.push(format!(
                r#"{{"invoice_no":"INV-{d}{i}","code":"c{i}","amount":{amount}}}"#
            ));
        }
        spent.push(total);
        departments.push(format!(
            r#"{{"code":{},"department":"{name}","budget":{},"invoices":[{}]}}"#,
            100 + d,
            48000 + d,
            invoices.join(",")
        ));
    }
    let json = format!(
        r#"{{"production":"Salt","departments":[{}]}}"#,
        departments.join(",")
    );
    let (_, _, err) = trend(&["bar", "-x", "nosuch"], &json);
    for name in ["code (number)", "department (text)", "budget (number)", "invoice_no (text)", "invoices.code (text)", "amount (number)"] {
        assert!(err.contains(name), "{err}");
    }
    let out = ok(&["bar", "-x", "department", "-y", "amount", "--sum", "--target", "budget", "-w", "90"], &json);
    for total in spent {
        let grouped = match total >= 1000 {
            true => format!("{},{:03}", total / 1000, total % 1000),
            false => total.to_string(),
        };
        assert!(out.contains(&grouped), "{grouped}: {out}");
    }
    assert!(out.contains("48,000"), "{out}");
}

#[test]
fn a_constant_unit_word_in_a_log_is_no_event() {
    let ping = "2026-12-22 19:00:00 icmp_seq=1 time=18.0 ms\n2026-12-22 19:00:05 icmp_seq=2 time=22.3 ms\n";
    let (_, _, err) = trend(&["bar", "-x", "nosuch"], ping);
    assert!(!err.contains("event"), "{err}");
}

#[test]
fn a_word_that_varies_behind_words_that_do_not_is_the_event() {
    let mut log = String::new();
    for i in 0..30 {
        let word = if i % 3 == 0 { "STOP" } else { "START" };
        log.push_str(&format!(
            "2026-12-22 19:00:{i:02} washer bay controller unit {word} water_l={}\n",
            80 + i
        ));
    }
    let out = ok(&["bar", "-x", "event", "-w", "60"], &log);
    assert!(out.contains("START") && out.contains("STOP") && !out.contains("washer"), "{out}");
}

#[test]
fn a_count_is_named_after_an_event_only_where_every_row_is_one() {
    let csv = |other: bool| {
        let mut csv = String::from("at,event\n");
        for i in 0..200 {
            let event = if other && i % 20 == 0 { "door_retry" } else { "cycle_start" };
            csv.push_str(&format!("2026-11-{:02}T{:02}:00:00,{event}\n", 2 + i % 14, 8 + i % 11));
        }
        csv
    };
    let args = ["heat", "--unit", "cycles started", "-w", "90"];
    let mixed = ok(&args, &csv(true));
    assert!(mixed.contains("rows by weekday and hour") && !mixed.contains("cycles started"), "{mixed}");
    assert!(mixed.replace('\n', " ").contains("190 cycle_start, 10 other"), "{mixed}");
    let one = ok(&args, &csv(false));
    assert!(one.contains("cycles started by weekday and hour") && !one.contains("other"), "{one}");
    // 46 hours hold 3: no one of them is the busiest.
    assert!(!one.contains("busiest"), "{one}");
}
