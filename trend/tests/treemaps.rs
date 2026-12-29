//! Treemaps: the area of a tile is its share.

mod forms_help;
use forms_help::*;

#[test]
fn shares_and_sums() {
    let out = draw("n,g,v\na,x,50\nb,x,25\nc,y,20\nd,y,5\na,x,0\ne,y,-3\n", &["treemap", "--by", "g", "-y", "v", "--stats"]).unwrap();
    for line in ["x: 75 (75%) in 2 names", "y: 25 (25%) in 2 names", "x / a: 50 (50%)", "y / d: 5 (5%)", "1 row below 0 left out"] {
        assert!(out.contains(line), "{line}\n{out}");
    }
}

#[test]
fn a_tile_is_as_large_as_its_share() {
    // Half, a quarter, a quarter: side by side, with a line after each.
    let out = draw("n,v\na,2\nb,1\nc,1\n", &["treemap", "-w", "100"]).unwrap();
    let rows: Vec<Vec<usize>> = out
        .lines()
        .map(|l| l.chars().enumerate().filter(|c| c.1 == '│').map(|c| c.0 + 1).collect())
        .filter(|l: &Vec<usize>| !l.is_empty())
        .collect();
    assert!(rows.len() > 8 && rows.iter().all(|r| *r == [50, 75]), "{rows:?}\n{out}");
}

#[test]
fn small_ones_are_counted() {
    let mut csv = "n,v\nbig,10000\n".to_string();
    (0..100).for_each(|i| csv += &format!("s{i},1\n"));
    let out = draw(&csv, &["treemap"]).unwrap();
    assert!(out.contains("100 names too small for a tile stand together as others"), "{out}");
}
