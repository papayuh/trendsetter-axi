//! A change of level in a noisy series: told first, marked and ruled on the
//! chart, and never denied. A lone low marked like a lone peak. Columns that
//! hold the same number of points.

mod readback;

use readback::{table, Rng};
use trend::canvas::{Cell, Role};
use trend::chart::line::{render, LineSpec};
use trend::chart::{Options, Style};
use trend::frame::{Frame, Surface};
use trend::theme::Tone;

/// The yearly flow of the Nile, 1871 to 1970.
const NILE: [f64; 100] = [
    1120.0, 1160.0, 963.0, 1210.0, 1160.0, 1160.0, 813.0, 1230.0, 1370.0, 1140.0, 995.0, 935.0, 1110.0, 994.0,
    1020.0, 960.0, 1180.0, 799.0, 958.0, 1140.0, 1100.0, 1210.0, 1150.0, 1250.0, 1260.0, 1220.0, 1030.0, 1100.0,
    774.0, 840.0, 874.0, 694.0, 940.0, 833.0, 701.0, 916.0, 692.0, 1020.0, 1050.0, 969.0, 831.0, 726.0,
    456.0, 824.0, 702.0, 1120.0, 1100.0, 832.0, 764.0, 821.0, 768.0, 845.0, 864.0, 862.0, 698.0, 845.0,
    744.0, 796.0, 1040.0, 759.0, 781.0, 865.0, 845.0, 944.0, 984.0, 897.0, 822.0, 1010.0, 771.0, 676.0,
    649.0, 846.0, 812.0, 742.0, 801.0, 1040.0, 860.0, 874.0, 848.0, 890.0, 744.0, 749.0, 838.0, 1050.0,
    918.0, 986.0, 797.0, 923.0, 975.0, 815.0, 1020.0, 906.0, 901.0, 1170.0, 912.0, 746.0, 919.0, 718.0,
    714.0, 740.0,
];

/// 1899, where the flow changes.
const CHANGE: usize = 28;

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn nile() -> String {
    let rows: String =
        NILE.iter().enumerate().map(|(i, v)| format!("{},{v}\n", 1871 + i)).collect();
    format!("year,flow\n{rows}")
}

fn numbered(values: &[f64]) -> String {
    let rows: String = values.iter().enumerate().map(|(i, v)| format!("{i},{v}\n")).collect();
    format!("x,v\n{rows}")
}

/// Standard output of `trend line` on `csv`.
fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/levels-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn draw(csv: &str, width: usize, surface: Surface, marks: &[&str]) -> Frame {
    let spec = LineSpec { x: 0, ys: vec![1], by: None, auto_ys: false };
    let options = Options {
        width,
        surface,
        // Unasked, colour draws these as lines of dots: the area is asked for.
        style: if surface == Surface::Colour { Style::Area } else { Style::Auto },
        annotations: marks.iter().map(|m| m.to_string()).collect(),
        ..Options::default()
    };
    render(&table(csv), &spec, &options).unwrap()
}

/// The column of the plot that row `i` of `n` falls in.
fn column(frame: &Frame, i: usize, n: usize) -> usize {
    let plot = &frame.meta.plots[0];
    let x = &plot.x_scale;
    let at = x.min + (x.max - x.min) * i as f64 / (n - 1) as f64;
    ((x.pos(at) / 2.0) as usize).min(plot.w - 1)
}

/// How far down its cell a level glyph is, in rows; nothing for another glyph.
fn level(glyph: char) -> Option<f64> {
    let at = match glyph {
        '⎺' => 6.0,
        '⎻' => 10.0,
        '─' | '╌' => 16.0,
        '⎼' => 19.0,
        '⎽' => 23.0,
        '▁' => 26.0,
        _ => return None,
    };
    Some(at / 28.0)
}

/// Whether a cell is part of a rule across a level.
fn is_rule(cell: &Cell, surface: Surface) -> bool {
    level(cell.ch).is_some()
        && match surface {
            Surface::Plain => cell.role == Role::MarkLine,
            Surface::Colour => matches!(cell.role, Role::Paint { fg: Tone::Mark, .. }),
        }
}

