//! Ranks over time, followed along their lines.

mod forms_help;
use forms_help::*;

/// Follow the line from the mark at `(x, y)` to the next mark on its right.
fn follow(grid: &[Vec<char>], mut x: usize, mut y: usize) -> (usize, usize) {
    let at = |x: usize, y: usize| grid.get(y).and_then(|r| r.get(x)).copied().unwrap_or(' ');
    let mut way = 0i64;
    loop {
        match way {
            0 => x += 1,
            d => y = (y as i64 + d) as usize,
        }
        match (at(x, y), way) {
            ('●', _) => return (x, y),
            ('─', 0) | ('│', 1 | -1) => {}
            ('╮', 0) => way = 1,
            ('╯', 0) => way = -1,
            ('╰', 1) | ('╭', -1) => way = 0,
            (c, w) => panic!("lost at {x},{y}: {c:?} going {w}"),
        }
    }
}

#[test]
fn a_lone_change_of_places_can_be_followed() {
    // c climbs from 3rd to 1st while a and b step down one after the other.
    let csv = "year,name,v\n2020,a,9\n2020,b,5\n2020,c,1\n2021,a,9\n2021,b,5\n2021,c,7\n2022,a,9\n2022,b,5\n2022,c,7\n";
    let out = draw(csv, &["bump", "-w", "80", "--stats"]).unwrap();
    assert!(out.contains("c: 2020 3 (1), 2021 2 (7), 2022 2 (7)"), "{out}");
    let grid: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
    let row = |place: usize| grid.iter().position(|l| l.iter().collect::<String>().starts_with(&format!("{} {place} ●", ["a", "b", "c"][place - 1]))).unwrap();
    let start = |place: usize| (grid[row(place)].iter().position(|c| *c == '●').unwrap(), row(place));
    let (x, y) = start(1);
    let (x, y) = follow(&grid, x, y);
    assert_eq!(follow(&grid, x, y).1, row(1));
}

#[test]
fn ranks_follow_the_values_and_ties_share_theirs() {
    let csv = "week,team,points\n1,A,3\n1,B,3\n1,C,1\n2,A,3\n2,B,6\n2,C,4\n";
    let out = draw(csv, &["bump", "-x", "week", "--by", "team", "-y", "points", "--stats"]).unwrap();
    for line in ["A: 1 1 (3), 2 3 (3)", "B: 1 1 (3), 2 1 (6)", "C: 1 3 (1), 2 2 (4)"] {
        assert!(out.contains(line), "{line}\n{out}");
    }
    assert!(out.contains("equal values stand in the order they had before"), "{out}");
}

#[test]
fn a_column_of_ranks_is_taken_as_ranks() {
    let csv = "year,name,rank\n2020,a,1\n2020,b,2\n2021,a,2\n2021,b,1\n";
    let out = draw(csv, &["bump", "--stats"]).unwrap();
    assert!(out.contains("1 is the first place") && out.contains("b: 2020 2, 2021 1"), "{out}");
    let out = draw("year,name,time_s\n2020,a,9\n2020,b,2\n", &["bump", "--better", "lower", "--stats"]).unwrap();
    assert!(out.contains("1 has the lowest time_s") && out.contains("b: 2020 1 (2)"), "{out}");
}
