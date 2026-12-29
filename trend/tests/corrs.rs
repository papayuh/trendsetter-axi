//! Correlations, read back from the matrix.

mod forms_help;
use forms_help::*;

#[test]
fn every_cell_holds_the_r_of_its_two_columns() {
    // Worked out by hand here, the plain way.
    let columns = 6;
    let rows = 50;
    let v = |r: usize, c: usize| ((r * (c + 3)) as f64 * 0.7).sin() + r as f64 * 0.02 * c as f64 * if c.is_multiple_of(2) { 1.0 } else { -1.0 };
    let mut csv = (0..columns).map(|c| format!("c{c}")).collect::<Vec<_>>().join(",") + "\n";
    for r in 0..rows {
        csv += &((0..columns).map(|c| v(r, c).to_string()).collect::<Vec<_>>().join(",") + "\n");
    }
    let r_of = |a: usize, b: usize| {
        let n = rows as f64;
        let mean = |c: usize| (0..rows).map(|r| v(r, c)).sum::<f64>() / n;
        let (ma, mb) = (mean(a), mean(b));
        let cov: f64 = (0..rows).map(|r| (v(r, a) - ma) * (v(r, b) - mb)).sum();
        let var = |c: usize, m: f64| (0..rows).map(|r| (v(r, c) - m).powi(2)).sum::<f64>();
        cov / (var(a, ma) * var(b, mb)).sqrt()
    };
    for width in ["48", "80"] {
        let out = draw(&csv, &["corr", "-w", width, "--no-summary"]).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        let first = lines.iter().position(|l| *l == "c0").unwrap();
        for i in 1..columns {
            let words: Vec<&str> = lines[first + i].split_whitespace().collect();
            assert_eq!(words.len(), i + 1, "{out}");
            assert_eq!(words[i], format!("c{i}"));
            for (j, word) in words[..i].iter().enumerate() {
                let got: f64 = word.replace('−', "-").parse().unwrap();
                assert!((got - r_of(i, j)).abs() <= 0.0051, "{i} {j}: {got} {}", r_of(i, j));
            }
        }
    }
}

#[test]
fn a_column_that_never_changes_and_an_id_are_left_out_in_words() {
    let mut csv = "id,a,b,k\n".to_string();
    for i in 0..20 {
        csv += &format!("{i},{},{},7\n", i * i % 7, i * 3 % 5);
    }
    let out = draw(&csv, &["corr"]).unwrap();
    assert!(out.contains("left out as numbering: id") && out.contains("one value throughout: k"), "{out}");
}

#[test]
fn only_a_perfect_fit_is_written_as_one() {
    let mut csv = "a,b,c,d\n".to_string();
    for i in 0..30 {
        csv += &format!("{i}.5,{},{},{}\n", i * 2 + 1, -i, i as f64 + if i == 3 { 1.5 } else { 0.0 });
    }
    let out = draw(&csv, &["corr", "-y", "a,b,c,d", "--no-summary"]).unwrap();
    let at = out.lines().position(|l| l == "a").unwrap();
    let rows: Vec<Vec<&str>> = out.lines().skip(at).take(4).map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(rows[1], ["1", "b"]);
    assert_eq!(rows[2], ["−1", "−1", "c"]);
    assert_eq!(rows[3], ["0.99", "0.99", "−0.99", "d"], "{out}");
}
