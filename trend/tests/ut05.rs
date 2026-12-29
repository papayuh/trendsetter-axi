//! The highest and lowest value are among the marks of a long series.
mod forms_help;
use forms_help::draw;

#[test]
fn of_many_turns_the_two_extremes_are_marked() {
    // Waves of uneven length and height, with one top and one low of their own.
    let (mut seed, mut values) = (7u64, Vec::new());
    for wave in 0..16 {
        seed = (seed * 1_103_515_245 + 12_345) % (1 << 31);
        let n = 9 + seed % 23;
        let high = if wave == 4 { 25.31 } else { 20.0 + ((seed / 64) % 5) as f64 * 0.5 };
        let low = if wave == 11 { 2.17 } else { 6.0 + ((seed / 512) % 5) as f64 * 0.5 };
        values.extend((0..n).map(|j| low + (high - low) * (1.0 - (2.0 * j as f64 / n as f64 - 1.0).abs())));
    }
    let top = values.iter().copied().fold(0.0, f64::max);
    let csv: String = values.iter().enumerate().map(|(i, v)| format!("{i},{v:.2}\n")).collect();
    let out = draw(&format!("x,ice\n{csv}"), &["line", "--auto", "-w", "90"]).unwrap();
    // Each once in the sentence and once on the plot; no other turn is marked.
    for value in [format!("{top:.2}"), "2.17".to_string()] {
        assert_eq!(out.matches(&value).count(), 2, "{value}\n{out}");
    }
    let marks = out.lines().skip(3).flat_map(str::split_whitespace).filter(|w| w.contains('.') && w.parse::<f64>().is_ok());
    assert_eq!(marks.count(), 3, "two marks and the end\n{out}");
}
