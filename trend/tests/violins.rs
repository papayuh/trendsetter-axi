//! Violins read back: the drawn cells against a density worked out here by
//! summing kernels, and the numbers against percentiles of the values.

mod blocks;

use blocks::*;
use trend::chart::dist::Set;
use trend::chart::more::{self, Asked};
use trend::chart::violin::{render, ViolinMeta};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

fn draw(csv: &str, x: Option<usize>, by: Option<usize>, y: usize, opts: &Options) -> (Frame, ViolinMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "violin", x, ys: &[y], by, ..Asked::default() };
    let set = Set::read(&table, &asked, opts).unwrap();
    render(set, opts).unwrap()
}

fn refused(csv: &str, ys: &[usize], by: Option<usize>) -> String {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "violin", x: Some(0), ys, by, ..Asked::default() };
    more::render(&table, &asked, &Options::default()).unwrap_err().to_string()
}

/// Near enough to normal: the sum of twelve.
fn values(rng: &mut Rng, n: usize, middle: f64, sd: f64) -> Vec<f64> {
    (0..n)
        .map(|_| {
            let z: f64 = (0..12).map(|_| rng.unit()).sum::<f64>() - 6.0;
            ((middle + sd * z) * 100.0).round() / 100.0
        })
        .collect()
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let next = sorted[(at as usize + 1).min(sorted.len() - 1)];
    sorted[at as usize] * (1.0 - at.fract()) + next * at.fract()
}

/// Silverman's width and the density at `t`, straight from their definitions.
fn density(sorted: &[f64], t: f64) -> f64 {
    let n = sorted.len() as f64;
    let mean = sorted.iter().sum::<f64>() / n;
    let sd = (sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let iqr = percentile(sorted, 0.75) - percentile(sorted, 0.25);
    let h = 0.9 * sd.min(iqr / 1.34) * n.powf(-0.2);
    let kernel = |v: &f64| (-0.5 * ((t - v) / h).powi(2)).exp();
    sorted.iter().map(kernel).sum::<f64>() / (n * h * (2.0 * std::f64::consts::PI).sqrt())
}

#[test]
fn shapes_are_the_density_of_their_values() {
    for seed in 0..60 {
        let mut rng = Rng::new(seed);
        let mut csv = "g,v\n".to_string();
        let mut groups = Vec::new();
        for g in 0..rng.between(1, 6) {
            let (n, middle, sd) = (rng.between(30, 200), 100.0 * rng.unit() - 50.0, 1.0 + 9.0 * rng.unit());
            let mut v = values(&mut rng, n, middle, sd);
            v.iter().for_each(|v| csv.push_str(&format!("name {},{v}\n", ["a", "bb", "c", "d", "e", "f"][g])));
            v.sort_by(f64::total_cmp);
            groups.push((format!("name {}", ["a", "bb", "c", "d", "e", "f"][g]), v));
        }
        let width = rng.between(48, 201);
        let surface = if rng.chance(0.5) { Surface::Colour } else { Surface::Plain };
        let opts = Options { width, surface, ..Options::default() };
        let (frame, meta) = draw(&csv, Some(0), None, 1, &opts);
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width}\n{plain}");
        assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{context}");
        assert_eq!(meta.sides.len(), 2 * groups.len(), "{context}");
        let scale = &meta.reach.scale;
        let at = |dot: f64| scale.min + (dot - 0.5) / (2 * scale.cells - 1) as f64 * (scale.max - scale.min);
        for side in &meta.sides {
            let sorted = &groups.iter().find(|g| g.0 == side.name).unwrap().1;
            let (low, high) = (sorted[0], sorted[sorted.len() - 1]);
            let peak = side.density.iter().flatten().fold(0.0f64, |m, v| m.max(*v));
            let most = *side.eighths.iter().max().unwrap();
            for (cell, d) in side.density.iter().enumerate() {
                let (a, b) = (at(2.0 * cell as f64).max(low), at(2.0 * cell as f64 + 2.0).min(high));
                let inside = (meta.reach.cell(low)..=meta.reach.cell(high)).contains(&cell);
                // Nothing past the values, and no break between them.
                assert_eq!(d.is_some(), inside, "{context}");
                assert_eq!(side.eighths[cell] > 0, inside, "{context}");
                let Some(d) = d else { continue };
                if b - a > 1e-6 * (high - low) {
                    let steps = 40;
                    let mean = (0..steps)
                        .map(|k| density(sorted, a + (b - a) * (k as f64 + 0.5) / steps as f64))
                        .sum::<f64>() / steps as f64;
                    assert!((d - mean).abs() < 0.002 * peak, "cell {cell}: {d} for {mean}\n{context}");
                }
                let want = (d / peak * most as f64).max(1.0);
                assert!((side.eighths[cell] as f64 - want).abs() <= 0.5 + 1e-9, "{context}");
            }
            // The cells drawn are as many as the shape is thick there.
            for (cell, &e) in side.eighths.iter().enumerate() {
                // The thinnest part is one line, on the middle.
                if e == 1 && side.down {
                    continue;
                }
                let drawn = (0..most.div_ceil(8))
                    .take_while(|k| {
                        let row = if side.down { side.row + k } else { side.row - k };
                        let ch = frame.canvas.get(meta.x + cell, row).ch;
                        !matches!(ch, ' ' | '│' | '·')
                    })
                    .count();
                assert_eq!(drawn, e.div_ceil(8), "cell {cell} of {}\n{context}", side.name);
            }
        }
        for (name, sorted) in &groups {
            let line = plain.lines().find(|l| l.trim_start().starts_with(&format!("{name}  "))).unwrap_or_else(|| panic!("{name}: {context}"));
            let printed = plain.contains("middle half  values");
            assert!(!printed || line.ends_with(&sorted.len().to_string()), "{context}");
        }
    }
}

