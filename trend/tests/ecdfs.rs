//! Cumulative shares read back from the drawn dots.

mod blocks;

use blocks::*;
use trend::chart::dist::Set;
use trend::chart::ecdf::{render, EcdfMeta};
use trend::chart::more::Asked;
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

fn draw(csv: &str, x: Option<usize>, y: usize, opts: &Options) -> (Frame, EcdfMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "ecdf", x, ys: &[y], ..Asked::default() };
    render(Set::read(&table, &asked, opts).unwrap(), opts).unwrap()
}

#[test]
fn the_line_is_the_share_at_or_below() {
    for seed in 0..150 {
        let mut rng = Rng::new(seed);
        let mut csv = "g,v\n".to_string();
        let mut held: Vec<Vec<f64>> = Vec::new();
        for g in 0..rng.between(1, 6) {
            let middle = 30.0 * rng.unit();
            let v: Vec<f64> = (0..rng.between(1, 200))
                .map(|_| ((middle + 9.0 * rng.unit() * rng.unit()) * 10.0).round() / 10.0 + 1.0)
                .collect();
            v.iter().for_each(|v| csv.push_str(&format!("name {g},{v}\n")));
            held.push(v);
        }
        let surface = if rng.chance(0.5) { Surface::Colour } else { Surface::Plain };
        let log = rng.chance(0.3);
        let opts = Options { width: rng.between(48, 201), surface, log, linear: !log, ..Options::default() };
        let (frame, meta) = draw(&csv, Some(0), 1, &opts);
        let context = format!("seed={seed} log={log}\n{}", frame.to_plain());
        assert_eq!(meta.curves.len(), held.len(), "{context}");
        let high = 4 * (meta.rows - 1);
        for curve in &meta.curves {
            let g: usize = curve.name.trim_start_matches("name ").parse().unwrap();
            let v = &held[g];
            let place = |v: f64| meta.reach.scale.dot(if meta.reach.log { v.log10() } else { v });
            let first = v.iter().map(|&v| place(v)).min().unwrap();
            let last = v.iter().map(|&v| place(v)).max().unwrap();
            for (px, dots) in curve.dots.iter().enumerate() {
                assert_eq!(dots.is_some(), (first..=last).contains(&px), "{context}");
                let Some((low, up)) = *dots else { continue };
                // To half a dot, the share before and after this column.
                let share = |n: usize| (n as f64 / v.len() as f64) * high as f64;
                let before = share(v.iter().filter(|v| place(**v) < px).count());
                let after = share(v.iter().filter(|v| place(**v) <= px).count());
                assert!((low as f64 - before).abs() <= 0.5 + 1e-9, "{px}: {low} {before}\n{context}");
                assert!((up as f64 - after).abs() <= 0.5 + 1e-9, "{px}: {up} {after}\n{context}");
                // Those dots are lit.
                for dot in low..=up {
                    let from_top = high + 3 - dot;
                    let ch = frame.canvas.get(meta.x + px / 2, meta.y + from_top / 4).ch as u32;
                    let bit = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]][px % 2][from_top % 4];
                    assert!((0x2800..0x2900).contains(&ch) && ch & bit != 0, "{px} {dot}\n{context}");
                }
            }
        }
        // Each name is on the chart, or said to have no room.
        let plain = frame.to_plain().replace('\n', " ");
        for g in 0..held.len() {
            assert!(plain.contains(&format!("name {g}")), "{context}");
        }
    }
}

#[test]
fn one_group_is_told_in_shares() {
    let csv: String = (1..=12).map(|v| format!("{v}\n")).collect();
    let (frame, _) = draw(&format!("v\n{csv}"), None, 0, &Options::default());
    let plain = frame.to_plain();
    // 6 of 12 are at most 6; 10 of 12 are only 83%, 11 are 92%.
    assert!(plain.contains("Half of the 12 values are at most 6, nine in ten at most 11"), "{plain}");
}

#[test]
fn odd_data_is_drawn_at_every_width() {
    let many: String = (0..900).map(|i| format!("team {:02},{}\n", i % 30, i * 7 % 31)).collect();
    let many = format!("g,v\n{many}");
    let long = format!("g,v\n{}", "a customer segment with a very long name indeed 東京,-4\nb,-5\n".repeat(9));
    for csv in ["g,v\na,5\n", "g,v\na,5\na,5\na,5\na,5\na,5\n", "g,v\na,1e-9\na,3e12\na,-7\nb,\n", &long, &many] {
        for width in [40, 48, 60, 80, 100, 140, 200] {
            for (surface, theme) in
                [(Surface::Plain, Theme::Ember), (Surface::Colour, Theme::Ink), (Surface::Colour, Theme::Paper)]
            {
                for height in [None, Some(20), Some(30)] {
                    let opts = Options { width, surface, theme, height, stats: true, ..Options::default() };
                    let plain = draw(csv, Some(0), 1, &opts).0.to_plain();
                    assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{plain}");
                    assert!(height.is_none_or(|h| plain.lines().count() <= h), "{height:?}\n{plain}");
                }
            }
        }
    }
    let notes = draw(&many, Some(0), 1, &Options::default()).0.meta.notes;
    assert!(notes.iter().any(|n| n == "showing 8 of 30 groups"), "{notes:?}");
}
