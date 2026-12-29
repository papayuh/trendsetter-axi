//! Clusters: who joins whom, and at what distance.

mod forms_help;
use forms_help::*;

#[test]
fn near_rows_join_first_and_groups_are_found() {
    let out = draw("name,a\nw,1\nx,2\ny,10\nz,12\n", &["cluster", "--stats", "-w", "100"]).unwrap();
    // The spread of 1, 2, 10, 12 is 4.76.
    let spread = (((5.25f64).powi(2) + 4.25f64.powi(2) + 3.75f64.powi(2) + 5.75f64.powi(2)) / 4.0).sqrt();
    let joins: Vec<f64> = out
        .lines()
        .filter_map(|l| l.strip_prefix("joined at ")?.split(':').next()?.parse().ok())
        .collect();
    let want = [(9.0 + 11.0 + 8.0 + 10.0) / 4.0, 2.0, 1.0];
    assert_eq!(joins.len(), 3, "{out}");
    for (j, w) in joins.iter().zip(want) {
        assert!((j - w / spread).abs() < 1e-3, "{j} {w}\n{out}");
    }
    assert!(out.contains("2 groups, of 2 and 2 rows, w and x are most alike"), "{out}");
}

#[test]
fn every_leaf_hangs_on_the_tree() {
    let mut csv = "name,a,b\n".to_string();
    (0..23).for_each(|i| csv += &format!("n{i},{},{}\n", i * 7 % 23, i * i % 19));
    let out = draw(&csv, &["cluster", "-w", "110"]).unwrap();
    let tree: Vec<Vec<char>> = out.lines().filter(|l| l.contains("─ n") || l.contains("┴ n")).map(|l| l.chars().collect()).collect();
    assert_eq!(tree.len(), 23, "{out}");
    // Each glyph that leaves downwards meets one that leaves upwards.
    let down = |c: char| "│├┤┬┼┌┐".contains(c);
    let up = |c: char| "│├┤┴┼└┘".contains(c);
    for y in 0..22 {
        for x in 0..40 {
            assert_eq!(down(tree[y][x]), up(tree[y + 1][x]), "{x},{y}\n{out}");
        }
    }
}

#[test]
fn a_cut_tree_says_how_many_it_stands_for() {
    let mut csv = "name,a\n".to_string();
    (0..100).for_each(|i| csv += &format!("n{i},{}\n", (i * 37 % 100) as f64 * 1.01));
    let out = draw(&csv, &["cluster", "--top", "10"]).unwrap();
    let more: usize = out.split_whitespace().filter_map(|w| w.strip_prefix('+')?.parse::<usize>().ok()).sum();
    assert!(out.contains("cut at 10 branches"), "{out}");
    assert_eq!(more, 90, "{out}");
}
