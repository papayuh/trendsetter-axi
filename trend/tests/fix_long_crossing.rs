//! Several long daily series that cross all year read as calm lines.

use std::process::{Command, Stdio};

fn draw(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/long-crossing-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "-x", "date", "-y", "temp", "--by", "city", "--color", "never"])
        .args(args)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// `days` of three cities: a wave a year long each, two that peak in July and
/// one in January, under weather that holds for a few days.
fn cities(days: usize) -> String {
    let mut csv = String::from("date,city,temp\n");
    let mut state = 11u64;
    let mut noise = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as f64 / (1u64 << 31) as f64 - 0.5
    };
    let months = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for (city, level, wave, peak) in [("Lisbon", 17.0, 6.0, 200.0), ("Denver", 11.0, 13.0, 200.0), ("Sydney", 18.0, 6.0, 20.0)] {
        let mut held = 0.0;
        let (mut year, mut month, mut day) = (2023, 0, 1);
        for i in 0..days {
            held = 0.6 * held + 9.0 * noise();
            let v = level + wave * ((i as f64 - peak) / 365.0 * std::f64::consts::TAU).cos() + held;
            csv.push_str(&format!("{year}-{:02}-{day:02},{city},{v:.1}\n", month + 1));
            day += 1;
            if day > months[month] {
                (day, month) = (1, month + 1);
            }
            if month == 12 {
                (month, year) = (0, year + 1);
            }
        }
    }
    csv
}

#[test]
fn a_year_of_days_of_crossing_series_is_drawn_by_the_week() {
    for width in ["80", "120"] {
        let out = draw("year", &cities(365), &["--auto", "-w", width]);
        assert!(out.contains("mean of each 7 days"), "{out}");
        assert!(out.contains("365 values each"), "{out}");
        // Told by the whole year, not by its last day.
        assert!(out.contains("Sydney averages highest at 1") && out.contains("Denver lowest at 1"), "{out}");
    }
    // Asked for the single values, they are drawn.
    let raw = draw("raw", &cities(365), &["--auto", "-w", "80", "--raw"]);
    assert!(!raw.contains("mean of each"), "{raw}");
}

#[test]
fn several_years_of_days_take_a_longer_period() {
    let out = draw("years", &cities(1095), &["--auto", "-w", "100"]);
    assert!(out.contains("mean of each 14 days"), "{out}");
}

#[test]
fn slow_lines_that_cross_now_and_then_are_drawn_as_they_are() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/rates.csv");
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args(["line", path, "--auto", "-w", "100", "--color", "never"]).output().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(!out.contains("mean of each") && out.contains("fed funds 3.88"), "{out}");
}
