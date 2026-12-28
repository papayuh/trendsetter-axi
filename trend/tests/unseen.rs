//! A `rise:` or `fall:` line of `--stats` says when one of its two values is
//! not drawn at its own height, so that nobody quotes a number the reader
//! cannot find in the picture.

use trend::cli::{run, Input, Output};

fn trend(args: &[&str], data: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = data.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: false,
        },
        Output {
            writer: &mut out,
            is_terminal: false,
        },
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

/// Days of a price: up to a high, down again, a dip three days before the end
/// that is not the lowest of all, and a last value above the dip.
fn price(days: usize, dip: f64) -> String {
    let mut csv = String::from("day,usd\n");
    for i in 0..days {
        let t = i as f64 / days as f64;
        let mut v = 200.0 + 1000.0 * (t * std::f64::consts::PI).sin();
        if i == 0 {
            v = 150.0;
        }
        if i == days - 4 {
            v = dip;
        }
        csv.push_str(&format!("{i},{v:.2}\n"));
    }
    csv
}

fn fall(text: &str) -> String {
    text.lines().find(|l| l.starts_with("fall: ")).expect(text).to_string()
}

#[test]
fn a_low_inside_a_column_of_several_values_is_on_the_line() {
    // 900 days in fewer than 120 columns: a calm series passes through every
    // value of each, so nothing is said to be missing, in colour or plain.
    let csv = price(900, 160.0);
    for colour in ["always", "never"] {
        let drawn = trend(&["line", "--stats", "--format", "text", "--color", colour, "-w", "100"], &csv);
        assert!(fall(&drawn).contains(" to 160 ("), "{drawn}");
        assert!(!drawn.contains("does not show"), "{drawn}");
        assert!(drawn.contains("every one on the line"), "{drawn}");
    }
}

#[test]
fn a_value_drawn_at_its_own_height_gets_no_such_words() {
    // The dip is the lowest value of all: it stands at its own height.
    let lowest = fall(&trend(&["line", "--stats", "--format", "text", "-w", "100"], &price(900, 20.0)));
    assert!(lowest.contains(" to 20 (") && !lowest.contains("does not show"), "{lowest}");
    // A column for every day: every value is drawn.
    let few = trend(&["line", "--stats", "--format", "text", "--color", "always", "-w", "100"], &price(40, 160.0));
    assert!(!few.contains("does not show"), "{few}");
    // A low that is as good as its column's mean is shown by it.
    let mut flat = String::from("day,v\n");
    for i in 0..900 {
        let v = if i < 450 { 500.0 + i as f64 } else { 950.0 - (i - 450) as f64 * 2.0 };
        flat.push_str(&format!("{i},{}\n", if i == 898 { v - 1.0 } else { v }));
    }
    let near = trend(&["line", "--stats", "--format", "text", "-w", "100"], &flat);
    assert!(!near.contains("does not show"), "{near}");
}

#[test]
fn a_lone_high_of_a_calm_series_is_on_its_line() {
    // 900 days up to 1,000 and down, with a lone high in the middle.
    let mut csv = String::from("day,v\n");
    for i in 0..900 {
        let v = match i {
            450 => 1100,
            0..=450 => 100 + 2 * i,
            _ => 1000 - 2 * (i - 450),
        };
        csv.push_str(&format!("{i},{v}\n"));
    }
    let out = trend(
        &["line", "--stats", "--format", "text", "--color", "always", "-w", "100", "--mark", "none", "--no-summary"],
        &csv,
    );
    assert!(!out.contains("does not show") && out.contains("every one on the line"), "{out}");
}
