//! Survival curves, read back: the numbers, the censor marks, the groups, and
//! the rows that are refused.

mod forms_help;
use forms_help::draw;

fn ask(csv: &str, more: &[&str]) -> Result<String, String> {
    draw(csv, &[&["survival", "-x", "t", "-y", "e"], more].concat())
}

#[test]
fn an_event_and_a_censor_of_one_time_share_a_risk_set() {
    let out = ask("t,e\n2,1\n2,0\n5,1\n9,0\n", &["--stats"]).unwrap();
    assert!(out.contains("n=4 events=2 censored=2 median=5"), "{out}");
    assert!(out.contains("at 2: at_risk=4 events=1 censored=1 survival=0.75"), "{out}");
    assert!(out.contains("at 5: at_risk=2 events=1 censored=0 survival=0.375"), "{out}");
    assert!(out.contains("at 9: at_risk=1 events=0 censored=1 survival=0.375"), "{out}");
}

#[test]
fn a_sample_without_events_stays_at_all_of_it() {
    let out = ask("t,e\n3,0\n6,0\n8,0\n", &["--stats"]).unwrap();
    assert!(out.contains("no events: the estimate stays at 100% to 8"), "{out}");
    assert!(out.contains("median=not reached") && !out.contains("survival=0"), "{out}");
    // The line and its three marks lie in the row of the 100% label.
    let top = out.lines().find(|l| l.contains("100%") && l.contains('+')).unwrap();
    assert_eq!(top.matches('+').count(), 3, "{out}");
    let drawn = out.lines().filter(|l| l.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))).count();
    assert_eq!(drawn, 1, "{out}");
}

#[test]
fn an_event_at_time_zero_lowers_the_curve_from_the_start() {
    let out = ask("t,e\n0,1\n4,0\n4,1\n6,0\n", &["--stats"]).unwrap();
    assert!(out.contains("at 0: at_risk=4 events=1 censored=0 survival=0.75"), "{out}");
    assert!(ask("t,e\n0,0\n0,1\n", &[]).is_ok());
}

#[test]
fn a_code_or_a_time_that_makes_no_sense_is_refused() {
    for (csv, why) in [
        ("t,e\n1,1\n2,2\n", "e holds 2, only 1 and 0 are read"),
        ("t,e\n1,1\n2,-1\n", "only 1 and 0 are read"),
        ("t,e\n1,1\n2,0.5\n", "e holds 0.5"),
        ("t,e\n1,1\n-2,0\n", "t holds -2"),
        ("t,e\n1,yes\n2,no\n", "it holds text"),
        // Also where the other cell of the row is blank.
        ("t,e\n1,1\n,7\n", "e holds 7"),
        ("t,e\n1,1\n-4,\n", "t holds -4"),
        ("t,e\n,1\n3,\n", "no row holds both"),
    ] {
        let e = ask(csv, &[]).unwrap_err();
        assert!(e.contains(why), "{csv}: {e}");
    }
}

#[test]
fn blank_rows_are_counted_and_are_neither_events_nor_censors() {
    let out = ask("t,e\n2,1\n,1\n4,\n5,0\n", &["--stats"]).unwrap();
    assert!(out.contains("n=2 events=1 censored=1"), "{out}");
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(said.contains("2 rows without a time or a code left out"), "{out}");
}

#[test]
fn each_group_has_its_own_curve_and_the_rest_are_told() {
    let mut csv = "t,e,g\n".to_string();
    for (g, n) in [("a", 6), ("b", 3), ("c", 5), ("", 4)] {
        for i in 0..n {
            csv += &format!("{},{},{g}\n", i + 1, usize::from(g != "c"));
        }
    }
    let out = ask(&csv, &["--by", "g", "--stats"]).unwrap();
    assert!(out.contains("a: n=6 events=6 censored=0 median=3"), "{out}");
    assert!(out.contains("b: n=3 events=3 censored=0 median=2"), "{out}");
    assert!(out.contains("c: n=5 events=0 censored=5 median=not reached"), "{out}");
    assert!(out.contains("(no g): n=4") && !out.contains("not drawn"), "{out}");
    let two = ask(&csv, &["--by", "g", "--top", "2", "--stats"]).unwrap();
    assert!(two.contains("a: n=6") && two.contains("c: n=5") && !two.contains("b: n="), "{two}");
    assert!(two.split_whitespace().collect::<Vec<_>>().join(" ").contains("2 smaller groups not drawn (7 rows)"), "{two}");
}

#[test]
fn what_is_missing_is_asked_for_in_words() {
    for args in [&["survival"][..], &["survival", "-x", "t"], &["survival", "-y", "e"], &["survival", "-x", "t", "-y", "e,t"]] {
        let e = draw("t,e\n1,1\n2,0\n", args).unwrap_err();
        assert!(e.contains("needs one -x and one -y") && e.contains("0 for censored"), "{e}");
    }
    assert!(ask("t,e\n1,1\n2,0\n", &["--top", "2"]).unwrap_err().contains("--top needs --by"));
}

#[test]
fn a_censor_mark_is_told_from_the_line_in_ascii() {
    let out = ask("t,e\n1,1\n2,1\n5,0\n9,1\n", &["--ascii"]).unwrap();
    assert!(out.is_ascii() || out.chars().all(|c| c.is_ascii() || c.is_alphanumeric()), "{out}");
    assert!(out.lines().any(|l| l.contains('+') && l.contains('*')), "{out}");
}

#[test]
fn curves_keep_to_every_width_and_height() {
    let name = |i: usize| ["a very long name that nobody can fit 日本語 in its place, not here", "b", "c"][i % 3];
    let mut csv = "t,e,g\n".to_string();
    (0..90).for_each(|i| csv += &format!("{},{},\"{}\"\n", i * i % 71 * 1000, usize::from(i % 4 > 0), name(i)));
    for width in ["48", "80", "200"] {
        for more in [&[][..], &["--by", "g"], &["--height", "20"], &["--by", "g", "--height", "24"], &["--unit", "weeks"], &["--ascii", "--by", "g"]] {
            match ask(&csv, &[&["-w", width], more].concat()) {
                Ok(out) => assert!(out.lines().all(|l| trend::width::str_width(l) <= width.parse().unwrap()), "{more:?}\n{out}"),
                Err(e) => assert!(e.contains("do not fit in --height"), "{e}"),
            }
        }
    }
}