#[test]
fn stats_are_exact() {
    let csv = "g,v\na,1\na,2\na,3\na,4\na,10\nb,7\nb,7\n";
    let opts = Options { stats: true, ..Options::default() };
    let (frame, _) = draw(csv, Some(0), None, 1, &opts);
    let a = frame.meta.stats.iter().find(|s| s.starts_with("a:")).unwrap();
    // sd 3.5355; IQR/1.34 = 1.4925; 0.9 * 1.4925 * 5^-0.2 = 0.97357
    assert!(a.starts_with("a: n=5 min=1 q1=2 median=3 q3=4 max=10 mean=4 sd=3.53553 bandwidth=0.973"), "{a}");
    // Two equal values have no shape, and none is made up.
    let b = frame.meta.stats.iter().find(|s| s.starts_with("b:")).unwrap();
    assert!(!b.contains("bandwidth"), "{b}");
    assert!(frame.meta.notes.iter().any(|n| n.contains("drawn one by one")), "{:?}", frame.meta.notes);
}

#[test]
fn halves_are_two_groups_on_one_scale() {
    let mut rng = Rng::new(4);
    let mut csv = "g,w,v\n".to_string();
    for (g, w, m) in [("x", "after", 5.0), ("x", "before", 9.0), ("y", "after", 1.0)] {
        for v in values(&mut rng, 80, m, 1.0) {
            csv.push_str(&format!("{g},{w},{v}\n"));
        }
    }
    let (frame, meta) = draw(&csv, Some(0), Some(1), 2, &Options { width: 100, ..Options::default() });
    let plain = frame.to_plain();
    // y has no `before`: three halves, not four.
    assert_eq!(meta.sides.len(), 3, "{plain}");
    let of = |name: &str| meta.sides.iter().filter(|s| s.name == name).map(|s| s.down).collect::<Vec<_>>();
    assert_eq!(of("x"), [false, true], "{plain}");
    assert_eq!(of("y").len(), 1, "{plain}");
    assert!(plain.contains("(above)") && plain.contains("(below)"), "{plain}");
    assert!(plain.contains("x differs most: the median is "), "{plain}");
}

#[test]
fn what_it_cannot_draw_it_says() {
    let three = "g,w,v\na,1x,1\na,2x,2\na,3x,3\n";
    assert!(refused(three, &[2], Some(1)).contains("splits into two halves"));
    assert!(refused("g,v\na,\nb,NA\n", &[1], None).contains("no values"));
}

#[test]
fn odd_data_is_drawn_at_every_width() {
    let mut many = "g,v\n".to_string();
    let mut rng = Rng::new(9);
    for g in 0..30 {
        for v in values(&mut rng, 20, g as f64, 2.0) {
            many.push_str(&format!("team {g:02},{v}\n"));
        }
    }
    let long = format!("g,v\n{}", "a customer segment with a very long name indeed 東京,-4\nb,-5\n".repeat(9));
    for csv in ["g,v\na,5\n", "g,v\na,5\na,5\na,5\na,5\na,5\na,5\n", "g,v\na,1e-9\na,3e12\na,-7\nb,\n", &long, &many] {
        for width in [40, 48, 60, 80, 100, 140, 200] {
            for (surface, theme) in
                [(Surface::Plain, Theme::Ember), (Surface::Colour, Theme::Ink), (Surface::Colour, Theme::Paper)]
            {
                for height in [None, Some(20), Some(30)] {
                    let opts = Options { width, surface, theme, height, stats: true, ..Options::default() };
                    let (frame, _) = draw(csv, Some(0), None, 1, &opts);
                    let plain = frame.to_plain();
                    assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{plain}");
                    assert!(height.is_none_or(|h| plain.lines().count() <= h), "{height:?}\n{plain}");
                }
            }
        }
    }
    let (frame, _) = draw(&many, Some(0), None, 1, &Options::default());
    assert!(frame.meta.notes.iter().any(|n| n.contains("showing 20 of 30 groups")), "{:?}", frame.meta.notes);
}