/// `(plot column, height in rows below the top rule's row)` of every rule cell.
fn rule_cells(frame: &Frame, surface: Surface) -> Vec<(usize, f64)> {
    let plot = &frame.meta.plots[0];
    let mut found = Vec::new();
    for row in 0..=plot.h {
        for c in 0..plot.w {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            if is_rule(cell, surface) {
                found.push((c, row as f64 + level(cell.ch).unwrap()));
            }
        }
    }
    found
}

/// The first row of each plot column, from the top rule's, that shows the
/// series.
fn tops(frame: &Frame) -> Vec<Option<usize>> {
    let plot = &frame.meta.plots[0];
    (0..plot.w)
        .map(|c| {
            (0..=plot.h).find(|&row| {
                let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
                match cell.role {
                    Role::Mark => true,
                    Role::Paint { fg, bg } => [fg, bg].contains(&Tone::Area),
                    _ => false,
                }
            })
        })
        .collect()
}

#[test]
fn the_nile_is_told_by_its_change_in_1899() {
    let out = run("nile", &nile(), &["--auto", "-w", "100", "--color", "never", "--stats"]);
    let said: Vec<&str> = out.split_whitespace().collect();
    let said = said.join(" ");
    let (before, after) = (mean(&NILE[..CHANGE]), mean(&NILE[CHANGE..]));
    let percent = (before - after) / before * 100.0;
    assert_eq!((before.round(), after.round(), percent.round()), (1098.0, 850.0, 23.0));
    let head = "flow averages 1,098 before 1899 and 850 from then on";
    assert!(said.contains(head), "{out}");
    let stats = format!(
        "; mean {before:.1} before 1899, {after:.0} from then on (−{percent:.1}%)"
    );
    assert!(said.contains(&stats), "{stats}\n{out}");
    assert!(said.contains("level drops 23%"), "{out}");
    assert!(said.contains("rules: the mean before and from 1899"), "{out}");
}

#[test]
fn a_rise_is_said_to_be_higher_and_means_below_zero_get_no_percent() {
    let turned: Vec<f64> = NILE.iter().map(|v| -v).collect();
    let out = run("turned", &numbered(&turned), &["--auto", "-w", "100", "--stats"]);
    let said: Vec<&str> = out.split_whitespace().collect();
    let said = said.join(" ");
    assert!(said.contains(" before 28 and "), "{out}");
    assert!(said.contains("level rises from about -1,098 to -850, 28"), "{out}");
    // Neither the sentence nor the line of the stats goes on to a percent.
    assert!(said.contains("-850 from then on rise: "), "{out}");
    assert!(said.contains("−850 from then on"), "{out}");
    let back: Vec<f64> = NILE.iter().rev().copied().collect();
    let out = run("back", &numbered(&back), &["--auto", "-w", "100"]);
    let said: Vec<&str> = out.split_whitespace().collect();
    let said = said.join(" ");
    let percent = (mean(&NILE[..CHANGE]) / mean(&NILE[CHANGE..]) - 1.0) * 100.0;
    assert!(said.contains("and 1,098 from then on"), "{out}");
    assert!(said.contains(&format!("level rises {percent:.0}%, 72")), "{out}");
}

#[test]
fn pure_noise_gets_no_word_about_levels() {
    for seed in 0..30 {
        let mut rng = Rng::new(seed + 900);
        let n = [20, 50, 100, 300][seed as usize % 4];
        let values: Vec<f64> =
            (0..n).map(|_| (1000.0 + rng.unit() * 100.0).round() / 10.0).collect();
        let out = run("noise", &numbered(&values), &["-w", "90", "--stats"]);
        for word in ["level", "from then on", "rules:"] {
            assert!(!out.contains(word), "seed {seed}: {word}\n{out}");
        }
        assert!(!tells_a_drift(&out), "seed {seed}\n{out}");
    }
}

