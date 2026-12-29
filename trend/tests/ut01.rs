//! A heatmap of two named columns and no value counts the rows.
mod forms_help;
use forms_help::draw;

const SHIP: &str = "class,sex,fare\nFirst,male,50\nFirst,female,80\nThird,male,7\nThird,male,8\nFirst,male,60\nThird,,9\n";

#[test]
fn rows_are_counted_not_a_column_nobody_named() {
    let out = draw(SHIP, &["heat", "-x", "class", "-y", "sex", "--stats"]).unwrap();
    assert!(out.starts_with("rows by sex and class\n"), "{out}");
    let row = |name: &str| -> Vec<String> {
        let line = out.lines().find(|l| l.trim_start().starts_with(&format!("{name} "))).unwrap();
        line.split_whitespace().skip(1).map(str::to_string).collect()
    };
    assert_eq!(row("male"), ["2", "2"], "{out}");
    assert!(out.contains("male, First and male, Third are busiest with 2"), "{out}");
    // A pair with no rows is a true 0.
    assert_eq!(row("female"), ["1", "0"], "{out}");
    assert!(out.contains("1 row with no class or no sex left out"), "{out}");
    assert!(!out.contains("fare"), "{out}");
}

#[test]
fn one_row_a_cell_shows_its_value_and_says_which() {
    let csv = "year,month,passengers\n1949,Jan,112\n1949,Feb,118\n1950,Jan,115\n1950,Feb,126\n";
    let out = draw(csv, &["heat", "-x", "year", "-y", "month"]).unwrap();
    assert!(out.starts_with("passengers by month and year\n"), "{out}");
    assert!(out.contains("126") && out.contains("no -z given: the cells show passengers"), "{out}");
}

#[test]
fn a_value_asked_for_is_still_drawn() {
    for args in [&["heat", "-x", "class", "-y", "sex", "-z", "fare"][..], &["heat", "-x", "class", "-y", "sex", "--mean"]] {
        let out = draw(SHIP, args).unwrap();
        assert!(out.starts_with("fare by sex and class\n"), "{out}");
    }
}

#[test]
fn two_columns_of_names_alone_are_counted() {
    let out = draw("a,b\nx,p\ny,q\nx,p\n", &["heat", "-x", "a", "-y", "b"]).unwrap();
    assert!(out.starts_with("rows by b and a\n"), "{out}");
}
