//! Small multiples, read back panel by panel.

mod readback;

use std::collections::HashSet;

use readback::*;
use trend::canvas::{Resolution, Role};
use trend::chart::facet::{render, FacetSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::frame::{Frame, PlotMeta};
use trend::width::str_width;

/// Columns `x,panel,v`.
fn draw_facets(csv: &str, options: &Options) -> Frame {
    draw_with(csv, options, false)
}

fn draw_with(csv: &str, options: &Options, free: bool) -> Frame {
    let table = table(csv);
    let spec = FacetSpec {
        x: 0,
        y: 2,
        facet: 1,
        free,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

struct Case {
    seed: u64,
    csv: String,
    options: Options,
    /// Per panel, `(x, y)` sorted by x.
    panels: Vec<Vec<(f64, Option<f64>)>>,
}

fn case(seed: u64, marks: Resolution) -> Case {
    let mut rng = Rng::new(seed);
    let count = rng.between(1, 20);
    let per_panel = match rng.below(3) {
        0 => rng.between(1, 4),
        1 => rng.between(1, 30),
        _ => rng.between(1, 200),
    };
    let magnitude = 10f64.powi(rng.below(22) as i32 - 9);
    let style = rng.below(4);
    let null_rate = if rng.chance(0.5) {
        0.0
    } else {
        rng.unit() * 0.4
    };
    let mut panels = vec![Vec::new(); count];
    let mut csv = String::from("x,panel,v\n");
    for i in 0..per_panel {
        for (p, points) in panels.iter_mut().enumerate() {
            let x = i as f64 * 1.5 + if rng.chance(0.3) { rng.unit() } else { 0.0 };
            let v = match style {
                0 => magnitude,
                1 => magnitude * rng.unit(),
                2 => magnitude * (rng.unit() - 0.5),
                _ => magnitude * (p as f64 + rng.unit()),
            };
            // The first row of each panel keeps the panels in order.
            let v = (i == 0 || !rng.chance(null_rate)).then_some(v);
            points.push((x, v));
            let text = v.map_or(String::new(), |v| v.to_string());
            csv.push_str(&format!("{x},p{p},{text}\n"));
        }
    }
    let options = Options {
        width: rng.between(40, 200),
        height: rng.chance(0.2).then(|| rng.between(10, 60)),
        top: Some(20),
        marks,
        ..Options::default()
    };
    Case {
        seed,
        csv,
        options,
        panels,
    }
}

impl Case {
    fn context(&self, plain: &str) -> String {
        format!(
            "seed={} marks={:?} width={} panels={}\n{plain}",
            self.seed,
            self.options.marks,
            self.options.width,
            self.panels.len()
        )
    }
}

/// The text rows and columns a panel owns: header through axis.
fn rect(p: &PlotMeta) -> (usize, usize, usize, usize) {
    (p.x, p.x + p.w, p.y - 2, p.axis_row)
}

fn check_layout(frame: &Frame, free: bool, context: &str) {
    let plots = &frame.meta.plots;
    let first = &plots[0];
    for p in plots {
        // Shared scales, identical.
        assert_eq!((p.w, p.x_scale), (first.w, first.x_scale), "{context}");
        assert!(free || p.h == first.h, "{context}");
        let y = |p: &PlotMeta| {
            (
                p.y_scale.lo,
                p.y_scale.hi,
                p.y_scale.ticks.clone(),
                p.y_scale.power,
            )
        };
        if !free {
            assert_eq!(y(p), y(first), "{context}");
        }
        // The header sits directly above the plot: the name at its left.
        let header = p.y - 2;
        let cell = frame.canvas.get(p.x, header);
        assert_eq!(cell.role, Role::Empty, "{context}");
        assert_eq!(cell.ch, p.series[0].name.chars().next().unwrap(), "{context}");
        let under = frame.canvas.get(p.x, header + 1).role;
        assert!(matches!(under, Role::Rule | Role::Mark), "{context}");
    }
    for (i, a) in plots.iter().enumerate() {
        for b in &plots[i + 1..] {
            let ((ax0, ax1, ay0, ay1), (bx0, bx1, by0, by1)) = (rect(a), rect(b));
            let apart = ax1 + 3 <= bx0 || bx1 + 3 <= ax0 || ay1 <= by0 || by1 <= ay0;
            assert!(apart, "panels overlap\n{context}");
        }
    }
    // Flags under every panel with none below it.
    for p in plots {
        let below = plots.iter().any(|q| q.x == p.x && q.y > p.y);
        assert_eq!(p.x_ticks.is_empty(), below, "{context}");
        assert!(p.x_ticks.len() <= 3, "{context}");
    }
}

/// Line properties 1 to 4 and 6 for one panel.
fn check_panel(c: &Case, frame: &Frame, free: bool, index: usize) {
    let plain = frame.to_plain();
    let grid = grid(&plain);
    let plot = &frame.meta.plots[index];
    let points = &c.panels[index];
    let context = c.context(&plain);
    let lit = dots(&grid, plot);
    // Properties 1 to 3 are about dots: strokes are read back in `ribbons.rs`.
    if plot.y_scale.marks == Resolution::Braille {
        check_dots(&lit, plot, points, index, &context);
    }
    check_ticks(&grid, frame, free, plot, &context);
}

fn check_dots(
    lit: &HashSet<(usize, usize)>,
    plot: &PlotMeta,
    points: &[(f64, Option<f64>)],
    index: usize,
    context: &str,
) {
    let near = |v: f64| {
        let low = (v - 1.0 - 1e-6).ceil().max(0.0) as usize;
        let high = (v + 1e-6).floor().max(0.0) as usize;
        low..=high
    };
    let at = |i: usize| {
        let (x, y) = *points.get(i)?;
        Some((plot.x_scale.pos(x), plot.y_scale.pos(y?)))
    };

    // 1 and 2: every point is drawn, and nothing else.
    let mut allowed = HashSet::new();
    let mut lone = Vec::new();
    for i in 0..points.len() {
        let Some(here) = at(i) else {
            continue;
        };
        let found = near(here.0).any(|x| near(here.1).any(|y| lit.contains(&(x, y))));
        assert!(found, "panel {index}: no dot at {here:?}\n{context}");
        let before = i.checked_sub(1).and_then(at);
        let from = before.unwrap_or(here);
        let span = |p: f64, q: f64| {
            let lo = (p.min(q) - 1.0 - 1e-6).ceil().max(0.0) as usize;
            let hi = (p.max(q) + 1e-6).floor().max(0.0) as usize;
            lo..=hi
        };
        for x in span(from.0, here.0) {
            for y in span(from.1, here.1) {
                allowed.insert((x, y));
            }
        }
        if before.is_none() && at(i + 1).is_none() {
            lone.push(here);
        }
    }
    for &(px, py) in &lone {
        for x in near(px) {
            for y in near(py) {
                allowed.extend([(x ^ 1, y), (x, y ^ 1), (x ^ 1, y ^ 1)]);
            }
        }
    }
    for dot in lit {
        assert!(
            allowed.contains(dot),
            "panel {index}: stray {dot:?}\n{context}"
        );
    }

    // 3: gaps stay gaps.
    let columns: HashSet<usize> = lit.iter().map(|d| d.0).collect();
    let mut before: Option<f64> = None;
    let mut broken = false;
    for &(x, y) in points {
        if y.is_none() {
            broken = before.is_some();
            continue;
        }
        let here = plot.x_scale.pos(x);
        if let (true, Some(last)) = (broken, before) {
            for column in 0..plot.w * 2 {
                let centre = column as f64 + 0.5;
                if centre > last + 1.5 && centre < here - 1.5 {
                    assert!(
                        !columns.contains(&column),
                        "panel {index}: ink in a gap\n{context}"
                    );
                }
            }
        }
        broken = false;
        before = Some(here);
    }

}

fn check_ticks(grid: &[Vec<char>], frame: &Frame, free: bool, plot: &PlotMeta, context: &str) {
    // 4: y ticks are exact. A free panel reads its own gutter; shared panels
    // read the one left of the first panel of the row.
    let gutter = frame.meta.plots[0].x;
    let from = if free { plot.x - gutter } else { 0 };
    let own: Vec<Vec<char>> = grid
        .iter()
        .map(|row| (from..from + gutter).map(|x| row.get(x).copied().unwrap_or(' ')).collect())
        .collect();
    let mut left = plot.clone();
    left.x = gutter;
    let labels = y_labels(&own, &left);
    assert_eq!(labels.len(), plot.y_scale.ticks.len(), "{context}");
    let scale = &plot.y_scale;
    for (row, v) in labels {
        let edge = scale.hi - (scale.hi - scale.lo) * row as f64 / plot.h as f64;
        let tolerance = 1e-9 * (scale.hi - scale.lo) + 4.0 * f64::EPSILON * v.abs();
        assert!((edge - v).abs() <= tolerance, "{v} vs {edge}\n{context}");
    }
}

#[test]
fn random_panels() {
    for marks in BOTH {
        for seed in 0..220 {
            let c = case(seed, marks);
            let free = seed % 2 == 1;
            let frame = draw_with(&c.csv, &c.options, free);
            let plain = frame.to_plain();
            assert_eq!(
                frame.meta.plots.len(),
                c.panels.len(),
                "{}",
                c.context(&plain)
            );
            assert!(!plain.contains('\x1b'));
            for line in plain.lines() {
                assert!(
                    str_width(line) <= c.options.width && !line.ends_with(' '),
                    "{line:?}\n{}",
                    c.context(&plain)
                );
            }
            check_layout(&frame, free, &c.context(&plain));
            for i in 0..c.panels.len() {
                check_panel(&c, &frame, free, i);
            }
        }
    }
}

fn months(panels: usize) -> String {
    let mut csv = String::from("month,region,sales\n");
    for year in 2024..2027 {
        for month in 1..=12 {
            for p in 0..panels {
                csv.push_str(&format!(
                    "{year}-{month:02},region {p},{}\n",
                    (p + 1) * 1000 + month * 10
                ));
            }
        }
    }
    csv
}

#[test]
fn one_and_twelve_panels() {
    for (panels, width, columns) in [
        (1, 40, 1),
        (1, 200, 1),
        (12, 40, 1),
        (12, 80, 3),
        (12, 120, 4),
        (12, 200, 4),
    ] {
        let o = Options {
            width,
            ..Options::default()
        };
        let frame = draw_facets(&months(panels), &o);
        let plain = frame.to_plain();
        check_layout(&frame, false, &plain);
        let plots = &frame.meta.plots;
        assert_eq!(plots.len(), panels);
        let xs: HashSet<usize> = plots.iter().map(|p| p.x).collect();
        assert_eq!(xs.len(), columns, "{width}\n{plain}");
        assert!(plots.iter().all(|p| p.w >= 18), "{plain}");
        assert_eq!(plain.lines().next(), Some("sales by region"));
        assert_eq!(
            plain.lines().nth(1),
            Some("Jan 2024 – Dec 2026 · shared scales")
        );
        assert!(plain.contains("region 0") && plain.contains("2025"), "{plain}");
    }
}

#[test]
fn free_scales_show_each_shape() {
    let o = Options::default();
    let frame = draw_with(&months(6), &o, true);
    let plain = frame.to_plain();
    check_layout(&frame, true, &plain);
    assert_eq!(
        plain.lines().nth(1),
        Some("Jan 2024 – Dec 2026 · each panel on its own scale")
    );
    let plots = &frame.meta.plots;
    assert!(plots[0].y_scale.hi < plots[5].y_scale.lo, "{plain}");
    // Tiny values keep their power of ten in the panel header.
    let csv = "x,panel,v\n1,a,1e-9\n2,a,3e-9\n1,b,5\n2,b,9\n";
    let frame = draw_with(csv, &o, true);
    let header = frame.to_plain().lines().nth(4).map(str::to_string);
    assert!(header.is_some_and(|h| h.contains("a ×10⁻⁹")), "{}", frame.to_plain());
}

#[test]
fn every_panel_has_a_stats_line() {
    let o = Options {
        stats: true,
        ..Options::default()
    };
    let csv = "x,panel,v\n1,a,1\n1,b,\n2,a,3\n2,b,\n";
    let frame = draw_facets(csv, &o);
    assert_eq!(
        frame.meta.stats,
        [
            "a: n=2 first=1 (1) min=1 (1) max=3 (2) mean=2 last=3 (2) change=+2 (+200%)",
            "b: n=0",
            "drawn: each value within half a row (0.167) of the line"
        ]
    );
}

#[test]
fn an_empty_panel_keeps_its_place() {
    let csv = "x,panel,v\n1,a,1\n1,b,\n2,a,3\n2,b,\n";
    let frame = draw_facets(csv, &Options::default());
    let plain = frame.to_plain();
    check_layout(&frame, false, &plain);
    assert!(dots(&grid(&plain), &frame.meta.plots[1]).is_empty());
    assert!(!dots(&grid(&plain), &frame.meta.plots[0]).is_empty());
}

#[test]
fn top_limits_panels_with_a_note() {
    let csv = months(30);
    let frame = draw_facets(&csv, &Options::default());
    assert_eq!(frame.meta.plots.len(), 12);
    assert!(frame.meta.notes.contains(&"showing 12 of 30 panels (highest peaks), not region 0, region 1, region 2, region 3 and 14 more (sum 6.198M)".to_string()));
    let o = Options {
        top: Some(2),
        stats: true,
        ..Options::default()
    };
    let frame = draw_facets(&csv, &o);
    assert_eq!(frame.meta.plots.len(), 2);
    assert!(frame.meta.stats.iter().any(|s| s == "hint: --top 30 shows the rest"));
    assert!(frame.meta.notes.contains(&"showing 2 of 30 panels (highest peaks), not region 0, region 1, region 2, region 3 and 24 more (sum 14.68M)".to_string()));
}

#[test]
fn height_shrinks_the_panels() {
    let o = Options {
        height: Some(24),
        ..Options::default()
    };
    let lines = draw_facets(&months(6), &o).to_plain().lines().count();
    assert!(lines <= 24, "{lines}");
}

fn cli(args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: false,
        },
        Output {
            writer: &mut out,
            is_terminal: false,
        },
        &mut err,
    );
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

#[test]
fn command_line() {
    let data = "day,who,a,b\n2026-01-01,ann,1,2\n2026-01-01,bob,2,3\n2026-01-02,ann,3,4\n";
    let (code, out, err) = cli(&["--facet", "who", "-y", "a", "--fine"], data);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("a by who\n"), "{out}");
    let (code, out, err) = cli(&["--facet", "who", "-y", "a", "--free"], data);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("each panel on its own scale"), "{out}");
    for (args, want) in [
        (
            &["--facet", "who"][..],
            "trend: --facet needs exactly one y column, got 2: a, b\n  pass one: -y a\n",
        ),
        (
            &["--facet", "who", "-y", "a,b"][..],
            "trend: --facet needs exactly one y column, got 2: a, b\n  pass one: -y a\n",
        ),
        (
            &["--facet", "who", "--by", "who", "-y", "a"][..],
            "trend: --facet and --by cannot be used together\n  keep one: --facet for panels, --by for lines on one plot\n",
        ),
        (
            &["bar", "-x", "who", "-y", "a", "--facet", "b"][..],
            "trend: --facet does not split a bar chart\n  drop --facet, or use trend line\n",
        ),
        (
            &["spark", "--free", "-y", "a"][..],
            "trend: --free works with --facet only\n  add --facet COL, or drop --free\n",
        ),
    ] {
        let (code, out, err) = cli(args, data);
        assert_eq!((code, out.as_str(), err.as_str()), (2, "", want), "{args:?}");
    }
}
