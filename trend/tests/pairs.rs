//! Before and after, and amounts against targets, read back from the text:
//! positions from the printed axis or the printed numbers, never from the
//! scale the chart was drawn with.

mod blocks;

use blocks::*;
use trend::chart::more::{self, Asked};
use trend::chart::pair::{render, How, PairMeta, PairSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};
use trend::theme::Theme;

const CASES: u64 = 300;

fn draw(csv: &str, how: How, options: &Options) -> (Frame, PairMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let spec = PairSpec {
        name: 0,
        values: [1, 2],
        how,
        given: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn at_width(width: usize) -> Options {
    Options {
        width,
        // These tests read the two levels back.
        levels: true,
        ..Options::default()
    }
}

/// `(cell, value)` of every tick on the axis row.
fn ticks(row: &[char]) -> Vec<(usize, f64)> {
    let bars: Vec<usize> = (0..row.len()).filter(|&i| row[i] == '│').collect();
    bars.iter()
        .map(|&i| {
            let label = text(row, i + 1, row.len());
            let label = label.split([' ', '│']).next().unwrap();
            let label = label.replace('-', "−");
            (i, parse_label(&label).unwrap_or_else(|| panic!("tick {label:?}")))
        })
        .collect()
}

/// `n` rows of two values and a csv of them; some equal, some missing.
fn data(rng: &mut Rng, negatives: bool, gaps: bool) -> (String, Vec<[Option<f64>; 2]>) {
    let n = rng.between(1, 25);
    let size = 10f64.powi(rng.below(9) as i32 - 2);
    let mut rows = Vec::new();
    let mut csv = String::from("name,one,two\n");
    for i in 0..n {
        let value = |rng: &mut Rng| {
            let v = size * rng.unit() * if negatives && rng.chance(0.3) { -1.0 } else { 1.0 };
            (v * 1000.0 / size).round() * size / 1000.0
        };
        let a = value(rng);
        let b = if rng.chance(0.1) { a } else { value(rng) };
        let lost = |rng: &mut Rng, v| (!(gaps && i > 0 && rng.chance(0.1))).then_some(v);
        let row = [lost(rng, a), lost(rng, b)];
        let cell = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
        csv.push_str(&format!("item {}{i},{},{}\n", ["x", "yy", "zzz"][i % 3], cell(row[0]), cell(row[1])));
        rows.push(row);
    }
    (csv, rows)
}

#[test]
fn arrows_read_back_from_the_axis() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let negatives = rng.chance(0.3);
        let (csv, _) = data(&mut rng, negatives, true);
        let width = rng.between(60, 200);
        let (frame, meta) = draw(&csv, How::Change, &at_width(width));
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width}\n{csv}\n{plain}");
        assert!(plain.lines().all(|l| trend::width::str_width(l) <= width), "{context}");
        let lines = grid(&plain);
        let last = meta.rows.iter().map(|r| r.row).max().unwrap();
        let axis = (last + 1..lines.len())
            .find(|&y| lines[y].contains(&'│'))
            .unwrap_or_else(|| panic!("no axis: {context}"));
        let ticks = ticks(&lines[axis]);
        if ticks.len() < 2 {
            continue;
        }
        let ((c0, v0), (c1, v1)) = (ticks[0], *ticks.last().unwrap());
        let per_cell = (v1 - v0) / (c1 - c0) as f64;
        for row in &meta.rows {
            let line = &lines[row.row];
            let at = |glyph| (meta.x..line.len()).find(|&x| line[x] == glyph);
            let value = |cell: usize| v0 + (cell as f64 - c0 as f64) * per_cell;
            let [before, after] = row.values;
            let near = |cell: usize, v: f64| {
                let off = (value(cell) - v).abs() / per_cell;
                assert!(off <= 1.6, "{off} cells off for {v}: {context}");
            };
            match after {
                Some(v) => near(at('●').expect("after is drawn"), v),
                None => assert_eq!(at('●'), None, "{context}"),
            }
            match (before, at('○')) {
                (Some(v), Some(cell)) => near(cell, v),
                // Under the later one when both fall in one cell.
                (Some(v), None) => near(at('●').expect("one of them is drawn"), v),
                (None, found) => assert_eq!(found, None, "{context}"),
            }
        }
    }
}