#[test]
fn the_mark_and_both_rules_are_drawn_at_their_columns_and_heights() {
    let means = [mean(&NILE[..CHANGE]), mean(&NILE[CHANGE..])];
    for surface in [Surface::Plain, Surface::Colour] {
        for width in [80, 100, 120] {
            let frame = draw(&nile(), width, surface, &[]);
            let plain = frame.to_plain();
            let plot = &frame.meta.plots[0];
            let split = column(&frame, CHANGE, NILE.len());
            let mark = &frame.meta.marks[0];
            assert_eq!(mark.label, "level drops 23%, 1899", "{plain}");
            assert_eq!(mark.column, plot.x + split, "{plain}");
            // A value's height as the mark of this surface puts it.
            let height = |v: f64| {
                let rows = plot.y_scale.pos(v) / 8.0;
                match surface {
                    Surface::Colour => rows,
                    Surface::Plain => rows - 1.0 + 16.0 / 28.0,
                }
            };
            let cells = rule_cells(&frame, surface);
            for (part, (from, to)) in [(0, split), (split, plot.w)].into_iter().enumerate() {
                let inside: Vec<&(usize, f64)> =
                    cells.iter().filter(|c| (from..to).contains(&c.0)).collect();
                // On plain the line itself runs along its mean, each column
                // at its median, and leaves the rule fewer bare cells.
                let least = if surface == Surface::Plain { 6 } else { 4 };
                assert!(inside.len() > (to - from) / least, "{part}: {}\n{plain}", inside.len());
                // The six glyphs put a level within a seventh of a row.
                for &&(c, at) in &inside {
                    let off = (at - height(means[part])).abs();
                    assert!(off <= 1.0 / 7.0 + 1e-9, "{width} column {c}: {off}\n{plain}");
                }
                // Over the area the rule is not broken into dashes.
                if surface == Surface::Colour {
                    let held = inside.len() * 10 >= (to - from) * 7;
                    assert!(held, "{width} part {part}: {} of {}\n{plain}", inside.len(), to - from);
                }
                // A column of the part without the rule shows the series there.
                let row = plot.y - 1 + inside[0].1 as usize;
                for c in from..to {
                    let cell = frame.canvas.get(plot.x + c, row);
                    let series = match cell.role {
                        Role::Mark => true,
                        Role::Paint { fg, bg } => [fg, bg].contains(&Tone::Area),
                        _ => false,
                    };
                    assert!(series || is_rule(cell, surface), "column {c}: {cell:?}\n{plain}");
                }
            }
            // The rules take no value from the area: each column starts on the
            // row it starts on without them.
            let bare = draw(&nile(), width, surface, &["none"]);
            assert_eq!(tops(&frame), tops(&bare), "{width}\n{plain}");
        }
    }
}

#[test]
fn mark_none_takes_the_mark_and_the_rules_away_and_keeps_the_words() {
    for surface in [Surface::Plain, Surface::Colour] {
        let frame = draw(&nile(), 100, surface, &["none"]);
        let plain = frame.to_plain();
        assert!(frame.meta.marks.is_empty());
        assert!(rule_cells(&frame, surface).is_empty(), "{plain}");
        assert!(!plain.contains("rules:") && !plain.contains("level drops"), "{plain}");
        assert!(plain.contains("from then on"), "{plain}");
        // A mark asked for wins over the chart's own.
        let asked = draw(&nile(), 100, surface, &["1913"]);
        assert_eq!(asked.meta.marks.len(), 1);
        assert!(rule_cells(&asked, surface).is_empty(), "{}", asked.to_plain());
    }
}

/// A calm wave with a short fall to near nothing and, with `peak`, one value
/// far above.
fn outage(peak: bool) -> Vec<f64> {
    let mut values: Vec<f64> = (0..300)
        .map(|i| (100.0 + 30.0 * (f64::from(i) / 25.0).sin()).round())
        .collect();
    values[200..204].fill(2.0);
    if peak {
        values[80] = 400.0;
    }
    values
}

