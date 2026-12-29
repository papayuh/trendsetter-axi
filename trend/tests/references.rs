//! `--target` on a scatter, and `--target x`: the line y = x.
mod forms_help;
use forms_help::draw;

const SCATTER: &[&str] = &["scatter", "-x", "x", "-y", "y", "-w", "80"];

/// Forty points about zero, 24 above it, 14 below and two on it.
fn residuals() -> String {
    let rows: String = (0..40)
        .map(|i| {
            let y = match i {
                0..=23 => 1 + i % 7,
                24..=37 => -1 - i % 5,
                _ => 0,
            };
            format!("{},{y},{}\n", i * 37 % 41, ["a", "b"][i as usize % 2])
        })
        .collect();
    format!("x,y,half\n{rows}")
}

#[test]
fn a_level_on_a_scatter_with_the_points_on_each_side() {
    let out = draw(&residuals(), &[SCATTER, &["--target", "0", "--stats"]].concat()).unwrap();
    assert!(out.contains("24 points lie above 0, 14 below, 2 on it"), "{out}");
    assert!(out.contains("target 0: above=24 below=14 on=2"), "{out}");
    let rule = out.lines().find(|l| l.contains("╌╌╌")).unwrap_or_else(|| panic!("{out}"));
    assert!(rule.trim_start().starts_with("0 "), "{out}");
}

#[test]
fn the_range_goes_out_to_the_level() {
    let out = draw("x,y\n1,5\n2,6\n3,7\n4,6\n", &[SCATTER, &["--target", "20"]].concat()).unwrap();
    assert!(out.contains("0 points lie above 20, 4 below"), "{out}");
    assert!(out.lines().any(|l| l.contains("╌╌╌") && l.trim_start().starts_with("20 ")), "{out}");
}

#[test]
fn each_group_in_a_panel_of_its_own_has_the_line() {
    let out = draw(&residuals(), &[SCATTER, &["--target", "0", "--facet", "half"]].concat()).unwrap();
    let rule = out.lines().find(|l| l.contains("╌╌╌")).unwrap();
    assert!(rule.matches("0 ").count() >= 2, "{out}");
    assert!(out.contains("12 above"), "{out}");
}

/// The first and last rows of a plot, by its axis labels.
fn corners(out: &str, top: &str, bottom: &str) -> (String, String) {
    let row = |label: &str| {
        let line = out.lines().find(|l| l.trim_start().starts_with(&format!("{label} ")));
        line.unwrap_or_else(|| panic!("no row {label}: {out}")).to_string()
    };
    (row(top), row(bottom))
}

fn dots(line: &str) -> Vec<usize> {
    let braille = |c: char| ('\u{2801}'..='\u{28ff}').contains(&c);
    line.chars().enumerate().filter(|c| braille(c.1)).map(|c| c.0).collect()
}

#[test]
fn y_equals_x_runs_from_corner_to_corner_under_lines() {
    let rows: String = (0..=20).map(|i| (f64::from(i) / 20.0, i)).map(|(x, _)| format!("{x},{:.3},{:.3}\n", x.sqrt(), x.powf(0.3))).collect();
    let out = draw(&format!("fpr,one,two\n{rows}"), &["line", "-x", "fpr", "--target", "x", "-w", "80"]).unwrap();
    assert!(out.contains("points above and below y = x: "), "{out}");
    assert!(out.contains("one 19 and 0") && out.contains("two 19 and 0"), "{out}");
    let (_, bottom) = corners(&out, "1.0", "0");
    assert!(dots(&bottom)[0] <= 6, "{out}");
    let highest = out.lines().find(|l| !dots(l).is_empty()).unwrap();
    assert!(dots(highest)[0] > 50, "{out}");
}

#[test]
fn y_equals_x_goes_through_equal_values_on_log_axes() {
    let rows: String = (0..30).map(|i| 10f64.powf(f64::from(i) / 10.0)).map(|v| format!("{v:.3},{:.3}\n", 1001.0 / v)).collect();
    let out = draw(&format!("x,y\n{rows}"), &[SCATTER, &["--log", "--target", "x", "--height", "20"]].concat()).unwrap();
    assert!(out.contains("both on log scales"), "{out}");
    // At 1 on the left, at 1,000 in the last quarter.
    let (top, bottom) = corners(&out, "1k", "1");
    let (top, bottom) = (dots(&top), dots(&bottom));
    assert!(bottom.first().is_some_and(|&c| c < 12), "{out}");
    assert!(top.last().is_some_and(|&c| c > 60), "{out}");
}

#[test]
fn a_target_that_is_no_number_or_has_no_numbers_on_x() {
    let e = draw(&residuals(), &[SCATTER, &["--target", "high"]].concat()).unwrap_err();
    assert!(e.contains("a scatter takes a number") && e.contains("y = x"), "{e}");
    let e = draw("d,v\n2026-01-01,1\n2026-01-02,2\n2026-01-03,4\n", &["line", "--target", "x"]).unwrap_err();
    assert!(e.contains("needs numbers on x"), "{e}");
}
