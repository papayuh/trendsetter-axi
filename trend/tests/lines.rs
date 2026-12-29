//! The line of dots that lines which swing become in colour, read back.

mod blocks;
mod readback;

use blocks::plain_cli;
use readback::{grid, noisy, parse_label, range, table, y_labels, Rng};
use trend::canvas::Role;
use trend::chart::line::{render, LineSpec};
use trend::chart::{Options, Style};
use trend::data::load::parse_str;
use trend::data::Value;
use trend::frame::{Frame, Surface};
use trend::scale::YScale;
use trend::theme::Tone;

fn draw(csv: &str, options: &Options) -> Frame {
    let spec = LineSpec {
        x: 0,
        ys: (1..table(csv).columns.len()).collect(),
        by: None,
        auto_ys: false,
    };
    render(&table(csv), &spec, options).unwrap()
}

fn colour(width: usize) -> Options {
    Options {
        width,
        surface: Surface::Colour,
        ..Options::default()
    }
}

/// One series that swings: a yearly wave under daily noise.
fn swinging(n: usize) -> Vec<f64> {
    let mut seed = 3u64;
    (0..n)
        .map(|i| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let noise = (seed >> 40) as f64 / f64::from(1u32 << 24) * 40.0 - 20.0;
            120.0 - 10.0 * (i as f64 * std::f64::consts::TAU / n as f64).cos() + noise
        })
        .collect()
}

fn csv_of(values: &[Option<f64>]) -> String {
    let mut csv = String::from("x,v\n");
    for (x, v) in values.iter().enumerate() {
        let v = v.map_or(String::new(), |v| v.to_string());
        csv.push_str(&format!("{x},{v}\n"));
    }
    csv
}

/// The notes on the series of `csv` drawn twice over. A lone series marks its
/// rows without a value under the plot and counts no gaps; two count them.
fn gap_notes(csv: &str, options: &Options) -> String {
    let twice: String = csv
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let (x, v) = line.split_once(',').unwrap();
            let w = if i == 0 { "w" } else { v };
            format!("{x},{v},{w}\n")
        })
        .collect();
    draw(&twice, options).meta.notes.join(" · ")
}

/// The lit dot rows of each dot column of the plot, those of the lines: faint
/// values are left out.
fn dots(frame: &Frame) -> Vec<Vec<usize>> {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let plot = &frame.meta.plots[0];
    let mut lit = vec![Vec::new(); 2 * plot.w];
    for row in 0..=plot.h {
        for c in 0..plot.w {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            let code = u32::from(cell.ch);
            let faint = matches!(cell.role, Role::Paint { fg: Tone::Faint(_), .. });
            if faint || !(0x2801..0x2900).contains(&code) {
                continue;
            }
            for (side, bits) in BITS.iter().enumerate() {
                for (dy, bit) in bits.iter().enumerate() {
                    if (code - 0x2800) & bit != 0 {
                        lit[2 * c + side].push(row * 4 + dy);
                    }
                }
            }
        }
    }
    lit
}

/// No dot column between the first and the last lit one is empty, and each
/// touches the next.
fn unbroken(lit: &[Vec<usize>]) -> bool {
    let first = lit.iter().position(|c| !c.is_empty()).unwrap();
    let last = lit.iter().rposition(|c| !c.is_empty()).unwrap();
    lit[first..=last].windows(2).all(|w| {
        w[0].iter().any(|a| w[1].iter().any(|b| a.abs_diff(*b) <= 1))
    })
}

/// Where Apple Terminal draws the four dot rows of a braille cell and the rule
/// of a tick's row, in pixels from the top of a cell 28 high: measured in a
/// capture of the terminal, and written out here apart from the source.
const DOT_PX: [f64; 4] = [9.9, 14.65, 19.4, 24.2];
const RULE_PX: f64 = 16.6;

/// Where a dot row is seen, in rows from the top of the panel.
fn seen(dot: usize) -> f64 {
    (dot / 4) as f64 + DOT_PX[dot % 4] / 28.0
}

/// Where a value belongs, in rows from the top of the panel: a tick's value is
/// on the rule drawn in its row.
fn belongs(y: &YScale, v: f64) -> f64 {
    y.pos(v) / 8.0 - 1.0 + RULE_PX / 28.0
}

/// The dot row seen nearest to where a value belongs.
fn nearest(y: &YScale, v: f64) -> usize {
    let off = |dot: &usize| (seen(*dot) - belongs(y, v)).abs();
    (0..y.rows() * 4).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap()
}

