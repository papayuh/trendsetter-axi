//! Rankings follow the question: the end asked about leads, is lit and is said
//! first (docs/REQUESTS.md, "A ranking").

use trend::cli::{run, Input, Output};

fn trend(args: &[&str], csv: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// The chart as text, and the same with its lines run together.
#[track_caller]
fn chart(args: &str, csv: &str) -> (String, String) {
    let mut all: Vec<&str> = args.split('|').collect();
    all.extend(["--color", "never"]);
    let (code, out, err) = trend(&all, csv);
    assert_eq!(code, 0, "{all:?}: {err}");
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (out, flat)
}

#[track_caller]
fn has(flat: &str, want: &str) {
    assert!(flat.contains(want), "no {want:?} in {flat:?}");
}

/// The names of the bars, top to bottom.
fn order(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| l.contains(['█', '▏', '▎', '▍', '▌', '▋', '▊', '▉']))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

fn sprays() -> String {
    let mut csv = "spray,insects_counted\n".to_string();
    for (name, v) in [("A", 14), ("B", 15), ("C", 2), ("D", 5), ("E", 3), ("F", 17)] {
        for d in [-1, 1] {
            csv.push_str(&format!("{name},{}\n", v + d));
        }
    }
    csv
}

#[test]
fn less_is_better_leads_with_the_least() {
    let (out, flat) = chart("bar|-y|insects_counted|--better|lower|--unit|insects per plot", &sprays());
    has(&flat, "C is best at 2 ");
    assert_eq!(flat.matches("insects per plot").count(), 1, "{out}");
    has(&flat, "smallest first");
    has(&flat, "each bar is the mean of 2 rows");
    assert_eq!(order(&out), ["C", "E", "D", "A", "B", "F"]);
    assert!(!flat.split("by spray").nth(1).unwrap().contains('_'), "{out}");
}

#[test]
fn the_other_words() {
    let csv = "topic,score\nbio,42.5\ngenetics,48.3\ncells,90\n";
    has(&chart("bar", csv).1, "cells is highest at 90.0");
    has(&chart("bar|--lead|lowest", csv).1, "bio is lowest at 42.5");
    has(&chart("bar|--better|higher", csv).1, "cells is best at 90.0");
    has(&chart("bar|--better|lower", csv).1, "bio is best at 42.5");
    let weak = chart("bar|--lead|lowest|--better|higher", csv).1;
    has(&weak, "bio is worst at 42.5");
    has(&weak, "smallest first");
    has(&chart("bar|--lead|highest|--better|lower", csv).1, "cells is worst at 90.0");
}

#[test]
fn names_with_an_order_keep_it() {
    let csv = "month,sales\nJanuary,300\nFebruary,208\nMarch,412\n";
    let (out, flat) = chart("bar|--lead|lowest", csv);
    assert_eq!(order(&out), ["January", "February", "March"]);
    has(&flat, "February is lowest at 208, March highest at 412");
}

#[test]
fn ties_are_said() {
    let csv = "n,v\na,5\nb,5\nc,9\nd,7\n";
    has(&chart("bar|--lead|lowest", csv).1, "a and b are lowest at 5");
}

#[test]
fn two_bars_give_both_and_the_difference() {
    let csv = "variant,rate\nA,3.5\nB,4.1\n";
    has(&chart("bar|--unit|%", csv).1, "B is higher: 4.1% against 3.5% for A");
    has(&chart("bar|--better|higher|--unit|%", csv).1, "B is better: 4.1% against 3.5% for A");
    has(&chart("bar|--better|lower|--unit|%", csv).1, "A is better: 3.5% against 4.1% for B");
}

#[test]
fn counted_rows_and_shares() {
    let mut csv = "ticket,category\n".to_string();
    for (name, k) in [("shipping", 6), ("billing", 3), ("login", 1)] {
        for i in 0..k {
            csv.push_str(&format!("{name}{i},{name}\n"));
        }
    }
    let flat = chart("bar|-x|category", &csv).1;
    has(&flat, "shipping is most common: 6 of 10 rows (60%)");
    has(&flat, "10 rows counted");
    has(&chart("bar|-x|category|--unit|tickets", &csv).1, "6 of 10 tickets (60%)");
    has(&chart("bar|-x|category|--lead|lowest", &csv).1, "login is least common: 1 of 10 rows (10%)");

    let money = "category,usd\nrent,38\nfood,20\nfun,13\ncar,15\nother,14\n";
    has(&chart("bar|--share", money).1, "rent takes 38% of the 100 in all");
}

#[test]
fn a_rate_carries_its_counts_and_names_the_few() {
    let csv = "test,runs,failures\ncheckout,260,38\nlogin,7,1\nexport,400,4\n";
    let flat = chart("bar|-y|failures/runs|--unit|%", csv).1;
    has(&flat, "checkout is highest at 14.6");
    has(&flat, "38 of 260");
    has(&flat, "1 of 7");
}

#[test]
fn over_a_limit() {
    let csv = "svc,ms\napi,900\nweb,700\nbatch,600\ndb,200\n";
    let flat = chart("bar|--target|500|--unit|ms", csv).1;
    has(&flat, "3 of 4 are over the limit of 500 ms: api, web, batch");
    let none = chart("bar|--target|1000", csv).1;
    has(&none, "none is over the limit of 1,000");
}

#[test]
fn a_long_list_keeps_its_leading_end() {
    let mut csv = "city,sales\n".to_string();
    // Names with no order of their own: aa, ab, and so on to 51.
    let name = |i: u8| format!("{}{}", (b'a' + (i - 1) / 26) as char, (b'a' + (i - 1) % 26) as char);
    for i in 1..=51 {
        csv.push_str(&format!("{},{i}\n", name(i)));
    }
    let (out, flat) = chart("bar", &csv);
    assert_eq!(order(&out).len(), 12, "{out}");
    has(&flat, "the other 39 780");
    has(&flat, "by is highest at 51");
    // Means do not add up: the rest is told by its ends.
    let rates = csv.replace("sales", "score");
    let (out, flat) = chart("bar|--lead|lowest", &rates);
    has(&flat, "the other 39 13 to 51");
    assert!(!flat.contains("top 3") && order(&out)[0] == "aa", "{out}");
    // --top is obeyed, and names with an order are never folded.
    // No row stands for the others; the note says what they come to.
    let top = chart("bar|--top|30", &csv).1;
    has(&top, "the other 21: sum 231");
    assert!(!top.contains("the other 21 "), "{top}");
}

#[test]
fn changes_by_improvement() {
    let csv = "page,before,after\ncheckout,412,255\nsearch,210,260\nhome,100,90\ncart,80,70\n";
    let (out, flat) = chart("change|--better|lower|--unit|ms|--levels", csv);
    has(&flat, "3 of 4 improved");
    has(&flat, "most improved first");
    let first = out.lines().find(|l| l.contains("checkout") && l.contains('●')).unwrap();
    let search = out.lines().find(|l| l.contains("search") && l.contains('●')).unwrap();
    assert!(out.find(first) < out.find(search));
    has(&chart("change", csv).1, "1 of 4 rose");
    has(&chart("change|--better|lower|--lead|highest", csv).1, "1 of 4 worsened");
}

#[test]
fn ranges_lead_with_the_end_asked_about() {
    let csv = "api,p50,p95\na,10,90\nb,20,40\nc,30,200\n";
    let flat = chart("range|--better|lower", csv).1;
    has(&flat, "b has the best p95, 40");
    has(&flat, "lowest p95 first");
}

#[test]
fn periods_pick_the_end_asked_about() {
    let mut csv = "date,id\n".to_string();
    // Monday Mar 2 2026 on: 3, 1 and 5 rows a week.
    for (day, k) in [(2, 3), (9, 1), (16, 5)] {
        for i in 0..k {
            csv.push_str(&format!("2026-03-{:02},r{day}{i}\n", day + i));
        }
    }
    has(&chart("bar|-x|date|--per|week", &csv).1, "9 rows in 3 weeks");
    has(&chart("bar|-x|date|--per|week|--lead|lowest", &csv).1, "least 1 in the week of Mar 9");
}

#[test]
fn wrong_combinations_say_how_to_fix_them() {
    let csv = "date,v\n2026-01-01,1\n2026-01-02,2\n";
    for (args, want) in [
        (vec!["--lead", "top"], "use --lead highest or lowest"),
        (vec!["--better", "less"], "use --better higher or lower"),
    ] {
        let (code, _, err) = trend(&args, csv);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
    // The two flags describe the question: a kind with no use for them draws as it would without.
    let (code, plain, _) = trend(&["line"], csv);
    let (with, asked, _) = trend(&["line", "--better", "lower", "--lead", "lowest"], csv);
    assert_eq!((code, with), (0, 0));
    assert_eq!(plain, asked);
}

/// A small generator: the same numbers on every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn says_apart(values: &[f64]) -> bool {
    let mut csv = "name,v\n".to_string();
    for (i, v) in values.iter().enumerate() {
        csv.push_str(&format!("n{}x,{v:.3}\n", (b'a' + i as u8) as char));
    }
    chart("bar|-w|120", &csv).1.contains("stand apart")
}

#[test]
fn standing_apart_is_rare_by_chance_and_found_where_it_is_there() {
    let mut random = Random(7);
    // By chance one gap is most of the range in some short lists, more
    // rarely the longer they are.
    for (n, most) in [(8, 30), (12, 9), (18, 3)] {
        let chance = (0..300)
            .filter(|_| says_apart(&(0..n).map(|_| 100.0 * random.next()).collect::<Vec<_>>()))
            .count();
        assert!(chance <= most, "{n}: {chance} of 300 random sets");
        assert!(!says_apart(&(0..n).map(|i| i as f64).collect::<Vec<_>>()));
        let two = (0..100)
            .filter(|_| {
                let low = n / 2;
                let of = |i: usize, r: f64| if i < low { r * 10.0 } else { 80.0 + r * 10.0 };
                says_apart(&(0..n).map(|i| of(i, random.next())).collect::<Vec<_>>())
            })
            .count();
        // One fact to a headline: that a group stands apart is left to the bars.
        assert_eq!(two, 0, "{n}");
    }
    // Never of four or fewer, nor of one alone.
    assert!(!says_apart(&[1.0, 2.0, 90.0, 91.0]));
    assert!(!says_apart(&[1.0, 2.0, 3.0, 4.0, 90.0]));
}

fn rows(names: &[(&str, usize, f64)], head: &str) -> String {
    let mut csv = format!("{head}\n");
    for &(name, n, v) in names {
        for _ in 0..n {
            csv.push_str(&format!("{name},{v}\n"));
        }
    }
    csv
}

#[test]
fn best_and_worst_are_never_judged_by_totals() {
    let csv = rows(&[("often", 9, 10.0), ("seldom", 2, 20.0), ("rare", 2, 30.0)], "route,cost");
    let flat = chart("bar|-x|route|-y|cost|--better|lower", &csv).1;
    has(&flat, "often is best at 10");
    has(&flat, "each bar is the mean of 2 to 9 rows");
    let flat = chart("bar|-x|route|-y|cost|--better|lower|--sum", &csv).1;
    has(&flat, "seldom is best at 40");
    has(&flat, "each bar is the total of 2 to 9 rows");
}

#[test]
fn times_taken_are_averaged() {
    for (head, unit) in [("route,door_to_door_min", ""), ("route,wait_sec", ""), ("route,duration", ""), ("route,took", "min")] {
        let csv = rows(&[("a", 4, 10.0), ("b", 2, 20.0)], head);
        let y = head.split_once(',').unwrap().1;
        let mut args = format!("bar|-x|route|-y|{y}");
        if !unit.is_empty() {
            args.push_str(&format!("|--unit|{unit}"));
        }
        has(&chart(&args, &csv).1, "each bar is the mean of 2 to 4 rows");
    }
    let csv = rows(&[("a", 4, 10.0), ("b", 2, 20.0)], "route,sales");
    // Any other column is averaged too, and the note names the flag that adds.
    has(&chart("bar|-x|route|-y|sales", &csv).1, "each bar is the mean of 2 to 4 rows; --sum adds them up");
    has(&chart("bar|-x|route|-y|sales|--sum", &csv).1, "each bar is the total of 2 to 4 rows");
}

#[test]
fn one_target_for_a_name_is_counted_once() {
    let csv = "team,cost_usd,team_budget_usd\nData,70,100\nData,45,100\nOps,40,50\nOps,20,50\nWeb,10,90\nWeb,20,90\n";
    let (out, flat) = chart("bar|--sum|-x|team|-y|cost_usd|--target|team_budget_usd|--unit|$", csv);
    has(&flat, "2 of 3 are over their budget: Ops by $10 (20%), Data by $15 (15%)");
    has(&flat, "furthest over budget first");
    has(&flat, "the budget is the same on every row of a team and is counted once");
    assert!(!out.contains("team_budget"), "{out}");
    assert!(out.find("\n Ops").unwrap() < out.find("\nData").unwrap(), "{out}");
    // A target that differs from row to row is added up like the amounts.
    let csv = "team,cost,target\nData,70,50\nData,45,60\nOps,40,30\nOps,20,35\n";
    let flat = chart("bar|--sum|-x|team|-y|cost|--target|target", csv).1;
    has(&flat, "1 of 2 is over their target: Data by 5 (4.5%)");
    assert!(!flat.contains("counted once"), "{flat}");
    let csv = "team,cost,target\nData,1,9\nOps,2,9\n";
    has(&chart("bar|--sum|-x|team|-y|cost|--target|target|--lead|lowest", csv).1, "none of 2 is over their target");
}

/// 2026-03-02 was a Monday.
fn orders() -> String {
    let mut csv = "date,time,total\n".to_string();
    // Two Mondays of 4 rows; a Tuesday of 2 and one with none.
    let days = [(2, 4, 9), (3, 2, 9), (4, 6, 17), (5, 3, 17), (6, 3, 17), (7, 3, 17), (8, 3, 17), (9, 4, 9), (11, 1, 17)];
    for (day, n, hour) in days {
        for _ in 0..n {
            csv.push_str(&format!("2026-03-{day:02},{hour:02}:15,3\n"));
        }
    }
    csv
}

#[test]
fn an_average_day_of_each_weekday() {
    let csv = orders();
    let flat = chart("bar|-x|date|--per|weekday|--lead|lowest", &csv).1;
    has(&flat, "Tuesday is lowest: 1.0 rows on an average Tuesday (2 Tuesdays)");
    has(&flat, "Mar 2 to Mar 11");
    has(&flat, "2 Mondays, 2 Tuesdays, 2 Wednesdays, 1 Thursday");
    has(&flat, "1 day with no rows counted as zero");
    let flat = chart("bar|-x|date|-y|total|--per|weekday|--sum|--unit|$", &csv).1;
    has(&flat, "Monday is highest: $12.00 on an average Monday ($24.00 over 2)");
    let flat = chart("bar|-x|date|-y|total|--per|weekday", &csv).1;
    has(&flat, "mean total by weekday");
}

#[test]
fn rows_in_each_hour_of_an_average_day() {
    let flat = chart("bar|--per|hour", &orders()).1;
    // 10 rows at nine over the ten days of the file.
    has(&flat, "17:00 is highest: 1.9 rows in that hour on an average day (10 days)");
    has(&flat, "1.0");
    // The clock beside the date is part of the moment.
    let flat = chart("bar|-x|date|--per|hour", &orders()).1;
    has(&flat, "date and time read as one moment");
    let dates = "date,v\n2026-03-02,1\n2026-03-03,2\n";
    let (code, _, err) = trend(&["bar", "-x", "date", "--per", "hour"], dates);
    assert_eq!(code, 2);
    assert!(err.contains("carry no hour"), "{err}");
}

#[test]
fn every_dot_is_where_its_value_maps_to() {
    let mut random = Random(5);
    for seed in 0..120 {
        let base = 10f64.powf(random.next() * 7.0 - 1.0);
        let wide = 0.001 + random.next() * 0.09;
        let n = 3 + (random.next() * 15.0) as usize;
        let mut csv = "name,v\n".to_string();
        for i in 0..n {
            csv.push_str(&format!("n{i},{}\n", base * (1.0 - wide * random.next())));
        }
        let width = 40 + (random.next() * 160.0) as usize;
        let table = trend::data::load::parse_str(&csv, "test.csv").unwrap();
        let options = trend::chart::Options { width, ..Default::default() };
        let spec = trend::chart::bar::BarSpec { name: 0, value: Some(1), sort: true };
        let (frame, meta) = trend::chart::bar::render(&table, &spec, &options).unwrap();
        let plain = frame.to_plain();
        let context = format!("seed {seed} width {width}\n{csv}{plain}");
        let (low, high) = meta.axis.unwrap_or_else(|| panic!("no axis: {context}"));
        let lines: Vec<Vec<char>> = plain.lines().map(|l| l.chars().collect()).collect();
        for bar in &meta.bars {
            assert!(low <= bar.value && bar.value <= high, "{context}");
            let at = lines[bar.row].iter().position(|&c| c == '●').unwrap() - meta.zero;
            let exact = (bar.value - low) / (high - low) * meta.cells as f64;
            assert!((exact - (at as f64 + 0.5)).abs() <= 0.5 + 1e-6 + 0.5 / 2.0, "{at} {exact} {context}");
        }
    }
}

#[test]
fn dots_only_where_bars_from_zero_would_look_alike() {
    let close = "name,v\na,90\nb,95\nc,100\n";
    let apart = "name,v\na,89\nb,95\nc,100\n";
    has(&chart("bar", close).1, "axis from 90 to 100, not from zero");
    for (args, csv) in [
        ("bar", apart),
        ("bar|--bars", close),
        ("bar|--share", close),
        ("bar|--target|95", close),
        ("bar", "name,v\na,95\nb,100\n"),
        ("bar", "name\na\nb\nc\na\nb\nc\n"),
    ] {
        let out = chart(args, csv).0;
        assert!(!out.contains('●') && !out.contains("not from zero"), "{args}: {out}");
    }
}

#[test]
fn a_percent_of_rows_from_a_yes_no_column() {
    let mut csv = "topic,correct\n".to_string();
    for (topic, no, yes) in [("bio", 23, 17), ("eco", 1, 9)] {
        csv.push_str(&format!("{topic},no\n").repeat(no));
        csv.push_str(&format!("{topic},yes\n").repeat(yes));
    }
    let flat = chart("bar|-x|topic|-y|correct=no", &csv).1;
    has(&flat, "percent of rows where correct is no");
    has(&flat, "bio is higher: 57.5% (23 of 40) against 10.0% for eco");
    has(&flat, "eco has only 10 rows");
    let (code, _, err) = trend(&["bar", "-x", "topic", "-y", "correct=maybe"], &csv);
    assert_eq!(code, 2);
    assert!(err.contains("never 'maybe'") && err.contains("its values: no, yes"), "{err}");
    let (code, _, err) = trend(&["bar", "-x", "topic", "-y", "correct=no", "--sum"], &csv);
    assert_eq!(code, 2);
    assert!(err.contains("cannot be added up"), "{err}");
}

#[test]
fn a_long_list_says_what_its_bars_hold() {
    let mut csv = "account,revenue\n".to_string();
    for i in 1..=30u8 {
        let name = [b'k' + i % 7, b'a' + i % 26, b'q'].map(char::from);
        csv.push_str(&format!("{},{i}\n", String::from_iter(name)));
    }
    // 19 to 30 are drawn, 1 to 18 add up to 171.
    has(&chart("bar", &csv).1, "the other 18 171");
}

#[test]
fn a_rate_over_repeated_names_is_one_sum_over_the_other() {
    // One day of 1 run that failed weighs as one run, not as a whole day.
    let csv = "job,runs,failed\ne2e,99,9\ne2e,1,1\nlint,50,1\nlint,50,1\n";
    let flat = chart("bar|-x|job|-y|failed/runs|--unit|%", csv).1;
    has(&flat, "e2e is higher: 10.0% (10 of 100) against");
    has(&flat, "each rate is its failed over its runs, added up over 2 rows");
    has(&chart("bar|-x|job|-y|failed/runs", csv).1, "e2e is higher: 0.1");
    let flat = chart("bar|-x|job|-y|failed/runs|--unit|%|--mean", csv).1;
    has(&flat, "e2e is higher: 54.55%");
    has(&flat, "each bar is the mean of 2 rows");
    let days = "date,runs,failed\n2026-03-02,99,9\n2026-03-03,1,1\n2026-03-09,50,1\n";
    let flat = chart("bar|-x|date|-y|failed/runs|--unit|%|--per|week", days).1;
    has(&flat, "10%");
    assert!(!flat.contains("54.5"), "{flat}");
}

#[test]
fn spending_is_ranked_by_size_with_its_sign() {
    let csv = "kind,amount\nrent,-18835.2\ncar,-814.54\nhealth,-814.96\nfood,-8528.6\n";
    let (out, flat) = chart("bar|-x|kind|-y|amount|--unit|$|--share", csv);
    has(&flat, "rent is largest at −$18,835, 65% of the total");
    has(&flat, "every amount is negative: bars show their size");
    assert!(!out.contains('k') || out.contains("kind"), "{out}");
    assert_eq!(order(&out), ["rent", "food", "health", "car"]);
    let flat = chart("bar|-x|kind|-y|0-amount|--unit|$", csv).1;
    has(&flat, "rent is highest at $18,835");
    has(&flat, "$815");
    // Not money: signed values stay as they are.
    assert!(!chart("bar|-x|kind|-y|amount", csv).1.contains("by size"));
}

#[test]
fn a_fiscal_year_is_not_a_quantity() {
    let csv = "Fiscal Year,loans\n2015,10\n2016,20\n2017,15\n2018,30\n";
    for args in ["bar|-x|Fiscal Year|-y|loans", "line|-x|Fiscal Year|-y|loans"] {
        let out = chart(args, csv).0;
        assert!(out.contains("2016") && !out.contains("2,016"), "{out}");
    }
}

#[test]
fn a_change_is_drawn_as_the_change() {
    let csv = "shop,a,b\nup,100,150\nbig,1000,1200\ndown,100,80\n";
    let (out, flat) = chart("change|-x|shop|-y|a,b", csv);
    has(&flat, "percent change · largest rise first");
    has(&flat, "2 of 3 rose, up most by percent (100 to 150)");
    has(&flat, "+50% 100 → 150");
    let row = |name: &str| out.lines().find(|l| l.trim_start().starts_with(name)).unwrap().to_string();
    let zero = |l: &str| l.chars().position(|c| c == '┃').unwrap();
    let filled = |l: &str, right: bool| {
        let at = zero(l);
        l.chars().enumerate().filter(|&(i, c)| "█▉▊▋▌▍▎▏▐".contains(c) && (i > at) == right).count()
    };
    assert!(filled(&row("up"), true) > filled(&row("big"), true), "{out}");
    assert!(filled(&row("down"), false) > 0 && filled(&row("down"), true) == 0, "{out}");
    let levels = chart("change|-x|shop|-y|a,b|--levels", csv).0;
    assert!(levels.contains('○') && !levels.contains('┃'), "{levels}");
    let flat = chart("change|-x|shop|-y|a,b", "shop,a,b\np,0,5\nq,10,4\n").1;
    has(&flat, "change in amounts: a percent needs a value above zero before");
}

#[test]
fn a_few_values_each_are_told_by_the_typical_one_and_the_spread() {
    let mut random = Random(9);
    for seed in 0..80 {
        let mut csv = "runner,seconds\n".to_string();
        let mut groups = Vec::new();
        for g in 0..2 + (random.next() * 5.0) as usize {
            let n = 1 + (random.next() * 60.0) as usize;
            let level = 100.0 + 300.0 * random.next();
            let mut values: Vec<f64> = (0..n).map(|_| (level * (0.5 + random.next())).round()).collect();
            for v in &values {
                csv.push_str(&format!("r{g},{v}\n"));
            }
            values.sort_by(f64::total_cmp);
            groups.push((format!("r{g}"), values));
        }
        let (out, flat) = chart("range|-x|runner|-y|seconds|--better|lower|--stats|-w|100", &csv);
        assert!(!flat.contains("p95") && !flat.contains("p99"), "{out}");
        for (name, v) in &groups {
            let at = |p: f64| {
                let h = (v.len() - 1) as f64 * p;
                let (i, part) = (h as usize, h.fract());
                v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * part
            };
            let line = out.lines().find(|l| l.starts_with(&format!("{name}: n="))).unwrap();
            for (head, want) in [("min", at(0.0)), ("q1", at(0.25)), ("median", at(0.5)), ("q3", at(0.75)), ("max", at(1.0))] {
                let said = line.split_once(&format!(" {head}=")).unwrap().1.split(' ').next().unwrap();
                let said: f64 = said.replace(',', "").parse().unwrap();
                assert!((said - want).abs() < 1e-6 * want + 1e-6, "seed {seed} {head}: {line}");
            }
        }
    }
    // A hundred values each and no question: the tail, as before.
    let mut csv = "runner,seconds\n".to_string();
    for i in 0..200 {
        csv.push_str(&format!("r{},{i}\n", i % 2));
    }
    has(&chart("range|-x|runner|-y|seconds", &csv).1, "p99");
    assert!(!chart("range|-x|runner|-y|seconds|--lead|lowest", &csv).1.contains("p99"));
}

#[test]
fn counted_periods_say_whether_there_are_more_than_before() {
    let mut csv = "when\n".to_string();
    // Eight a month, then four: January to August, and one row in September.
    for (month, n) in [(1, 8), (2, 8), (3, 8), (4, 8), (5, 4), (6, 4), (7, 4), (8, 4), (9, 1)] {
        for day in 0..n {
            csv.push_str(&format!("2025-{month:02}-{:02}\n", 1 + day * 3));
        }
    }
    csv.push_str("2025-08-31\n");
    let flat = chart("bar|--per|month|--unit|visits", &csv).1;
    has(&flat, "visits a month over the last");
    has(&flat, "fewer");
    assert!(!flat.contains("rows"), "{flat}");
}

/// `amount` on each day of March 2026 from the 2nd (a Monday).
fn march(days: u32) -> String {
    let mut csv = "date,amount\n".to_string();
    for d in 2..2 + days {
        csv.push_str(&format!("2026-03-{d:02},{}\n", if d % 7 == 3 { 10 } else { 100 + d }));
    }
    csv
}

#[test]
fn totals_of_weekdays_where_each_comes_as_often() {
    let week = "bar|-y|amount|--per|weekday|--sum|--lead|lowest|--better|higher|--unit|$";
    let (_, flat) = chart(week, &march(14));
    has(&flat, "total of the 2 of each weekday");
    has(&flat, "Tuesday is worst: $20 over the 2 Tuesdays ($10 a day)");
    // A target is for a day: the bars stay average days.
    let (_, flat) = chart(&format!("{week}|--target|150"), &march(14));
    assert!(!flat.contains("total of"), "{flat}");
    // Nine days: Mondays and Tuesdays twice, the rest once.
    let (_, flat) = chart(week, &march(9));
    has(&flat, "an average Monday, Tuesday and so on");
    has(&flat, "on an average Tuesday ($20.00 over 2)");
    assert!(!flat.contains("total of"), "{flat}");
}

fn yields(a: &[f64], b: &[f64]) -> String {
    let mut csv = "plot,yield\n".to_string();
    for (name, values) in [("north", a), ("south", b)] {
        for v in values {
            csv.push_str(&format!("{name},{v}\n"));
        }
    }
    csv
}

#[test]
fn medians_inside_each_others_half_are_not_clearly_apart() {
    let base: Vec<f64> = (0..21).map(|i| 10.0 + f64::from(i)).collect();
    let moved = |by: f64| base.iter().map(|v| v + by).collect::<Vec<f64>>();
    let range = "range|-x|plot|-y|yield|--better|higher";
    let (out, flat) = chart(range, &yields(&base, &moved(2.0)));
    has(&flat, "south and north are not clearly apart: typically 20 to 22");
    assert!(!flat.contains("overlap"), "{flat}");
    has(&out.split_whitespace().collect::<Vec<_>>().join(" "), "typical mean middle half values");
    // Half of the values still overlap, but a median lies outside.
    let (_, flat) = chart(range, &yields(&base, &moved(8.0)));
    has(&flat, "8 more than north, the next");
    assert!(!flat.contains("apart"), "{flat}");
}

#[test]
fn drawn_notes_name_no_flag() {
    let csv = "k,v\na,1\na,1\na,1\na,1\nb,5\nc,2\n";
    for extra in ["|--sum", "|--share"] {
        let (_, flat) = chart(&format!("bar|-y|v{extra}"), csv);
        has(&flat, "each bar is the total of 1 to 4 rows");
        assert!(!flat.contains("--"), "{flat}");
    }
}

#[test]
fn percents_stand_in_one_column_at_the_right() {
    let (out, _) = chart("bar|--share|-w|60", "k,v\na,900\nb,80\nc,20\n");
    let ends: Vec<usize> =
        out.lines().filter(|l| l.ends_with('%')).map(|l| l.chars().count()).collect();
    assert_eq!(ends, [60, 60, 60], "{out}");
}

#[test]
fn before_and_after_share_a_precision() {
    let csv = "shop,last,now\na,1197500,1204900\nb,1320000,1460000\nc,2140000,2240000\n";
    let (_, flat) = chart("change|-x|shop|-y|last,now|--unit|$", csv);
    has(&flat, "$1.198M → $1.205M");
    has(&flat, "$1.32M → $1.46M");
}

#[test]
fn a_targets_column_is_headed_by_its_word() {
    let csv = "team,spent,team_monthly_budget\na,12,10\nb,8,10\n";
    let (out, flat) = chart("bar|-x|team|-y|spent|--target|team_monthly_budget", csv);
    has(&flat, "┃ budget");
    let head = out.lines().find(|l| l.contains('┃') && l.contains("over")).unwrap_or("");
    assert!(!head.contains("monthly"), "{out}");
}

#[test]
fn a_tiny_ratio_is_said_per_thousand() {
    let csv = "model,range_km,price\na,100,2000\nb,60,3000\n";
    let ask = "bar|-x|model|-y|range_km/price|--unit|km per $";
    let (_, flat) = chart(ask, csv);
    has(&flat, "km per $1,000");
    has(&flat, "a is higher: 50.0 km per $1,000 against 20.0 for b");
    let (_, flat) = chart(&format!("{ask}|--stats"), csv);
    has(&flat, "values are km per $1,000: the ratio × 1,000");
    let errors = "model,errors,requests\na,3,100000\nb,1,90000\n";
    let (_, flat) = chart("bar|-x|model|-y|errors/requests|--unit|errors per request", errors);
    has(&flat, "errors per 1,000,000 requests");
    // At 0.1 and above nothing is scaled.
    let (_, flat) = chart(ask, "model,range_km,price\na,100,900\nb,60,3000\n");
    assert!(!flat.contains("1,000"), "{flat}");
}

fn yearly(n: i32) -> String {
    let mut csv = "year,crop,notes\n".to_string();
    for i in 0..n {
        let note = if i == 4 { "new orchard planted" } else { "" };
        csv.push_str(&format!("{},{},{note}\n", 2000 + i, 100 + i * 10));
    }
    csv
}

#[test]
fn a_short_series_asked_as_a_line_is_columns() {
    for n in [6, 15] {
        let (out, flat) = chart("line|--auto|-x|year|-y|crop|-w|100", &yearly(n));
        has(&flat, "new orchard planted");
        has(&flat, "marks: the notes column");
        has(&flat, "rose");
        assert!(out.contains('█') && out.contains("100"), "{out}");
    }
    // More points, a style and several series stay lines.
    let (out, _) = chart("line|--auto|-x|year|-y|crop", &yearly(16));
    assert!(!out.contains('█'), "{out}");
    let (out, _) = chart("line|--auto|-x|year|-y|crop|--style|stroke", &yearly(6));
    assert!(!out.contains('█'), "{out}");
    let (out, _) = chart("line|--auto|-x|year|-y|a,b", "year,a,b\n2000,1,5\n2001,2,4\n2002,3,3\n");
    assert!(!out.contains('█'), "{out}");
    // A mark with no room over its column is a note under the plot.
    let long = "year|=|2001";
    let label = "a label far too long to stand over one of the columns";
    let (_, flat) = chart(
        &format!("line|--auto|-x|year|-y|crop|--mark|{}={label}", &long[long.len() - 4..]),
        &yearly(6),
    );
    has(&flat, &format!("2001: {label}"));
}

/// Twelve weeks from Monday June 1st 2026: `early` rows in each of the first
/// six, `late` in each of the others.
fn weeks(early: usize, late: usize) -> String {
    let mut csv = "date,id\n".to_string();
    for week in 0..12 {
        let day = trend::time::DateTime::from_ms(
            trend::time::DateTime::date(2026, 6, 1).to_ms() + week * 7 * 86_400_000,
        );
        let rows = if week < 6 { early } else { late };
        for i in 0..rows {
            let d = trend::time::DateTime::from_ms(day.to_ms() + (i as i64 % 7) * 86_400_000);
            csv.push_str(&format!("{}-{:02}-{:02},{week}-{i}\n", d.year, d.month, d.day));
        }
    }
    csv
}

#[test]
fn a_mark_on_bars_compares_the_two_sides() {
    let ask = "bar|-x|date|--per|week|--better|lower|--mark";
    let (out, flat) = chart(&format!("{ask}|2026-07-13=later bell"), &weeks(20, 10));
    has(&flat, "20 rows a week before Jul 13 (later bell), 10 from then on: 50% fewer: better");
    has(&out, "later bell");
    let (_, flat) = chart(&format!("{ask}|2026-07-13=later bell"), &weeks(10, 20));
    has(&flat, "100% more: worse");
    // Inside a week, that week is on neither side.
    let (_, flat) = chart(&format!("{ask}|2026-07-15=later bell"), &weeks(20, 10));
    has(&flat, "before the week of Jul 15 (later bell)");
    // Rows have the rule in a row of its own.
    let (out, _) = chart(&format!("{ask}|2026-07-13=later bell|--share"), &weeks(20, 10));
    assert!(out.lines().any(|l| l.starts_with("── Jul 13 · later bell")), "{out}");
}

#[test]
fn amounts_below_zero_are_sizes_with_or_without_a_unit() {
    let csv = "kind,amount\nrent,-18835.00\nfood,-814.54\ngym,-814.96\nfee,-85.00\n";
    let (_, flat) = chart("bar|--share", csv);
    has(&flat, "rent is largest at −18,835, 92% of the total");
    has(&flat, "−85 0.4%");
    assert!(!flat.contains("5k"), "{flat}");
    let months = "date,amount\n2026-01-05,-10\n2026-02-05,-30\n2026-03-05,-20\n";
    let (_, flat) = chart("bar|-x|date|-y|amount|--per|month|--sum|--unit|$", months);
    has(&flat, "every amount is negative: bars show their size");
    has(&flat, "rose in size 100% from −$10");
}

#[test]
fn a_rate_has_every_bars_counts_in_a_column() {
    let mut csv = "job_id,printer,status\n".to_string();
    for i in 0..60 {
        let (name, failed) = if i % 2 == 0 { ("hal", i % 4 == 0) } else { ("tars", i % 10 == 1) };
        csv.push_str(&format!("{},{name},{}\n", 100 + i, if failed { "failed" } else { "done" }));
    }
    let (out, flat) = chart("bar|-x|printer|-y|status=failed|-w|72", &csv);
    has(&flat, "failed of jobs");
    let held: Vec<&str> = out.lines().filter(|l| l.ends_with(" of 30")).collect();
    assert_eq!(held.len(), 2, "{out}");
    assert!(held.iter().all(|l| l.chars().count() == 72), "{out}");
}

#[test]
fn a_period_without_rows_among_full_ones_is_left_out() {
    let mut csv = "date,id\n".to_string();
    // Mondays of June and July 2026; nothing in the week of Jun 22.
    let weeks = ["06-01", "06-08", "06-15", "06-29", "07-06", "07-13"];
    for (w, day) in weeks.iter().enumerate() {
        for i in 0..20 {
            csv.push_str(&format!("2026-{day},{w}-{i}\n"));
        }
    }
    let (out, flat) = chart("bar|-x|date|--per|week|--better|lower", &csv);
    has(&flat, "has no rows and is left out");
    has(&flat, "the week of Jun 22");
    assert!(!flat.contains("best 0") && !flat.contains("fewest 0"), "{out}");
    has(&flat, "–");
    // Among periods of few rows a period of none is a count like any other.
    let few: String = csv.lines().filter(|l| l.ends_with("-0") || l.ends_with("id") || l.ends_with("-1")).map(|l| format!("{l}\n")).collect();
    let (_, flat) = chart("bar|-x|date|--per|week", &few);
    assert!(!flat.contains("left out"), "{flat}");
}

#[test]
fn seasons_and_quarters_asked_as_a_line_are_columns() {
    let mut seasons = "season,crowd\n".to_string();
    for y in 2011..2026 {
        seasons.push_str(&format!("{y}/{:02},{}\n", (y + 1) % 100, 1000 + (y - 2011) * 100));
    }
    for w in ["76", "120"] {
        let (out, _) = chart(&format!("line|--auto|-x|season|-y|crowd|-w|{w}"), &seasons);
        assert!(out.contains('█') && out.contains("11/"), "{out}");
    }
    let quarters = "quarter,sales\nQ3 2025,5\nQ4 2025,8\nQ1 2026,6\nQ2 2026,9\n";
    let (out, flat) = chart("line|--auto|-x|quarter|-y|sales", quarters);
    assert!(out.contains('█'), "{out}");
    has(&flat, "Q3 Q4 Q1 Q2 2025 2026");
}

#[test]
fn money_has_two_decimals_or_none() {
    let months = "date,amount\n2026-01-05,-813.6\n2026-02-05,-30\n2026-03-05,-20.25\n";
    let (_, flat) = chart("bar|-x|date|-y|amount|--per|month|--sum|--unit|$", months);
    has(&flat, "−$813.60");
    has(&flat, "−$30.00");
}

#[test]
fn a_typical_value_and_its_half_are_told_without_brackets() {
    let mut csv = "tyre,loss\n".to_string();
    for (name, base) in [("Hartwick Pro TL", 100), ("Corvane Strada 28", 130)] {
        for i in 0..8 {
            csv.push_str(&format!("{name},{}\n", f64::from(base + i) / 10.0));
        }
    }
    let (out, flat) = chart("range|-x|tyre|-y|loss|--better|lower|--unit|W|-w|80", &csv);
    has(&flat, "typically 10.35 W, 3.00 less than Corvane Strada 28, the next");
    assert!(!flat.contains('(') || flat.contains("(median)"), "{out}");
    assert!(!flat.contains("only"), "{out}");
}

/// Jobs of two printers: `reason` is filled in on failed ones only, and in the
/// JSON lines it first appears after `first` rows.
fn jobs(first: usize, on_done: usize) -> String {
    let mut lines = String::new();
    for i in 0..200 {
        let printer = if i % 2 == 0 { "hal" } else { "tars" };
        let failed = i >= first && (i % 4 == 0 || i % 10 == 1);
        let reason = match (failed, printer) {
            (true, "hal") if i % 3 != 0 => Some("bed adhesion"),
            (true, "tars") if i % 3 != 0 => Some("clogged nozzle"),
            (true, "tars") => Some("layer shift"),
            _ => (!failed && i % 2 == 1 && i < on_done).then_some("test print"),
        };
        let status = if failed { "failed" } else { "done" };
        let reason = reason.map_or(String::new(), |r| format!(",\"reason\":\"{r}\""));
        lines.push_str(&format!(
            "{{\"job\":{},\"printer\":\"{printer}\",\"status\":\"{status}\"{reason}}}\n",
            1000 + i
        ));
    }
    lines
}

#[test]
fn the_reasons_of_a_rate_are_noted() {
    let ask = "bar|-x|printer|-y|status=failed";
    // The key comes first at row 60 or later, and is a column all the same.
    let data = jobs(60, 0);
    assert!(!data.lines().take(50).any(|l| l.contains("reason")));
    let (out, flat) = chart(ask, &data);
    let rows: Vec<&str> = data.lines().collect();
    let count = |of: &[&str]| rows.iter().filter(|l| of.iter().all(|o| l.contains(o))).count();
    let failed = count(&["failed"]);
    let none = failed - count(&["\"reason\""]);
    has(&flat, "reason, where status is failed: ");
    has(&flat, &format!("bed adhesion {}", count(&["bed adhesion"])));
    has(&flat, &format!("; {none} give none"));
    let hal = count(&["failed", "\"hal\""]);
    has(&flat, &format!("hal: bed adhesion {} of {hal}", count(&["bed adhesion"])));
    assert!(!flat.contains("--"), "{out}");
    // Filled in among the others too, it says nothing of the failed ones.
    let (_, flat) = chart(ask, &jobs(60, 200));
    assert!(!flat.contains("reason"), "{flat}");
    // Nor does a file without such a column get a line.
    let plain: String = data.lines().map(|l| format!("{}}}\n", l.split(",\"reason").next().unwrap_or(l).trim_end_matches('}'))).collect();
    let (_, flat) = chart(ask, &plain);
    assert!(!flat.contains("where status is failed:"), "{flat}");
}

#[test]
fn quarters_and_weeks_are_named_as_the_file_writes_them() {
    // Each case: x, the rows, the labels and the period of the highest value.
    let cases = [
        ("quarter", "Q3 2025,5\nQ4 2025,9\nQ2 2026,6\nQ3 2026,7\n", "Q3 Q4 Q1 Q2 Q3 2025 2026", "Q4 2025"),
        ("quarter", "2025-Q3,5\n2025-Q4,9\n2026-Q2,6\n2026-Q3,7\n", "Q3 Q4 Q1 Q2 Q3 2025 2026", "Q4 2025"),
        ("week", "2026-W14,5\n2026-W15,9\n2026-W16,6\n2026-W18,4\n", "W14 W15 W16 W17 W18 2026", "W15 2026"),
    ];
    for (x, rows, labels, high) in cases {
        let csv = format!("{x},sales\n{rows}");
        for kind in ["bar", "line|--auto"] {
            for width in [60, 76, 120] {
                let (out, flat) = chart(&format!("{kind}|-x|{x}|-y|sales|-w|{width}"), &csv);
                has(&flat, labels);
                has(&flat, high);
                // The period the file has no row for keeps its place.
                has(&flat, "–: no value (1)");
                for month in ["Jan", "Mar", "Apr", "Jul", "Oct"] {
                    assert!(!out.contains(month), "{out}");
                }
            }
        }
    }
}

#[test]
fn a_quarter_of_each_year_is_a_yearly_series_of_quarters() {
    let csv = "quarter,sales\nQ1 2022,4\nQ1 2023,9\nQ1 2024,5\nQ1 2025,8\n";
    for kind in ["bar", "line|--auto"] {
        let (_, flat) = chart(&format!("{kind}|-x|quarter|-y|sales"), csv);
        has(&flat, "Q1 Q1 Q1 Q1 2022 2023 2024 2025");
        assert!(!flat.contains("no value"), "{flat}");
    }
    let few = "quarter,sales\nQ1 2024,5\nQ1 2025,8\nQ1 2026,6\n";
    let (_, flat) = chart("bar|-x|quarter|-y|sales", few);
    has(&flat, "Q1 2025 is highest at 8");
}

#[test]
fn months_stay_months() {
    let csv = "month,sales\n2026-05,4\n2026-06,9\n2026-07,5\n2026-08,8\n";
    let (_, flat) = chart("line|--auto|-x|month|-y|sales", csv);
    has(&flat, "May Jun Jul Aug");
}

#[test]
fn a_rate_by_weekday_and_month_carries_its_counts() {
    // Generated: the share of rows that match differs by weekday.
    let mut csv = "at,status\n".to_string();
    let mut wanted = [(0, 0); 7];
    for day in 0..56 {
        let weekday = day % 7;
        for row in 0..40 {
            let hit = row < 2 + weekday;
            wanted[weekday].0 += usize::from(hit);
            wanted[weekday].1 += 1;
            let (month, date) = if day < 28 { (2, day + 1) } else { (3, day - 27) };
            csv.push_str(&format!("2026-{month:02}-{date:02} 12:00,{}\n", if hit { "No-show" } else { "Seated" }));
        }
    }
    let (_, flat) = chart("bar|-x|at|-y|status=No-show|--per|weekday|--unit|% of bookings", &csv);
    has(&flat, "percent of rows where status is No-show · by weekday");
    assert!(!flat.contains("of bookings") && !flat.contains("mean"), "{flat}");
    // 2 February 2026 is a Monday, so the first day is a Sunday.
    has(&flat, "Saturday is highest at 20.0% (64 of 320)");
    for (hits, rows) in wanted {
        has(&flat, &format!("{hits} of {rows}"));
    }
    let (_, month) = chart("bar|-x|at|-y|status=No-show|--per|month", &csv);
    has(&month, "by month");
    has(&month, "of 1,120");
}

#[test]
fn a_change_of_one_size_is_told_in_its_unit() {
    let close = "who,Best 2025 (s),Best 2026 (s)\na,58.73,58.55\nb,72.90,68.04\nc,81.04,78.29\n";
    let (_, flat) = chart("change|-x|who|-y|Best 2025 (s),Best 2026 (s)", close);
    has(&flat, "change in seconds");
    has(&flat, "−4.86 s −6.7% 72.90 → 68.04");
    // Sizes three times apart and more stay percents, as do columns of no unit.
    let wide = "who,t (s),u (s)\na,10,12\nb,40,41\n";
    let (_, flat) = chart("change|-x|who|-y|t (s),u (s)", wide);
    has(&flat, "percent change");
    let bare = "who,t,u\na,58,59\nb,72,68\n";
    let (_, flat) = chart("change|-x|who|-y|t,u", bare);
    has(&flat, "percent change");
}

#[test]
fn a_group_far_from_the_rest_is_told_with_the_median() {
    // Generated: two groups, one with a sixth of its values far below, and the
    // same without them.
    let rows = |low: usize| {
        let mut csv = "who,min\n".to_string();
        for i in 0..60 {
            let a = if i < low { 340.0 + i as f64 } else { 430.0 + (i % 11) as f64 };
            csv.push_str(&format!("a,{a}\nb,{}\n", 400 + i % 9));
        }
        csv
    };
    let args = "range|-x|who|-y|min|--better|higher";
    let (_, flat) = chart(args, &rows(10));
    has(&flat, "but 10 of its 60 values lie under");
    let (_, flat) = chart(args, &rows(0));
    assert!(!flat.contains("far below"), "{flat}");
    // A median on a tie rounds up.
    let (_, flat) = chart(args, "who,min\na,435.5\na,435.6\nb,1.5\nb,2.5\n");
    has(&flat, "435.6");
}

#[test]
fn a_ratio_of_one_row_to_a_name_carries_both_parts() {
    // Generated.
    let mut csv = "Model,Price (USD),Claimed Range (km)\n".to_string();
    for i in 0..8 {
        csv.push_str(&format!("m{i},{},{}\n", 1400 + 310 * i, 100 - 3 * i));
    }
    let args = "bar|-x|Model|-y|100*Claimed Range (km)/Price (USD)|--unit|km per $100";
    let (out, flat) = chart(args, &csv);
    has(&flat, "range km price $");
    has(&flat, "7.14 100 1,400");
    assert!(!flat.contains("7.142"), "{out}");
    let (_, narrow) = chart(&format!("{args}|-w|44"), &csv);
    has(&narrow, "a wider chart also prints price $");
    // Several rows to a name have no one pair of parts.
    let twice = format!("{csv}m0,1500,90\n");
    let (_, flat) = chart(args, &twice);
    assert!(!flat.contains("price $"), "{flat}");
}

#[test]
fn a_rate_over_months_keeps_its_change_and_its_columns() {
    // Generated: 1 of 10 rows matches in the first month, 3 of 10 in the last.
    let mut csv = "at,status\n".to_string();
    for (month, hits) in [(1, 1), (2, 2), (3, 2), (4, 3)] {
        for row in 0..10 {
            let status = if row < hits { "No-show" } else { "Seated" };
            csv.push_str(&format!("2025-{month:02}-{:02},{status}\n", row * 3 + 1));
        }
    }
    let (out, flat) = chart("bar|-x|at|-y|status=No-show|--per|month", &csv);
    has(&flat, "rose 20 points, from 10.0% of rows in Jan (1 of 10) to 30.0% in Apr (3 of 10)");
    assert!(out.contains("Jan     Feb") && !flat.contains("is highest"), "{out}");
    let (_, flat) = chart("bar|-x|at|-y|status=No-show|--per|month|--mark|2025-03-01=sms", &csv);
    has(&flat, "15.0% of rows before");
    has(&flat, "25.0% from then on: 10 points higher");
}

#[test]
fn a_weekday_without_rows_is_named_and_not_drawn() {
    let mut csv = "at,status\n".to_string();
    // February 2026 from the 1st, a Sunday, without its Mondays.
    for day in (1..=28).filter(|d| d % 7 != 2) {
        let status = if day % 3 == 0 { "No-show" } else { "Seated" };
        csv.push_str(&format!("2026-02-{day:02},{status}\n"));
    }
    let (out, flat) = chart("bar|-x|at|-y|status=No-show|--per|weekday", &csv);
    has(&flat, "no rows on Monday");
    assert!(!out.lines().any(|l| l.trim_start().starts_with("Monday")), "{out}");
}

#[test]
fn a_number_something_goes_by_is_no_value_of_a_change() {
    let csv = "MemberNo,who,Best 2025 (s),Best 2026 (s)\n1047,a,58.7,58.5\n1043,b,59.8,60.2\n1044,c,75.3,73.1\n";
    let (_, flat) = chart("change", csv);
    has(&flat, "Best 2025 (s) to Best 2026 (s) by who");
}

#[test]
fn a_yes_or_no_value_names_what_is_charted() {
    let mut csv = "at,month,correct,status\n".to_string();
    for (month, name, hits) in [(1, "Jan", 1), (2, "Feb", 2), (3, "Mar", 2), (4, "Apr", 3)] {
        for row in 0..10 {
            let (correct, status) = if row < hits { ("no", "No-show") } else { ("yes", "Seated") };
            csv.push_str(&format!("2025-{month:02}-{:02},{name},{correct},{status}\n", row * 3 + 1));
        }
    }
    let (_, flat) = chart("bar|-x|at|-y|status=No-show|--per|month", &csv);
    has(&flat, "No-show by month");
    has(&flat, "No-show rose 20 points, from 10.0% of rows in Jan (1 of 10) to 30.0% in Apr (3 of 10)");
    assert!(!flat.contains("tatus=") && !flat.contains("mean"), "{flat}");
    let (_, flat) = chart("bar|-x|at|-y|status=No-show|--per|month|--mark|2025-03-01=sms", &csv);
    has(&flat, "No-show was 15.0% of rows before Mar 1 (sms) and 25.0% from then on: 10 points higher");
    for args in ["bar|-x|month|-y|correct=no", "bar|-x|at|-y|correct=no|--per|month"] {
        let (_, flat) = chart(args, &csv);
        has(&flat, "correct = no by month");
        has(&flat, "percent of rows where correct is no");
        assert!(!flat.contains("correct=no") && !flat.contains("mean"), "{flat}");
    }
}

/// Forty payments: `payer` decides who paid each, and `extra` adds columns.
fn payments(payer: impl Fn(usize) -> &'static str, extra: &str) -> String {
    let mut csv = format!("item,cost,paidBy{}\n", if extra.is_empty() { "" } else { ",method" });
    for i in 0..40 {
        let item = ["hall", "food", "band", "cars"][i % 4];
        let method = if extra.is_empty() {
            String::new()
        } else {
            format!(",{}", if i % 5 == 0 { "cash" } else { extra })
        };
        csv.push_str(&format!("{item},{},{}{method}\n", 100 * (i % 4 + 1), payer(i)));
    }
    csv
}

#[test]
fn shares_carry_the_total_and_who_paid_it() {
    let args = "bar|-x|item|-y|cost|--sum|--share|--unit|£|-w|76";
    let uneven = |i: usize| if i.is_multiple_of(3) { "Sam" } else if i < 6 { "Kim" } else { "Ana" };
    let (out, flat) = chart(args, &payments(uneven, ""));
    // 40% of 10,000 on the cars; "spent", as the values are a cost.
    has(&flat, "cars takes 40% of the £10,000 spent");
    has(&flat, "by paidBy: Ana £");
    // Who paid as much as each other is no news.
    let (_, even) = chart(args, &payments(|i| ["Sam", "Kim", "Ana"][(i / 4) % 3], ""));
    assert!(!even.contains("by paidBy"), "{even}");
    // Of two columns the one that names who is taken.
    let (_, two) = chart(args, &payments(uneven, "card"));
    has(&two, "by paidBy: Ana £");
    assert!(!two.contains("by method"), "{two}");
    assert!(out.lines().all(|l| l.chars().count() <= 76), "{out}");
}

#[test]
fn top_bars_say_the_share_they_hold() {
    let mut csv = "track,plays\n".to_string();
    for i in 1..=20 {
        csv.push_str(&format!("t{i:02},{v}\nt{i:02},{v}\n", v = 21 - i));
    }
    let (_, flat) = chart("bar|-x|track|-y|plays|--sum|--top|5|-w|76", &csv);
    // 2 × (20+19+18+17+16) of 420.
    has(&flat, "the 5 shown are 43% of 420");
    has(&flat, "the other 15");
    let (_, mean) = chart("bar|-x|track|-y|plays|--mean|--top|5|-w|76", &csv);
    assert!(!mean.contains("shown are"), "{mean}");
}

#[test]
fn ranges_are_no_finer_than_their_values() {
    let mut csv = "flour,rise\n".to_string();
    for i in 0..12 {
        csv.push_str(&format!("rye,{}\nwhite,{}\n", 110 + i * 3, 70 + i));
    }
    for width in [60, 76, 80, 100] {
        let (out, flat) = chart(
            &format!("range|-x|flour|-y|rise|--better|higher|--unit|%|-w|{width}"),
            &csv,
        );
        assert!(!flat.contains("wider chart"), "{flat}");
        assert!(!flat.contains(".0%") && !flat.contains(".75"), "{flat}");
        // Every step of the axis is as wide as the others.
        let axis = out.lines().find(|l| l.trim_start().starts_with('│')).unwrap_or("");
        let ticks: Vec<f64> = axis
            .split('│')
            .filter_map(|t| t.trim().trim_end_matches('%').parse().ok())
            .collect();
        assert!(ticks.windows(2).all(|w| w[1] - w[0] == ticks[1] - ticks[0]), "{out}");
    }
}

#[test]
fn money_is_written_to_the_cent_or_three_figures() {
    let (_, flat) = chart("bar|-x|a|-y|price|--unit|$|-w|76", "a,price\nx,0.672\ny,0.5\n");
    has(&flat, "$0.67");
    has(&flat, "$0.50");
    assert!(!flat.contains("$0.672"), "{flat}");
    let (_, big) = chart("bar|-x|a|-y|sales|--unit|$|-w|76", "a,sales\nx,2141000\ny,900000\n");
    has(&big, "$2.14M");
    assert!(!big.contains("$2.141M"), "{big}");
}

fn tiers() -> String {
    "region,tier,sales\nnorth,gold,10\nnorth,gold,30\nnorth,silver,5\nsouth,gold,0\nsouth,gold,0\n".to_string()
}

#[test]
fn bars_split_by_another_column_have_a_bar_for_each_pair() {
    // The count, with no value: two, one, two and no rows.
    let (_, count) = chart("bar|-x|region|--by|tier|--stats|-w|72", &tiers());
    for want in ["rows by region and tier", "north, gold: 2", "north, silver: 1", "south, gold: 2", "south, silver: no rows"] {
        has(&count, want);
    }
    // Sum and mean differ on repeated rows; a zero is not a missing pair.
    let (_, sum) = chart("bar|-x|region|-y|sales|--by|tier|--sum|--stats|-w|72", &tiers());
    for want in ["north, gold: 40", "north, silver: 5", "south, gold: 0", "south, silver: no rows"] {
        has(&sum, want);
    }
    let (_, mean) = chart("bar|-x|region|-y|sales|--by|tier|--mean|--stats|-w|72", &tiers());
    for want in ["mean sales by region and tier", "north, gold: 20", "north, silver: 5", "south, gold: 0"] {
        has(&mean, want);
    }
    let (out, _) = chart("bar|-x|region|--by|tier|--as-is|-w|72", "region,tier\nz,b\na,a\nz,a\n");
    let at = |s: &str| out.lines().position(|l| l.trim_start().starts_with(s)).unwrap();
    assert!(at("z") < at("a\n".trim()), "{out}");
    assert!(at("b") < at("a "), "{out}");
}

#[test]
fn plain_grouped_bars_name_every_pair_and_its_value() {
    let data = tiers().replace("gold", "North Atlantic research cohort Gold")
        .replace("silver", "North Atlantic research cohort Silver");
    for width in ["40", "80"] {
        for format in [&["--color", "never"][..], &["--ascii"]] {
            let args = [&["bar", "-x", "region", "-y", "sales", "--by", "tier", "--sum", "--as-is", "-w", width][..], format].concat();
            let (code, out, err) = trend(&args, &data);
            assert_eq!(code, 0, "{err}");
            let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
            for (i, group) in [(1, "Gold"), (2, "Silver")] {
                assert!(flat.contains(&format!("Group [{i}] = North Atlantic research cohort {group}")), "{out}");
            }
            for (category, values) in [("north", ["40", "5"]), ("south", ["0", "no rows"])] {
                let mut lines = out.lines().skip_while(|line| line.trim() != category).skip(1);
                for (g, value) in values.iter().enumerate() {
                    let row = lines.next().unwrap_or_else(|| panic!("{category}: {out}"));
                    assert!(row.trim().starts_with(&format!("[{}]", g + 1)) && row.trim_end().ends_with(value), "{out}");
                    if let Some(n) = match *value { "40" => Some(40), "5" => Some(5), _ => None } {
                        let bars = row.chars().filter(|&ch| matches!(ch, '█' | '#')).count();
                        if n == 40 { assert!(bars >= 8, "{out}"); } else { assert!(bars <= 8, "{out}"); }
                    }
                }
            }
        }
    }
}

#[test]
fn by_alone_still_names_the_bars() {
    let (_, count) = chart("bar|--by|tier|-w|72", "tier\ngold\ngold\nsilver\n");
    has(&count, "gold");
    has(&count, "silver");
    let (_, value) = chart("bar|--by|tier|-w|72", "tier,sales\ngold,41\nsilver,7\n");
    has(&value, "41");
}

#[test]
fn split_bars_refuse_what_they_cannot_draw() {
    for flag in [&["--share"][..], &["--target", "3"], &["--sort"], &["--top", "1"], &["-y", "sales,cost"]] {
        let mut args = vec!["bar", "-x", "region", "--by", "tier"];
        args.extend(flag);
        let (code, _, err) = trend(&args, "region,tier,sales,cost\nnorth,gold,10,1\nsouth,gold,2,3\n");
        assert_eq!(code, 2, "{flag:?}");
        assert!(err.contains("does not work with bar -x and --by together"), "{flag:?}: {err}");
    }
}

#[test]
fn days_of_the_week_are_not_split_by_a_column() {
    let csv = "date,kind\n2026-03-02,a\n2026-03-03,b\n2026-03-04,a\n";
    for per in ["weekday", "hour"] {
        let (code, _, err) = trend(&["bar", "-x", "date", "--per", per, "--by", "kind"], csv);
        assert_eq!(code, 2);
        assert!(err.contains("ask one chart per group with --where 'kind=a', or a heat chart"), "{err}");
    }
}

#[test]
fn numbered_group_names_stand_clear_of_their_bars() {
    let data = "r,g,v\nn,µ,3\nn,u,9\n";
    let args = ["bar", "-x", "r", "-y", "v", "--by", "g", "--sum", "-w", "40"];
    let (_, out, _) = trend(&[&args[..], &["--ascii"]].concat(), data);
    assert!(out.contains("  [1] #") && out.contains("  [2] #"), "{out}");
    // Only --ascii draws the two alike.
    let (_, out, _) = trend(&args, data);
    assert!(out.contains("  µ █") && out.contains("  u █"), "{out}");
}
