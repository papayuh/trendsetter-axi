//! Surfaces: seen from the side that --turn names.

mod forms_help;
use forms_help::*;

/// A flat field with one spike at `(x, y)` of a grid of 11 by 11.
fn spike(at: (i32, i32)) -> String {
    let mut csv = "x,y,h\n".to_string();
    (0..11).for_each(|x| (0..11).for_each(|y| csv += &format!("{x},{y},{}\n", if (x, y) == at { 10 } else { 0 })));
    csv
}

/// The column and row of the topmost dot.
fn tip(out: &str) -> (usize, usize) {
    out.lines()
        .enumerate()
        .skip(3)
        .find_map(|(y, l)| Some((l.chars().position(|c| ('\u{2801}'..='\u{28ff}').contains(&c))?, y)))
        .unwrap()
}

fn seen(at: (i32, i32), turn: &str) -> String {
    draw(&spike(at), &["surface", "-x", "x", "-y", "y", "-z", "h", "-w", "100", "--turn", turn]).unwrap()
}

#[test]
fn turning_walks_around_it() {
    // From the front x runs to the right; half a turn shows the back.
    assert!(tip(&seen((2, 5), "0")).0 < 45);
    assert!(tip(&seen((8, 5), "0")).0 > 55);
    assert!(tip(&seen((2, 5), "180")).0 > 55);
    // A quarter: y, that ran away from the eye, now runs to the left.
    assert!(tip(&seen((5, 2), "90")).0 > 55);
    assert_eq!(seen((3, 4), "-90"), seen((3, 4), "270"));
}

#[test]
fn what_stands_behind_is_hidden() {
    // A wall in front of a low bump: with and without the bump it is the same.
    let field = |bump: i32| {
        let mut csv = "x,y,h\n".to_string();
        (0..11).for_each(|x| {
            (0..11).for_each(|y| csv += &format!("{x},{y},{}\n", if y == 2 { 100 } else if (x, y) == (5, 3) { bump } else { 0 }))
        });
        draw(&csv, &["surface", "-x", "x", "-y", "y", "-z", "h", "-w", "100", "--turn", "0", "--no-summary"]).unwrap()
    };
    assert_eq!(field(0), field(20));
}

#[test]
fn numbers_and_refusals() {
    let out = draw(&spike((3, 7)), &["surface", "-x", "x", "-y", "y", "-z", "h", "--stats"]).unwrap();
    assert!(out.contains("highest at x 3, y 7") && out.contains("n=121 min=0 max=10"), "{out}");
    assert!(draw("x,y,h\n1,1,1\n2,2,2\n3,3,9\n", &["surface", "-x", "x", "-y", "y", "-z", "h"]).is_err());
    assert!(draw("x,y\n1,1\n2,2\n", &["line", "--turn", "20"]).unwrap_err().contains("--turn works with surface only"));
}
