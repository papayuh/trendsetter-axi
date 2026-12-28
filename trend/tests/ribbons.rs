//! Ribbons and strokes read back cell by cell. Where the marks belong is
//! worked out here from the data alone, with this file's own column clipping.

mod readback;

use readback::{draw, grid, noisy, range, Rng, STROKES};
use trend::canvas::{Cell, Role};
use trend::chart::{Options, Style};
use trend::cli::{run, Input, Output};
use trend::frame::{Frame, PlotMeta, Surface};
use trend::theme::{Theme, Tone};
use trend::width::str_width;

type Points = Vec<(f64, Option<f64>)>;

struct Case {
    context: String,
    csv: String,
    options: Options,
    series: Vec<Points>,
}

fn case(seed: u64, count: usize, surface: Surface) -> Case {
    let mut rng = Rng::new(seed);
    let width = rng.between(40, 200);
    let n = match rng.below(5) {
        0 => 1,
        1 => rng.between(2, 6),
        2 => rng.between(2, 60),
        3 => rng.between(60, 220),
        _ => rng.between(200, 700),
    };
    let log = rng.chance(0.15);
    let style = if log { rng.below(3) } else { rng.below(6) };
    let magnitude = match rng.below(4) {
        0 => 1e-9,
        1 => 1e12,
        2 => 1e200,
        _ => 10.0,
    };
    let nulls = if rng.chance(0.5) { 0.0 } else { rng.unit() * 0.5 };
    let mut walk = vec![magnitude * 5.0; count];
    let mut x = 0.0;
    let mut series = vec![Points::new(); count];
    let mut csv = String::from("x");
    for s in 0..count {
        csv.push_str(&format!(",s{s}"));
    }
    csv.push('\n');
    for row in 0..n {
        x += 0.1 + rng.unit() * if rng.chance(0.05) { 40.0 } else { 2.0 };
        csv.push_str(&x.to_string());
        for (s, points) in series.iter_mut().enumerate() {
            let v = match style {
                0 => magnitude,
                1 => magnitude * (0.001 + rng.unit() * 9.0),
                2 => {
                    walk[s] *= 0.85 + rng.unit() * 0.3;
                    walk[s]
                }
                3 => magnitude * (rng.unit() - 0.5),
                4 => -magnitude * (1.0 + rng.unit()),
                _ => magnitude * (1000.0 + rng.unit()),
            };
            // Each series needs a value somewhere.
            let v = (row == 0 || !rng.chance(nulls)).then_some(v);
            points.push((x, v));
            csv.push(',');
            if let Some(v) = v {
                csv.push_str(&v.to_string());
            }
        }
        csv.push('\n');
    }
    let height = rng.chance(0.4).then(|| rng.between(8, 60));
    let options = Options {
        // These read the lines back: a random race must not turn into gaps.
        no_gap: true,
        width,
        height,
        log,
        surface,
        // Several series as blocks; strokes are read back further down.
        style: match surface {
            Surface::Colour => Style::Block,
            Surface::Plain => Style::Auto,
        },
        // The mark of a peak is not part of the ribbon.
        annotations: vec!["none".into()],
        ..Options::default()
    };
    Case {
        context: format!(
            "seed={seed} series={count} width={width} height={height:?} log={log} rows={n}"
        ),
        csv,
        options,
        series,
    }
}

/// What the polyline does in the column `[c, c + 1]`, in eighths of a row.
#[derive(Debug, Clone, Copy)]
struct Column {
    top: f64,
    bottom: f64,
    joins_right: bool,
}

