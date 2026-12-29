//! Boxes read back: quartiles, whiskers and the values beyond them against
//! what is worked out here, and the drawn cells against the axis.

mod blocks;

use blocks::*;
use trend::chart::boxes::{render, BoxMeta};
use trend::chart::dist::Set;
use trend::chart::more::{self, Asked};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

fn draw(csv: &str, by: Option<usize>, y: usize, opts: &Options) -> (Frame, BoxMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "box", x: Some(0), ys: &[y], by, ..Asked::default() };
    render(Set::read(&table, &asked, opts).unwrap(), opts).unwrap()
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let next = sorted[(at as usize + 1).min(sorted.len() - 1)];
    sorted[at as usize] * (1.0 - at.fract()) + next * at.fract()
}

#[test]
fn boxes_read_back() {
    for seed in 0..150 {
        let mut rng = Rng::new(seed);
        let split = rng.chance(0.4);
        let parts = if split { 3 } else { 1 };
        let mut csv = "g,w,v\n".to_string();
        let mut held: Vec<(String, usize, Vec<f64>)> = Vec::new();
        for g in 0..rng.between(1, 7) {
            for p in 0..parts {
                // A long tail on one side, so that some lie beyond.
                let middle = 100.0 * rng.unit();
                let mut v: Vec<f64> = (0..rng.between(1, 80))
                    .map(|_| ((middle + 5.0 / (0.05 + rng.unit())) * 10.0).round() / 10.0)
                    .collect();
                v.iter().for_each(|v| csv.push_str(&format!("name {g},part {p},{v}\n")));
                v.sort_by(f64::total_cmp);
                held.push((format!("name {g}"), p, v));
            }
        }
        let surface = if rng.chance(0.5) { Surface::Colour } else { Surface::Plain };
        let opts = Options { width: rng.between(48, 201), surface, linear: true, ..Options::default() };
        let (frame, meta) = draw(&csv, split.then_some(1), 2, &opts);
        let context = format!("seed={seed}\n{}", frame.to_plain());
        assert_eq!(meta.boxes.len(), held.len(), "{context}");
        for b in &meta.boxes {
            let v = &held.iter().find(|h| h.0 == b.name && h.1 == b.part).unwrap().2;
            let ch = |v: f64| frame.canvas.get(meta.x + meta.reach.cell(v), b.row).ch;
            if v.len() < 5 {
                assert_eq!(&b.beyond, v, "{context}");
                assert!(b.quartiles.is_none() && v.iter().all(|&v| "•●".contains(ch(v))), "{context}");
                continue;
            }
            let q = [0.25, 0.5, 0.75].map(|q| percentile(v, q));
            assert!(b.quartiles.unwrap().iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-9), "{context}");
            let far = (1.5 + 1e-9) * (q[2] - q[0]);
            let inside = |x: f64| x >= q[0] - far && x <= q[2] + far;
            let within: Vec<f64> = v.iter().copied().filter(|&x| inside(x)).collect();
            assert_eq!(b.whiskers, Some((within[0], within[within.len() - 1])), "{context}");
            assert_eq!(b.beyond, v.iter().copied().filter(|&x| !inside(x)).collect::<Vec<_>>(), "{context}");
            // Every value beyond has a mark, and the box is where it should be.
            assert!(b.beyond.iter().all(|&v| "•●".contains(ch(v))), "{context}");
            let cells = q.map(|v| meta.reach.cell(v));
            for cell in cells[0]..=cells[2] {
                let ch = frame.canvas.get(meta.x + cell, b.row).ch;
                assert!("█┃•●".contains(ch), "{ch} in cell {cell}\n{context}");
            }
        }
    }
}

#[test]
fn what_it_cannot_draw_it_says_and_the_rest_fits() {
    let nine: String = (0..9).map(|p| format!("a,part {p}x,{p}\n")).collect();
    let table = parse_str(&format!("g,w,v\n{nine}"), "test.csv").unwrap();
    let asked = Asked { kind: "box", x: Some(0), ys: &[2], by: Some(1), ..Asked::default() };
    let said = more::render(&table, &asked, &Options::default()).unwrap_err().to_string();
    assert!(said.contains("9 values") && said.contains("--where"), "{said}");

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
    // Without colour the parts are told by the order of their rows.
    let split = "g,w,v\na,x,1\na,y,2\na,x,3\na,y,4\n";
    let plain = draw(split, Some(1), 2, &Options::default()).0.to_plain();
    assert!(plain.contains("from the top: x, y"), "{plain}");
    let plain = draw(&many, None, 1, &Options::default()).0.to_plain();
    assert!(plain.contains("team 00") && plain.contains("team 29"), "{plain}");
}
