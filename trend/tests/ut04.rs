//! Years with a part for the month are times; other numbers stay numbers.
mod forms_help;
use forms_help::draw;

fn series(name: &str, from: f64, step: f64, n: usize, digits: usize) -> String {
    let rows: String = (0..n).map(|i| format!("{:.digits$},{}\n", from + step * i as f64, 100 + i * 7 % 40)).collect();
    format!("{name},value\n{rows}")
}

#[test]
fn months_quarters_and_years_are_dates() {
    for digits in [2, 4, 11] {
        let out = draw(&series("time", 1949.0, 1.0 / 12.0, 144, digits), &["line", "-x", "time"]).unwrap();
        assert!(out.contains("Jan 1949 – Dec 1960"), "{out}");
    }
    let out = draw(&series("date", 1950.0, 0.25, 40, 2), &["line", "-x", "date"]).unwrap();
    assert!(out.contains("Q1 1950") && out.contains("Q4 1959"), "{out}");
    let out = draw(&series("time", 1900.0, 1.0, 60, 0), &["line", "-x", "time"]).unwrap();
    assert!(out.contains("1900 – 1959") && !out.contains("1,9"), "{out}");
}

#[test]
fn months_group_by_year() {
    let out = draw(&series("time", 1949.0, 1.0 / 12.0, 144, 8), &["bar", "-x", "time", "-y", "value", "--per", "year"]).unwrap();
    assert!(out.contains("1949") && out.contains("1960"), "{out}");
}

#[test]
fn other_numbers_are_left_alone() {
    let seconds = draw(&series("time", 1600.0, 5.0, 101, 0), &["line", "--auto", "-x", "time"]).unwrap();
    assert!(seconds.contains("1,800"), "{seconds}");
    // Not an even run of months.
    let uneven = draw("time,value\n1950,1\n1950.1,2\n1950.3,3\n1951,4\n", &["line", "--auto", "-x", "time"]).unwrap();
    assert!(uneven.contains("1950.1"), "{uneven}");
    // The name says nothing of time.
    let depth = draw(&series("depth", 1949.0, 1.0 / 12.0, 60, 6), &["line", "--auto", "-x", "depth"]).unwrap();
    assert!(depth.contains("depth 1949"), "{depth}");
}