/// The value a dot row shows, read off the gridlines as a person does: from
/// the rules of the highest and the lowest tick label, each in its own row.
fn read_off(frame: &Frame, dot: usize) -> f64 {
    let plot = &frame.meta.plots[0];
    let labels = y_labels(&grid(&frame.to_plain()), plot);
    let (top, bottom) = (labels[0], labels[labels.len() - 1]);
    let rule = |row: usize| row as f64 + RULE_PX / 28.0;
    let share = (seen(dot) - rule(top.0)) / (rule(bottom.0) - rule(top.0));
    top.1 + (bottom.1 - top.1) * share
}

#[test]
fn a_swinging_line_is_one_line_of_dots_through_the_means_where_dense() {
    // The second swings as much with no noise: its ends are kept.
    let wave: Vec<f64> = (0..365)
        .map(|i| 120.0 + 25.0 * (i as f64 * std::f64::consts::TAU / 61.0 + 0.4).sin())
        .collect();
    let alone = |v: &[f64]| noisy(v, range(v));
    assert!(alone(&swinging(365)) && !alone(&wave));
    for (values, width) in [swinging(365), wave].iter().flat_map(|v| [50, 66, 110].map(|w| (v, w))) {
        let csv = csv_of(&values.iter().copied().map(Some).collect::<Vec<_>>());
        let frame = draw(&csv, &colour(width));
        let plain = frame.to_plain();
        let lit = dots(&frame);
        assert!(unbroken(&lit), "{plain}");
        let plot = &frame.meta.plots[0];
        let (x, y) = (&plot.x_scale, &plot.y_scale);
        // A value is on the dot row seen nearest to it.
        let row_of = |v: f64| nearest(y, v);
        let mut held = vec![Vec::new(); plot.w];
        for (i, v) in values.iter().enumerate() {
            held[x.dot(i as f64) / 2].push(*v);
        }
        // Noisy, or more than three values to a cell: each cell between the
        // ends is drawn at its mean, and in a noisy series the end cells too.
        let ends = usize::from(!alone(values));
        let means = alone(values);
        for c in (ends..plot.w - ends).filter(|_| means) {
            let mean = held[c].iter().sum::<f64>() / held[c].len() as f64;
            let rows: Vec<usize> = lit[2 * c].iter().chain(&lit[2 * c + 1]).copied().collect();
            let (top, bottom) = (rows.iter().min().unwrap(), rows.iter().max().unwrap());
            let want = row_of(mean);
            assert!(top.saturating_sub(1) <= want && want <= bottom + 1, "cell {c}\n{plain}");
        }
        // Without the noise, every value is on the line.
        for (i, &v) in values.iter().enumerate().filter(|_| !means) {
            assert!(lit[x.dot(i as f64)].contains(&row_of(v)), "{i}: {v}\n{plain}");
        }
        let notes = frame.meta.notes.join(" · ");
        let said = "365 points · the line averages the points that fall in one column · \
                    faint dots are the single values";
        if alone(values) {
            assert_eq!(notes, said, "{plain}");
        } else if means {
            let said = said.split(" · faint").next().unwrap();
            assert!(notes.starts_with(said), "{notes}");
        } else {
            assert!(notes.starts_with("365 points, every one on the line"), "{notes}");
        }
    }
}

#[test]
fn blanks_are_joined_and_only_a_hole_breaks_the_line() {
    // A value every fourth row, falling and rising again.
    let sparse = |hole: std::ops::Range<usize>| {
        let values: Vec<Option<f64>> = (0..121)
            .map(|i| (i % 4 == 0 && !hole.contains(&i)).then(|| 100.0 + (i as f64 - 60.0).abs()))
            .collect();
        csv_of(&values)
    };
    let csv = sparse(0..0);
    let frame = draw(&csv, &colour(100));
    assert!(unbroken(&dots(&frame)), "{}", frame.to_plain());
    // 121 rows, a value on every fourth: 90 rows without one.
    assert_eq!(frame.meta.notes[0], "× under the plot: rows with no value (90)");
    // 30 runs of three rows without one, none of them a hole.
    let notes = gap_notes(&csv, &colour(100));
    assert!(notes.contains("30 gaps, in both series, drawn straight across"), "{notes}");
    assert!(!notes.contains("left open"), "{notes}");
    // Seven rows without a value are under three times the usual four. Rows 17
    // to 23 are one run of them.
    let notes = gap_notes(&sparse(20..23), &colour(100));
    assert!(notes.contains("29 gaps, in both series, drawn straight across"), "{notes}");
    assert!(!notes.contains("left open"), "{notes}");
    let csv = sparse(20..45);
    let frame = draw(&csv, &colour(100));
    assert!(!unbroken(&dots(&frame)), "{}", frame.to_plain());
    // 24 values have 23 runs of rows between them; rows 17 to 47 are one hole.
    let notes = gap_notes(&csv, &colour(100));
    let said = "22 gaps, in both series, drawn straight across · 1 gap, in both series, left open";
    assert!(notes.contains(said), "{notes}");
}

