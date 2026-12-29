//! A year of daily sales that go up and down with the week reads as one line,
//! with its odd days marked.

use std::process::Command;

fn draw(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/odd-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["line", &path, "--color", "never"]).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// 364 days from Wed Jan 1 2025, higher at the weekend, rising slowly, but for
/// the days in `odd`.
fn sales(odd: &[(usize, i64)]) -> String {
    let months = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 30];
    let mut csv = String::from("date,sales\n");
    let mut i = 0usize;
    for (m, days) in months.iter().enumerate() {
        for d in 1..=*days {
            let week = [0, -200, 100, 900, 1200, -500, -300][i % 7];
            let stray = (i * 7919 % 401) as i64 - 200;
            let v = odd.iter().find(|o| o.0 == i).map_or(4000 + 6 * i as i64 + week + stray, |o| o.1);
            csv.push_str(&format!("2025-{:02}-{d:02},{v}\n", m + 1));
            i += 1;
        }
    }
    csv
}

/// Fri Nov 28 and Thu Dec 25.
const ODD: [(usize, i64); 2] = [(331, 19400), (358, 0)];

#[test]
fn a_year_of_daily_sales_is_a_weekly_line_with_its_odd_days_marked() {
    for width in ["70", "100", "160"] {
        let out = draw("year", &sales(&ODD), &["--auto", "-w", width]);
        assert!(out.contains("mean of each week"), "{out}");
        assert!(out.contains("peak 19,400") && out.contains("Nov 28"), "{out}");
        assert!(out.contains("low 0") && out.contains("Dec 25"), "{out}");
        assert!(!out.contains("outside the axis") && !out.contains("above the axis"), "{out}");
        let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains("2 odd days are in no mean"), "{out}");
        assert!(out.contains("sales peaked at 19,400 on Nov 28"), "{out}");
    }
}

#[test]
fn one_odd_day_alone_does_not_scatter_the_year() {
    let out = draw("one", &sales(&ODD[..1]), &["--auto", "-w", "100"]);
    assert!(out.contains("mean of each week") && out.contains("peak 19,400"), "{out}");
    assert!(out.contains("1 odd day is in no mean"), "{out}");
}

#[test]
fn a_day_far_off_all_the_rest_stands_on_the_line_and_a_run_is_named_by_its_farthest() {
    // So far off that it is an event of its own.
    let out = draw("far", &sales(&[(331, 90_000)]), &["--auto", "-w", "100"]);
    assert!(out.contains("mean of each week") && out.contains("peak 90,000"), "{out}");
    let shut: Vec<(usize, i64)> = [310, 250, 90, 400].iter().enumerate().map(|(i, &v)| (160 + i, v)).collect();
    let out = draw("shut", &sales(&shut), &["--auto", "-w", "100"]);
    assert!(out.contains("low 90, Jun 12") && out.contains("4 odd days are in no mean"), "{out}");
}

#[test]
fn a_year_without_one_and_one_drawn_raw_stay_as_they_were() {
    let out = draw("none", &sales(&[]), &["--auto", "-w", "100"]);
    assert!(out.contains("mean of each month") && !out.contains("odd day"), "{out}");
    let out = draw("raw", &sales(&ODD), &["-w", "100", "--raw"]);
    assert!(!out.contains("mean of each") && !out.contains("odd day"), "{out}");
}
