//! Values from 0 to 1 take no log axis unasked; other wide ones still do.
mod forms_help;
use forms_help::draw;

/// Model scores: half near 0, down to 1e-12, and half near `top`.
fn scores(top: f64) -> String {
    let mut csv = "prob,other,actual\n".to_string();
    for i in 0..60 {
        let p = match i % 3 {
            0 => top * (1.0 - 0.001 * i as f64),
            1 => top * 0.01,
            _ => top * 10f64.powi(-(i % 11) - 2),
        };
        csv += &format!("{p},{i},{}\n", ["yes", "no"][i as usize % 2]);
    }
    csv
}

/// A few values near `top` and all others within a ten-thousandth of it: a
/// plain axis shows one block.
fn squeezed(top: f64) -> String {
    let mut csv = "prob,other,actual\n".to_string();
    for i in 0..60 {
        let p = if i % 10 == 0 { top * (1.0 - 0.001 * f64::from(i)) } else { top * 1e-4 * (1.0 + f64::from(i) / 60.0) };
        csv += &format!("{p},{i},{}\n", ["yes", "no"][i as usize % 2]);
    }
    csv
}

const KINDS: [&[&str]; 4] = [
    &["ecdf", "-y", "prob", "--by", "actual"],
    &["box", "-y", "prob", "--by", "actual"],
    &["scatter", "-x", "other", "-y", "prob"],
    &["range", "-x", "actual", "-y", "prob"],
];

fn logs(csv: &str, kind: &[&str], more: &[&str]) -> bool {
    draw(csv, &[kind, &["-w", "90"], more].concat()).unwrap().contains("log scale")
}

#[test]
fn scores_are_drawn_from_0_to_1() {
    for kind in KINDS {
        assert!(!logs(&scores(1.0), kind, &[]), "{kind:?}");
        assert!(logs(&scores(1.0), kind, &["--log"]), "{kind:?} --log");
    }
}

#[test]
fn small_chances_and_large_numbers_keep_their_log_axis() {
    for kind in KINDS {
        assert!(logs(&squeezed(0.04), kind, &[]), "{kind:?} to 0.04");
        assert!(logs(&squeezed(3000.0), kind, &[]), "{kind:?} to 3,000");
    }
}
