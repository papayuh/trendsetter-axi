//! Ridges read back: how high each hill is drawn against the density, and the
//! one scale they share.

mod blocks;

use blocks::*;
use trend::chart::dist::Set;
use trend::chart::more::{self, Asked};
use trend::chart::ridge::{render, RidgeMeta};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

fn draw(csv: &str, opts: &Options) -> (Frame, RidgeMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "ridge", x: Some(0), ys: &[1], ..Asked::default() };
    render(Set::read(&table, &asked, opts).unwrap(), opts).unwrap()
}

/// Near enough to normal: the sum of twelve.
fn values(rng: &mut Rng, n: usize, middle: f64, sd: f64) -> String {
    let one = |rng: &mut Rng| (0..12).map(|_| rng.unit()).sum::<f64>() - 6.0;
    (0..n).map(|_| format!("name,{:.2}\n", middle + sd * one(rng))).collect()
}

#[test]
fn hills_are_as_high_as_their_density() {
    for seed in 0..60 {
        let mut rng = Rng::new(seed);
        let groups = rng.between(1, 8);
        let tight = rng.chance(0.3);
        let mut csv = "g,v\n".to_string();
        for g in 0..groups {
            let sd = if tight && g == 0 { 0.2 } else { 2.0 + 3.0 * rng.unit() };
            let (n, middle) = (rng.between(60, 150), 60.0 * rng.unit());
            csv.push_str(&values(&mut rng, n, middle, sd).replace("name", &format!("name {g}")));
        }
        let surface = if rng.chance(0.6) { Surface::Colour } else { Surface::Plain };
        let opts = Options { width: rng.between(48, 201), surface, ..Options::default() };
        let (frame, meta) = draw(&csv, &opts);
        let context = format!("seed={seed}\n{}", frame.to_plain());
        assert_eq!(meta.hills.len(), groups, "{context}");
        let peak = |h: &trend::chart::ridge::Hill| h.density.iter().flatten().fold(0.0f64, |m, v| m.max(*v));
        let peaks: Vec<f64> = meta.hills.iter().map(peak).collect();
        let high = peaks.iter().fold(0.0f64, |m, v| m.max(*v));
        let low = peaks.iter().fold(f64::INFINITY, |m, v| m.min(*v));
        let shared = high <= 4.0 * low;
        assert_eq!(frame.meta.notes.iter().any(|n| n.starts_with("one density scale")), shared && groups > 1, "{context}");
        let rows = if surface == Surface::Colour { 2 * meta.step } else { meta.step };
        for (h, hill) in meta.hills.iter().enumerate() {
            for (cell, d) in hill.density.iter().enumerate() {
                let of = if shared { high } else { peaks[h] };
                let want = d.map_or(0.0, |d| (d / of * (8 * rows) as f64).max(1.0));
                assert!((hill.eighths[cell] as f64 - want).abs() <= 0.5 + 1e-9, "{context}");
            }
        }
        // The last hill is in front of all others: every cell of it is there.
        let last = &meta.hills[groups - 1];
        for (cell, &e) in last.eighths.iter().enumerate() {
            for k in 0..rows {
                let at = frame.canvas.get(meta.x + cell, last.row - k);
                let ink = !matches!(at.ch, ' ' | '│' | '·');
                assert!(ink || k >= e.div_ceil(8), "cell {cell} row {k}\n{context}");
            }
        }
    }
}

#[test]
fn a_ridge_takes_no_split_and_says_what_it_leaves_out() {
    let table = parse_str("g,w,v\na,x,1\na,y,2\nb,x,3\n", "test.csv").unwrap();
    let asked = Asked { kind: "ridge", x: Some(0), ys: &[2], by: Some(1), ..Asked::default() };
    let said = more::render(&table, &asked, &Options::default()).unwrap_err().to_string();
    assert!(said.contains("trend violin"), "{said}");

    let mut rng = Rng::new(3);
    let mut many = "g,v\n".to_string();
    for g in 0..30 {
        many.push_str(&values(&mut rng, 20, g as f64, 3.0).replace("name", &format!("team {g:02}")));
    }
    let long = format!("g,v\n{}", "a customer segment with a very long name indeed 東京,-4\nb,-5\n".repeat(9));
    for csv in ["g,v\na,5\n", "g,v\na,5\na,5\na,5\na,5\na,5\n", "g,v\na,1e-9\na,3e12\na,-7\nb,\n", &long, &many] {
        for width in [40, 48, 60, 80, 100, 140, 200] {
            for (surface, theme) in
                [(Surface::Plain, Theme::Ember), (Surface::Colour, Theme::Ink), (Surface::Colour, Theme::Paper)]
            {
                for height in [None, Some(20), Some(30)] {
                    let opts = Options { width, surface, theme, height, stats: true, ..Options::default() };
                    let plain = draw(csv, &opts).0.to_plain();
                    assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{plain}");
                    assert!(height.is_none_or(|h| plain.lines().count() <= h), "{height:?}\n{plain}");
                }
            }
        }
    }
    let notes = draw(&many, &Options::default()).0.meta.notes;
    assert!(notes.iter().any(|n| n == "showing 24 of 30 groups"), "{notes:?}");
}
