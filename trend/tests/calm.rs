//! Several jumpy series on one plot: drawn as the means of whole periods, said
//! in the subtitle, the note and the sentence, and by one rule for all lines.

mod readback;

use readback::{table, Rng};
use trend::canvas::Role;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::frame::{Frame, Surface};
use trend::theme::Tone;

/// A household's solar roof over 84 days from 2026-10-01, kWh a day.
const PRODUCED: [f64; 84] = [
    9.8, 9.2, 19.6, 17.8, 14.8, 20.8, 12.3, 20.1, 14.0, 11.8,
    9.0, 12.5, 17.4, 18.3, 20.6, 11.6, 17.4, 20.5, 14.3, 14.4,
    20.1, 19.9, 19.7, 19.2, 10.9, 15.2, 12.4, 14.3, 12.2, 18.2,
    15.5, 5.8, 9.2, 18.1, 16.8, 16.7, 17.6, 10.4, 9.0, 9.2,
    17.0, 16.9, 16.7, 14.7, 16.4, 13.6, 16.1, 15.9, 15.0, 13.5,
    11.5, 8.0, 8.0, 15.0, 14.8, 11.5, 11.5, 10.9, 7.6, 11.7,
    11.5, 13.8, 13.7, 13.5, 10.4, 8.6, 12.1, 12.5, 12.7, 12.6,
    9.8, 4.3, 7.7, 7.3, 6.0, 11.7, 9.1, 6.5, 8.6, 7.5,
    6.1, 6.5, 6.2, 8.9,
];
const USED: [f64; 84] = [
    11.9, 11.3, 12.7, 15.6, 10.4, 12.3, 9.0, 12.4, 14.4, 14.8,
    13.8, 13.4, 13.3, 10.7, 10.4, 10.7, 15.1, 11.8, 14.1, 9.2,
    14.4, 12.2, 13.7, 17.2, 17.9, 13.7, 12.9, 14.4, 14.9, 13.9,
    17.4, 16.8, 14.7, 12.2, 16.7, 15.3, 14.2, 16.2, 19.5, 17.9,
    15.8, 15.8, 14.5, 15.5, 19.0, 18.5, 15.6, 16.3, 15.2, 15.3,
    16.7, 19.2, 18.4, 18.0, 15.7, 17.5, 20.2, 15.7, 24.2, 20.3,
    18.2, 18.4, 14.9, 15.8, 17.5, 18.2, 19.9, 17.2, 18.6, 18.4,
    19.9, 20.4, 24.3, 23.1, 19.2, 18.0, 19.2, 20.5, 19.8, 21.3,
    24.2, 17.3, 19.1, 20.9,
];
/// The means of days 1–7, 8–14 and so on, worked out with python3 from the file.
const PRODUCED_WEEKS: [f64; 12] = [
    14.900000, 14.728571, 16.985714, 15.942857, 13.685714, 13.828571, 15.485714, 11.757143, 11.528571, 11.771429, 7.985714, 7.185714,
];
const USED_WEEKS: [f64; 12] = [
    11.885714, 13.257143, 12.242857, 14.571429, 15.228571, 16.385714, 16.371429, 17.257143, 18.842857, 17.942857, 20.585714, 20.442857,
];

/// Day `i` counted from 2026-10-01.
fn day(i: usize) -> String {
    let months = [("10", 31), ("11", 30), ("12", 31)];
    let mut left = i;
    for (month, days) in months {
        if left < days {
            return format!("2026-{month}-{:02}", left + 1);
        }
        left -= days;
    }
    format!("2027-01-{:02}", left + 1)
}

fn csv_of(names: &[&str], series: &[&[f64]]) -> String {
    let mut csv = format!("date,{}\n", names.join(","));
    for i in 0..series[0].len() {
        let row: Vec<String> = series.iter().map(|s| s[i].to_string()).collect();
        csv.push_str(&format!("{},{}\n", day(i), row.join(",")));
    }
    csv
}