fn columns(plot: &PlotMeta, points: &Points) -> Vec<Option<Column>> {
    let place = |i: usize| {
        let (x, y) = *points.get(i)?;
        Some((plot.x_scale.pos(x) / 2.0, plot.y_scale.pos(y?)))
    };
    (0..plot.w)
        .map(|c| {
            let (from, to) = (c as f64, c as f64 + 1.0);
            let mut inside = Vec::new();
            let mut joins_right = false;
            for i in 0..points.len() {
                let Some((u0, p0)) = place(i) else {
                    continue;
                };
                let Some((u1, p1)) = place(i + 1) else {
                    let alone = i == 0 || place(i - 1).is_none();
                    if alone && (u0.floor() as usize).min(plot.w - 1) == c {
                        inside.push(p0);
                    }
                    continue;
                };
                let (a, b) = (u0.max(from), u1.min(to));
                if a > b {
                    continue;
                }
                for u in [a, b] {
                    inside.push(if u <= u0 {
                        p0
                    } else if u >= u1 {
                        p1
                    } else {
                        p0 + (p1 - p0) * ((u - u0) / (u1 - u0))
                    });
                }
                joins_right |= c + 1 < plot.w && u0 <= to && to <= u1;
            }
            (!inside.is_empty()).then(|| Column {
                top: inside.iter().copied().fold(f64::INFINITY, f64::min),
                bottom: inside.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                joins_right,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Owner {
    Panel,
    Ribbon(usize),
}

fn owner(tone: Tone) -> Owner {
    match tone {
        Tone::Panel => Owner::Panel,
        Tone::Series(i) => Owner::Ribbon(i),
        Tone::Area => Owner::Ribbon(0),
        other => panic!("{other:?} is not a panel tone"),
    }
}

/// The plot's rows: the floor is the lowest tick.
fn panel_slices(plot: &PlotMeta) -> usize {
    (plot.h + 1) * 8
}

/// The owner of each eighth of one plot column, read from the cells.
fn decode(frame: &Frame, plot: &PlotMeta, column: usize) -> Vec<Owner> {
    let mut slices = Vec::new();
    for row in 0..plot.h + 1 {
        let cell = frame.canvas.get(plot.x + column, plot.y - 1 + row);
        let Role::Paint { fg, bg } = cell.role else {
            panic!("unpainted cell {cell:?} in the panel");
        };
        if matches!(fg, Tone::Rule | Tone::ZeroRule) {
            assert_eq!((cell.ch, bg), ('▁', Tone::Panel));
            assert!(plot.y_scale.ticks.iter().any(|t| t.row == row));
            slices.extend([Owner::Panel; 8]);
            continue;
        }
        // A cell owned whole: ink on paint of the same tone.
        if cell.ch == '█' {
            // At the top of an area a full block may stand on panel: Apple
            // Terminal draws it 5 of 28 pixels short of the cell.
            assert!(fg == bg || (fg, bg) == (Tone::Area, Tone::Panel), "{cell:?}");
            assert!(matches!(fg, Tone::Series(_) | Tone::Area), "{cell:?}");
            slices.extend([owner(fg); 8]);
            continue;
        }
        if cell.ch == ' ' {
            assert!(bg == Tone::Panel, "{cell:?}");
        }
        let lower = " ▁▂▃▄▅▆▇"
            .chars()
            .position(|c| c == cell.ch)
            .unwrap_or_else(|| panic!("bad glyph {:?}", cell.ch));
        if lower > 0 {
            assert_ne!(fg, Tone::Panel, "{cell:?}");
        }
        slices.extend(std::iter::repeat_n(owner(bg), 8 - lower));
        if lower > 0 {
            slices.extend(std::iter::repeat_n(owner(fg), lower));
        }
    }
    slices
}

/// A position in whole eighths, a tie going up.
fn round(p: f64) -> usize {
    (p - 0.5).ceil().max(0.0) as usize
}

/// The most an area's top edge is from its value, in eighths of a row, where
/// blocks fill the cell. In Apple Terminal it is nearer: see
/// `an_area_ends_at_its_value_in_apple_terminal`.
const AREA_OFF: f64 = 4.5 / 3.5;

/// The slices a ribbon owns, from the largest value, at least one above the
/// floor. A block runs down to the floor of the row holding the smallest, a row
/// further when that is under half a row and the floor allows. A lone series'
/// area runs down to the floor of the plot.
fn span(part: &Column, floor: usize, block: bool) -> std::ops::Range<usize> {
    let top = round(part.top).min(floor - 1);
    if !block {
        return top..floor;
    }
    let lowest = (part.bottom - 1e-9).max((top + 1) as f64);
    let mut end = ((lowest / 8.0).ceil() as usize * 8).min(floor);
    if end - top < 4 && end + 8 <= floor {
        end += 8;
    }
    top..end
}

/// The top edge is the largest value, to half a slice, or up to a slice high
/// within one of the floor. The mark ends on a row edge: a block at or under
/// the smallest value, an area on the floor.
fn check_ends(part: &Column, own: &std::ops::Range<usize>, floor: usize, block: bool, context: &str) {
    let high = part.top - own.start as f64;
    let most = if floor as f64 - part.top <= 1.0 { 1.0 } else { 0.5 };
    let (least, most) = if block { (0.5, most) } else { (AREA_OFF, AREA_OFF) };
    assert!((-least - 1e-6..=most + 1e-6).contains(&high), "{own:?} {part:?}\n{context}");
    assert!(own.end.is_multiple_of(8) && own.end <= floor, "{own:?}\n{context}");
    if block {
        assert!(own.len() >= 4 || own.end == floor, "{own:?}\n{context}");
        let under = own.end as f64 - part.bottom;
        assert!((-1e-6..16.0).contains(&under), "{own:?} {part:?}\n{context}");
    } else {
        assert_eq!(own.end, floor, "{context}");
    }
}

fn runs(cell: &[Owner]) -> usize {
    1 + cell.windows(2).filter(|w| w[0] != w[1]).count()
}

/// The position of the mean of each column of an area, worked out from the
/// data; a column with no point, between two points, takes the line between
/// them at its centre.
fn means(plot: &PlotMeta, points: &Points) -> Vec<Option<f64>> {
    let column = |x: f64| ((plot.x_scale.pos(x) / 2.0) as usize).min(plot.w - 1);
    let mut held = vec![Vec::new(); plot.w];
    for (x, y) in points.iter().filter_map(|p| Some((p.0, p.1?))) {
        held[column(x)].push(y);
    }
    let mut out: Vec<Option<f64>> = held
        .iter()
        .map(|h| {
            let mean = h.iter().map(|v| v / h.len() as f64).sum();
            (!h.is_empty()).then(|| plot.y_scale.pos(mean))
        })
        .collect();
    for pair in points.windows(2) {
        let (Some(a), Some(b)) = (pair[0].1, pair[1].1) else {
            continue;
        };
        let (u0, u1) = (plot.x_scale.pos(pair[0].0) / 2.0, plot.x_scale.pos(pair[1].0) / 2.0);
        let (p0, p1) = (plot.y_scale.pos(a), plot.y_scale.pos(b));
        for c in column(pair[0].0)..=column(pair[1].0) {
            let centre = c as f64 + 0.5;
            if held[c].is_empty() && u0 <= centre && centre <= u1 && u1 > u0 {
                out[c] = Some(p0 + (p1 - p0) * ((centre - u0) / (u1 - u0)));
            }
        }
    }
    out
}

/// What a ribbon's top edge stands for in each column: in a block the largest
/// value there, in a lone series' area the mean.
fn tops(frame: &Frame, plot: &PlotMeta, points: &Points, block: bool) -> Vec<Option<Column>> {
    if block {
        return columns(plot, points);
    }
    // A lone series.
    let _ = frame;
    means(plot, points)
        .into_iter()
        .map(|pick| {
            pick.map(|p| Column {
                top: p,
                bottom: p,
                joins_right: false,
            })
        })
        .collect()
}

/// Every column of one plot against the data. Returns the empty columns.
fn check_ribbons(frame: &Frame, plot: &PlotMeta, series: &[Points], context: &str) -> usize {
    let height = panel_slices(plot);
    let several = series.len() > 1;
    let parts: Vec<_> = series.iter().map(|s| tops(frame, plot, s, several)).collect();
    // Nothing below the lowest tick's row: the axis comes next.
    assert_eq!(plot.axis_row, plot.y + plot.h, "{context}");
    // Neighbouring columns the line runs between touch.
    for part in &parts {
        for pair in part.windows(2) {
            let (Some(a), Some(b)) = (pair[0], pair[1]) else {
                continue;
            };
            if several && a.joins_right {
                let (a, b) = (span(&a, height, several), span(&b, height, several));
                assert!(a.start <= b.end && b.start <= a.end, "{a:?} {b:?}\n{context}");
            }
        }
    }
    let mut empty = 0;
    for c in 0..plot.w {
        let got = decode(frame, plot, c);
        let mut want = vec![Owner::Panel; height];
        for (i, part) in parts.iter().enumerate().rev() {
            let Some(part) = part[c] else {
                continue;
            };
            // An area's top is held by its distance from the value.
            let first = got.iter().position(|&o| o == Owner::Ribbon(0));
            let own = if several {
                span(&part, height, several)
            } else {
                first.expect(context)..height
            };
            check_ends(&part, &own, height, several, context);
            want[own.clone()].fill(Owner::Ribbon(i));
        }
        for (row, (got, want)) in got.chunks(8).zip(want.chunks(8)).enumerate() {
            if runs(want) <= 2 {
                assert_eq!(got, want, "column {c} row {row}\n{context}");
            } else {
                assert!(series.len() > 1, "one series is always exact\n{context}");
                for (g, w) in got.iter().zip(want) {
                    let first = Owner::Ribbon(0);
                    assert_eq!(*g == first, *w == first, "column {c} row {row}\n{context}");
                }
            }
        }
        if parts.iter().all(|p| p[c].is_none()) {
            assert!(got.iter().all(|&o| o == Owner::Panel), "{context}");
            empty += 1;
        }
    }
    empty
}

#[test]
fn ribbons_read_back() {
    let (mut empty, mut thin, mut unlabelled) = (0, 0, 0);
    for seed in 0..900 {
        let count = if seed % 2 == 0 { 1 } else { 2 + (seed as usize / 2) % 3 };
        let mut c = case(seed, count, Surface::Colour);
        c.options.theme = [Theme::Ember, Theme::Ink, Theme::Paper][(seed / 6) as usize % 3];
        let frame = draw(&c.csv, &c.options);
        let plot = &frame.meta.plots[0];
        let context = format!("{}\n{}", c.context, frame.to_plain());
        empty += check_ribbons(&frame, plot, &c.series, &context);
        if count == 1 {
            let parts = tops(&frame, plot, &c.series[0], false);
            for (x, part) in parts.iter().enumerate() {
                let Some(part) = part else {
                    continue;
                };
                let drawn = decode(&frame, plot, x);
                let mine = |o: &Owner| *o == Owner::Ribbon(0);
                let from = drawn.iter().position(mine).unwrap();
                let to = 1 + drawn.iter().rposition(mine).unwrap();
                check_ends(part, &(from..to), panel_slices(plot), false, &context);
                // Nothing of the series above its top edge, nothing but it
                // below.
                assert!(drawn[from..].iter().all(mine), "{context}");
                thin += usize::from(from % 8 != 0);
            }
        }
        // A single series' label sits on the row of its last top edge.
        let last = c.series[0].iter().rev().find_map(|p| p.1);
        if count == 1 && noisy_series(&c.series[0], &c.series) {
            // The last value of a noisy series is one of many: no label.
            let right = plot.x + plot.w..frame.canvas.width;
            let labelled = (0..frame.canvas.height)
                .flat_map(|y| right.clone().map(move |x| (x, y)))
                .any(|(x, y)| matches!(frame.canvas.get(x, y).role, Role::AreaLabel | Role::Label));
            assert!(!labelled, "{context}");
            unlabelled += 1;
        } else if let (1, Some(last)) = (count, last) {
            let row = round(plot.y_scale.pos(last)).min(panel_slices(plot) - 1) / 8;
            let cell = frame.canvas.get(plot.x + plot.w + 2, plot.y - 1 + row);
            assert_eq!(cell.role, Role::AreaLabel, "{context}");
        }
        check_card(&frame, c.options.width, &context);
    }
    assert!(empty > 100, "only {empty} empty columns");
    assert!(thin > 1000, "only {thin} top edges inside a cell");
    assert!(unlabelled > 50, "only {unlabelled} noisy series");
}

#[test]
fn a_flat_lone_series_is_level() {
    for width in [40, 77, 80, 200] {
        for csv in ["x,v\n1,5\n2,5\n3,5\n", "x,v\n1,-3e200\n", "x,v\n1,0\n9,0\n"] {
            let options = Options {
                width,
                surface: Surface::Colour,
                style: Style::Area,
                ..Options::default()
            };
            let frame = draw(csv, &options);
            let plot = &frame.meta.plots[0];
            let thick: Vec<usize> = (0..plot.w)
                .map(|c| {
                    let column = decode(&frame, plot, c);
                    column.iter().filter(|&&o| o == Owner::Ribbon(0)).count()
                })
                .filter(|&n| n > 0)
                .collect();
            assert!(!thick.is_empty(), "{csv}");
            assert!(thick.iter().all(|&n| n > 0), "{thick:?}");
            assert!(thick.iter().all(|&n| n == thick[0]), "{thick:?}");
        }
    }
}

fn on_card(csv: &str, log: bool) -> Frame {
    let options = Options {
        log,
        surface: Surface::Colour,
        style: Style::Block,
        ..Options::default()
    };
    draw(csv, &options)
}

#[test]
fn a_lone_series_is_one_tone_down_to_the_floor() {
    for (csv, log) in [
        ("x,v\n1,0\n2,40\n3,100\n4,70\n", false),
        ("x,v\n1,-60\n2,40\n3,100\n4,-90\n", false),
        ("x,v\n1,-500\n2,-540\n3,-600\n", false),
        ("x,v\n1,1\n2,40\n3,1000\n", true),
    ] {
        let frame = on_card(csv, log);
        let plot = &frame.meta.plots[0];
        assert_eq!(plot.series[0].color, frame.theme.tone(Tone::Area));
        for c in 0..plot.w {
            let column = decode(&frame, plot, c);
            let top = column.iter().position(|&o| o == Owner::Ribbon(0)).unwrap();
            assert!(column[top..].iter().all(|&o| o == Owner::Ribbon(0)), "{csv}");
            for row in 0..=plot.h {
                let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
                let inked = matches!(cell.role, Role::Paint { fg: Tone::Series(_), .. });
                assert!(!inked, "only the area tone: {cell:?}");
            }
        }
    }
}

#[test]
fn a_value_on_a_tick_is_flush_with_its_rule() {
    // Both ends of the range are ticks: a level line at the top one, and one
    // value at the bottom.
    let frame = on_card("x,v\n1,100\n2,100\n3,100\n9,0\n", false);
    let plot = &frame.meta.plots[0];
    let tick = &plot.y_scale.ticks[0];
    assert_eq!(tick.value, 100.0);
    let column = decode(&frame, plot, 1);
    // The ribbon starts on the row edge the rule is drawn along.
    let top = column.iter().position(|&o| o == Owner::Ribbon(0));
    assert_eq!(top, Some((tick.row + 1) * 8));
    let rule = frame.canvas.get(plot.x + 1, plot.y - 1 + tick.row);
    assert_eq!(rule.ch, '▁');
}

#[test]
fn the_dense_note_says_what_each_surface_draws() {
    let csv = |n: usize| {
        let mut csv = String::from("x,v\n");
        for x in 0..n {
            csv.push_str(&format!("{x},{}\n", x % 7));
        }
        csv
    };
    let frame = draw(&csv(500), &Options { stats: true, ..Options::default() });
    let note = frame.meta.notes.join(" ");
    // Seven values to a column lie more than a row apart.
    let spread = "a single value lies up to 6 from what its column shows";
    let last = frame.meta.stats.last().unwrap();
    // A calm series is on its line, however far its values lie apart.
    assert!(last.starts_with("drawn: ") && !last.contains(spread), "{last}");
    assert!(!note.contains("lie up to"), "{note}");
    // Strokes, on either surface, say how a column's value is picked.
    for n in [100, 500] {
        for surface in [Surface::Plain, Surface::Colour] {
            let options = Options {
                surface,
                style: Style::Stroke,
                ..Options::default()
            };
            let note = draw(&csv(n), &options).meta.notes.join(" ");
            let said = [
                "columns: column means",
                "columns: column medians",
                "each column shows the mean of its values",
                "each column shows the median of its values",
                "every one on the line",
                "every one on its line",
            ];
            assert!(said.iter().any(|s| note.contains(s)) && !note.contains("lie up to"), "{n}: {note}");
        }
    }
}

#[test]
fn a_value_on_the_floor_is_an_eighth_above_it() {
    for csv in ["x,v\n1,0\n2,0\n3,100\n", "x,a,b\n1,0,0\n2,0,0\n3,100,50\n"] {
        let frame = on_card(csv, false);
        let plot = &frame.meta.plots[0];
        assert_eq!(plot.y_scale.ticks.last().unwrap().value, 0.0);
        let cell = frame.canvas.get(plot.x, plot.y - 1 + plot.h);
        assert_eq!(cell.ch, '▁', "{}", frame.to_plain());
        let tone = if csv.starts_with("x,v") {
            Tone::Area
        } else {
            Tone::Series(0)
        };
        let Role::Paint { fg, bg } = cell.role else {
            panic!("unpainted {cell:?}");
        };
        assert_eq!((fg, bg), (tone, Tone::Panel));
        assert_eq!(plot.axis_row, plot.y + plot.h);
    }
}

#[test]
fn facet_panels_are_ribbons_too() {
    let mut csv = String::from("x,panel,v\n");
    let mut series = vec![Points::new(); 5];
    let mut rng = Rng::new(11);
    for x in 0..40 {
        for (p, points) in series.iter_mut().enumerate() {
            let v = (x != 7).then(|| rng.unit() * 100.0);
            points.push((f64::from(x), v));
            let v = v.map_or(String::new(), |v| v.to_string());
            csv.push_str(&format!("{x},p{p},{v}\n"));
        }
    }
    for width in [40, 80, 200] {
        let args = ["line", "--facet", "panel", "-y", "v"];
        let spec = trend::chart::facet::FacetSpec {
            x: 0,
            y: 2,
            facet: 1,
            free: width == 80,
        };
        let options = Options {
            width,
            surface: Surface::Colour,
            style: Style::Area,
            ..Options::default()
        };
        let frame = trend::chart::facet::render(&readback::table(&csv), &spec, &options).unwrap();
        assert_eq!(frame.meta.plots.len(), 5, "{args:?}");
        for (plot, points) in frame.meta.plots.iter().zip(&series) {
            check_ribbons(&frame, plot, std::slice::from_ref(points), &frame.to_plain());
        }
        check_card(&frame, width, "facets");
    }
}

/// The background of every character of an ANSI line, and the line's width.
fn painted(line: &str) -> usize {
    assert!(line.ends_with("\x1b[0m"), "{line:?}");
    assert!(!line.contains("38;2;") && !line.contains("48;2;"), "{line:?}");
    let mut width = 0;
    for run in line.split("\x1b[0m").filter(|r| !r.is_empty()) {
        let (codes, text) = run
            .strip_prefix("\x1b[")
            .and_then(|r| r.split_once('m'))
            .unwrap_or_else(|| panic!("bare text in {line:?}"));
        assert!(codes.contains("48;5;"), "no background: {line:?}");
        width += str_width(text);
    }
    width
}

/// Every row is `width` painted columns, inside a blank margin.
fn check_card(frame: &Frame, width: usize, context: &str) {
    let ansi = frame.to_ansi();
    for line in ansi.lines() {
        assert_eq!(painted(line), width, "{context}");
    }
    let plain = frame.to_plain();
    let rows = grid(&plain);
    assert!(rows.first().is_some_and(Vec::is_empty), "{context}");
    assert!(rows.last().is_some_and(Vec::is_empty), "{context}");
    for y in 0..frame.canvas.height {
        for x in [0, frame.canvas.width - 1] {
            assert_eq!(frame.canvas.get(x, y).role, Role::Empty, "{context}");
        }
    }
    assert_eq!(frame.canvas.width, width, "{context}");
}

#[test]
fn every_kind_is_a_card() {
    let data = "when,who,a,b\n2026-01-01,ann,1,2\n2026-01-02,bob,-2,3\n2026-01-03,ann,3,9\n2026-01-04,bob,4,1\n";
    let kinds: [&[&str]; 9] = [
        &["line", "-y", "a,b"],
        &["line", "-y", "a", "--fine"],
        &["line", "-y", "a", "--facet", "who"],
        &["bar", "-x", "who", "-y", "b"],
        &["hist", "-y", "b"],
        &["scatter", "-x", "a", "-y", "b"],
        &["heat", "-x", "who", "-y", "when", "-z", "a"],
        &["spark"],
        &["spark", "-y", "a"],
    ];
    for theme in ["ember", "ink", "paper", "dark", "light"] {
        for width in ["40", "83"] {
            for kind in kinds {
                let mut args: Vec<String> = kind.iter().map(|s| s.to_string()).collect();
                args.extend(
                    ["--format", "ansi", "--theme", theme, "-w", width].map(String::from),
                );
                let mut reader = data.as_bytes();
                let (mut out, mut err) = (Vec::new(), Vec::new());
                let input = Input {
                    reader: &mut reader,
                    is_terminal: false,
                };
                let output = Output {
                    writer: &mut out,
                    is_terminal: false,
                };
                let code = run(&args, input, output, &mut err);
                assert_eq!(code, 0, "{args:?}: {}", String::from_utf8_lossy(&err));
                for line in String::from_utf8(out).unwrap().lines() {
                    assert_eq!(painted(line), width.parse().unwrap(), "{args:?}");
                }
            }
        }
    }
    assert_eq!(Theme::Ember.tone(Tone::Ground), 234);
}

/// `(ink, background)` of every block glyph in an ANSI line.
fn blocks_in(line: &str) -> Vec<(char, Option<u8>, Option<u8>)> {
    let mut found = Vec::new();
    for run in line.split("\x1b[0m") {
        let Some((codes, text)) = run.strip_prefix("\x1b[").and_then(|r| r.split_once('m')) else {
            continue;
        };
        let code = |prefix: &str| {
            let at = codes.find(prefix)? + prefix.len();
            codes[at..].split(';').next()?.parse().ok()
        };
        let glyphs = text.chars().filter(|c| ('\u{2580}'..='\u{259f}').contains(c));
        found.extend(glyphs.map(|c| (c, code("38;5;"), code("48;5;"))));
    }
    found
}

#[test]
fn no_block_glyph_is_inked_in_a_background_tone() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/gallery/data/");
    let kinds: [&[&str]; 12] = [
        &["line", "requests.csv"],
        &["line", "stock.csv", "-x", "date", "-y", "close"],
        &["line", "regions.csv", "-x", "month", "-y", "sales", "--by", "region"],
        &["line", "regions.csv", "-x", "month", "-y", "sales", "--facet", "region"],
        &["bar", "profit.csv", "-x", "division", "-y", "profit"],
        &["hist", "scores.csv", "-y", "score"],
        &["scatter", "cars.csv", "-x", "weight_kg", "-y", "mpg", "--by", "origin"],
        &["heat", "corr.csv", "-x", "a", "-y", "b", "-z", "r"],
        &["spark", "metrics.csv"],
        &["line", "gas.csv", "-x", "date", "-y", "price,price_today", "--fine"],
        &["line", "requests.csv", "--style", "block"],
        &["line", "regions.csv", "-x", "month", "-y", "sales", "--by", "region", "--style", "block"],
    ];
    let mut seen = 0;
    for (name, theme) in [
        ("ember", Theme::Ember),
        ("ink", Theme::Ink),
        ("paper", Theme::Paper),
    ] {
        let dark = [theme.tone(Tone::Panel), theme.tone(Tone::Ground)];
        for width in ["60", "80", "120"] {
            for kind in kinds {
                let mut args: Vec<String> = kind.iter().map(|s| s.to_string()).collect();
                args[1] = format!("{dir}{}", args[1]);
                args.extend(["--format", "ansi", "--theme", name, "-w", width].map(String::from));
                let (mut reader, mut out, mut err) = (std::io::empty(), Vec::new(), Vec::new());
                let input = Input {
                    reader: &mut reader,
                    is_terminal: false,
                };
                let output = Output {
                    writer: &mut out,
                    is_terminal: false,
                };
                let code = run(&args, input, output, &mut err);
                assert_eq!(code, 0, "{args:?}: {}", String::from_utf8_lossy(&err));
                for line in String::from_utf8(out).unwrap().lines() {
                    for (glyph, ink, ground) in blocks_in(line) {
                        let ink = ink.unwrap_or_else(|| panic!("default ink: {line:?}"));
                        assert!(!dark.contains(&ink), "{ink} {args:?}: {line:?}");
                        // Only a full block is ink on its own tone.
                        assert!(glyph == '█' || Some(ink) != ground, "{args:?}: {line:?}");
                        seen += 1;
                    }
                }
            }
        }
    }
    assert!(seen > 1000, "only {seen} block glyphs");
}

fn row_of(p: f64, plot: &PlotMeta) -> usize {
    // The nearest centre, a tick's position standing for its row's.
    (((p - 12.0) / 8.0 - 1e-9).ceil().max(0.0) as usize).min(plot.h)
}

/// Whether the sentence gives `v` and the x it was at.
fn says(frame: &Frame, x: f64, v: f64) -> bool {
    let plain = frame.to_plain();
    // The sentence: under the title and subtitle, down to the first blank line.
    let said: Vec<&str> = plain.lines().skip(2).take_while(|line| !line.is_empty()).collect();
    let said = said.join(" ").replace('−', "-");
    let v = trend::num::format_value(v);
    said.contains(&v) && said.contains(&x.to_string())
}

/// Whether `points` are noisy among all the series of their chart.
fn noisy_series(points: &Points, all: &[Points]) -> bool {
    // Several series are drawn by one rule: all noisy where one is.
    if all.len() > 1 {
        return all.iter().any(|one| own_noisy(one, all));
    }
    own_noisy(points, all)
}

fn own_noisy(points: &Points, all: &[Points]) -> bool {
    let values: Vec<f64> = points.iter().filter_map(|p| p.1).collect();
    let drawn: Vec<f64> = all.iter().flatten().filter_map(|p| p.1).collect();
    noisy(&values, range(&drawn))
}

/// The position each column of a stroke takes, worked out from the data: the
/// only point; else a value the chart names by itself (a mark, the series'
/// ends and extremes); else the median of the column, or with `averaged`, as
/// in an area, its mean.
fn picks(
    frame: &Frame,
    plot: &PlotMeta,
    points: &Points,
    averaged: bool,
    noisy: bool,
) -> Vec<Option<f64>> {
    let place = |i: usize| {
        let (x, y) = *points.get(i)?;
        Some((plot.x_scale.pos(x) / 2.0, plot.y_scale.pos(y?)))
    };
    let column = |u: f64| (u as usize).min(plot.w - 1);
    // Each of several noisy series still ends on its last value.
    let ends_own = !noisy || plot.series.len() > 1;
    // In a noisy series a column of several values shows none of them for what
    // it is: not an end or an extreme, only a mark's.
    let mut inside = vec![Vec::new(); plot.w];
    for (u, p) in (0..points.len()).filter_map(place) {
        inside[column(u)].push((u, p));
    }
    let values: Vec<f64> = inside.iter().flatten().map(|p| p.1).collect();
    let highest = values.iter().copied().fold(f64::INFINITY, f64::min);
    let lowest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let full: Vec<usize> = (0..plot.w).filter(|&c| !inside[c].is_empty()).collect();
    // The first column that holds the highest value, and the lowest.
    let first_with = |p: f64| inside.iter().position(|b| b.iter().any(|q| q.1 == p));
    let (high_at, low_at) = (first_with(highest), first_with(lowest));
    // A high or a low that a mark or the sentence names keeps its column.
    let mut named: Vec<Option<f64>> = vec![None; plot.w];
    let present = || points.iter().filter_map(|p| Some((p.0, p.1?)));
    let first_of = |better: fn(f64, f64) -> bool| {
        present().reduce(|a, b| if better(b.1, a.1) { b } else { a })
    };
    for (x, v) in [first_of(|a, b| a < b), first_of(|a, b| a > b)].into_iter().flatten() {
        let c = column(plot.x_scale.pos(x) / 2.0);
        if (!noisy && says(frame, x, v)) || frame.meta.marks.iter().any(|m| m.column == plot.x + c) {
            named[c] = Some(plot.y_scale.pos(v));
        }
    }
    // The series ends on its last value: a named one in that column stands in
    // the column before, when that holds values and names none.
    if let Some(&c) = full.last() {
        let last = inside[c][inside[c].len() - 1].1;
        if let Some(p) = named[c].filter(|&p| p != last && ends_own) {
            let open = |c: usize| {
                let b: Vec<f64> = inside[c].iter().map(|p| p.1).collect();
                !b.is_empty() && c != full[0] && !b.contains(&highest) && !b.contains(&lowest)
            };
            if c > 0 && named[c - 1].is_none() && open(c - 1) {
                named[c - 1] = Some(p);
            }
            named[c] = Some(last);
        }
    }
    // The middle value, or half way between the two middle ones.
    let median = |c: usize| {
        let mut sorted: Vec<f64> = inside[c].iter().map(|p| p.1).collect();
        sorted.sort_by(f64::total_cmp);
        (sorted[(sorted.len() - 1) / 2] + sorted[sorted.len() / 2]) / 2.0
    };
    let mut out = vec![None; plot.w];
    for (i, &c) in full.iter().enumerate() {
        let here: Vec<f64> = inside[c].iter().map(|p| p.1).collect();
        let single = !noisy || here.len() == 1;
        let chosen = if let Some(p) = named[c] {
            p
        } else if i + 1 == full.len() && (single || ends_own) {
            here[here.len() - 1]
        } else if i == 0 && single {
            here[0]
        } else if Some(c) == high_at && single {
            highest
        } else if Some(c) == low_at && single {
            lowest
        } else {
            if averaged && here.len() >= 2 {
                let values = points.iter().filter_map(|p| Some((p.0, p.1?)));
                let inside = values.filter(|p| column(plot.x_scale.pos(p.0) / 2.0) == c);
                let sum: f64 = inside.map(|p| p.1 / here.len() as f64).sum();
                plot.y_scale.pos(sum)
            } else {
                median(c)
            }
        };
        out[c] = Some(chosen);
    }
    for i in 1..points.len() {
        let (Some((u0, p0)), Some((u1, p1))) = (place(i - 1), place(i)) else {
            continue;
        };
        for c in column(u0)..=column(u1) {
            let centre = c as f64 + 0.5;
            if inside[c].is_empty() && u0 <= centre && centre <= u1 && u1 > u0 {
                out[c] = Some(p0 + (p1 - p0) * ((centre - u0) / (u1 - u0)));
            }
        }
    }
    out
}

/// The arms of a point on its own.
const DOT: usize = 16;

/// `(row, column) -> (series, arms)` as one series' picks join up.
fn path(
    frame: &Frame,
    plot: &PlotMeta,
    points: &Points,
    noisy: bool,
) -> Vec<(usize, usize, usize)> {
    let picks = picks(frame, plot, points, false, noisy);
    let column = |x: f64| ((plot.x_scale.pos(x) / 2.0) as usize).min(plot.w - 1);
    // The line runs from column `c - 1` into `c`.
    let linked = |c: usize| {
        points.windows(2).any(|w| {
            w[0].1.is_some() && w[1].1.is_some() && column(w[0].0) < c && c <= column(w[1].0)
        })
    };
    let mut cells = Vec::new();
    let mut left_at = None;
    for c in 0..plot.w {
        // A calm series covers the rows of all the values of a column and
        // leaves it on its last one.
        let own: Vec<f64> = points
            .iter()
            .filter(|p| !noisy && column(p.0) == c)
            .filter_map(|p| Some(plot.y_scale.pos(p.1?)))
            .collect();
        let Some(p) = own.last().copied().or(picks[c]) else {
            continue;
        };
        let leave = row_of(p, plot);
        // The drawn row's centre is within half a row of the value.
        assert!(((leave * 8 + 8) as f64 - p).abs() <= 4.0 + 1e-6, "{p} on row {leave}");
        let after_gap = !linked(c) && left_at.is_some();
        let before_gap = !linked(c + 1) && picks[c + 1..].iter().any(Option::is_some);
        let enter = left_at.filter(|_| linked(c)).unwrap_or(leave);
        left_at = Some(leave);
        let (lo, hi) = own.iter().fold((enter.min(leave), enter.max(leave)), |s, &p| {
            (s.0.min(row_of(p, plot)), s.1.max(row_of(p, plot)))
        });
        let alone = points
            .iter()
            .filter(|p| p.1.is_some() && column(p.0) == c)
            .count();
        let dot = !linked(c) && !linked(c + 1) && alone == 1;
        for row in lo..=hi {
            let turns = lo != hi;
            let arms = usize::from(row == enter && (turns || !after_gap))
                + 2 * usize::from(row == leave && (turns || !before_gap))
                + 4 * usize::from(row > lo)
                + 8 * usize::from(row < hi);
            cells.push((row, c, if dot { DOT } else { arms }));
        }
    }
    cells
}

/// The series and glyph a cell of the canvas holds, if it is part of a stroke.
fn stroke_at(frame: &Frame, x: usize, y: usize) -> Option<(usize, char)> {
    let cell = frame.canvas.get(x, y);
    let stroke = match cell.role {
        Role::Mark => true,
        Role::Paint {
            fg: Tone::Series(i),
            bg: Tone::Panel,
        } => {
            assert_eq!(cell.series, Some(i));
            true
        }
        _ => false,
    };
    stroke.then(|| (cell.series.unwrap(), cell.ch))
}

#[test]
fn strokes_read_back() {
    let (mut dense, mut joined, mut gaps, mut shared, mut whole) = (0, 0, 0, 0, 0);
    for seed in 0..900 {
        let count = if seed % 2 == 0 { 1 } else { 2 + (seed as usize / 2) % 3 };
        let colour = seed % 4 >= 2;
        let surface = if colour { Surface::Colour } else { Surface::Plain };
        let mut c = case(seed, count, surface);
        c.options.style = Style::Stroke;
        let frame = draw(&c.csv, &c.options);
        let plot = &frame.meta.plots[0];
        let context = format!("{}\n{}", c.context, frame.to_plain());

        // The first series is in front; in colour a shared cell has the arms
        // of every series in it.
        let mut want = vec![vec![None; plot.w]; plot.h + 1];
        // A log scale judges noise by the logs of the values.
        let judged: Vec<Points> = c
            .series
            .iter()
            .map(|one| {
                let log = |v: f64| if plot.y_scale.log { v.ln() } else { v };
                one.iter().map(|p| (p.0, p.1.map(log))).collect()
            })
            .collect();
        for (s, points) in c.series.iter().enumerate().rev() {
            let noisy = noisy_series(&judged[s], &judged);
            for (row, x, arms) in path(&frame, plot, points, noisy) {
                let behind = want[row][x]
                    .filter(|&(_, a)| colour && a != DOT && arms != DOT)
                    .map_or(0, |(_, a)| a);
                shared += usize::from(want[row][x].is_some());
                want[row][x] = Some((s, arms | behind));
            }
            let held = picks(&frame, plot, points, false, noisy);
            dense += usize::from(points.len() > plot.w);
            // What follows is of the columns of a noisy series, which show one
            // position each.
            if !noisy {
                continue;
            }
            // Every pick of a column with points is one of its values, or half
            // way between the two middle ones of an even count, and the
            // largest and smallest are picked unless an end of the series, or
            // for the smallest the largest, has the column.
            let column =
                |x: f64| ((plot.x_scale.pos(x) / 2.0) as usize).min(plot.w - 1);
            let values: Vec<(usize, f64)> = points
                .iter()
                .filter_map(|p| Some((column(p.0), plot.y_scale.pos(p.1?))))
                .collect();
            let end = values.last().map_or(0, |v| v.0);
            // Whether a column has a value that stands for it: in a noisy
            // series only one that is alone there.
            let told = |x: usize| !noisy || values.iter().filter(|v| v.0 == x).count() == 1;
            for &(x, _) in &values {
                let pick = held[x].unwrap();
                // A named value of the last column stands in the one before.
                let moved = x + 1 == end && values.contains(&(end, pick));
                let mut here: Vec<f64> = values.iter().filter(|v| v.0 == x).map(|v| v.1).collect();
                here.sort_by(f64::total_cmp);
                let between = (here[(here.len() - 1) / 2] + here[here.len() / 2]) / 2.0;
                assert!(values.contains(&(x, pick)) || moved || pick == between, "{context}");
            }
            let top = values.iter().min_by(|a, b| a.1.total_cmp(&b.1));
            let low = values.iter().rev().max_by(|a, b| a.1.total_cmp(&b.1));
            if let (Some(top), Some(low)) = (top, low) {
                let (start, end) = (values[0].0, values.last().unwrap().0);
                // The series ends on its last value, whatever else is named.
                let last = values.last().unwrap().1;
                if told(end) || plot.series.len() > 1 {
                    assert_eq!(held[end], Some(last), "{context}");
                } else {
                    // The middle of the column, half way between two.
                    let mut here: Vec<f64> =
                        values.iter().filter(|v| v.0 == end).map(|v| v.1).collect();
                    here.sort_by(f64::total_cmp);
                    let middle = (here[(here.len() - 1) / 2] + here[here.len() / 2]) / 2.0;
                    assert_eq!(held[end], Some(middle), "{context}");
                }
                let free = |x: usize| x != start && x != end && told(x);
                if free(top.0) {
                    assert_eq!(held[top.0], Some(top.1), "{context}");
                }
                if free(low.0) && low.0 != top.0 {
                    assert_eq!(held[low.0], Some(low.1), "{context}");
                }
            }
        }
        // Fine strokes are read back in `fine.rs`.
        // A chart with no upright does not show which of the two it is.
        let upright = (0..frame.canvas.height)
            .flat_map(|y| frame.canvas.row(y))
            .any(|cell| cell.series.is_some() && "│╭╮╰╯┃┏┓┗┛║╔╗╚╝┆".contains(cell.ch));
        let fine = readback::is_fine(&frame) || (!upright && (colour || count == 1));
        whole += usize::from(!fine && colour);
        for (row, cells) in want.iter().enumerate().filter(|_| !fine) {
            for (x, want) in cells.iter().enumerate() {
                let got = stroke_at(&frame, plot.x + x, plot.y - 1 + row);
                let want = want.map(|(s, arms): (usize, usize)| {
                    let style = STROKES[if colour { 0 } else { s % 4 }];
                    (s, style.get(arms).copied().unwrap_or('●'))
                });
                assert_eq!(got, want, "column {x} row {row}\n{context}");
            }
        }
        // No stroke leaves the plot.
        for y in 0..frame.canvas.height {
            for x in 0..frame.canvas.width {
                let inside = (plot.x..plot.x + plot.w).contains(&x)
                    && (plot.y - 1..plot.y + plot.h).contains(&y);
                assert!(inside || stroke_at(&frame, x, y).is_none(), "{context}");
            }
        }
        // A calm series runs up and down within a column, which leaves stubs.
        if count == 1 && noisy_series(&judged[0], &judged) {
            // How the picks join up, before a fine stroke smooths them.
            let missing = c.series[0].iter().any(|p| p.1.is_none());
            for glyph in want
                .iter()
                .flatten()
                .flatten()
                .map(|w| STROKES[0].get(w.1).copied().unwrap_or('●'))
            {
                assert!(!"┼├┤┬┴╵╷".contains(glyph), "{glyph}\n{context}");
                assert!(missing || !"╴╶".contains(glyph), "{glyph}\n{context}");
                gaps += usize::from("╴╶".contains(glyph));
                joined += 1;
            }
        }

        // In plain text each label carries its stroke when there are several.
        for s in 0..count {
            let plain = frame.to_plain();
            let labelled = plain
                .lines()
                .any(|l| l.contains(&format!("{} s{s}", STROKES[s % 4][3])));
            assert!(
                colour
                    || count == 1
                    || labelled
                    || c.series[s].iter().all(|p| p.1.is_none())
                    || plot.h < 3,
                "no sample for s{s}\n{context}"
            );
        }
    }
    assert!(whole > 100, "only {whole} colour charts on whole rows");
    assert!(dense > 300, "only {dense} dense series");
    assert!(joined > 5000, "only {joined} cells");
    assert!(gaps > 100, "only {gaps} ends at gaps");
    assert!(shared > 1000, "only {shared} shared cells");
}

#[test]
fn crossing_strokes_share_a_cell_and_neither_is_cut() {
    // Both jump past each other between two columns: a point to a column.
    let steep = |n: usize| {
        let mut csv = String::from("x,a,b\n");
        for x in 0..n {
            let (a, b) = if x < n / 2 { (0, 100) } else { (100, 0) };
            csv.push_str(&format!("{x},{a},{b}\n"));
        }
        csv
    };
    let options = Options {
        surface: Surface::Colour,
        style: Style::Stroke,
        ..Options::default()
    };
    let frame = (30..80)
        .map(|n| (n, draw(&steep(n), &options)))
        .find_map(|(n, frame)| (frame.meta.plots[0].w == n).then_some(frame))
        .expect("as many points as columns");
    let plot = &frame.meta.plots[0];
    let crossed: Vec<(usize, char)> = (0..frame.canvas.height)
        .flat_map(|y| (plot.x..plot.x + plot.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| stroke_at(&frame, x, y))
        .filter(|&(_, ch)| "┼├┤┬┴".contains(ch))
        .collect();
    assert!(!crossed.is_empty(), "{}", frame.to_plain());
    assert!(crossed.iter().all(|&(s, _)| s == 0), "{crossed:?}");
}

#[test]
fn a_stroke_is_in_the_row_whose_centre_is_nearest() {
    // Each value on its own, between gaps.
    let values = [0.0, 6.0, 3.84, 4.0, 3.5, 3.2];
    let mut csv = String::from("x,v\n");
    for (i, v) in values.iter().enumerate() {
        csv.push_str(&format!("{},{v}\n{},\n", 2 * i, 2 * i + 1));
    }
    for surface in [Surface::Plain, Surface::Colour] {
        // A height that gives the axis 0 to 6 five rows to a tick.
        let frame = (10..40)
            .map(|height| {
                let options = Options {
                    width: 64,
                    height: Some(height),
                    surface,
                    style: Style::Stroke,
                    summary: false,
                    ..Options::default()
                };
                draw(&csv, &options)
            })
            .find(|f| {
                let y = &f.meta.plots[0].y_scale;
                y.body_rows == 15 && y.ticks.len() == 4
            })
            .expect("a height with fifteen rows");
        let plot = &frame.meta.plots[0];
        let ticks: Vec<(f64, usize)> =
            plot.y_scale.ticks.iter().map(|t| (t.value, t.row)).collect();
        assert_eq!(ticks, [(6.0, 0), (4.0, 5), (2.0, 10), (0.0, 15)]);
        // The value a row stands for: 0.4 apart.
        for (i, want) in [0.0, 6.0, 4.0, 4.0, 3.6, 3.2].into_iter().enumerate() {
            let column = (plot.x_scale.pos(2.0 * i as f64) / 2.0) as usize;
            let x = plot.x + column.min(plot.w - 1);
            let rows: Vec<usize> = (0..=plot.h)
                .filter(|&row| stroke_at(&frame, x, plot.y - 1 + row).is_some())
                .collect();
            let row = ((6.0 - want) / 0.4_f64).round() as usize;
            assert_eq!(rows, [row], "{}\n{}", values[i], frame.to_plain());
        }
        // Gridlines are through the middle of a tick's row.
        let rule = frame.canvas.get(plot.x + 4, plot.y - 1 + 5);
        let glyph = if surface == Surface::Plain { '·' } else { '─' };
        assert_eq!(rule.ch, glyph, "{}", frame.to_plain());
    }
}

/// Every column of an area that was asked for shows the mean of its values:
/// none, not the last or the highest, stands apart.
#[test]
fn every_column_of_an_area_shows_its_mean() {
    let mut several = 0;
    for seed in 0..300 {
        let c = case(seed, 1, Surface::Colour);
        let frame = draw(&c.csv, &c.options);
        let plot = &frame.meta.plots[0];
        for (x, mean) in means(plot, &c.series[0]).into_iter().enumerate() {
            let slices = decode(&frame, plot, x);
            let top = slices.iter().position(|&o| o == Owner::Ribbon(0));
            let Some(mean) = mean else {
                continue;
            };
            let off = (mean - top.expect("a column with points is drawn") as f64).abs();
            assert!(off <= AREA_OFF + 1e-6, "column {x}: {off}, {}", c.context);
        }
        let notes = frame.meta.notes.join(" · ");
        assert!(!notes.contains("own height"), "{notes}");
        several += usize::from(c.series[0].len() > plot.w);
    }
    assert!(several > 0);
}

/// A spike is drawn at its own height only where it is the series' highest
/// value. Under a higher one it is its column's level that is drawn, which one
/// value does not move by a row.
#[test]
fn noise_under_a_row_draws_flat_and_every_spike_stands_at_its_row() {
    for (seed, highest) in (0..50).flat_map(|seed| [(seed, false), (seed, true)]) {
        let mut rng = Rng::new(seed);
        // The axis is 0 to 100; the noise is 2 wide and the spike 30 tall or
        // more.
        let spike = rng.between(200, 700);
        let (start, top) = if highest { (80, 100.0) } else { (100, 80.0) };
        let mut csv = format!("x,v\n0,{start}\n1,0\n");
        for i in 2..900 {
            let v = if i == spike {
                top
            } else {
                49.0 + rng.unit() * 2.0
            };
            csv.push_str(&format!("{i},{v}\n"));
        }
        let options = Options {
            width: rng.between(60, 120),
            ..Options::default()
        };
        let frame = draw(&csv, &options);
        let plot = &frame.meta.plots[0];
        let column = |x: usize| ((plot.x_scale.pos(x as f64) / 2.0) as usize).min(plot.w - 1);
        // The row a stroke leaves a column on.
        let row_h = 100.0 / plot.y_scale.body_rows as f64;
        assert!(row_h > 2.0 && 30.0 >= 3.0 * row_h, "{row_h}");
        let rows = |x: usize| -> Vec<usize> {
            (0..=plot.h)
                .filter(|&row| stroke_at(&frame, plot.x + x, plot.y - 1 + row).is_some())
                .collect()
        };
        let at = column(spike);
        let true_row = row_of(plot.y_scale.pos(top), plot);
        assert!(rows(at).contains(&true_row), "{}", frame.to_plain());
        // Away from the start, and from a spike that is drawn, within a row of
        // flat.
        let flat: Vec<usize> = (column(1) + 2..plot.w)
            .filter(|&x| x + 1 < at || x > at + 1)
            .flat_map(rows)
            .collect();
        let (lo, hi) = (flat.iter().min().unwrap(), flat.iter().max().unwrap());
        assert!(hi - lo <= 1, "{}", frame.to_plain());
    }
}

#[test]
fn an_area_stands_on_zero_unless_asked_for() {
    let area = |values: [i32; 3], log: bool, style: Style| {
        let csv = format!("x,v\n1,{}\n2,{}\n3,{}\n", values[0], values[1], values[2]);
        let options = Options {
            surface: Surface::Colour,
            log,
            style,
            ..Options::default()
        };
        let frame = draw(&csv, &options);
        let plot = &frame.meta.plots[0];
        let tone = frame.theme.tone(Tone::Area);
        let filled = plot.series[0].color == tone;
        let series = frame.theme.series(0);
        assert!(filled || plot.series[0].color == series);
        let label = (0..frame.canvas.height)
            .flat_map(|y| (plot.x + plot.w..frame.canvas.width).map(move |x| (x, y)))
            .find_map(|(x, y)| {
                let role = frame.canvas.get(x, y).role;
                matches!(role, Role::Label | Role::AreaLabel).then_some(role)
            });
        let want = if filled { Role::AreaLabel } else { Role::Label };
        assert_eq!(label, Some(want), "{}", frame.to_plain());
        filled
    };
    // Temperatures through zero, an axis far above it, and counts from it.
    let cases = [
        ([-14, 2, 9], false, false),
        ([230, 250, 270], false, false),
        ([3, 40, 100], false, true),
        ([0, 40, 100], false, true),
        ([-3, -40, -100], false, false),
        ([1, 40, 1000], true, false),
    ];
    for (values, log, filled) in cases {
        assert_eq!(area(values, log, Style::Auto), filled, "{values:?}");
        assert!(area(values, log, Style::Area), "{values:?}");
        assert!(!area(values, log, Style::Stroke), "{values:?}");
    }
}

#[test]
fn panels_decide_on_their_own_scale() {
    // One panel from zero, one far above it.
    let csv = "x,s,v\n1,a,0\n2,a,900\n1,b,800\n2,b,900\n";
    for (free, want) in [(false, [true, true]), (true, [true, false])] {
        let spec = trend::chart::facet::FacetSpec {
            x: 0,
            y: 2,
            facet: 1,
            free,
        };
        let options = Options {
            surface: Surface::Colour,
            ..Options::default()
        };
        let frame = trend::chart::facet::render(&readback::table(csv), &spec, &options).unwrap();
        let tone = frame.theme.tone(Tone::Area);
        let got: Vec<bool> = frame
            .meta
            .plots
            .iter()
            .map(|p| p.series[0].color == tone)
            .collect();
        assert_eq!(got, want, "{}", frame.to_plain());
    }
}

#[test]
fn a_spike_of_two_and_a_half_rows_in_a_flat_column_is_drawn_highest_or_not() {
    // Five points to a column; the axis is 0 to 100.
    let width = 72;
    let options = Options {
        width,
        ..Options::default()
    };
    let flat = |first: f64, spike: Option<(usize, f64)>, n: usize| {
        let mut csv = format!("x,v\n0,{first}\n1,0\n");
        for i in 2..n {
            let v = spike.filter(|s| s.0 == i).map_or(40.0, |s| s.1);
            csv.push_str(&format!("{i},{v}\n"));
        }
        csv
    };
    let cells = draw(&flat(100.0, None, 300), &options).meta.plots[0].w;
    let n = cells * 5;
    let frame = draw(&flat(100.0, None, n), &options);
    let plot = &frame.meta.plots[0];
    let height = 40.0 + 2.5 * 100.0 / plot.y_scale.body_rows as f64;
    let spike = n / 2;
    // Under a first value of 100, and as the highest.
    for (first, highest) in [(100.0, false), (40.0, true)] {
        let frame = draw(&flat(first, Some((spike, height)), n), &options);
        let plot = &frame.meta.plots[0];
        let x = plot.x + ((plot.x_scale.pos(spike as f64) / 2.0) as usize).min(plot.w - 1);
        // Either row, for a value on the edge between two.
        let on = |v: f64| {
            let row = row_of(plot.y_scale.pos(v), plot);
            (row..=row + 1).any(|row| stroke_at(&frame, x, plot.y - 1 + row).is_some())
        };
        // Highest or not, every value of a calm series is on its line.
        let _ = highest;
        assert!(on(height) && on(40.0), "{}", frame.to_plain());
    }
}

#[test]
fn an_area_ends_at_its_value_in_apple_terminal() {
    // Pixels from the top of a 28 pixel cell to the top of its ink, measured.
    let ink = |cell: &Cell| match (cell.ch, cell.role) {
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
    };
    let (mut n, mut sum) = (0, 0.0);
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        let points = rng.between(2, 30);
        let values: Vec<f64> = (0..points).map(|_| rng.unit() * 1000.0).collect();
        let csv: String = values.iter().enumerate().map(|(x, v)| format!("{x},{v}\n")).collect();
        let options = Options {
            width: rng.between(60, 160),
            surface: Surface::Colour,
            ..Options::default()
        };
        let frame = draw(&format!("x,v\n0,0\n{csv}").replacen("0,0\n0,", "0,", 1), &options);
        let plot = &frame.meta.plots[0];
        if plot.y_scale.lo != 0.0 {
            continue;
        }
        for (x, v) in values.iter().enumerate() {
            let c = plot.x + ((plot.x_scale.pos(x as f64) / 2.0) as usize).min(plot.w - 1);
            let want = plot.y_scale.pos(*v) / 8.0;
            if want > plot.y_scale.rows() as f64 - 0.15 {
                continue; // near the floor a value is lifted so that it shows
            }
            let is_area = |row: &usize| {
                let role = frame.canvas.get(c, plot.y - 1 + row).role;
                matches!(role, Role::Paint { fg: Tone::Area, .. })
            };
            let row = (0..=plot.h).find(is_area).expect("an area in every column");
            let cell = frame.canvas.get(c, plot.y - 1 + row);
            let off = (row as f64 + ink(cell) / 28.0 - want).abs();
            assert!(off <= 0.125, "{v} is {off} rows off\n{}", frame.to_plain());
            // The line of background under a block is filled.
            let paint = matches!(cell.role, Role::Paint { fg, bg } if fg == bg);
            assert_eq!(cell.under, !paint && row < plot.h, "{cell:?}");
            n += 1;
            sum += off;
        }
    }
    println!("{n} values, {:.3} rows off on average", sum / n as f64);
    assert!(n > 2000, "{n}");
}

#[test]
fn a_lone_series_stands_on_zero_when_that_costs_little() {
    let floor = |csv: &str, options: Options| {
        let frame = draw(csv, &options);
        frame.meta.plots[0].y_scale.lo
    };
    let colour = || Options { surface: Surface::Colour, ..Options::default() };
    // The values use at least two fifths of an axis from zero.
    assert_eq!(floor("x,v\n1,2.65\n2,7.79\n3,7.1\n", colour()), 0.0);
    assert_eq!(floor("x,v\n1,2.65\n2,7.79\n3,7.1\n", Options::default()), 0.0);
    assert!(floor("x,v\n1,90\n2,99\n3,95\n", colour()) > 0.0);
    assert!(floor("x,v\n1,2.65\n2,7.79\n", Options { style: Style::Stroke, ..colour() }) > 0.0);
    // Several lines are read against each other, not as amounts.
    assert!(floor("x,a,b\n1,50,95\n2,99,60\n", colour()) > 0.0);
}

#[test]
fn a_single_point_is_a_dot() {
    for surface in [Surface::Plain, Surface::Colour] {
        let options = Options {
            surface,
            style: Style::Stroke,
            ..Options::default()
        };
        for (csv, dots) in [
            ("x,v\n1,5\n", 1),
            ("x,v\n1,5\n2,\n3,7\n4,8\n5,\n6,6\n", 2),
            ("x,v\n1,5\n2,7\n", 0),
        ] {
            let frame = draw(csv, &options);
            let found = frame.to_plain().matches('●').count();
            assert_eq!(found, dots, "{}", frame.to_plain());
        }
    }
}

#[test]
fn stroke_charts_say_how_near_they_are() {
    let calm = "x,v\n1,1.2\n2,5.8\n3,3\n";
    // Up and down in every column: drawn on the rows.
    let swinging: String =
        (0..40).map(|i| format!("{i},{}\n", if i % 2 == 0 { -5.0 } else { 7.3 })).collect();
    let swinging = format!("x,v\n{swinging}");
    for (csv, rows) in [(calm, 4.0 / 28.0), (&swinging, 0.5)] {
        for (unit, log, surface) in [
            (None, false, Surface::Plain),
            (Some("$"), false, Surface::Colour),
            (Some("$/gal"), false, Surface::Plain),
            (None, true, Surface::Plain),
        ] {
            if log && rows == 0.5 {
                continue;
            }
            let options = Options {
                unit: unit.map(String::from),
                log,
                surface,
                style: Style::Stroke,
                stats: true,
                ..Options::default()
            };
            let frame = draw(csv, &options);
            let y = &frame.meta.plots[0].y_scale;
            let note = frame.meta.stats.iter().find(|l| l.starts_with("drawn: ")).unwrap();
            if log {
                assert_eq!(note, "drawn: each value within a seventh of a row of the line");
                continue;
            }
            let (top, bottom) = (&y.ticks[0], &y.ticks[y.ticks.len() - 1]);
            let step = (top.value - bottom.value) / (bottom.row - top.row) as f64 * rows;
            let near = note.strip_prefix("drawn: each value within ").expect(note);
            let near = near.strip_suffix(" of the line").expect(note);
            let number = if rows == 0.5 {
                near.strip_prefix("half a row (").and_then(|n| n.strip_suffix(')')).expect(note)
            } else {
                near
            };
            let digits = match unit {
                Some("$") => number.strip_prefix('$').expect(note),
                Some(word) => number.strip_suffix(&format!(" {word}")).expect(note),
                None => number,
            };
            let said: f64 = digits.parse().expect(note);
            // Two digits, rounded up.
            assert!(said <= step * 1.1, "{note}: {step}");
            assert!(rows < 0.5 || (said - step).abs() <= step * 0.005, "{note}: {step}");
        }
    }
    // An area has no rows to snap to.
    let area = on_card("x,v\n1,0\n2,5\n", false);
    assert!(area.meta.notes.iter().all(|n| !n.contains("half a row")));
}

/// Four swings from 0 to 200 over `n` values with `noise` either way on each,
/// and the values at `spikes` at 150.
fn cycle(n: usize, noise: f64, spikes: &[usize]) -> Vec<f64> {
    let mut rng = Rng::new(n as u64);
    let wave = |i: usize| 100.0 - 100.0 * (i as f64 / (n as f64 / 4.0) * std::f64::consts::TAU).cos();
    (0..n)
        .map(|i| {
            let v = if spikes.contains(&i) { 150.0 } else { wave(i) + noise * (2.0 * rng.unit() - 1.0) };
            (v.max(0.0) * 10.0).round() / 10.0
        })
        .collect()
}

/// The note of a dense area says what its columns are: the mean of their
/// values, every one of them. A spike stands in its column's mean.
#[test]
fn a_dense_area_shows_the_mean_in_every_column_and_says_so() {
    // Noise as large as the swing; a calm series with two spikes in its
    // troughs, under its highest value; and one of them above it.
    for (noise, spikes, top) in [(80.0, vec![], None), (2.0, vec![123, 246], None), (2.0, vec![123], Some(246))] {
        for width in [70, 100, 130] {
            let mut values = cycle(492, noise, &spikes);
            if let Some(i) = top {
                values[i] = 300.0;
            }
            let rows: String = values.iter().enumerate().map(|(i, v)| format!("{i},{v}\n")).collect();
            // No mark: its leader would stand in the columns read back.
            let annotations = vec!["none".to_string()];
            let style = Style::Area;
            let options =
                Options { width, surface: Surface::Colour, style, annotations, ..Options::default() };
            let frame = draw(&format!("x,v\n{rows}"), &options);
            let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
            let note = frame.meta.notes.join(" · ");
            assert!(note.contains("each column shows the mean of its "), "{note}\n{plain}");
            assert!(!note.contains("own height") && !note.contains("lie up to"), "{note}");
            let points: Points =
                values.iter().enumerate().map(|(i, &v)| (i as f64, Some(v))).collect();
            for (c, mean) in means(plot, &points).into_iter().enumerate() {
                let slices = decode(&frame, plot, c);
                let top = slices.iter().position(|&o| o == Owner::Ribbon(0)).expect(&plain) as f64;
                let off = (mean.expect(&plain) - top).abs();
                assert!(off <= AREA_OFF + 1e-6, "column {c}: {off}\n{plain}");
            }
        }
    }
}

/// A long daily series with a level held for most of a column's days and then a
/// drop, below the columns on either side but not to the lowest value: the
/// column is drawn at its mean, not at the one day.
#[test]
fn a_drop_at_the_end_of_a_column_does_not_pull_the_column_down() {
    let n = 1820;
    for width in [80, 120] {
        let options = Options {
            width,
            surface: Surface::Colour,
            style: Style::Area,
            annotations: vec!["none".to_string()],
            ..Options::default()
        };
        // A rise to a long level of 80, its lowest day far before the drop.
        let level = |i: usize| match i {
            100 => 10.0,
            i if i < 900 => 20.0 + i as f64 / 15.0,
            _ => 80.0,
        };
        let csv = |values: &[f64]| {
            let rows: String = values.iter().enumerate().map(|(i, v)| format!("{i},{v}\n")).collect();
            format!("x,v\n{rows}")
        };
        let mut values: Vec<f64> = (0..n).map(level).collect();
        let cells = draw(&csv(&values), &options).meta.plots[0].w;
        // The days of one column, well inside the level; its last is the drop.
        let plot_column = |plot: &PlotMeta, i: usize| ((plot.x_scale.pos(i as f64) / 2.0) as usize).min(plot.w - 1);
        let frame = draw(&csv(&values), &options);
        let c = cells * 3 / 4;
        let days: Vec<usize> = (0..n).filter(|&i| plot_column(&frame.meta.plots[0], i) == c).collect();
        assert!(days.len() > 10, "{}", days.len());
        let drop = *days.last().unwrap();
        values[drop] = 30.0;
        let frame = draw(&csv(&values), &options);
        let (plot, plain) = (&frame.meta.plots[0], frame.to_plain());
        let mean = days.iter().map(|&i| values[i]).sum::<f64>() / days.len() as f64;
        let slices = decode(&frame, plot, c);
        let top = slices.iter().position(|&o| o == Owner::Ribbon(0)).expect(&plain) as f64;
        let off = (plot.y_scale.pos(mean) - top).abs();
        assert!(off <= 2.0 + 1e-6, "{width}: {off} eighths from {mean}\n{plain}");
        assert!(!plain.contains("spike"), "{plain}");
    }
}