/// A wave far above zero with the values `missing` picks left out.
fn holed(n: usize, missing: impl Fn(usize) -> bool) -> String {
    let value = |i: usize| (!missing(i)).then(|| 1000.0 + 20.0 * (i as f64 / n as f64 * 5.0).sin());
    csv_of(&(0..n).map(value).collect::<Vec<_>>())
}

#[test]
fn a_gap_that_can_be_seen_is_left_open() {
    let missing = [13, 29, 30, 46];
    for width in [72, 90, 130] {
        let frame = draw(&holed(60, |i| missing.contains(&i)), &colour(width));
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        let lit = dots(&frame);
        for (before, after) in [(12, 14), (28, 31), (45, 47)] {
            let dot = |i: usize| plot.x_scale.dot(i as f64);
            let inside = dot(before) + 1..dot(after);
            assert!(inside.len() >= 2, "{inside:?}\n{plain}");
            assert!(inside.clone().all(|c| lit[c].is_empty()), "{inside:?}\n{plain}");
            assert!(!lit[dot(before)].is_empty() && !lit[dot(after)].is_empty(), "{plain}");
        }
        let notes = &frame.meta.notes;
        assert!(notes.iter().any(|n| n == "3 gaps"), "{notes:?}\n{plain}");
    }
}

#[test]
fn a_gap_too_narrow_to_see_is_joined_and_counted() {
    for width in [72, 90, 130] {
        let csv = holed(1000, |i| i == 500);
        let frame = draw(&csv, &colour(width));
        assert_eq!(frame.meta.notes[0], "× under the plot: rows with no value (1)");
        let notes = gap_notes(&csv, &colour(width));
        assert!(notes.contains("1 gap, in both series, drawn straight across"), "{notes}");
        assert!(!notes.contains("left open"), "{notes}");
        assert!(unbroken(&dots(&frame)), "{}", frame.to_plain());
    }
}

#[test]
fn gaps_before_a_third_of_the_values_are_joined_and_counted() {
    for width in [100, 130] {
        // Every third value: 20 gaps, each wide enough to see.
        let csv = holed(60, |i| i % 3 == 1);
        let frame = draw(&csv, &colour(width));
        let x = &frame.meta.plots[0].x_scale;
        assert!(x.dot(2.0) > x.dot(0.0) + 2);
        let notes = gap_notes(&csv, &colour(width));
        assert!(notes.contains("20 gaps, in both series, drawn straight across"), "{notes}");
        assert!(!notes.contains("left open"), "{notes}");
        assert!(unbroken(&dots(&frame)), "{}", frame.to_plain());
    }
}

#[test]
fn a_style_asked_for_and_plain_text_keep_their_strokes() {
    let values: Vec<Option<f64>> = swinging(200).into_iter().map(Some).collect();
    let csv = csv_of(&values);
    let braille = |f: &Frame| f.to_plain().chars().any(|c| ('⠁'..='⣿').contains(&c));
    assert!(braille(&draw(&csv, &colour(80))));
    let stroke = Options {
        style: Style::Stroke,
        ..colour(80)
    };
    assert!(!braille(&draw(&csv, &stroke)));
    let plain = Options {
        width: 80,
        ..Options::default()
    };
    assert!(!braille(&draw(&csv, &plain)));
}

