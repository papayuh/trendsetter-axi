//! Every column of a small heatmap has its name.
mod forms_help;
use forms_help::draw;

/// The row of names under the grid.
fn axis(out: &str, last: &str) -> String {
    let at = out.lines().position(|l| l.trim_start().starts_with(&format!("{last} "))).unwrap();
    out.lines().nth(at + 1).unwrap().to_string()
}

fn grid(names: &[&str]) -> String {
    let rows = names.iter().enumerate().map(|(i, n)| format!("{n},p,{}\n{n},q,{}\n", i + 1, i + 5));
    rows.fold("place,kind,v\n".to_string(), |s, r| s + &r)
}

#[test]
fn names_are_whole_where_there_is_room() {
    let islands = grid(&["Torgersen", "Biscoe", "Dream"]);
    let out = draw(&islands, &["heat", "-x", "place", "-y", "kind", "-z", "v", "-w", "90"]).unwrap();
    assert_eq!(axis(&out, "q").split_whitespace().collect::<Vec<_>>(), ["Torgersen", "Biscoe", "Dream"], "{out}");
}

#[test]
fn names_are_cut_where_there_is_none() {
    let towns = grid(&["Manhattan", "Queens", "Bronx", "Brooklyn", "Staten Island", "Hoboken"]);
    let out = draw(&towns, &["heat", "-x", "place", "-y", "kind", "-z", "v", "-w", "44"]).unwrap();
    assert_eq!(axis(&out, "q").split_whitespace().collect::<Vec<_>>(), ["Manha…", "Queens", "Bronx", "Brook…", "State…", "Hobok…"], "{out}");
}

#[test]
fn names_that_would_look_alike_and_numbers_are_skipped_as_before() {
    let alike = grid(&["warehouse one", "warehouse two", "warehouse three", "warehouse four", "warehouse five", "warehouse six"]);
    let out = draw(&alike, &["heat", "-x", "place", "-y", "kind", "-z", "v", "-w", "44"]).unwrap();
    assert!(axis(&out, "q").contains('▏'), "{out}");
    let years: Vec<String> = (0..12).map(|i| (100_000 + i).to_string()).collect();
    let years = grid(&years.iter().map(String::as_str).collect::<Vec<_>>());
    let out = draw(&years, &["heat", "-x", "place", "-y", "kind", "-z", "v", "-w", "60"]).unwrap();
    assert!(!axis(&out, "q").contains('…'), "{out}");
}