/// The rows of the leader in canvas column `at`, between the header and the
/// axis.
fn leader(frame: &Frame, at: usize) -> Vec<usize> {
    (0..frame.meta.plots[0].axis_row)
        .filter(|&y| {
            let cell = frame.canvas.get(at, y);
            matches!(cell.ch, '┊' | '│')
                && match cell.role {
                    Role::MarkLine => true,
                    Role::Paint { fg, .. } => matches!(fg, Tone::Mark | Tone::Text | Tone::Rule),
                    _ => false,
                }
        })
        .collect()
}

#[test]
fn a_lone_low_is_marked_down_to_the_series_like_a_lone_peak() {
    for (peak, surface) in [(false, Surface::Plain), (false, Surface::Colour), (true, Surface::Colour)]
    {
        let frame = draw(&numbered(&outage(peak)), 100, surface, &[]);
        let plain = frame.to_plain();
        let labels: Vec<&str> = frame.meta.marks.iter().map(|m| m.label.as_str()).collect();
        let low = labels.iter().position(|l| *l == "low 2 (4 times), first at 200").expect(&plain);
        assert_eq!(labels.len(), 1 + usize::from(peak), "{plain}");
        assert_eq!(peak, labels.contains(&"peak 400, 80"), "{labels:?}");
        // The label says it: the sentence does not.
        assert_eq!(plain.matches("low 2").count(), 1, "{plain}");
        let plot = &frame.meta.plots[0];
        let at = frame.meta.marks[low].column;
        let rows = leader(&frame, at);
        let &end = rows.last().expect(&plain);
        if surface == Surface::Colour {
            // Down inside the notch: the leader passes where the columns beside
            // it are filled, and ends on the top of the low's own column.
            let area = |x: usize, y: usize| {
                matches!(frame.canvas.get(x, y).role, Role::Paint { fg: Tone::Area, .. })
            };
            assert!(area(at - 2, end) && area(at + 2, end), "{plain}");
            assert!(area(at, end + 1), "{plain}");
            assert!((plot.y - 1..=end).all(|y| !area(at, y)), "{plain}");
        } else {
            // Down to the series, and no leader on its far side.
            assert_eq!(frame.canvas.get(at, end + 1).role, Role::Mark, "{plain}");
        }
    }
}

#[test]
fn a_fall_to_nothing_is_a_lone_low_where_the_usual_values_swing_widely() {
    // Long nights and short days: the lowest twentieth lies far below the
    // middle, too far for the test of a peak turned over.
    let mut values: Vec<f64> = (0..600)
        .map(|i| {
            let day = (1.0 - (f64::from(i) / 40.0).cos()) / 2.0;
            (900.0 + 2000.0 * day.powf(1.5)).round()
        })
        .collect();
    values[300..306].fill(3.0);
    let frame = draw(&numbered(&values), 100, Surface::Plain, &[]);
    let labels: Vec<&str> = frame.meta.marks.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["low 3 (6 times), first at 300"], "{}", frame.to_plain());
    // Without the fall the lows of the nights are no lone one.
    values[300..306].fill(900.0);
    let frame = draw(&numbered(&values), 100, Surface::Plain, &[]);
    let low = frame.meta.marks.iter().find(|m| m.label.starts_with("low "));
    assert!(low.is_none(), "{}", frame.to_plain());
}

/// Pixels from the top of a 28 pixel cell to the top of its ink, as measured in
/// Apple Terminal.
fn ink(cell: &Cell) -> f64 {
    match (cell.ch, cell.role) {
        ('▁', _) => 25.0,
        ('▂', _) => 22.0,
        ('▃', _) => 19.0,
        ('▄', _) => 16.0,
        ('▅', _) => 14.0,
        ('▆', _) => 11.0,
        ('▇', _) => 8.0,
        ('█', Role::Paint { fg, bg }) if fg != bg => 5.0,
        ('█', _) => 0.0,
        other => panic!("{other:?}"),
    }
}