/// The gallery's calm charts are lines of dots unasked: every value is on the
/// dot seen nearest to it, and no box-drawing stroke is left.
#[test]
fn calm_gallery_charts_are_lines_of_dots() {
    let gallery = concat!(env!("CARGO_MANIFEST_DIR"), "/gallery");
    for (file, x, ys, by) in [
        ("cloud.csv", "month", "usd", Some("service")),
        ("gdp.csv", "year", "United States,China,Germany,India", None),
        ("revenue.tsv", "month", "revenue,cost", None),
    ] {
        let path = format!("{gallery}/data/{file}");
        let data = parse_str(&std::fs::read_to_string(&path).unwrap(), file).unwrap();
        let column = |name: &str| data.columns.iter().position(|c| c.name == name).unwrap();
        let spec = LineSpec {
            x: column(x),
            ys: ys.split(',').map(column).collect(),
            by: by.map(column),
            auto_ys: false,
        };
        let frame = render(&data, &spec, &colour(120)).unwrap();
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        assert!(plain.chars().any(|c| ('⠁'..='⣿').contains(&c)), "{file}\n{plain}");
        assert!(!plain.chars().any(|c| "⎺⎻⎼⎽╱╲╭╮╰╯".contains(c)), "{file}\n{plain}");

        let number = |v: &Value| match v {
            Value::Num(v) => Some(*v),
            Value::Time { ms, .. } => Some(*ms as f64),
            _ => None,
        };
        let lit = dots(&frame);
        let y = &plot.y_scale;
        let mut read = 0;
        for series in &plot.series {
            let name = if by.is_some() { ys } else { series.name.as_str() };
            for row in 0..data.row_count {
                if by.is_some_and(|by| data.columns[column(by)].label(row).unwrap() != series.name) {
                    continue;
                }
                let at = number(&data.columns[column(x)].values[row]).unwrap();
                let v = number(&data.columns[column(name)].values[row]).unwrap();
                // One value to a dot column: the chart has room for them all.
                let dot = plot.x_scale.dot(at);
                // The dot seen nearest to the value is lit: a cell two lines
                // cross holds the dots of both.
                let found = lit[dot].contains(&nearest(y, v));
                assert!(found, "{file}: {} {v} in dot column {dot}\n{plain}", series.name);
                read += 1;
            }
        }
        assert!(read >= 30, "{file}: {read}");
    }
}

/// The distance the note of a line of dots promises, in the units of the data.
fn promised(frame: &Frame) -> f64 {
    let stats = frame.meta.stats.join(" · ");
    let said = stats.split_once("each value within ").unwrap_or_else(|| panic!("{stats}")).1;
    let said = said.strip_prefix("half a row (").unwrap_or(said);
    parse_label(said.split([' ', ')']).next().unwrap()).unwrap_or_else(|| panic!("{stats}"))
}

/// The note "drawn within N of each value" holds for a reader who measures the
/// dots against the gridlines of the chart, as they are seen in the terminal:
/// days of three series, as few points as dot columns or fewer.
#[test]
fn the_note_of_a_line_of_dots_holds_when_read_off_the_gridlines() {
    let mut rng = Rng::new(11);
    let mut farthest = 0.0f64;
    for round in 0..120 {
        let (days, series) = (rng.between(8, 40), rng.between(2, 3));
        let top = [40.0, 900.0, 6e7, 0.8][round % 4];
        let mut levels: Vec<f64> = (0..series).map(|_| top * (0.1 + 0.8 * rng.unit())).collect();
        let mut csv = String::from("day,a,b,c\n");
        let mut values = vec![Vec::new(); series];
        for day in 0..days {
            let mut row = format!("{day}");
            for (s, level) in levels.iter_mut().enumerate() {
                *level = (*level + top * 0.3 * (rng.unit() - 0.5)).clamp(0.0, top);
                let v: f64 = format!("{:.4e}", *level).parse().unwrap();
                values[s].push(v);
                row.push_str(&format!(",{v}"));
            }
            csv.push_str(&row);
            csv.push_str(if series == 2 { ",\n" } else { "\n" });
        }
        let csv = if series == 2 { csv.replace("day,a,b,c", "day,a,b,c_") } else { csv };
        for width in [60, 80, 120] {
            let table = table(&csv);
            let spec = LineSpec { x: 0, ys: (1..=series).collect(), by: None, auto_ys: false };
            let options = Options { stats: true, ..colour(width) };
            let frame = render(&table, &spec, &options).unwrap();
            let plain = frame.to_plain();
            if !frame.meta.stats.iter().any(|n| n.contains("each value within ")) {
                continue;
            }
            let said = promised(&frame);
            let plot = &frame.meta.plots[0];
            let lit = dots(&frame);
            let mut most = 0.0f64;
            for one in &values {
                for (day, &v) in one.iter().enumerate() {
                    let column = &lit[plot.x_scale.dot(day as f64)];
                    // The dot of the column a reader takes for this value: the
                    // one nearest to it.
                    let off = column
                        .iter()
                        .map(|&dot| (read_off(&frame, dot) - v).abs())
                        .fold(f64::INFINITY, f64::min);
                    assert!(off.is_finite(), "no dot for {v} on day {day}\n{plain}");
                    most = most.max(off);
                }
            }
            // Tick labels are round numbers, so reading off them is exact but
            // for the float.
            assert!(most <= said * (1.0 + 1e-6), "{said} said, {most} read\n{plain}");
            // A dot is never farther than half the widest band without dots.
            let row = (plot.y_scale.hi - plot.y_scale.lo) / plot.y_scale.body_rows as f64;
            assert!(most <= row * (28.0 - DOT_PX[3] + DOT_PX[0]) / 2.0 / 28.0 + row * 1e-6, "{plain}");
            farthest = farthest.max(most / row);
        }
    }
    // The band without dots is met: the note is not a promise of half a dot.
    assert!(farthest > 0.2, "{farthest}");
}

