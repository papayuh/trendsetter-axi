//! Waterfalls, read back from plain text.

mod forms_help;
use forms_help::*;

/// Of each row its name, the ends of its bar in cells, change and sum.
fn read(out: &str) -> Vec<(String, usize, usize, String, String)> {
    let is = |c: char| matches!(c, '█' | '░' | '▓');
    out.lines()
        .skip_while(|l| !l.contains("so far"))
        .skip(1)
        .filter_map(|l| {
            let chars: Vec<char> = l.chars().collect();
            let a = chars.iter().position(|c| is(*c))?;
            let b = chars.iter().rposition(|c| is(*c))? + 1;
            let name: String = chars[..a].iter().collect();
            let numbers: String = chars[b..].iter().filter(|c| **c != '·').collect();
            let words: Vec<String> = numbers.split_whitespace().map(str::to_string).collect();
            let change = if words.len() > 1 { words[0].clone() } else { String::new() };
            Some((name.replace('·', "").trim().to_string(), a, b, change, words.last()?.clone()))
        })
        .collect()
}

#[test]
fn each_bar_begins_where_the_one_before_it_ends() {
    let csv = "step,v\nSales,400\nReturns,-100\nWages,-200\nGrant,300\nRent,-50\n";
    let out = draw(csv, &["waterfall", "-w", "100"]).unwrap();
    let rows = read(&out);
    let names: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(names, ["Sales", "Returns", "Wages", "Grant", "Rent", "Total"], "{out}");
    let sums: Vec<&str> = rows.iter().map(|r| r.4.as_str()).collect();
    assert_eq!(sums, ["400", "300", "100", "400", "350", "350"]);
    assert_eq!(rows[1].3, "−100");
    assert_eq!(rows[3].3, "+300");
    // 400 is the widest: a cell is worth the same everywhere.
    let cell = 400.0 / (rows[0].2 - rows[0].1) as f64;
    let zero = rows[0].1 as f64;
    let at = |v: f64| zero + v / cell;
    let want = [(0.0, 400.0), (300.0, 400.0), (100.0, 300.0), (100.0, 400.0), (350.0, 400.0), (0.0, 350.0)];
    for (row, (a, b)) in rows.iter().zip(want) {
        assert!((row.1 as f64 - at(a)).abs() <= 1.0 && (row.2 as f64 - at(b)).abs() <= 1.0, "{row:?}\n{out}");
    }
}

#[test]
fn a_total_in_the_file_is_not_added_again() {
    let out = draw("s,v\nOpening,100\nIn,50\nSubtotal,150\nOut,-30\nClosing,120\n", &["waterfall", "--stats"]).unwrap();
    assert!(out.contains("Closing: 120") && !out.contains("Total:") && out.contains("from 100 to 120"), "{out}");
    let out = draw("s,v\nIn,50\nOut,-30\nNet,25\n", &["waterfall", "--stats"]).unwrap();
    assert!(out.contains("Net (25) is not the sum of the rows above it (20)") && out.contains("Total: 45"), "{out}");
}

#[test]
fn many_changes_fold_and_the_sum_stays() {
    let mut csv = "s,v\n".to_string();
    for i in 0..60 {
        csv += &format!("step {i},{}\n", (i * 37 % 41) as i64 - 15);
    }
    let sum: i64 = (0..60).map(|i| (i * 37 % 41) as i64 - 15).sum();
    let out = draw(&csv, &["waterfall", "--stats"]).unwrap();
    assert!(out.contains("20 smaller ones") && out.contains(&format!("Total: {sum}")), "{out}");
}
