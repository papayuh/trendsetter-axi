//! Histograms split by group, read back from the drawn cells.

mod blocks;

use blocks::*;
use trend::canvas::Role;
use trend::chart::more::{hist, HistAsk};
use trend::chart::split::{render, Groups, SplitMeta, SplitSpec};
use trend::chart::Options;
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};

fn at_width(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

fn draw(csv: &str, options: &Options, bins: Option<usize>) -> (Frame, SplitMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let spec = SplitSpec {
        groups: Groups::By { value: 1, by: 0 },
        bins,
        free: false,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

/// Eighths of a row at column `x`, up from the floor of a panel.
fn height(frame: &Frame, x: usize, floor: usize) -> usize {
    let mut eighths = 0;
    for y in (0..=floor).rev() {
        let cell = frame.canvas.get(x, y);
        let full = matches!(cell.role, Role::Paint { fg, bg } if fg == bg && cell.ch == '█');
        match "▁▂▃▄▅▆▇█".chars().position(|g| g == cell.ch) {
            _ if full => eighths += 8,
            Some(7) => eighths += 8,
            Some(i) => return eighths + i + 1,
            None => break,
        }
    }
    eighths
}

#[test]
fn random_groups_read_back() {
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let groups = rng.between(1, 11);
        let magnitude = 10f64.powi(rng.below(7) as i32 - 2);
        let mut values: Vec<Vec<f64>> = Vec::new();
        let mut csv = String::from("group,v\n");
        for g in 0..groups {
            let middle = magnitude * rng.unit() * 10.0;
            let list: Vec<f64> = (0..rng.between(1, 300))
                .map(|_| {
                    let wide = if rng.chance(0.01) { 40.0 } else { 1.0 };
                    let v = middle + magnitude * wide * (rng.unit() + rng.unit() - 1.0);
                    (v * 1e4).round() / 1e4
                })
                .collect();
            let name = ["hit", "miss", "stale", "x", "y", "z", "q", "u", "w", "k", "j"][g];
            csv.extend(list.iter().map(|v| format!("{name},{v}\n")));
            values.push(list);
        }
        let options = Options {
            surface: if rng.chance(0.5) { Surface::Colour } else { Surface::Plain },
            height: rng.chance(0.3).then(|| rng.between(38, 60)),
            ..at_width(rng.between(40, 200))
        };
        let (frame, meta) = draw(&csv, &options, rng.chance(0.2).then(|| rng.between(2, 40)));
        let plain = frame.to_plain();
        let show = || format!("seed {seed}\n{plain}");
        assert_eq!(meta.panels.len(), groups.min(8), "{}", show());
        assert!(options.height.is_none_or(|h| frame.canvas.height <= h), "{}", show());
        let mut outside = 0;
        for panel in &meta.panels {
            let of = ["hit", "miss", "stale", "x", "y", "z", "q", "u", "w", "k", "j"];
            let own = &values[of.iter().position(|n| *n == panel.name).unwrap()];
            // Every value is in its bin, or in the note.
            let rows = panel.cells_per_bin == 0;
            if rows {
                // Doubling bins: a value on an edge is in the row that starts
                // with it, and the largest in the last.
                let inner = &panel.edges[1..panel.edges.len() - 1];
                let mut held = vec![0; panel.counts.len()];
                own.iter().for_each(|v| held[inner.partition_point(|e| e <= v)] += 1);
                assert_eq!(held, panel.counts, "{}", show());
            }
            for (i, &count) in panel.counts.iter().enumerate().filter(|_| !rows) {
                // The last bin of a chart may hold both its ends, as its
                // note says.
                let both = i + 1 == panel.counts.len()
                    && (plain.contains("the last bin, ") || plain.contains("counted in the last bin"));
                let inside = |v: &&f64| {
                    (panel.edges[i]..panel.edges[i + 1]).contains(*v) || (both && **v == panel.edges[i + 1])
                };
                assert_eq!(own.iter().filter(inside).count(), count, "{}", show());
                let want = count as f64 / panel.full as f64 * (panel.h * 8) as f64;
                for k in 0..panel.cells_per_bin {
                    let x = panel.x + i * panel.cells_per_bin + k;
                    let got = height(&frame, x, panel.y + panel.h - 1).min(panel.h * 8) as f64;
                    let near = (got - want).abs() <= 0.5 + 1e-9 || (got == 1.0 && count > 0 && want < 1.0);
                    assert!(near, "bin {i}: {got} for {want}\n{}", show());
                }
            }
            outside += own.len() - panel.counts.iter().sum::<usize>();
            let line = plain.lines().find(|l| l.trim_start().starts_with(&format!("{}  ", panel.name)));
            let n = format!("  {} value", trend::num::group_thousands(&own.len().to_string()));
            assert!(line.is_some_and(|l| l.contains(&n)), "{}", show());
        }
        assert_eq!(outside > 0, plain.contains("not shown (m"), "{outside} {}", show());
        assert_eq!(groups > 8, plain.contains("not drawn: "), "{}", show());
    }
}

/// What the runs of round 2 were refused, and a few near them.
#[test]
fn any_flag_may_name_the_values_or_the_groups() {
    let rows: String = (0..60)
        .map(|i| format!("{},{},{}\n", if i % 3 == 0 { "miss" } else { "hit" }, 10 + i * (i % 3 + 1), 200 + i % 2))
        .collect();
    let table = parse_str(&format!("cache,ms,status\n{rows}"), "test.csv").unwrap();
    let title = |x: Option<usize>, ys: &[usize], by: Option<usize>| {
        let ask = HistAsk { x, ys, by, bins: None, free: false };
        hist(&table, &ask, &at_width(80)).map(|f| f.to_plain().lines().next().unwrap().to_string())
    };
    assert_eq!(title(Some(1), &[], None).unwrap(), "ms");
    assert_eq!(title(None, &[1], None).unwrap(), "ms");
    assert_eq!(title(Some(1), &[], Some(0)).unwrap(), "ms by cache");
    assert_eq!(title(None, &[1], Some(0)).unwrap(), "ms by cache");
    assert_eq!(title(Some(0), &[1], None).unwrap(), "ms by cache");
    assert_eq!(title(Some(1), &[0], None).unwrap(), "ms by cache");
    assert_eq!(title(Some(2), &[1], None).unwrap(), "ms by status");
    assert_eq!(title(None, &[1, 2], None).unwrap(), "ms, status");
    assert!(title(None, &[1, 2], Some(0)).unwrap_err().to_string().contains("one y column"));
}

#[test]
fn bins_counted_already_are_columns() {
    let table = parse_str("ms,count\n0,5\n10,9\n20,30\n30,12\n40,2\n", "test.csv").unwrap();
    let ask = HistAsk {
        x: Some(0),
        ys: &[1],
        ..HistAsk::default()
    };
    let plain = hist(&table, &ask, &at_width(80)).unwrap().to_plain();
    assert!(plain.starts_with("count by ms\n") && plain.contains(" 30 "), "{plain}");
}

#[test]
fn plain_grouped_hist_labels_seven_panels_on_shared_bins() {
    let mut csv = String::from("team,v\n");
    for team in 1..=7 {
        for value in 0..20 {
            csv.push_str(&format!("North Atlantic research cohort {team},{}\n", value + team));
        }
    }
    for width in ["40", "80"] {
        let (_, meta) = draw(&csv, &at_width(width.parse().unwrap()), Some(5));
        assert_eq!(meta.panels.len(), 7);
        assert!(meta.panels.iter().all(|p| p.edges == meta.panels[0].edges));
        for format in [&["--color", "never"][..], &["--ascii"]] {
            let out = plain_cli(&[&["hist", "-y", "v", "--by", "team", "--bins", "5", "-w", width][..], format].concat(), &csv);
            let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
            for i in 1..=7 {
                assert!(out.lines().any(|line| line.starts_with(&format!("[{i}]  20 values"))), "{out}");
                assert!(flat.contains(&format!("[{i}] = North Atlantic research cohort {i}")), "{out}");
            }
            check_lines(&out, width.parse().unwrap(), "split hist");
        }
    }
}

#[test]
fn two_groups_are_told_apart() {
    let rows: String = (0..200)
        .map(|i| if i % 4 == 0 { format!("miss,{}\n", 400 + i) } else { format!("hit,{}\n", 20 + i % 30) })
        .collect();
    let (frame, _) = draw(&format!("cache,ms\n{rows}"), &at_width(80), None);
    let plain = frame.to_plain();
    assert!(plain.contains("the median is 34 for hit and 498 for miss"), "{plain}");
    // Without the split the sentence still says that there are two.
    let table = parse_str(&format!("cache,ms\n{rows}"), "test.csv").unwrap();
    let ask = HistAsk {
        ys: &[1],
        ..HistAsk::default()
    };
    let plain = hist(&table, &ask, &at_width(80)).unwrap().to_plain();
    assert!(plain.contains("two groups: 150 values under 50, 50 from 400 up"), "{plain}");
}
