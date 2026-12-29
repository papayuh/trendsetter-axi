//! Swarms read back: every value has its dot, or its share of one.

mod blocks;

use blocks::*;
use trend::chart::dist::Set;
use trend::chart::more::Asked;
use trend::chart::swarm::{render, SwarmMeta};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

fn draw(csv: &str, by: Option<usize>, y: usize, opts: &Options) -> (Frame, SwarmMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "swarm", x: Some(0), ys: &[y], by, ..Asked::default() };
    render(Set::read(&table, &asked, opts).unwrap(), opts).unwrap()
}

/// The dots lit in a cell: of braille, or one whole one.
fn lit(ch: char) -> usize {
    match ch {
        '●' => 1,
        '\u{2801}'..='\u{28ff}' => (ch as u32 - 0x2800).count_ones() as usize,
        _ => 0,
    }
}

#[test]
fn every_value_has_a_dot() {
    let (mut whole, mut fine, mut shared) = (0, 0, 0);
    for seed in 0..120 {
        let mut rng = Rng::new(seed);
        let split = rng.chance(0.3);
        let parts = if split { 2 } else { 1 };
        let most = [8, 60, 400, 3000][rng.below(4)];
        let mut csv = "g,w,v\n".to_string();
        let mut held: Vec<(String, usize, Vec<f64>)> = Vec::new();
        for g in 0..rng.between(1, 6) {
            for p in 0..parts {
                let middle = 20.0 * rng.unit();
                let v: Vec<f64> = (0..rng.between(1, most))
                    .map(|_| ((middle + 5.0 * (rng.unit() + rng.unit())) * 10.0).round() / 10.0)
                    .collect();
                v.iter().for_each(|v| csv.push_str(&format!("name {g},part {p},{v}\n")));
                held.push((format!("name {g}"), p, v));
            }
        }
        let ascii = rng.chance(0.2);
        let surface = if rng.chance(0.5) { Surface::Colour } else { Surface::Plain };
        let opts = Options { width: rng.between(48, 201), surface, linear: true, ascii, ..Options::default() };
        let (frame, meta) = draw(&csv, split.then_some(1), 2, &opts);
        assert!(!(ascii && meta.fine));
        let context = format!("seed={seed} fine={} each={}\n{}", meta.fine, meta.each, frame.to_plain());
        assert_eq!(meta.swarms.len(), held.len(), "{context}");
        match (meta.fine, meta.each) {
            (false, 1) => whole += 1,
            (true, 1) => fine += 1,
            _ => shared += 1,
        }
        let said = frame.meta.notes.iter().any(|n| n == "a dot for every value");
        assert_eq!(said, meta.each == 1, "{context}");
        for s in &meta.swarms {
            let v = &held.iter().find(|h| h.0 == s.name && h.1 == s.part).unwrap().2;
            assert_eq!(s.held.iter().sum::<usize>(), v.len(), "{context}");
            for cell in 0..meta.reach.scale.cells {
                let here = v.iter().filter(|v| meta.reach.cell(**v) == cell).count();
                let column: usize = (0..s.rows).map(|k| lit(frame.canvas.get(meta.x + cell, s.row + k).ch)).sum();
                let want: usize = match meta.fine {
                    true => s.held[2 * cell..2 * cell + 2].iter().map(|n| n.div_ceil(meta.each)).sum(),
                    false => here.div_ceil(meta.each),
                };
                assert_eq!(column, want, "cell {cell} of {}\n{context}", s.name);
                assert!(meta.each > 1 || column == here, "{context}");
            }
        }
    }
    assert!(whole > 10 && fine > 5 && shared > 5, "{whole} {fine} {shared}");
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
                    let plain = draw(csv, None, 1, &opts).0.to_plain();
                    assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{plain}");
                    assert!(height.is_none_or(|h| plain.lines().count() <= h), "{height:?}\n{plain}");
                }
            }
        }
    }
    let notes = draw(&many, None, 1, &Options::default()).0.meta.notes;
    assert!(notes.iter().any(|n| n == "showing 16 of 30 groups"), "{notes:?}");
}
