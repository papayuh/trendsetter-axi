//! Calendars, read back day by day.

mod forms_help;
use forms_help::*;

/// The glyph of every day of a year drawn with one strip of half a year.
#[test]
fn every_day_stands_in_its_month_and_weekday() {
    // One day alone is high: its cell must be the only full one.
    for (day, strip, row) in [("2025-01-01", 0, 2), ("2025-03-31", 0, 0), ("2025-07-06", 1, 6), ("2025-12-31", 1, 2)] {
        let mut csv = "date,v\n".to_string();
        for m in 1..=12 {
            for d in 1..=[31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1] {
                let date = format!("2025-{m:02}-{d:02}");
                let v = if date == day { 9 } else { 1 };
                csv.push_str(&format!("{date},{v}\n"));
            }
        }
        let out = draw(&csv, &["calendar", "-w", "100", "--no-summary"]).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        let top = lines.iter().position(|l| l.starts_with("2025 Jan")).unwrap();
        let grid = &lines[top..top + 18];
        let held: Vec<usize> = (0..18).filter(|&i| grid[i].contains('█')).collect();
        assert_eq!(held, [strip * 9 + 1 + row], "{day}\n{out}");
        // Under the name of its month: the last that begins no later.
        let at = grid[held[0]].chars().position(|c| c == '█').unwrap();
        let names = grid[strip * 9];
        let want = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        let month = want.iter().rposition(|m| names.find(m).is_some_and(|x| x <= at)).unwrap();
        assert_eq!(month + 1, day[5..7].parse::<usize>().unwrap(), "{day}\n{out}");
    }
}

#[test]
fn rows_of_a_day_are_added_and_a_rate_is_averaged() {
    let csv = "date,sales,temp_c\n2025-03-03,2,10\n2025-03-03,3,20\n2025-03-04,1,30\n";
    let out = draw(csv, &["calendar", "-y", "sales", "--stats"]).unwrap();
    assert!(out.contains("total sales of each day") && out.contains("max=5 (Mar 3, 2025)"), "{out}");
    let out = draw(csv, &["calendar", "-y", "sales", "--mean", "--stats"]).unwrap();
    assert!(out.contains("max=2.5 (Mar 3, 2025)"), "{out}");
}

#[test]
fn a_day_without_a_value_is_not_a_zero() {
    let csv = "date,v\n2025-03-03,2\n2025-03-05,3\n";
    let out = draw(csv, &["calendar"]).unwrap();
    assert!(out.contains("1 of 3 days have no value") && out.contains("- no value"), "{out}");
    // Rows counted: a day without a row has none.
    let out = draw("date\n2025-03-03\n2025-03-05\n2025-03-05\n", &["calendar", "--stats"]).unwrap();
    assert!(out.contains("min=0 (Mar 4, 2025)") && !out.contains("no value"), "{out}");
}

#[test]
fn years_beyond_the_page_are_said_to_be_left_out() {
    let mut csv = "date,v\n".to_string();
    for y in 1990..2025 {
        for m in 1..=12 {
            csv.push_str(&format!("{y}-{m:02}-15,{}\n", y - 1980));
        }
    }
    let out = draw(&csv, &["calendar"]).unwrap();
    assert!(out.contains("shown from Jan 1, 2019"), "{out}");
    assert!(out.contains("2024 Jan") && !out.contains("2018 Jan"), "{out}");
}
