//! Lines of groups with several rows at each x are drawn and told by means.
mod forms_help;
use forms_help::draw;

/// Two groups, three rows at each of five x; the last row of each is far off.
fn trial() -> String {
    let mut csv = "day,score,arm\n".to_string();
    for day in 0..5 {
        for (arm, base) in [("a", 10), ("b", 12)] {
            // On the last day `a` is above.
            let base = if day == 4 && arm == "a" { 20 } else { base + day };
            for off in [-3, -3, 6] {
                csv += &format!("{day},{},{arm}\n", base + off);
            }
        }
    }
    csv
}

#[test]
fn the_line_ends_on_the_mean() {
    let out = draw(&trial(), &["line", "-x", "day", "-y", "score", "--by", "arm", "--stats", "-w", "90"]).unwrap();
    let ends: Vec<&str> = out.lines().filter_map(|l| l.trim_end().rsplit_once(" a ").or(l.trim_end().rsplit_once(" b "))).map(|e| e.1).collect();
    assert!(ends.contains(&"20") && ends.contains(&"16"), "{ends:?}\n{out}");
    assert!(out.contains("mean of 3 rows at each day"), "{out}");
    assert!(out.contains("a was above b in 1 of 5 values of day"), "{out}");
    assert!(out.contains("a: n=5 ") && out.contains("--raw draws the single rows"), "{out}");
}

#[test]
fn raw_keeps_every_row_and_pairs_none() {
    let out = draw(&trial(), &["line", "-x", "day", "-y", "score", "--by", "arm", "--raw", "--stats"]).unwrap();
    assert!(!out.contains("mean of 3 rows") && !out.contains("was above"), "{out}");
    assert!(out.contains("a: n=15 "), "{out}");
}

#[test]
fn one_row_at_each_x_is_left_alone() {
    let csv = "day,score,arm\n0,1,a\n0,2,b\n1,3,a\n1,5,b\n2,4,a\n2,9,b\n";
    let out = draw(csv, &["line", "-x", "day", "-y", "score", "--by", "arm"]).unwrap();
    assert!(!out.contains("mean of"), "{out}");
}

#[test]
fn rows_without_a_group_are_counted_before_they_are_means() {
    let csv = trial().replace(",b\n", ",\n");
    let out = draw(&csv, &["line", "-x", "day", "-y", "score", "--by", "arm", "-w", "120"]).unwrap();
    assert!(out.contains("15 rows have no arm"), "{out}");
}
