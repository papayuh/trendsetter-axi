//! Contours: the lines lie where the heights say.

mod forms_help;
use forms_help::*;

/// Cells with dots, as columns of the text, of each row of the plot.
fn dots(out: &str) -> Vec<Vec<usize>> {
    out.lines()
        .map(|l| l.chars().enumerate().filter(|c| ('\u{2801}'..='\u{28ff}').contains(&c.1)).map(|c| c.0).collect())
        .collect()
}

#[test]
fn a_slope_has_straight_lines_at_its_heights() {
    // Height is x: lines at 20, 40, 60 and so on stand upright at those x.
    let mut csv = "x,y,h\n".to_string();
    (0..=10).for_each(|x| (0..=10).for_each(|y| csv += &format!("{},{y},{}\n", x * 10, x * 10)));
    let out = draw(&csv, &["contour", "-x", "x", "-y", "y", "-z", "h", "-w", "100", "--stats"]).unwrap();
    assert!(out.contains("lines at 20, 40, 60, 80"), "{out}");
    let axis: Vec<char> = out.lines().find(|l| l.matches('▏').count() > 3).unwrap().chars().collect();
    let marks: Vec<usize> = axis.iter().enumerate().filter(|c| *c.1 == '▏').map(|c| c.0).collect();
    let text: String = axis.iter().collect();
    let eighty = marks[text.split('▏').skip(1).position(|t| t.trim() == "80").unwrap()];
    let cell = |v: f64| marks[0] as f64 + (eighty - marks[0]) as f64 * v / 80.0;
    let rows: Vec<Vec<usize>> = dots(&out).into_iter().filter(|r| r.len() == 4).collect();
    assert!(rows.len() > 10, "{out}");
    for row in rows {
        for (c, v) in row.iter().zip([20.0, 40.0, 60.0, 80.0]) {
            assert!((*c as f64 + 0.5 - cell(v)).abs() <= 1.0, "{c} for {v}\n{out}");
        }
    }
}

#[test]
fn a_table_with_holes_draws_and_scattered_heights_do_not() {
    let mut csv = "x,y,h\n".to_string();
    (0..8).for_each(|x| (0..8).filter(|y| (x, *y) != (3, 3)).for_each(|y| csv += &format!("{x},{y},{}\n", x * y)));
    let out = draw(&csv, &["contour", "-x", "x", "-y", "y", "-z", "h"]).unwrap();
    assert!(out.contains("1 of 64 spots without a value"), "{out}");
    let mut csv = "x,y,h\n".to_string();
    (0..40).for_each(|i| csv += &format!("{},{},{i}\n", (i * 37 % 101) as f64 / 7.0, (i * 53 % 97) as f64 / 3.0));
    let err = draw(&csv, &["contour", "-x", "x", "-y", "y", "-z", "h"]).unwrap_err();
    assert!(err.contains("needs h for every x and y"), "{err}");
}

#[test]
fn points_on_one_line_are_refused() {
    let csv: String = "x,y\n".to_string() + &(0..50).map(|i| format!("{i}.5,{}\n", i * 2)).collect::<String>();
    let err = draw(&csv, &["contour", "-x", "x", "-y", "y"]).unwrap_err();
    assert!(err.contains("on one line"), "{err}");
}