/// The last columns of a row, split on runs of blanks.
fn columns(line: &str) -> Vec<String> {
    line.split("  ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn numbers_and_changes_are_the_data() {
    for seed in 0..CASES {
        let mut rng = Rng::new(1000 + seed);
        let (csv, _) = data(&mut rng, false, false);
        for how in [How::Change, How::Target] {
            let (frame, meta) = draw(&csv, how, &at_width(110));
            let plain = frame.to_plain();
            let lines: Vec<&str> = plain.lines().collect();
            for row in &meta.rows {
                let context = format!("seed={seed}\n{csv}\n{plain}\n{row:?}");
                let all = columns(lines[row.row]);
                let [a, b, d] = &all[all.len() - 3..] else {
                    panic!("{context}")
                };
                let [Some(va), Some(vb)] = row.values else {
                    panic!("{context}")
                };
                for (label, v) in [(a, va), (b, vb)] {
                    let got = parse_label(label).unwrap_or_else(|| panic!("{label}: {context}"));
                    assert!((got - v).abs() <= 0.5 * last_digit(label) + 1e-9 * v.abs(), "{label} {v}: {context}");
                }
                let (from, to) = if how == How::Change { (va, vb) } else { (vb, va) };
                if from == to {
                    assert_eq!(d, "0", "{context}");
                } else if let Some(body) = d.strip_suffix('%').filter(|b| !b.starts_with('<')) {
                    let p: f64 = body.replace('−', "-").replace(',', "").parse().unwrap();
                    let exact = (to - from) / from * 100.0;
                    let slack = if body.contains('.') { 0.051 } else { 0.51 };
                    assert!((p - exact).abs() <= slack, "{d} {exact}: {context}");
                }
                assert_eq!(to > from, d.contains('+') || d.ends_with('×'), "{context}");
            }
        }
    }
}

#[test]
fn bars_and_ticks_agree_with_the_numbers() {
    for seed in 0..CASES {
        let mut rng = Rng::new(5000 + seed);
        let (csv, _) = data(&mut rng, false, true);
        let width = rng.between(60, 200);
        let (frame, meta) = draw(&csv, How::Target, &at_width(width));
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width}\n{csv}\n{plain}");
        let lines = grid(&plain);
        let most = meta.rows.iter().flat_map(|r| r.values.into_iter().flatten()).fold(0.0, f64::max);
        let cells = meta.reach.scale.cells as f64;
        for row in &meta.rows {
            let line = &lines[row.row];
            let tick = (meta.x..line.len()).find(|&x| line[x] == '┃').map(|x| x - meta.x);
            let eighth = |c: char| "▏▎▍▌▋▊▉█".chars().position(|g| g == c).map_or(0, |i| i + 1);
            let last = (meta.x..line.len()).rev().find(|&x| eighth(line[x]) > 0);
            let length = last.map_or(0.0, |x| (x - meta.x) as f64 + eighth(line[x]) as f64 / 8.0);
            let [amount, goal] = row.values;
            if let Some(v) = amount {
                assert!((length - v / most * cells).abs() <= 1.2, "{length} for {v}: {context}");
            }
            assert_eq!(tick.is_some(), goal.is_some(), "{context}");
            if let (Some(tick), Some(goal)) = (tick, goal) {
                assert!((tick as f64 + 0.5 - goal / most * cells).abs() <= 1.6, "{context}");
                // However close, the picture says over exactly when it is.
                if let Some(v) = amount {
                    assert_eq!(length > tick as f64, v > goal, "{v} against {goal}: {context}");
                }
            }
        }
    }
}

const BUDGET: &str = "team,actual,budget\nOps,120,100\nData,90,100\nWeb,50,50\n";

#[test]
fn colour_says_over_and_up() {
    let tone = |frame: &Frame, x: usize, y: usize| {
        let cell = frame.canvas.get(x, y);
        frame.theme.style(cell.role, cell.series).fg.unwrap()
    };
    let colour = |theme| Options {
        surface: Surface::Colour,
        theme,
        ..at_width(80)
    };
    let (frame, meta) = draw(BUDGET, How::Target, &colour(Theme::Ember));
    let tones: Vec<u8> = meta.rows.iter().map(|r| tone(&frame, meta.x, r.row)).collect();
    // The two within their budget are quiet beside the one over it.
    assert_eq!(tones, [214, 137, 137]);
    for (theme, up, down) in [(Theme::Ember, 214, 110), (Theme::Paper, 236, 25)] {
        let (frame, meta) = draw("n,a,b\nx,1,9\ny,9,1\n", How::Change, &colour(theme));
        for (row, want) in meta.rows.iter().zip([up, down]) {
            let dot = (0..80).find(|&x| frame.canvas.get(x, row.row).ch == '●').unwrap();
            assert_eq!(tone(&frame, dot, row.row), want);
        }
    }
}

fn asked(csv: &str, kind: &str, ys: &[usize], width: usize) -> String {
    let table = parse_str(csv, "t.csv").unwrap();
    let asked = Asked {
        kind,
        ys,
        ..Asked::default()
    };
    more::render(&table, &asked, &at_width(width)).unwrap().to_plain()
}

