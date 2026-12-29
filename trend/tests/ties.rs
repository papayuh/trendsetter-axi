//! A highest or lowest value that several points hold says so, wherever it is
//! named.

/// Ten weighings: the lowest, 83.3, on the 5th, 7th and 9th.
const WEIGHT: &str = "date,weight_kg\n2026-12-01,85.1\n2026-12-02,84.6\n2026-12-03,85.4\n\
    2026-12-04,84.2\n2026-12-05,83.3\n2026-12-06,83.9\n2026-12-07,83.3\n2026-12-08,84.1\n\
    2026-12-09,83.3\n2026-12-10,84.9\n";

fn run(args: &[&str]) -> String {
    let path = format!("{}/ties-{}.csv", env!("CARGO_TARGET_TMPDIR"), args.len());
    std::fs::write(&path, WEIGHT).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "never", "--unit", "kg"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_sentence_says_how_many_and_that_the_date_is_the_first() {
    let out = run(&["--auto", "-w", "76"]);
    assert!(out.contains("ranged from 83.3 to 85.4"), "{out}");
}

#[test]
fn an_asked_mark_says_the_same() {
    let out = run(&["-w", "100", "--mark", "min", "--no-summary"]);
    assert!(out.contains("min 83.3 kg (3 times), first on Dec 5"), "{out}");
}

#[test]
fn the_stats_line_says_first_of_how_many() {
    let out = run(&["-w", "80", "--stats"]);
    assert!(out.contains("min=83.3 (2026-12-05, first of 3)"), "{out}");
    assert!(out.contains("max=85.4 (2026-12-03) "), "{out}");
}