fn draw(csv: &str, options: &Options) -> Frame {
    let table = table(csv);
    let spec = LineSpec {
        x: 0,
        ys: (1..table.columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    render(&table, &spec, options).unwrap()
}

fn options(width: usize) -> Options {
    Options {
        width,
        unit: Some("kWh".to_string()),
        stats: true,
        surface: Surface::Colour,
        ..Options::default()
    }
}

fn solar(options: &Options) -> Frame {
    draw(&csv_of(&["produced_kwh", "used_kwh"], &[&PRODUCED, &USED]), options)
}

/// All of the text of a chart, its wrapped lines joined by one space.
fn text(frame: &Frame) -> String {
    let plain = frame.to_plain();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn notes(frame: &Frame) -> String {
    frame.meta.notes.join(" · ")
}

fn averaged(frame: &Frame) -> bool {
    text(frame).contains("mean of each")
}

#[test]
fn the_solar_weeks_are_the_means_of_the_file() {
    let frame = solar(&options(76));
    for (name, want) in [("produced_kwh", PRODUCED_WEEKS), ("used_kwh", USED_WEEKS)] {
        let lead = format!("drawn: mean of each 7 days from 2026-10-01; {name} ");
        let line = frame.meta.stats.iter().find_map(|l| l.strip_prefix(&lead));
        let got: Vec<&str> = line.unwrap_or_else(|| panic!("{:?}", frame.meta.stats)).split(", ").collect();
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (got, want) in got.iter().zip(want) {
            let places = got.split_once('.').map_or(0, |p| p.1.len());
            let half = 0.5 * 10f64.powi(-(places as i32));
            assert!((got.parse::<f64>().unwrap() - want).abs() <= half + 1e-6, "{got} {want}");
        }
    }
    // The raw figures stay, and no line speaks of the raw changes of places.
    let stats = frame.meta.stats.join("\n");
    assert!(stats.contains("produced_kwh: n=84 first=9.8 (2026-10-01)"), "{stats}");
    assert!(stats.contains("max=24.3 (2026-12-12)"), "{stats}");
    assert!(!stats.lines().any(|l| l.starts_with("crosses: ")), "{stats}");
    assert!(!stats.contains("columns: each") && !stats.contains("does not show"), "{stats}");
    let crossed = "drawn crosses: used_kwh above produced_kwh from the 7 days from 2026-10-29";
    assert!(stats.contains(crossed), "{stats}");
}

#[test]
fn the_chart_says_that_it_draws_means() {
    for width in [64, 76, 100, 116] {
        for surface in [Surface::Plain, Surface::Colour] {
            let frame = solar(&Options { surface, ..options(width) });
            let said = text(&frame);
            assert!(said.contains("Oct 1 – Dec 23, 2026 · kWh · mean of each 7 days"), "{said}");
            assert!(
                said.contains(
                    "used is above produced from Oct 29 on, ends at 20.44 against 7.19 (7-day means)"
                ),
                "{said}"
            );
            assert!(
                notes(&frame).starts_with(
                    "84 values each: every point of a line is the mean of 7 days, counted from Oct 1"
                ),
                "{}",
                notes(&frame)
            );
            assert!(!notes(&frame).contains("averages the points"), "{}", notes(&frame));
            assert!(said.contains("produced 7.19") && said.contains("used 20.44"), "{said}");
        }
    }
}

#[test]
fn every_dot_lies_on_the_lines_through_the_means() {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    for width in [64, 76, 116] {
        let frame = solar(&options(width));
        let plot = &frame.meta.plots[0];
        let (x, y) = (&plot.x_scale, &plot.y_scale);
        // Each mean at the middle of its seven days, in dot columns and rows.
        let day_ms = 86_400_000.0;
        let lines: Vec<Vec<(f64, f64)>> = [PRODUCED_WEEKS, USED_WEEKS]
            .iter()
            .map(|weeks| {
                weeks
                    .iter()
                    .enumerate()
                    .map(|(k, &v)| {
                        let at = x.min + (7 * k + 3) as f64 * day_ms;
                        (x.dot(at) as f64, y.pos(v) / 8.0 - 1.0 + 16.6 / 28.0)
                    })
                    .collect()
            })
            .collect();
        let mut lit = Vec::new();
        for row in 0..y.rows() {
            for c in 0..plot.w {
                let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
                let code = u32::from(cell.ch);
                if !matches!(cell.role, Role::Paint { fg: Tone::Series(_), .. }) {
                    continue;
                }
                for (side, bits) in BITS.iter().enumerate() {
                    for (dy, bit) in bits.iter().enumerate() {
                        if (0x2801..0x2900).contains(&code) && (code - 0x2800) & bit != 0 {
                            let px = [9.9, 14.65, 19.4, 24.2][dy];
                            lit.push(((2 * c + side) as f64, row as f64 + px / 28.0));
                        }
                    }
                }
            }
        }
        assert!(!lit.is_empty());
        // Within a dot column either way of a line and half a row of it.
        for &(column, height) in &lit {
            let near = lines.iter().any(|line| {
                line.windows(2).any(|w| {
                    let ((a, p), (b, q)) = (w[0], w[1]);
                    if column < a - 1.0 || column > b + 1.0 {
                        return false;
                    }
                    let at = |c: f64| p + (q - p) * (c.clamp(a, b) - a) / (b - a);
                    let (lo, hi) = (at(column - 1.0), at(column + 1.0));
                    height >= lo.min(hi) - 0.5 && height <= lo.max(hi) + 0.5
                })
            });
            assert!(near, "width {width}: dot {column} {height}\n{}", frame.to_plain());
        }
        // And every mean has a dot.
        for &(column, height) in lines.iter().flatten() {
            let held = lit.iter().any(|d| (d.0 - column).abs() <= 1.0 && (d.1 - height).abs() <= 0.25);
            assert!(held, "width {width}: mean {column} {height}\n{}", frame.to_plain());
        }
    }
}

/// Values uniform within 4 of `level`.
fn jumpy(seed: u64, n: usize, level: f64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    (0..n).map(|_| ((level + 8.0 * rng.unit() - 4.0) * 10.0).round() / 10.0).collect()
}

#[test]
fn the_rule_takes_several_jumpy_series_and_six_periods() {
    let (a, b) = (jumpy(1, 84, 10.0), jumpy(2, 84, 14.0));
    assert!(averaged(&draw(&csv_of(&["a", "b"], &[&a, &b]), &options(76))));
    let smooth: Vec<f64> = (0..84).map(|i| 10.0 + (i as f64 / 9.0).sin() * 4.0).collect();
    let other: Vec<f64> = smooth.iter().map(|v| v + 3.0).collect();
    assert!(!averaged(&draw(&csv_of(&["a", "b"], &[&smooth, &other]), &options(76))));
    // One jumpy series is drawn as period means too.
    assert!(averaged(&draw(&csv_of(&["a"], &[&a]), &options(76))));
    // Five weeks are too few, a sixth of one day is a period of its own.
    let few = draw(&csv_of(&["a", "b"], &[&a[..35], &b[..35]]), &options(76));
    assert!(!averaged(&few), "{}", text(&few));
    let six = draw(&csv_of(&["a", "b"], &[&a[..36], &b[..36]]), &options(76));
    assert!(averaged(&six), "{}", text(&six));
    assert!(notes(&six).contains("; the last, from Nov 5, holds 1 value"), "{}", notes(&six));
}

#[test]
fn raw_draws_every_value_by_one_rule() {
    for surface in [Surface::Plain, Surface::Colour] {
        let frame = solar(&Options { raw: true, surface, ..options(116) });
        assert!(!averaged(&frame), "{}", text(&frame));
        let notes = notes(&frame);
        assert!(!notes.contains("averages the points"), "{notes}");
        assert!(!notes.contains("produced:") && !notes.contains("used:"), "{notes}");
        let said = text(&frame);
        assert!(said.contains("produced 8.9") && said.contains("used 20.9"), "{said}");
    }
}

#[test]
fn one_rule_also_where_the_periods_are_too_few() {
    // A walk and noise, 40 days in a narrow plot: more than one and a half a
    // cell, and too few weeks.
    let a = jumpy(3, 40, 10.0);
    let calm: Vec<f64> = (0..40).map(|i| 14.0 + i as f64 / 10.0).collect();
    let frame = draw(&csv_of(&["a", "b"], &[&a[..40], &calm]), &options(34));
    let notes = notes(&frame);
    assert!(!averaged(&frame));
    assert!(!notes.contains("a: the line") && !notes.contains("b: the line"), "{notes}");
}

#[test]
fn all_labels_carry_a_value_or_none() {
    // A climb with uneven steps counts as noisy; its end is still its own.
    let climb = [2.9, 4.5, 9.1, 13.2, 19.1, 21.0, 28.2, 30.9, 33.8, 39.2, 40.6, 45.7, 48.6, 51.0, 54.6, 58.3, 60.9, 67.5, 70.4, 73.9, 81.3, 80.7, 80.5, 84.2, 84.5];
    let other: Vec<f64> = (0..25).map(|i| 3.0 * i as f64 + 2.0).collect();
    let frame = draw(&csv_of(&["Brazil", "China"], &[&climb, &other]), &options(76));
    assert!(!averaged(&frame), "{}", text(&frame));
    let said = text(&frame);
    assert!(said.contains("Brazil 84.5") && said.contains("China 74"), "{said}");
    let long = "a_name_that_is_far_too_long_for_a_label";
    let frame = draw(&csv_of(&[long, "b"], &[&climb, &other]), &options(48));
    let said = text(&frame);
    assert!(!said.contains("b 74 "), "{said}");
    assert!(notes(&frame).contains(&format!("last values: {} 84.5, b 74", long.replace('_', " "))), "{}", notes(&frame));
}

#[test]
fn the_rule_does_not_depend_on_the_width() {
    let (a, b) = (jumpy(1, 84, 10.0), jumpy(2, 84, 12.0));
    let many = (jumpy(1, 300, 10.0), jumpy(2, 300, 12.0));
    let cases = [
        (solar as fn(&Options) -> Frame, true),
        (|o| draw(&csv_of(&["a", "b"], &[&jumpy(1, 84, 10.0), &jumpy(2, 84, 12.0)]), o), true),
        // Lines that never change places.
        (|o| draw(&csv_of(&["a", "b"], &[&jumpy(1, 84, 10.0), &jumpy(2, 84, 30.0)]), o), false),
        // One value far above all the rest.
        (|o| {
            let mut a = jumpy(1, 84, 10.0);
            a[40] = 400.0;
            draw(&csv_of(&["a", "b"], &[&a, &jumpy(2, 84, 12.0)]), o)
        }, false),
    ];
    for width in (40..=200).step_by(4) {
        for surface in [Surface::Plain, Surface::Colour] {
            for (i, (chart, fires)) in cases.iter().enumerate() {
                let frame = chart(&Options { surface, ..options(width) });
                let means = frame.meta.stats.iter().any(|l| l.starts_with("drawn: mean of each"));
                assert_eq!(means, *fires, "case {i} width {width}\n{}", frame.to_plain());
            }
        }
    }
    assert!(!averaged(&draw(&csv_of(&["a", "b"], &[&many.0, &many.1]), &options(200))));
    assert!(averaged(&draw(&csv_of(&["a", "b"], &[&a, &b]), &options(76))));
}

#[test]
fn an_event_among_lines_that_cross_is_not_averaged_away() {
    let (mut a, b) = (jumpy(1, 84, 10.0), jumpy(2, 84, 12.0));
    a[40] = 40.0;
    let frame = draw(&csv_of(&["a", "b"], &[&a, &b]), &options(100));
    assert!(!averaged(&frame), "{}", text(&frame));
    assert!(text(&frame).contains("a peaked at 40"), "{}", text(&frame));
}

#[test]
fn hourly_latencies_that_never_cross_keep_their_values() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/gallery/data/latency.csv");
    let csv = std::fs::read_to_string(path).unwrap();
    for width in [64, 76, 120] {
        let frame = draw(&csv, &Options { unit: Some("ms".to_string()), ..options(width) });
        let said = text(&frame);
        assert!(!averaged(&frame), "{said}");
        assert!(said.contains("p99 peaked at 2,743") && said.contains("log scale"), "{said}");
    }
}

/// Every value the note says each series shows at its own height is inked in
/// its cell, the stats do not call it unshown, and every label gives the last
/// value, at any width.
#[test]
fn what_the_note_says_stands_is_drawn_at_every_width() {
    let csv = include_str!("../gallery/data/latency.csv");
    let table = table(csv);
    let spec = LineSpec { x: 0, ys: vec![1, 2, 3], by: None, auto_ys: false };
    let series: Vec<Vec<f64>> = (1..4)
        .map(|c| {
            csv.lines().skip(1).map(|l| l.split(',').nth(c).unwrap().parse().unwrap()).collect()
        })
        .collect();
    for width in 40..=200 {
        let options = Options { width, stats: true, ..Options::default() };
        let frame = render(&table, &spec, &options).unwrap();
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        let rows: Vec<Vec<char>> = plain.lines().map(|l| l.chars().collect()).collect();
        let notes = frame.meta.notes.join(" · ");
        let own = notes.split(", but ").nth(1).map_or("", |s| s.split(" · ").next().unwrap());
        for (name, values) in ["p50_ms", "p95_ms", "p99_ms"].iter().zip(&series) {
            let last = *values.last().unwrap();
            assert!(plain.contains(&format!("{} {last}", name.replace('_', " "))), "{width}: {name}\n{plain}");
            let highest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let lowest = values.iter().copied().fold(f64::INFINITY, f64::min);
            let claimed = [
                ("first", values[0], Some(0)),
                ("last", last, Some(values.len() - 1)),
                ("highest", highest, values.iter().position(|&v| v == highest)),
                ("lowest", lowest, values.iter().position(|&v| v == lowest)),
            ];
            for (word, v, at) in claimed {
                if !own.contains(word) {
                    continue;
                }
                let x = table.columns[0].values[at.unwrap()].clone();
                let trend::data::Value::Time { ms, .. } = x else {
                    panic!("a time column");
                };
                let column = plot.x + plot.x_scale.dot(ms as f64) / 2;
                let above = (plot.y_scale.pos(v) - 12.0) / 8.0;
                // The first row of the scale is the top rule, above `plot.y`.
                let row = plot.y - 1 + (above - 1e-9).ceil().max(0.0) as usize;
                let cell = rows[row].get(column).copied().unwrap_or(' ');
                assert!(!" ·┊".contains(cell), "{width}: {name} {word} {v}\n{plain}");
                let unshown = format!("does not show {} apart", trend::num::full_grouped(v));
                let said = frame.meta.stats.iter().any(|l| l.starts_with(name) && l.contains(&unshown));
                assert!(!said, "{width}: {name} {word} {v}: {:?}", frame.meta.stats);
            }
        }
    }
}

/// Of the changes of places not listed, some lasted longer than a listed one,
/// so none is called shorter.
#[test]
fn unlisted_changes_of_places_are_not_called_shorter() {
    let csv = csv_of(&["produced_kwh", "used_kwh"], &[&PRODUCED, &USED]);
    let frame = draw(&csv, &Options { raw: true, stats: true, ..Options::default() });
    let crosses: Vec<&String> =
        frame.meta.stats.iter().filter(|l| l.starts_with("crosses: ")).collect();
    assert_eq!(crosses.len(), 4, "{crosses:?}");
    assert_eq!(crosses[3], "crosses: 11 more changes of places are not listed");
}

/// A climb by uneven steps is not noise, however large the steps: it seldom
/// turns back. Values that go up and down about a level still are.
#[test]
fn an_uneven_climb_is_not_noisy() {
    let climb: Vec<f64> = (0..40)
        .scan(2.0, |v, i| {
            *v += if i % 9 == 8 { -0.2 } else if i % 2 == 0 { 5.0 } else { 0.5 };
            Some(*v)
        })
        .collect();
    let both: Vec<f64> = climb.iter().map(|v| v + 3.0).collect();
    let csv = csv_of(&["a", "b"], &[&climb, &both]);
    let frame = draw(&csv, &Options { stats: true, ..Options::default() });
    let called = |frame: &Frame| frame.meta.stats.iter().any(|l| l.contains(" noisy: "));
    assert!(!called(&frame), "{:?}", frame.meta.stats);
    let jumpy = csv_of(&["produced", "used"], &[&PRODUCED, &USED]);
    let frame = draw(&jumpy, &Options { stats: true, ..Options::default() });
    assert!(called(&frame), "{:?}", frame.meta.stats);
}

/// A day is said `on`, a year `in`.
#[test]
fn a_peak_is_dated_in_words() {
    let csv = csv_of(&["produced", "used"], &[&PRODUCED, &USED]);
    let said = draw(&csv, &Options { raw: true, ..Options::default() }).to_plain();
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(!said.contains("(used) at "), "{said}");
    let years = "year,a,b\n2020,1,5\n2021,9,6\n2022,3,7\n";
    let said = draw(years, &Options::default()).to_plain();
    assert!(said.contains("in 2021") && !said.contains("at 2021"), "{said}");
}