#[test]
fn the_columns_say_what_is_compared() {
    let out = asked(BUDGET, "bar", &[1, 2], 80);
    assert!(out.starts_with("actual against budget by team\n"), "{out}");
    assert!(out.contains("\n1 of 3 is over their budget: Ops by 20 (20%)\n"), "{out}");
    // In either order.
    assert_eq!(asked(BUDGET, "bar", &[2, 1], 80), out);
    let out = asked("day,old,new\nMon,5,9\nTue,9,1\n", "bar", &[1, 2], 80);
    assert!(out.contains("\n1 of 2 rose"), "{out}");
    let out = asked("pkg,main,branch\na,80%,84%\nb,50%,49%\n", "change", &[], 80);
    assert!(out.contains("\n1 of 2 rose"), "{out}");
    assert!(out.contains("+4 pt\n") && out.contains("−1 pt\n"), "{out}");
}

#[test]
fn narrow_boards_drop_numbers_and_say_so() {
    let csv = "endpoint,before_ms,after_ms\nGET /orders/{id},107,92\nPOST /payments,1240,1015\n";
    for width in 40..=200 {
        let out = asked(csv, "change", &[], width);
        assert!(out.lines().all(|l| trend::width::str_width(l) <= width), "{width}\n{out}");
        assert!(out.contains("1,015") && out.contains('●'), "{width}\n{out}");
        let row = out.lines().find(|l| l.contains('●') && l.contains("1,015")).unwrap();
        assert_eq!(row.contains("1,240"), !out.contains("also prints"), "{width}\n{out}");
    }
}

#[test]
fn one_target_for_all() {
    let table = parse_str("n,v\na,900\nb,301\nc,300\nd,299\ne,10\n", "t.csv").unwrap();
    for width in 40..=200 {
        let ask = Asked {
            kind: "bar",
            target: Some("300"),
            ..Asked::default()
        };
        let out = more::render(&table, &ask, &at_width(width)).unwrap().to_plain();
        assert!(out.contains("2 of 5 are over the limit of 300: a, b"), "{out}");
        let rows: Vec<Vec<char>> = grid(&out).into_iter().filter(|l| l.contains(&'█') || l.contains(&'▏') || l.starts_with(&['e'])).collect();
        assert_eq!(rows.len(), 5, "{width}\n{out}");
        let line = rows[0].iter().position(|&c| c == '┃').unwrap();
        for (row, value) in rows.iter().zip(["900", "301", "300", "299", "10"]) {
            assert_eq!(row.iter().position(|&c| c == '┃'), Some(line), "{width}\n{out}");
            let past = row[line + 1..].iter().any(|c| "▏▎▍▌▋▊▉█".contains(*c));
            assert_eq!(past, matches!(value, "900" | "301"), "{width}\n{out}");
            assert!(row.iter().collect::<String>().contains(value), "{width}\n{out}");
        }
        assert!(out.lines().all(|l| trend::width::str_width(l) <= width), "{width}\n{out}");
    }
    let bad = |target| {
        let ask = Asked {
            kind: "bar",
            target: Some(target),
            ..Asked::default()
        };
        more::render(&table, &ask, &at_width(80)).unwrap_err().to_string()
    };
    assert!(bad("fast").contains("neither a column nor a number"));
    assert!(bad("n").contains("not a number column"));
    assert!(bad("-3").contains("zero or more"));
}

#[test]
fn a_better_rank_is_up() {
    let csv = "lang,rank_2025,rank_2026\nA,1,1\nB,4,2\nC,2,4\nD,3,3\nE,,5\nF,5,\n";
    let table = trend::data::load::parse_str(csv, "t.csv").unwrap();
    let asked = trend::chart::more::Asked {
        kind: "change",
        ys: &[1, 2],
        ..Default::default()
    };
    let options = trend::chart::Options {
        width: 80,
        ..Default::default()
    };
    let out = trend::chart::more::render(&table, &asked, &options).unwrap().to_plain();
    assert!(out.contains("B climbed most, from 4 to 2"), "{out}");
    assert!(out.contains("by rank_2026"), "{out}");
    let rows: Vec<Vec<&str>> = out
        .lines()
        .filter(|l| ["A ", "B ", "C ", "D ", "E ", "F "].iter().any(|n| l.starts_with(n)))
        .filter(|l| !l.contains("climbed"))
        .map(|l| l.split_whitespace().collect())
        .collect();
    let ends: Vec<(&str, &str)> = rows.iter().map(|r| (r[0], r[r.len() - 1])).collect();
    assert_eq!(ends, [("A", "="), ("B", "▲2"), ("D", "="), ("C", "▼2"), ("E", "new"), ("F", "gone")], "{out}");
    // Places are whole: so are the ticks.
    let axis = out.lines().find(|l| l.contains("│1") && !l.contains('●')).unwrap();
    assert!(!axis.contains('.'), "{out}");
}