/// The height of an area's top in column `c`, in rows below the top rule's row.
fn area_top(frame: &Frame, c: usize) -> f64 {
    let plot = &frame.meta.plots[0];
    let cell = |row: usize| frame.canvas.get(plot.x + c, plot.y - 1 + row);
    let row = (0..=plot.h)
        .find(|&row| matches!(cell(row).role, Role::Paint { fg: Tone::Area, .. }))
        .expect("an area in every column");
    row as f64 + ink(cell(row)) / 28.0
}

#[test]
fn columns_hold_the_same_number_of_points_where_the_width_allows() {
    // A card in colour keeps a margin of a cell on each side. 109 has room for
    // a column a year and 120 has columns enough. At 80 and at 100 two years a
    // column would leave the plot at half its width, so it stays as it is and
    // the note says that columns hold means.
    for (width, columns) in [(80, 70), (100, 90), (109, 100), (120, 110)] {
        let frame = draw(&nile(), width, Surface::Colour, &["none"]);
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        assert_eq!(plot.w, columns, "{width}\n{plain}");
        let mut held = vec![Vec::new(); plot.w];
        for (i, &v) in NILE.iter().enumerate() {
            held[column(&frame, i, NILE.len())].push(v);
        }
        if columns == 100 {
            assert!(held.iter().all(|h| h.len() == 1), "{held:?}");
        }
        for (c, inside) in held.iter().enumerate().filter(|(_, h)| !h.is_empty()) {
            let off = (area_top(&frame, c) - plot.y_scale.pos(mean(inside)) / 8.0).abs();
            assert!(off <= 0.125 + 1e-9, "{width} column {c}: {off} rows\n{plain}");
        }
        let notes = frame.meta.notes.join(" · ");
        if columns < 100 {
            let said =
                format!("100 points in {columns} columns: each column shows the mean of its values");
            assert!(notes.contains(&said), "{notes}");
        } else {
            assert!(!notes.contains("points in"), "{notes}");
        }
    }
}

/// 130 values a step apart that swing over a floor of zero, so that colour
/// draws them as an area.
fn swings() -> Vec<f64> {
    (0..130).map(|i| 5.0 + ((i * 37) % 53) as f64).collect()
}

#[test]
fn a_plot_narrows_to_two_points_a_column_where_it_keeps_its_width() {
    // 130 points in 70 columns: 65 columns of two are 93% of the width.
    let values = swings();
    let frame = draw(&numbered(&values), 80, Surface::Colour, &["none"]);
    let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
    assert_eq!(plot.w, 65, "{plain}");
    for c in 0..65 {
        let inside = &values[2 * c..2 * c + 2];
        for k in 0..2 {
            assert_eq!(column(&frame, 2 * c + k, values.len()), c, "{plain}");
        }
        let off = (area_top(&frame, c) - plot.y_scale.pos(mean(inside)) / 8.0).abs();
        assert!(off <= 0.125 + 1e-9, "column {c}: {off} rows\n{plain}");
    }
    let notes = frame.meta.notes.join(" · ");
    let said = "130 points in 65 columns: each column shows the mean of its 2 values";
    assert!(notes.contains(said), "{notes}");
    // Unasked, no column of an area holds a mean: it is a line, not narrowed.
    let spec = LineSpec { x: 0, ys: vec![1], by: None, auto_ys: false };
    let options = Options { width: 80, surface: Surface::Colour, ..Options::default() };
    let unasked = render(&table(&numbered(&values)), &spec, &options).unwrap();
    assert!(unasked.meta.plots[0].w >= 70, "{}", unasked.to_plain());
    let notes = unasked.meta.notes.join(" · ");
    // These swing as noise does: the line of means over faint values.
    assert!(notes.starts_with("130 points · the line averages"), "{notes}");
    // Plain text narrows the same way.
    let frame = draw(&numbered(&values), 80, Surface::Plain, &["none"]);
    assert_eq!(frame.meta.plots[0].w, 65, "{}", frame.to_plain());
}

