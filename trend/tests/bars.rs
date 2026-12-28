//! Bar charts, read back from the drawn text.

mod blocks;

use blocks::*;
use trend::chart::bar::{render, render_ask, BarAsk, BarMeta, BarSpec, Order};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::frame::{Frame, Surface};

const CASES: u64 = 400;

/// Column 0 names the bars and column 1, if there is one, holds the values.
fn draw(csv: &str, sort: bool, options: &Options) -> (Frame, BarMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let spec = BarSpec {
        name: 0,
        value: (table.columns.len() > 1).then_some(1),
        sort,
    };
    render(&table, &spec, options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

fn at_width(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// The bar and the value label of one row, read from the text alone.
fn read_row(row: &[char], meta: &BarMeta, negative: bool) -> (Option<Bar>, String) {
    let zero = meta.zero;
    let (bar, label) = if negative {
        let bar = leftward(row, zero);
        let end = bar.map_or(zero, |b| b.start) - 1;
        let from = row[..end]
            .iter()
            .rposition(|&c| c == ' ')
            .map_or(0, |i| i + 1);
        (bar, text(row, from, end))
    } else {
        let bar = rightward(row, zero);
        let from = bar.map_or(zero, |b| b.end) + 1;
        // A share may follow the value.
        let label = text(row, from, row.len());
        (bar, label.split("  ").next().unwrap_or("").to_string())
    };
    (bar, label)
}

fn value_of(label: &str) -> f64 {
    parse_label(label).unwrap_or_else(|| panic!("bad label {label:?}"))
}

/// Within half a unit of the last digit shown.
fn same_value(label: &str, value: f64) -> bool {
    (value_of(label) - value).abs() <= 0.5 * last_digit(label) * (1.0 + 1e-9)
}

/// The suffix and decimals of a label.
fn shape(label: &str) -> (Option<char>, usize) {
    let body = label.trim_end_matches('%');
    let suffix = body.chars().last().filter(|c| "kMBT".contains(*c));
    let body = body.trim_end_matches(['k', 'M', 'B', 'T']);
    let decimals = body.split_once('.').map_or(0, |(_, d)| d.len());
    (suffix, decimals)
}

fn name(rng: &mut Rng, i: usize) -> String {
    let alphabet: &[char] = match rng.below(3) {
        0 => &['a', 'b', 'c', 'x', 'y', '/', '.', ' ', '_'],
        1 => &['東', '京', '都', '서', '울', '市', 'a'],
        _ => &['🚀', '🔥', '✅', 'é', 'z', ' '],
    };
    let length = match rng.below(3) {
        0 => rng.between(0, 6),
        1 => rng.between(0, 20),
        _ => rng.between(0, 60),
    };
    let tail: String = (0..length)
        .map(|_| alphabet[rng.below(alphabet.len())])
        .collect();
    format!("{i}-{}", tail.trim_end())
}

#[test]
fn random_bars_read_back() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let n = rng.between(1, 40);
        let width = rng.between(40, 200);
        let sort = rng.chance(0.4);
        let negatives = rng.chance(0.4);
        let null_rate = if rng.chance(0.3) { 0.2 } else { 0.0 };
        let magnitude = rng.below(18) as i32 - 6;
        let spread = rng.chance(0.5);
        let keep = rng.below(n);
        let rows: Vec<(String, Option<f64>)> = (0..n)
            .map(|i| {
                let exp = if spread {
                    rng.below(18) as i32 - 6
                } else {
                    magnitude
                };
                let mut v = (10f64.powi(exp) * (1.0 + 9.0 * rng.unit())).min(1e12);
                if rng.chance(0.05) {
                    v = 0.0;
                }
                if negatives && rng.chance(0.4) {
                    v = -v;
                }
                let null = i != keep && rng.chance(null_rate);
                (name(&mut rng, i), (!null).then_some(v))
            })
            .collect();
        let mut csv = String::from("name,v\n");
        for (name, v) in &rows {
            let v = v.map_or(String::new(), |v| v.to_string());
            csv.push_str(&format!("\"{name}\",{v}\n"));
        }
        let top = rng.chance(0.5).then(|| rng.between(1, 45));
        let options = Options {
            top,
            // Values close together would be dots.
            bars: true,
            ..at_width(width)
        };
        let (frame, meta) = draw(&csv, sort, &options);
        let plain = frame.to_plain();
        let context = format!("seed={seed} width={width} sort={sort} top={top:?}\n{csv}");
        check_lines(&plain, width, &context);
        let lines = grid(&plain);

        let mut expected: Vec<(&str, f64)> = rows
            .iter()
            // Adding zero turns -0 into 0, which is one value, not two.
            .filter_map(|(n, v)| Some((n.as_str(), (*v)? + 0.0)))
            .collect();
        // `sort` or not: these names have no order of their own.
        let all: Vec<String> = expected.iter().map(|e| e.0.to_string()).collect();
        if sort || trend::chart::order::natural(&all).is_none() {
            expected.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
        // Past 20 names a long list keeps its 12 leading bars.
        let long = top.is_none() && all.len() > 20 && trend::chart::order::natural(&all).is_none();
        expected.truncate(if long { 12 } else { top.unwrap_or(40) });
        assert_eq!(meta.bars.len(), expected.len(), "{context}\n{plain}");

        // The scale is tight: the longest bar nearly fills its side.
        let longest = |sign: f64| {
            expected.iter().fold(0.0f64, |m, e| m.max(e.1 * sign)) * meta.cells_per_unit
        };
        let used = longest(1.0) + longest(-1.0);
        if used > 0.0 {
            assert!(
                used <= meta.cells as f64 + 1e-6 && used >= meta.cells as f64 * 0.5,
                "scale uses {used} of {} cells\n{context}\n{plain}",
                meta.cells
            );
        }
        if expected.iter().all(|e| e.1 >= 0.0) && used > 0.0 {
            assert!(
                (used - meta.cells as f64).abs() < 1e-6,
                "{context}\n{plain}"
            );
        }

        // Labels share a suffix and decimals, and the largest has enough
        // digits.
        let labels: Vec<(String, f64)> = meta
            .bars
            .iter()
            .map(|b| (read_row(&lines[b.row], &meta, b.value < 0.0).1, b.value))
            .collect();
        let most = expected.iter().fold(0.0f64, |m, e| m.max(e.1.abs()));
        if (1e-4..1e15).contains(&most) {
            let (suffix, decimals) = labels
                .iter()
                .filter(|l| l.1 != 0.0)
                .map(|l| shape(&l.0))
                .next()
                .unwrap_or((None, 0));
            // Five digits are written whole where they fit; then none has a suffix.
            let whole = suffix.is_none() && (10_000.0..1e5).contains(&most);
            assert!(whole || suffix.is_some() == (most >= 10_000.0), "{context}\n{plain}");
            for (label, v) in &labels {
                if *v != 0.0 {
                    assert_eq!(shape(label), (suffix, decimals), "{context}\n{plain}");
                }
                assert!(!label.contains('-'), "{context}\n{plain}");
            }
            if suffix.is_some() {
                let top = labels
                    .iter()
                    .find(|l| l.1.abs() == most)
                    .map(|l| value_of(&l.0).abs() / last_digit(&l.0))
                    .unwrap();
                assert!(top >= 99.5, "{top}: {context}\n{plain}");
            }
        }

        for (bar_meta, &(source, v)) in meta.bars.iter().zip(&expected) {
            let row = &lines[bar_meta.row];
            let (bar, label) = read_row(row, &meta, v < 0.0);
            let context = format!("{context}\n{plain}\nrow {} value {v}", bar_meta.row);

            // Length.
            let (per_cell, drawn) = if v < 0.0 {
                (2.0, bar.map_or(0, |b| b.eighths / 4))
            } else {
                (8.0, bar.map_or(0, |b| b.eighths))
            };
            let ideal = v.abs() * meta.cells_per_unit * per_cell;
            let minimum = v != 0.0 && ideal < 0.5 && drawn == 1;
            assert!(
                (drawn as f64 - ideal).abs() <= 0.5 + 1e-6 || minimum,
                "drawn {drawn}, ideal {ideal}: {context}"
            );
            assert_eq!(drawn == 0, v == 0.0, "{context}");

            // Position: nothing else in the row is bar ink.
            let ink: Vec<usize> = (0..row.len())
                .filter(|&i| "▏▎▍▌▋▊▉█▐".contains(row[i]))
                .collect();
            match bar {
                Some(b) => assert_eq!(ink, (b.start..b.end).collect::<Vec<_>>(), "{context}"),
                None => assert!(ink.is_empty(), "{context}"),
            }

            assert!(same_value(&label, v), "label {label}: {context}");

            // Order: the name in this row is the expected one.
            // A negative bar and its label stand in the same columns.
            let mut shown = text(row, 0, meta.zero);
            if v < 0.0 {
                let end = shown.rfind(&label).unwrap_or(shown.len());
                shown.truncate(end);
            }
            let mut shown = shown.trim().to_string();
            if let Some(next) = lines.get(bar_meta.row + 1) {
                let wrapped = !meta.bars.iter().any(|b| b.row == bar_meta.row + 1);
                let next = text(next, 0, meta.zero).trim().to_string();
                if wrapped && !next.is_empty() && !bar_meta.name.contains('…') {
                    shown = format!("{shown}{next}");
                }
            }
            let squash = |s: &str| s.replace(' ', "");
            let (head, tail) = bar_meta.name.split_once('…').unwrap_or((&bar_meta.name, ""));
            let whole = squash(source);
            assert!(whole.starts_with(&squash(head)), "{head:?}: {context}");
            assert!(whole.ends_with(&squash(tail)), "{tail:?}: {context}");
            assert!(squash(&shown).starts_with(&squash(head)), "{shown:?}: {context}");
        }
    }
}

/// `(name column text, bar, label)` for each bar row.
fn read(csv: &str, sort: bool, width: usize) -> (String, Vec<(Option<Bar>, f64)>) {
    let (frame, meta) = draw(csv, sort, &at_width(width));
    let plain = frame.to_plain();
    check_lines(&plain, width, csv);
    let lines = grid(&plain);
    let bars = meta
        .bars
        .iter()
        .map(|b| {
            let (bar, label) = read_row(&lines[b.row], &meta, b.value < 0.0);
            (bar, value_of(&label))
        })
        .collect();
    (plain, bars)
}

fn eighths(bars: &[(Option<Bar>, f64)]) -> Vec<usize> {
    bars.iter().map(|b| b.0.map_or(0, |b| b.eighths)).collect()
}

#[test]
fn one_bar_fills_the_width() {
    let (plain, bars) = read("name,v\nonly,7\n", false, 40);
    assert!(plain.starts_with("v by name\nv\nonly: 7\n\n"), "{plain}");
    // 40 columns less the name, its two spaces and " 7".
    assert_eq!(eighths(&bars), [(40 - 4 - 2 - 2) * 8]);
    assert_eq!(plain.lines().nth(4).unwrap().chars().count(), 40);
}

#[test]
fn all_equal() {
    let (_, bars) = read("name,v\na,5\nb,5\nc,5\n", false, 80);
    let e = eighths(&bars);
    assert!(e.iter().all(|&x| x == e[0] && x > 500), "{e:?}");
}

#[test]
fn all_negative() {
    let (plain, bars) = read("name,v\na,-10\nb,-5\n", false, 80);
    assert!(bars.iter().all(|b| b.0.unwrap().leftward), "{plain}");
    assert_eq!(bars[0].0.unwrap().end, 80, "{plain}");
    assert_eq!(bars[1].0.unwrap().end, 80, "{plain}");
    let e = eighths(&bars);
    assert!(e[1].abs_diff(2 * e[0]) <= 4, "{e:?}");
    assert_eq!([bars[0].1, bars[1].1], [-5.0, -10.0]);
}

#[test]
fn zero_value_has_a_label_and_no_bar() {
    let (plain, bars) = read("name,v\na,0\nb,3\n", false, 80);
    assert_eq!(bars[1].0, None, "{plain}");
    assert_eq!(plain.lines().last().unwrap(), "a   0");
    let (plain, _) = read("name,v\na,0\nb,0\n", false, 80);
    assert!(plain.ends_with("a   0\nb   0\n"), "{plain}");
}

#[test]
fn duplicate_names_are_summed() {
    let (plain, bars) = read("name,v\na,1\nb,5\na,2\n", false, 80);
    assert_eq!(bars.len(), 2);
    assert_eq!([bars[0].1, bars[1].1], [5.0, 3.0]);
    assert!(
        plain.ends_with("\n\neach bar is the total of 1 to 2 rows: more rows make a longer bar\n"),
        "{plain}"
    );
}

#[test]
fn counting_and_nulls() {
    let (plain, bars) = read("who\nann\nbob\nann\nann\n", true, 80);
    assert!(
        plain.starts_with(
            "count by who\nlargest first\nann is most common: 3 of 4 rows (75%)"
        ),
        "{plain}"
    );
    assert_eq!([bars[0].1, bars[1].1], [3.0, 1.0]);
    let shares: Vec<&str> = plain.lines().filter_map(|l| l.rsplit_once("  ")).map(|l| l.1).collect();
    assert_eq!(shares, ["75%", "25%"], "{plain}");
    assert!(plain.ends_with("4 rows counted\n"), "{plain}");
    let (plain, _) = read("name,v\na,1\nb,\n", false, 80);
    assert!(plain.ends_with("1 missing value skipped\n"), "{plain}");
}

#[test]
fn top_is_noted() {
    let csv: String = (0..42).map(|i| format!("n{i},{i}\n")).collect();
    let csv = format!("name,v\n{csv}");
    let (plain, bars) = read(&csv, false, 80);
    assert_eq!(bars.len(), 40);
    assert!(plain.ends_with("showing 40 of 42 bars · not drawn: n40, n41 (none over 41)\n"), "{plain}");
    let (frame, meta) = draw(
        &csv,
        true,
        &Options {
            top: Some(2),
            ..at_width(80)
        },
    );
    assert_eq!(meta.bars.len(), 2);
    assert_eq!(meta.bars[0].value, 41.0);
    let plain = frame.to_plain();
    // Four names of forty say nothing: the count and what the rest come to do.
    let left = "showing 2 of 42 bars · the rest: none over 39\n";
    assert!(plain.ends_with(left), "{plain}");
}

#[test]
fn a_height_limit_is_noted_with_the_end_kept() {
    let rows: String = (0..57).map(|i| format!("n{i},{i}\n")).collect();
    let csv = format!("name,v\n{rows}");
    for (sort, first, note) in [
        // Numbered names keep their order.
        (false, 0.0, "showing 19 of 57 bars"),
        (true, 56.0, "showing 19 of 57 bars"),
    ] {
        let options = Options {
            height: Some(25),
            ..at_width(80)
        };
        let (frame, meta) = draw(&csv, sort, &options);
        let plain = frame.to_plain();
        assert_eq!(meta.bars.len(), 19, "{plain}");
        assert_eq!(meta.bars[0].value, first);
        assert!(plain.ends_with(&format!("\n\n{note}\n")), "{plain}");
        assert!(plain.lines().count() <= 25, "{plain}");
    }
}

#[test]
fn wide_names_are_truncated_at_width_40() {
    let (frame, meta) = draw(
        "name,v\n東京都庁東京都庁東京都庁,2\na,1\n",
        false,
        &at_width(40),
    );
    let plain = frame.to_plain();
    check_lines(&plain, 40, "wide");
    // Half of 40 columns is 20; a two-cell character cannot straddle the cut.
    assert_eq!(meta.bars[0].name, "東京都庁東京都庁東…");
    let lines: Vec<&str> = plain.lines().collect();
    let at = meta.bars[0].row;
    assert!(lines[at].starts_with(" 東京都庁東京都庁東…  █"), "{plain}");
    assert!(lines[at + 1].starts_with("                   a  █"), "{plain}");
}

#[test]
fn units_go_on_the_values_or_in_the_subtitle() {
    let (plain, _) = read("name,v\na,$4\nb,$-2\n", false, 80);
    assert!(
        plain.starts_with("v by name\nv · largest first\na is higher: $4 against −$2 for b"),
        "{plain}"
    );
    assert!(plain.contains("$4") && plain.contains("−$2"), "{plain}");
    let (frame, _) = draw(
        "name,v\na,4\n",
        false,
        &Options {
            unit: Some("ms".to_string()),
            title: Some("T".to_string()),
            ..at_width(80)
        },
    );
    assert!(frame.to_plain().starts_with("T\nms\na: 4 ms\n\n"));
}

#[test]
fn labels_share_one_scale() {
    let labels = |csv: &str| {
        let (frame, meta) = draw(csv, false, &at_width(80));
        let lines = grid(&frame.to_plain());
        meta.bars
            .iter()
            .map(|b| read_row(&lines[b.row], &meta, b.value < 0.0).1)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels("n,v\na,37115000\nb,1448000\nc,249000\n"),
        ["37.12M", "1.45M", "0.25M"]
    );
    assert_eq!(
        labels("n,v\na,$4820000\nb,$-420000\nc,$610000\n"),
        ["$4.82M", "$0.61M", "−$0.42M"]
    );
    assert_eq!(
        labels("n,v\na,2875\nb,1240\nc,3\n"),
        ["2,875", "1,240", "3"]
    );
    assert_eq!(labels("n,v\na,25.7\nb,1.5\n"), ["25.7", "1.5"]);
    assert_eq!(labels("n,v\na,999999\nb,5\n"), ["1.00M", "0.00M"]);
}

#[test]
fn names_with_an_order_keep_it() {
    let order = |csv: &str, sort: bool| {
        let (frame, meta) = draw(csv, sort, &at_width(80));
        let names: Vec<String> = meta.bars.iter().map(|b| b.name.clone()).collect();
        (names.join(" "), frame.to_plain().contains("largest first"))
    };
    for (csv, sort, want) in [
        ("m,v\nJan,3\nFeb,9\nMar,1\n", false, ("Jan Feb Mar", false)),
        ("m,v\nWed,3\nMon,9\nTue,1\n", false, ("Mon Tue Wed", false)),
        ("m,v\nWed,3\nMon,9\nTue,1\n", true, ("Mon Wed Tue", true)),
        ("code,v\n500,3\n200,9\n404,1\n", false, ("200 404 500", false)),
        ("size,v\nL,3\nS,9\nM,1\n", false, ("S M L", false)),
        ("city,v\nRome,3\nOslo,9\nParis,1\n", false, ("Oslo Rome Paris", true)),
        // Ties stay as they came.
        ("city,v\nRome,3\nOslo,3\nParis,3\n", false, ("Rome Oslo Paris", true)),
    ] {
        assert_eq!(order(csv, sort), (want.0.to_string(), want.1), "{csv}");
    }
    let table = parse_str("city,v\nRome,3\nOslo,9\n", "t.csv").unwrap();
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Given,
        share: true,
        target: None,
    };
    let (frame, meta) = render_ask(&table, &ask, &at_width(80)).unwrap();
    let plain = frame.to_plain();
    assert_eq!(meta.bars[0].name, "Rome", "{plain}");
    assert!(plain.contains(" 3 ") && plain.contains("  25%\n") && plain.contains(" 9  75%\n"), "{plain}");
}

#[test]
fn long_names_are_shown_in_full() {
    let long = "ConnectionResetError: upstream closed the socket before headers";
    let csv = format!("m,v\n{long},9\nKeyError,3\n");
    let (frame, meta) = draw(&csv, false, &at_width(80));
    let plain = frame.to_plain();
    assert_eq!(meta.bars[0].name, long, "{plain}");
    // The bar and its value are on the first line of the name.
    assert_eq!(meta.bars[1].row, meta.bars[0].row + 2, "{plain}");
    let lines = grid(&plain);
    assert!(rightward(&lines[meta.bars[0].row], meta.zero).is_some(), "{plain}");
    assert_eq!(rightward(&lines[meta.bars[0].row + 1], meta.zero), None, "{plain}");
    // A line budget leaves no second lines.
    let short = Options {
        height: Some(20),
        ..at_width(80)
    };
    let (_, meta) = draw(&csv, false, &short);
    assert!(meta.bars[0].name.ends_with('…'));
}

/// On the card only the one highest bar has the first hue.
#[test]
fn the_highest_bar_stands_out() {
    let tones = |csv: &str| -> Vec<u8> {
        let options = Options {
            surface: Surface::Colour,
            ..at_width(80)
        };
        let (frame, meta) = draw(csv, false, &options);
        meta.bars
            .iter()
            .map(|b| {
                let cell = frame.canvas.get(meta.zero, b.row);
                frame.theme.style(cell.role, cell.series).fg.unwrap()
            })
            .collect()
    };
    assert_eq!(tones("n,v\na,3\nb,9\nc,1\n"), [214, 137, 137]);
    assert_eq!(tones("n,v\na,9\nb,9\nc,1\n"), [214, 214, 137]);
    assert_eq!(tones("n,v\na,9\nb,9\nc,9\n"), [179, 179, 179]);
    assert_eq!(tones("n,v\nJan,3\nFeb,9\nMar,1\n"), [137, 214, 137]);
}

#[test]
fn negative_bars_take_the_second_hue() {
    let (frame, _) = draw("name,v\na,4\nb,-4\n", false, &at_width(80));
    let ansi = frame.to_ansi();
    assert!(ansi.contains("\x1b[38;5;214m█") && ansi.contains("\x1b[38;5;110m"));
}

/// `(exit code, stdout, stderr)`.
fn trend(args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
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
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

#[track_caller]
fn fails(args: &[&str], stdin: &str, expected: &str) {
    let (code, out, err) = trend(args, stdin);
    assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
    assert_eq!(err, format!("{expected}\n"), "{args:?}");
}

#[test]
fn cli_picks_and_draws_bars() {
    let csv = "name,v\na,1\nb,2\n";
    let (code, auto, err) = trend(&[], csv);
    assert_eq!(code, 0, "{err}");
    assert!(auto.starts_with("v by name\nv · largest first\nb is higher: 2 against 1 for a"), "{auto}");
    assert_eq!(trend(&["bar", "-x", "name", "-y", "v"], csv).1, auto);
    assert!(trend(&["bar", "--sort", "--top", "1"], csv)
        .1
        .contains("b  █"));
    // A number column can name the bars.
    let (code, out, err) = trend(&["bar", "-x", "id", "-y", "v"], "id,v\n7,1\n9,2\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("\n7  █"), "{out}");
}

#[test]
fn cli_errors() {
    let csv = "name,a,b\nx,1,2\n";
    // Two columns are a before and an after.
    let (code, out, err) = trend(&["bar", "-y", "a,b"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("a to b by name\n"), "{out}");
    fails(
        &["bar"],
        csv,
        "trend: bar needs one y column, found 2: a, b\n  pass one: -y a",
    );
    fails(
        &["bar", "-y", "v"],
        "name,v\na,1\nb,lots\n",
        "trend: column 'v' is not numeric\n  row 2 (line 3): 'lots'\n  leave the cell empty for a gap",
    );
    fails(
        &["bar", "-y", "v"],
        "name,v\n",
        "trend: stdin has no data rows\n  give a file with a header row and at least one data row",
    );
    fails(
        &["bar", "-y", "v"],
        "name,v\na,\nb,\n",
        "trend: column 'v' has no values to plot\n  pick another column with -y",
    );
    fails(
        &["bar", "--log"],
        "name,v\na,1\n",
        "trend: --log works with line, scatter and hist charts only\n  drop --log, or use trend line",
    );
    fails(
        &["bar", "-x", "name", "--by", "kind"],
        "name,kind,v\na,k,1\n",
        "trend: --by does not split a bar chart\n  drop --by, or use trend line",
    );
}

#[test]
fn stats_list_every_bar_in_full() {
    let options = Options {
        stats: true,
        ..at_width(60)
    };
    let (frame, _) = draw(
        "name,v\na very long name that the chart truncates,1798\nb,2.5\nc,-7\n",
        false,
        &options,
    );
    assert_eq!(
        frame.meta.stats,
        [
            "v: n=3 min=-7 (c) max=1,798 (a very long name that the chart truncates) \
             mean=597.833 sum=1,793.5",
            "a very long name that the chart truncates: 1,798",
            "b: 2.5",
            "c: -7",
            "total=1,793.5 largest=a very long name that the chart truncates 1,798 \
             smallest=c -7",
        ]
    );
    let mut rng = Rng::new(7);
    for _ in 0..100 {
        let values: Vec<f64> = (0..rng.between(1, 30))
            .map(|_| (rng.unit() - 0.3) * 10f64.powi(rng.below(9) as i32 - 3))
            .collect();
        let rows: String = values.iter().enumerate().map(|(i, v)| format!("n{i},{v}\n")).collect();
        let (frame, meta) = draw(&format!("name,v\n{rows}"), false, &options);
        assert_eq!(frame.meta.stats.len(), meta.bars.len() + 2);
        for line in &frame.meta.stats[1..=meta.bars.len()] {
            let (name, said) = line.split_once(": ").unwrap();
            let at: usize = name[1..].parse().unwrap();
            assert_eq!(said.replace(',', "").parse::<f64>().unwrap(), values[at], "{line}");
        }
    }
}

/// The value label that ends each bar's row, in the order of the bars.
fn row_labels(frame: &Frame, meta: &BarMeta) -> Vec<String> {
    let lines = grid(&frame.to_plain());
    meta.bars
        .iter()
        .map(|b| {
            let row: String = lines[b.row].iter().collect();
            // Left of its bar in a row under the target of a gap view.
            row.split(|c| " ┃▏▎▍▌▋▊▉█▐".contains(c))
                .rfind(|s| !s.is_empty())
                .unwrap()
                .to_string()
        })
        .collect()
}

fn against(csv: &str, target: f64, width: usize) -> (Frame, BarMeta) {
    let table = parse_str(csv, "test.csv").expect("test data parses");
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Largest,
        share: false,
        target: Some(target),
    };
    let mut options = at_width(width);
    options.unit = Some("%".to_string());
    render_ask(&table, &ask, &options).unwrap_or_else(|e| panic!("{e}\n{csv}"))
}

#[test]
fn labels_are_not_rounded_onto_a_target_or_each_other() {
    let csv = "service,uptime\napi,99.982\nweb,99.995\nsearch,99.871\nbilling,99.964\n\
               auth,100\nexports,99.743\n";
    for width in [40, 60, 80, 120] {
        let (frame, meta) = against(csv, 99.9, width);
        let plain = frame.to_plain();
        check_lines(&plain, width, &plain);
        assert_eq!(
            row_labels(&frame, &meta),
            ["100.000%", "99.995%", "99.982%", "99.964%", "99.871%", "99.743%"],
            "{plain}"
        );
        assert!(plain.contains("bars show the distance"), "{plain}");
        // Title, subtitle and sentence, however they wrap.
        let head = plain.split("\n\n").next().unwrap().replace('\n', " ");
        let said = " 4 of 6 are over the limit of 99.9%: auth, web, api, billing";
        assert!(head.ends_with(said), "{plain}");
    }
}

#[test]
fn a_target_that_would_round_is_written_in_full() {
    let (frame, _) = against("n,v\na,150\nb,50\n", 99.999, 60);
    assert!(frame.to_plain().contains("┃ at 99.999%\n"), "{}", frame.to_plain());
}

#[test]
fn a_sum_on_the_target_is_not_over_it() {
    let (frame, _) = against("n,v\na,0.1\na,0.2\nb,0.1\n", 0.3, 60);
    let plain = frame.to_plain();
    assert!(plain.contains("none is over the limit of 0.3%"), "{plain}");
}

#[test]
fn labels_keep_their_side_of_the_target_and_apart() {
    for seed in 0..CASES {
        let mut rng = Rng::new(seed);
        let places = rng.below(5);
        let step = 10f64.powi(-(places as i32));
        let base = [1.0, 100.0, 1000.0, 20_000.0][rng.below(4)];
        let target = base - step * rng.below(3) as f64;
        let target: f64 = format!("{target:.places$}").parse().unwrap();
        let values: Vec<f64> = (0..rng.between(2, 12))
            .map(|_| {
                let v = target + step * (rng.below(41) as f64 - 20.0);
                format!("{:.places$}", v.max(0.0)).parse().unwrap()
            })
            .collect();
        let rows: String = values.iter().enumerate().map(|(i, v)| format!("n{i},{v}\n")).collect();
        let (frame, meta) = against(&format!("name,v\n{rows}"), target, 100);
        let labels = row_labels(&frame, &meta);
        let context = format!("seed={seed} target={target}\n{rows}\n{}", frame.to_plain());
        // Six decimals are the most given: in thousands, three fewer are left.
        let in_thousands = labels.iter().any(|l| l.contains('k'));
        if in_thousands && places + 3 > 6 {
            continue;
        }
        for (label, bar) in labels.iter().zip(&meta.bars) {
            let read = parse_label(label).unwrap_or_else(|| panic!("{label}: {context}"));
            let read = (read * 1e6).round() / 1e6;
            assert_eq!(
                read.partial_cmp(&target),
                bar.value.partial_cmp(&target),
                "{label} for {}: {context}",
                bar.value
            );
        }
        for (label, bar) in labels.iter().zip(&meta.bars) {
            for (other, next) in labels.iter().zip(&meta.bars) {
                assert_eq!(label == other, bar.value == next.value, "{context}");
            }
        }
    }
}

#[test]
fn labels_without_a_clash_are_as_short_as_before() {
    let labels = |csv: &str| {
        let (frame, meta) = draw(csv, true, &at_width(60));
        row_labels(&frame, &meta)
    };
    assert_eq!(labels("n,v\na,139.07\nb,3.19\n"), ["139.1", "3.2"]);
    assert_eq!(labels("n,v\na,12500000\nb,3000000\n"), ["12.5M", "3.0M"]);
    assert_eq!(labels("n,v\na,25.7\nb,25.7\nc,1.5\n"), ["25.7", "25.7", "1.5"]);
}

const UPTIME: &str = "service,uptime\napi,99.982\nweb,99.995\nsearch,99.871\nbilling,99.964\n\
                      auth,100\nexports,99.743\n";

/// Eighths drawn on one side of the target's line, and the line's column.
fn sides(row: &[char], meta: &BarMeta) -> (usize, usize, usize) {
    let line = meta.zero - 1;
    assert_eq!(row[line], '┃', "{row:?}");
    let right = rightward(row, meta.zero).map_or(0, |b| b.eighths);
    let left = leftward(row, line).map_or(0, |b| b.eighths);
    (left, right, line)
}

/// Every bar is its value's distance from the target, on that side of it.
fn check_gap(frame: &Frame, meta: &BarMeta, target: f64, context: &str) {
    assert_eq!(meta.gap, Some(target), "{context}");
    let lines = grid(&frame.to_plain());
    let mut drawn: Vec<(f64, usize)> = Vec::new();
    for bar in &meta.bars {
        let (left, right, line) = sides(&lines[bar.row], meta);
        assert_eq!(line, meta.zero - 1);
        let distance = bar.value - target;
        let ideal = distance.abs() * meta.cells_per_unit;
        assert_eq!(left > 0, distance < -1e-9, "{}: {context}", bar.value);
        assert_eq!(right > 0, distance > 1e-9, "{}: {context}", bar.value);
        // Half a cell to the left, an eighth to the right, and never nothing.
        let (cells, step) = if distance < 0.0 { (left as f64 / 8.0, 0.5) } else { (right as f64 / 8.0, 0.125) };
        if distance.abs() > 1e-9 {
            assert!((cells - ideal).abs() <= step / 2.0 + 1e-6 || (ideal < step && cells == step), "{cells} {ideal}: {context}");
        }
        drawn.push((distance, left.max(right)));
    }
    for a in &drawn {
        for b in &drawn {
            if a.0 * b.0 > 0.0 && a.0.abs() > b.0.abs() {
                assert!(a.1 >= b.1, "{a:?} {b:?}: {context}");
            }
        }
    }
}

#[test]
fn bars_that_would_look_alike_show_the_distance_from_the_target() {
    let (frame, meta) = against(UPTIME, 99.9, 76);
    let plain = frame.to_plain();
    check_gap(&frame, &meta, 99.9, &plain);
    assert!(plain.contains("largest first · bars show the distance from 99.9%\n"), "{plain}");
    assert!(!plain.contains("┃ at"), "{plain}");
    let lines = grid(&plain);
    let sides: Vec<(usize, usize, usize)> = meta.bars.iter().map(|b| sides(&lines[b.row], &meta)).collect();
    assert!(sides[..4].iter().all(|s| s.0 == 0 && s.1 > 0), "{plain}");
    assert!(sides[4..].iter().all(|s| s.0 > 0 && s.1 == 0), "{plain}");
    // exports is furthest off, 0.157 under.
    assert!(sides.iter().all(|s| s.0.max(s.1) <= sides[5].0), "{plain}");
    assert_eq!(
        row_labels(&frame, &meta),
        ["100.000%", "99.995%", "99.982%", "99.964%", "99.871%", "99.743%"],
        "{plain}"
    );
}

#[test]
fn bars_that_differ_from_zero_stay_as_they_are() {
    let table = parse_str("n,v\na,40\nb,80\nc,120\n", "test.csv").unwrap();
    let ask = BarAsk {
        name: 0,
        value: Some(1),
        order: Order::Largest,
        share: false,
        target: Some(100.0),
    };
    let (frame, meta) = render_ask(&table, &ask, &at_width(60)).unwrap();
    assert_eq!(meta.gap, None);
    assert_eq!(
        frame.to_plain(),
        "v by n\n\
         v · largest first · ┃ at 100\n\
         1 of 3 is over the limit of 100: c\n\
         \n\
         c  ██████████████████████████████████████████┃████████ 120\n\
         b  ██████████████████████████████████ 80     ┃\n\
         a  █████████████████ 40                      ┃\n"
    );
}

#[test]
fn the_gap_view_keeps_side_and_length() {
    let mut views = 0;
    for seed in 0..CASES {
        let mut rng = Rng::new(9000 + seed);
        let target = [99.9, 1000.0, 5_000_000.0][rng.below(3)];
        let step = target * [1e-5, 1e-4, 5e-4][rng.below(3)];
        let values: Vec<f64> = (0..rng.between(2, 12))
            .map(|_| {
                let v = target + step * (rng.below(41) as f64 - 20.0);
                format!("{v:.3}").parse().unwrap()
            })
            .collect();
        if values.iter().all(|&v| v == target) {
            continue;
        }
        let rows: String = values.iter().enumerate().map(|(i, v)| format!("n{i},{v}\n")).collect();
        let width = rng.between(40, 160);
        let (frame, meta) = against(&format!("name,v\n{rows}"), target, width);
        let context = format!("seed={seed} target={target} width={width}\n{rows}\n{}", frame.to_plain());
        check_lines(&frame.to_plain(), width, &context);
        check_gap(&frame, &meta, target, &context);
        views += 1;
    }
    assert!(views > CASES / 2);
}

#[test]
fn the_gap_view_holds_at_every_width() {
    for width in (40..=200).step_by(20) {
        let (frame, meta) = against(UPTIME, 99.9, width);
        let plain = frame.to_plain();
        check_lines(&plain, width, &plain);
        check_gap(&frame, &meta, 99.9, &plain);
        for label in ["100.000%", "99.995%", "99.982%", "99.964%", "99.871%", "99.743%"] {
            assert!(plain.contains(label), "{width}\n{plain}");
        }
    }
}

/// The binary on `csv`: its exit code, stdout and stderr.
fn binary(args: &[&str], csv: &str) -> (i32, String, String) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .env("TREND_NOW", "2030-06-15")
        .env_remove("TREND_WIDTH")
        .env_remove("NO_COLOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("trend runs");
    child.stdin.take().expect("stdin").write_all(csv.as_bytes()).expect("write");
    let out = child.wait_with_output().expect("trend ends");
    let text = |b: Vec<u8>| String::from_utf8(b).expect("utf-8");
    (out.status.code().unwrap_or(-1), text(out.stdout), text(out.stderr))
}

#[test]
fn bars_against_a_target_say_a_tie_as_a_tie() {
    let mut rng = Rng::new(5);
    for round in 0..60 {
        let spread = rng.between(1, 4);
        let values: Vec<usize> = (0..rng.between(2, 12)).map(|_| 1 + rng.below(spread)).collect();
        let mut csv = String::from("name,v\n");
        for (i, v) in values.iter().enumerate() {
            csv.push_str(&format!("n{i},{v}\n"));
        }
        let (code, out, err) = binary(&["bar", "--target", "100", "-w", "100"], &csv);
        assert_eq!(code, 0, "{err}");
        let most = *values.iter().max().unwrap();
        let who: Vec<String> =
            (0..values.len()).filter(|&i| values[i] == most).map(|i| format!("n{i}")).collect();
        let n = values.len();
        // Names with no order of their own are drawn largest first, file order among equals.
        let claim = match who.len() {
            1 => format!("{} is closest at {most}", who[0]),
            2 => format!("{} and {} are closest at {most}", who[0], who[1]),
            3 => format!("{}, {} and {} are closest at {most}", who[0], who[1], who[2]),
            k => format!("{k} of {n} are closest at {most}"),
        };
        assert!(out.contains("none is over the limit of 100"), "round {round} {values:?}: {out}");
        assert!(!out.contains("closest at") || out.contains(&claim), "round {round} {values:?}: {claim}{out}");
    }
}

#[test]
fn the_stats_of_columns_say_a_shared_end() {
    let csv = "month,v\nJan,5\nFeb,2\nMar,5\nApr,2\nMay,5\n";
    let (code, out, err) = binary(&["bar", "--stats"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("v: n=5 min=2 (Feb and 1 more) max=5 (Jan and 2 more) mean=3.8 sum=19"), "{out}");
}

#[test]
fn a_ratio_is_not_added_up() {
    for (csv, names) in [
        ("team,a,b\nx,1,2\nx,3,4\ny,5,6\n", "1 name has"),
        ("team,a,b\nx,1,2\nx,3,4\ny,5,6\ny,1,6\nz,1,1\n", "2 names have"),
        ("month,a,b\nJan,1,2\nJan,3,4\nFeb,5,6\nMar,5,6\n", "1 name has"),
        ("day,a,b\n2025-01-01,1,2\n2025-01-01,3,4\n2025-01-02,5,6\n2025-01-03,5,6\n", "1 name has"),
    ] {
        let x = csv.split(',').next().unwrap();
        for extra in [&[][..], &["--sort"]] {
            let args = [&["bar", "-x", x, "-y", "a/b", "--sum"], extra].concat();
            let (code, out, err) = binary(&args, csv);
            assert_eq!(code, 2, "{out}{err}");
            let want = format!("a ratio cannot be added up: {names} more than one row");
            assert!(err.contains(&want), "{want}: {err}");
            assert!(err.contains("trend line FILE -y 'A/B'"), "{err}");
        }
    }
}

#[test]
fn a_ratio_with_one_row_to_a_name_is_drawn() {
    let csv = "team,a,b\nx,1,2\ny,3,4\nz,9,10\n";
    let (code, out, err) = binary(&["bar", "-x", "team", "-y", "a/b", "--stats"], csv);
    assert_eq!(code, 0, "{err}");
    for line in ["x: 0.5", "y: 0.75", "z: 0.9"] {
        assert!(out.contains(line), "{line}: {out}");
    }
}
