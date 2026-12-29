//! Candles, read back from plain text.

mod forms_help;
use forms_help::*;

/// The value at a row edge, by the labels of the axis: a tick is the bottom
/// edge of its row.
fn value_at(lines: &[&str], edge: f64) -> f64 {
    let ticks: Vec<(f64, f64)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Some((i as f64 + 1.0, l.split_whitespace().next()?.parse().ok()?)))
        .collect();
    let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
    a.1 + (edge - a.0) * (b.1 - a.1) / (b.0 - a.0)
}

#[test]
fn bodies_and_wicks_stand_at_their_prices() {
    let rows: [(f64, f64, f64, f64); 3] = [(20.0, 80.0, 10.0, 70.0), (70.0, 95.0, 25.0, 30.0), (30.0, 90.0, 5.0, 85.0)];
    let mut csv = "date,open,high,low,close\n".to_string();
    for (i, (o, h, l, c)) in rows.iter().enumerate() {
        csv += &format!("2025-01-{:02},{o},{h},{l},{c}\n", i + 6);
    }
    let out = draw(&csv, &["candle", "-w", "60", "--no-summary"]).unwrap();
    let all: Vec<&str> = out.lines().collect();
    let axis = all.iter().position(|l| l.contains("│Jan 6")).unwrap();
    let lines = &all[3..axis];
    let grid: Vec<Vec<char>> = lines.iter().map(|l| l.chars().collect()).collect();
    let left = all[axis].chars().position(|c| c == '│').unwrap() - 1;
    let tall = value_at(lines, 0.0) - value_at(lines, 1.0);
    for (i, (o, h, l, c)) in rows.iter().enumerate() {
        let glyph = if c >= o { '█' } else { '░' };
        let middle = left + i * 4 + 1;
        let held = |want: &dyn Fn(char) -> bool| -> Vec<usize> {
            (0..grid.len()).filter(|&y| grid[y].get(middle).is_some_and(|c| want(*c))).collect()
        };
        let body = held(&|g| g == glyph);
        let whole = held(&|g| g == glyph || "│╷╵".contains(g));
        for (edge, want) in [
            (body[0], o.max(*c)),
            (body[body.len() - 1] + 1, o.min(*c)),
            (whole[0], *h),
            (whole[whole.len() - 1] + 1, *l),
        ] {
            let got = value_at(lines, edge as f64);
            assert!((got - want).abs() <= tall, "{i}: {got} for {want}\n{out}");
        }
    }
}

#[test]
fn days_become_weeks_with_their_first_open_and_last_close() {
    // 200 days in a row, from a Monday; each week is known in advance.
    let mut csv = "date,open,high,low,close,volume\n".to_string();
    for i in 0..200i64 {
        let day = trend::time::days_from_civil(2024, 1, 1) + i;
        let d = trend::time::DateTime::from_ms(day * trend::time::DAY_MS);
        csv += &format!("{}-{:02}-{:02},{},{},{},{},10\n", d.year, d.month, d.day, 100 + i, 110 + i, 90 + i, 101 + i);
    }
    let out = draw(&csv, &["candle", "-w", "80", "--stats"]).unwrap();
    assert!(out.contains("each candle is a week"), "{out}");
    // Week 28 is days 189 to 195.
    assert!(out.contains("Jul 8: open=289 high=305 low=279 close=296 volume=70"), "{out}");
    assert!(out.contains("rows=200 first open=100 last close=300 high=309 (Jul 18) low=90 (Jan 1)"), "{out}");
}

#[test]
fn what_is_missing_or_doubled_is_said() {
    let e = draw("date,open,close\n2025-01-01,1,2\n", &["candle"]).unwrap_err();
    assert!(e.contains("no column for high"), "{e}");
    let e = draw("d,s,open,high,low,close\n2025-01-01,A,1,2,1,2\n2025-01-01,B,1,2,1,2\n", &["candle"]).unwrap_err();
    assert!(e.contains("same time") && e.contains("--where"), "{e}");
}