/// Whether the sentence or the stats give the means of the two ends.
fn tells_a_drift(out: &str) -> bool {
    let sentence = out.lines().nth(2).unwrap_or_default();
    sentence.contains(" averages ")
        || out.lines().any(|l| l.contains("noisy:") && l.contains(" up to "))
}

/// 60 values that fall two a step and swing eight up and down in turn.
fn falling() -> Vec<f64> {
    (0..60).map(|i| 200.0 - 2.0 * f64::from(i) + if i % 2 == 0 { 8.0 } else { -8.0 }).collect()
}

#[test]
fn a_slow_fall_of_a_noisy_series_is_told_by_the_means_of_its_two_ends() {
    let values = falling();
    // A fifth of the values at each end: the first twelve and the last twelve.
    let (first, last) = (mean(&values[..12]), mean(&values[48..]));
    assert_eq!((first, last), (189.0, 93.0));
    let out = run("falling", &numbered(&values), &["-w", "100", "--color", "never", "--stats"]);
    let said = out.lines().nth(2).unwrap();
    assert!(
        said.starts_with("v averages 189 up to 11 and 93 from 48 on"),
        "{out}"
    );
    assert!(out.contains("; mean 189 up to 11, 93 from 48 on (−50.8%)"), "{out}");
    // It is a fall, not one change: no mark of a level and no rules.
    for word in ["level", "from then on", "rules:"] {
        assert!(!out.contains(word), "{word}\n{out}");
    }
}

#[test]
fn two_high_ends_or_one_wave_are_no_fall() {
    // High, low, high: the ends are level with each other.
    let bowl: Vec<f64> = (0..60)
        .map(|i| {
            let from_middle = (f64::from(i) - 29.5).abs();
            100.0 + 3.0 * from_middle + if i % 2 == 0 { 8.0 } else { -8.0 }
        })
        .collect();
    // Low, high, low again, then lower: the ends differ, the middle is above both.
    let hill: Vec<f64> = (0..60)
        .map(|i| {
            let from_middle = (f64::from(i) - 25.0).abs();
            300.0 - 4.0 * from_middle + if i % 2 == 0 { 8.0 } else { -8.0 }
        })
        .collect();
    for (name, values) in [("bowl", bowl), ("hill", hill)] {
        let out = run(name, &numbered(&values), &["-w", "100", "--color", "never", "--stats"]);
        assert!(!tells_a_drift(&out), "{name}\n{out}");
    }
}

#[test]
fn an_outage_between_two_cliffs_is_marked_as_the_low() {
    // Days that swing from 500 to 3,500, and three values near nothing with
    // a full value on each side of them.
    let mut values: Vec<f64> = (0..336)
        .map(|i| (2000.0 + 1500.0 * (f64::from(i) * std::f64::consts::TAU / 48.0).sin()).round())
        .collect();
    let whole = values.clone();
    values[108..111].copy_from_slice(&[35.0, 54.0, 52.0]);
    let frame = draw(&numbered(&values), 100, Surface::Plain, &[]);
    let labels: Vec<&str> = frame.meta.marks.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["low 35, 108"], "{}", frame.to_plain());
    // The nightly lows of the days themselves are no outage.
    let frame = draw(&numbered(&whole), 100, Surface::Plain, &[]);
    let low = frame.meta.marks.iter().find(|m| m.label.starts_with("low "));
    assert!(low.is_none(), "{}", frame.to_plain());
    // Nor is a slow sag to the same depth: no cliff on either side.
    let mut sag = whole.clone();
    for (k, v) in sag[96..120].iter_mut().enumerate() {
        let depth = 1.0 - (k as f64 - 11.5).abs() / 12.0;
        *v = (*v * (1.0 - depth) + 35.0 * depth).round();
    }
    let frame = draw(&numbered(&sag), 100, Surface::Plain, &[]);
    let low = frame.meta.marks.iter().find(|m| m.label.starts_with("low "));
    assert!(low.is_none(), "{}", frame.to_plain());
}