#[test]
fn as_many_as_asked_for_are_drawn() {
    let csv: String = (0..900).map(|i| format!("team {:02},{}\n", i % 30, i * 7 % 31)).collect();
    let opts = Options { top: Some(30), ..Options::default() };
    let plain = draw(&format!("g,v\n{csv}"), Some(0), None, 1, &opts).0.to_plain();
    assert!((0..30).all(|t| plain.contains(&format!("team {t:02}"))), "{plain}");
}

/// Kind `a` or `b` of each row's `team`, with `blank` rows that have neither.
fn blanks(teams: &[&str], blank: usize) -> String {
    let mut csv = "kind,team,v\n".to_string();
    for i in 0..10 {
        for team in teams {
            csv.push_str(&format!("x,{team},{i}\n"));
        }
    }
    for i in 0..blank {
        csv.push_str(&format!("x,,{}\n", 100 + i));
    }
    csv
}

fn read_back(csv: &str, x: Option<usize>) -> (Vec<String>, String) {
    let table = parse_str(csv, "test.csv").unwrap();
    let asked = Asked { kind: "violin", x, ys: &[2], by: Some(1), ..Asked::default() };
    let set = Set::read(&table, &asked, &Options::default()).unwrap();
    let parts = set.parts.clone();
    let text = more::render(&table, &asked, &Options::default()).unwrap().to_plain();
    (parts, text.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[test]
fn a_blank_is_not_a_half_of_a_violin() {
    let (parts, out) = read_back(&blanks(&["red", "blue"], 3), Some(0));
    assert_eq!(parts, ["red", "blue"]);
    assert!(out.contains("3 measurements with a blank team left out"), "{out}");

    let (parts, out) = read_back(&blanks(&["red"], 2), Some(0));
    assert_eq!(parts, ["red"]);
    assert!(out.contains("2 measurements with a blank team left out; red is the one team named"), "{out}");
    assert!(!out.contains("(none)"), "{out}");

    let (parts, out) = read_back(&blanks(&[], 4), Some(0));
    assert_eq!(parts, [""]);
    assert!(out.contains("not split: team is blank on every row"), "{out}");

    // Alone, --by names the violins, and the blank ones keep theirs.
    let (_, out) = read_back(&blanks(&["red", "blue"], 3), None);
    assert!(out.contains("(none)") && !out.contains("left out"), "{out}");
}

#[test]
fn plain_grouped_violin_names_both_halves() {
    let names = ["North Atlantic research cohort A", "North Atlantic research cohort B"];
    let csv = blanks(&names, 0);
    for width in ["40", "80"] {
        for format in [&["--color", "never"][..], &["--ascii"]] {
            let out = plain_cli(&[&["violin", "-x", "kind", "-y", "v", "--by", "team", "-w", width][..], format].concat(), &csv);
            let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
            for (name, side) in names.iter().zip(["above", "below"]) {
                assert!(flat.contains(&format!("{side} = {name}")) || flat.contains(&format!("{name} ({side})")), "{out}");
            }
            check_lines(&out, width.parse().unwrap(), "split violin");
        }
    }
}

#[test]
fn three_named_halves_are_still_refused() {
    let err = refused(&blanks(&["red", "blue", "(none)"], 2), &[2], Some(1));
    assert!(err.contains("--by has 3 values"), "{err}");
}

#[test]
fn a_key_line_keeps_the_letters_that_are_not_ascii() {
    let names = ["Men’s downhill final – first round", "Women’s downhill final – first round"];
    let args = ["violin", "-x", "kind", "-y", "v", "--by", "team", "-w", "60"];
    let flat = |more: &[&str]| {
        let out = plain_cli(&[&args[..], more].concat(), &blanks(&names, 0));
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let out = flat(&[]);
    assert!(out.contains(&format!("above = {}", names[0])) && !out.contains("\\u"), "{out}");
    assert!(flat(&["--ascii"]).contains("Men\\u{2019}s"));
}