/// Two lines on the very same dots are both seen: their cells take turns by
/// column. Where one has more dots in a cell, the cell is that one's.
#[test]
fn lines_that_run_on_the_same_dots_take_turns() {
    let mut csv = String::from("year,a,b\n");
    for i in 0..30 {
        let v = 40.0 + f64::from(i) * 0.5;
        // The second leaves the first for the last third.
        let w = if i < 20 { v } else { v - 25.0 };
        csv.push_str(&format!("{},{v},{w}\n", 2000 + i));
    }
    let frame = draw(&csv, &colour(100));
    let plot = &frame.meta.plots[0];
    let end = plot.x_scale.dot(2019.0) / 2;
    let mut owners = [0usize; 2];
    for c in 0..end {
        let lit: Vec<usize> = (0..=plot.h)
            .filter_map(|row| frame.canvas.get(plot.x + c, plot.y - 1 + row).series)
            .collect();
        for series in lit {
            assert_eq!(series, c % 2, "column {c}\n{}", frame.to_plain());
            owners[series] += 1;
        }
    }
    assert!(owners[0] >= end / 3 && owners[1] >= end / 3, "{owners:?}");
    // Apart, each has its own cells.
    let last = plot.w - 1;
    let alone: Vec<usize> = (0..=plot.h)
        .filter_map(|row| frame.canvas.get(plot.x + last, plot.y - 1 + row).series)
        .collect();
    assert!(alone.contains(&0) && alone.contains(&1), "{}", frame.to_plain());
}

/// A grouped line chart of `groups` waves, through the command line.
fn grouped_lines(groups: usize, flags: &[&str]) -> String {
    let mut csv = String::from("x,g,v\n");
    for x in 0..30 {
        for g in 0..groups {
            let v = 50 + 4 * g as i64 + (((x + 2 * g) as f64 / 4.0).sin() * 20.0) as i64;
            csv.push_str(&format!("{x},group{g},{v}\n"));
        }
    }
    let mut args = vec!["line", "-x", "x", "-y", "v", "--by", "g", "--overlay"];
    args.extend_from_slice(flags);
    plain_cli(&args, &csv)
}

#[test]
fn grouped_lines_carry_a_mark_each_where_strokes_look_alike() {
    for (groups, flags) in [(3, &["--fine"][..]), (3, &["--ascii"]), (3, &["--fine", "--ascii"]), (7, &[])] {
        for width in ["48", "80"] {
            let out = grouped_lines(groups, &[flags, &["-w", width]].concat());
            for (g, mark) in "ox#@%&=".chars().take(groups).enumerate() {
                // At the end label, and on the line.
                assert!(out.contains(&format!("{mark} group{g}")), "{out}");
                let ascii_alone = if mark == 'x' { 2 } else { 1 };
                assert!(out.matches(mark).count() > ascii_alone, "{mark}: {out}");
            }
        }
    }
}

#[test]
fn grouped_lines_keep_their_strokes_where_those_differ() {
    let out = grouped_lines(3, &["-w", "80"]);
    for sample in ["─ group0", "━ group1", "═ group2"] {
        assert!(out.contains(sample), "{out}");
    }
    assert!(!out.contains('#') && !out.contains('@'), "{out}");
}

#[test]
fn thirteen_lines_have_thirteen_marks() {
    for flags in [&["--ascii"][..], &["--fine"], &[]] {
        let out = grouped_lines(13, &[&["--top", "13", "-w", "80"], flags].concat());
        let marks: std::collections::HashSet<char> = (0..13)
            .map(|g| out.split(&format!(" group{g} ")).next().unwrap().chars().last().unwrap())
            .collect();
        assert_eq!(marks.len(), 13, "{out}");
    }
}
