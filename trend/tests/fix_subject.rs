//! The line that is lit is the one the question is about, not the good one.

use std::process::Command;

/// The chart as coloured runs, and as plain text.
fn draw(name: &str, csv: &str, args: &[&str]) -> (String, String) {
    let path = format!("{}/subject-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let run = |more: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_trend")).args([args[0], &path]).args(&args[1..]).args(more).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let plain = run(&["-w", "100", "--color", "never"]).split_whitespace().collect::<Vec<_>>().join(" ");
    (run(&["-w", "100", "--color", "always", "--theme", "ember"]), plain)
}

/// The colour that the label `text` is painted in.
fn colour_of(ansi: &str, text: &str) -> String {
    let at = ansi.find(text).unwrap_or_else(|| panic!("{text}\n{ansi}"));
    let code = ansi[..at].rfind("38;5;").unwrap() + 5;
    ansi[code..].chars().take_while(char::is_ascii_digit).collect()
}

/// Weekly minutes of three jobs, of which one gets slower.
fn builds() -> String {
    let mut csv = String::from("week,job,minutes\n");
    for i in 0..20 {
        let f = i as f64;
        for (job, v) in [("lint", 2.0 - 0.01 * f), ("unit", 6.0 + 0.02 * f), ("e2e", 9.0 + 0.5 * f)] {
            csv.push_str(&format!("{},{job},{v:.2}\n", i + 1));
        }
    }
    csv
}

const BUILDS: [&str; 9] = ["line", "-x", "week", "-y", "minutes", "--by", "job", "--better", "lower"];

#[test]
fn the_line_that_got_slower_is_lit_where_lower_is_better() {
    for title in [&[][..], &["--title", "Did the build get slower?"], &["--title", "e2e takes twice as long"]] {
        let (ansi, plain) = draw("builds", &builds(), &[&BUILDS[..], title].concat());
        assert_eq!(colour_of(&ansi, "e2e 18.5"), "214", "{title:?}\n{ansi}");
        assert!(plain.contains("e2e rose most from 9.00 to 18.50: worse") || plain.contains("e2e rose most from 9 to 18.5: worse"), "{plain}");
    }
}

#[test]
fn the_words_of_the_title_choose_the_line() {
    let lit = |title: &str| draw("words", &builds(), &[&BUILDS[..], &["--title", title]].concat()).0;
    assert_eq!(colour_of(&lit("What got faster?"), "lint 1.81"), "214");
    assert_eq!(colour_of(&lit("unit tests hold steady"), "unit 6.38"), "214");
    assert_eq!(colour_of(&lit("Which job is slowest?"), "e2e 18.5"), "214");
    assert_eq!(colour_of(&lit("Which job is fastest?"), "lint 1.81"), "214");
    // Asked for an end by name, that end leads, whatever the title.
    let args = [&BUILDS[..], &["--lead", "lowest", "--title", "What got slower?"]].concat();
    assert_eq!(colour_of(&draw("lead", &builds(), &args).0, "lint 1.81"), "214");
}

#[test]
fn an_index_leads_with_what_got_worse() {
    let args = [&BUILDS[..], &["--index", "--title", "Did it get slower?"]].concat();
    let (_, plain) = draw("index", &builds(), &args);
    assert!(plain.contains("e2e rose most"), "{plain}");
}

#[test]
fn a_bar_asked_for_the_slowest_leads_with_it() {
    let csv = "clinic,wait\nHull,48\nYork,31\nLeeds,22\nBath,27\n";
    let (_, plain) = draw("bar", csv, &["bar", "--better", "lower", "--title", "Which clinic is slowest?"]);
    assert!(plain.find("Hull is worst").is_some() && plain.find("Hull █") < plain.find("Leeds █"), "{plain}");
    let (_, plain) = draw("best", csv, &["bar", "--better", "lower", "--title", "Waits by clinic"]);
    assert!(plain.contains("Leeds is best"), "{plain}");
}
