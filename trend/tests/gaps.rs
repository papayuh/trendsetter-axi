//! What is said under the title where who ends highest is not the story.
mod forms_help;
use forms_help::draw;

fn two(a: &[f64], b: &[f64]) -> String {
    let mut csv = "day,arm,rate\n".to_string();
    for (arm, values) in [("A", a), ("B", b)] {
        for (i, v) in values.iter().enumerate() {
            csv += &format!("2026-11-{:02},{arm},{v}\n", i + 2);
        }
    }
    csv
}

const ARGS: [&str; 10] = ["line", "-x", "day", "-y", "rate", "--by", "arm", "--unit", "%", "-w"];

fn said(csv: &str) -> String {
    draw(csv, &[&ARGS[..], &["110"]].concat()).unwrap()
}

/// The daily rates of an A/B test whose whole lift came in its first four days.
const A: [f64; 14] = [9.4, 9.6, 10.4, 9.9, 12.1, 10.4, 9.5, 9.4, 9.9, 9.0, 9.9, 9.4, 9.1, 9.9];
const B: [f64; 14] = [14.9, 15.9, 15.6, 13.9, 10.0, 8.6, 10.8, 10.2, 9.1, 10.6, 9.5, 10.3, 9.6, 10.9];

#[test]
fn a_lead_that_closed_is_told_instead_of_who_ends_highest() {
    let out = said(&two(&A, &B));
    assert!(out.contains("B averages 5.25 points above A to Nov 5"), "{out}");
    assert!(out.contains("from Nov 6 on") && !out.contains("ends highest") && !out.contains("ends 1"), "{out}");
}

#[test]
fn better_tells_the_closed_lead_and_lead_still_asks_for_the_end() {
    let csv = two(&A, &B);
    let with = |more: &[&str]| draw(&csv, &[&ARGS[..], &["110", "--raw"], more].concat()).unwrap();
    let better = with(&["--better", "higher", "--mark", "2026-11-06=lead ends"]);
    assert!(better.contains("B averages 5.25 points above A to Nov 5") && !better.contains("ends highest"), "{better}");
    let lead = with(&["--lead", "highest"]);
    assert!(lead.contains("B ends highest at 10.9%"), "{lead}");
}

#[test]
fn a_lead_that_lasts_is_told_by_the_ends() {
    let b: Vec<f64> = A.iter().map(|v| v + 5.0).collect();
    let out = said(&two(&A, &b));
    assert!(!out.contains("from Nov") && !out.contains("widest apart"), "{out}");
}

#[test]
fn lines_far_apart_before_their_end_are_told_where_they_are() {
    let mut csv = "hour,day,pct\n".to_string();
    let work = [2, 1, 1, 2, 5, 20, 45, 74, 50, 20, 15, 12, 6, 4, 3, 2];
    let off = [6, 5, 4, 3, 3, 4, 5, 6, 12, 30, 45, 50, 40, 20, 9, 5];
    for (name, values) in [("work", work), ("off", off)] {
        for (h, v) in values.iter().enumerate() {
            csv += &format!("{h},{name},{v}\n");
        }
    }
    let out = draw(&csv, &["line", "-x", "hour", "-y", "pct", "--by", "day", "--linear", "-w", "100"]).unwrap();
    assert!(!out.contains("ends 3 above") && !out.contains("ends highest"), "{out}");
}

#[test]
fn a_line_that_stops_early_is_not_ranked_against_the_ones_that_go_on() {
    let csv = "month,actual,forecast,low,high\n2012-07,203607,,,\n2012-08,214503,,,\n2012-09,218573,,,\n\
               2012-10,198841,198841,198841,198841\n2012-11,,150000,140000,160000\n2012-12,,121000,103000,146000\n";
    let out = draw(csv, &["line", "-x", "month", "-y", "actual,forecast,low,high", "--overlay", "--linear", "-w", "110"]).unwrap();
    assert!(!out.contains("highest at"), "{out}");
}

#[test]
fn intervals_say_how_many_pairs_are_clear() {
    let mut csv = "age,score\n".to_string();
    for (age, base) in [("a", 10.0), ("b", 20.0), ("c", 20.1), ("d", 30.0)] {
        for off in [-0.4, -0.2, 0.0, 0.2, 0.4] {
            csv += &format!("{age},{}\n", base + off);
        }
    }
    let out = draw(&csv, &["bar", "-x", "age", "-y", "score", "--mean", "--ci", "-w", "100"]).unwrap();
    assert!(out.contains("5 of 6 pairs do not overlap") && !out.contains("others do"), "{out}");
}
