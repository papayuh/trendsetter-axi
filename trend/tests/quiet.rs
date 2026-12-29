//! What a chart leaves unsaid or says quietly: `--stats` writes a time as fine
//! as the data is dated, and beside one series that stands out the lines that
//! cannot be told apart share one grey.

mod readback;

use readback::{table, Rng};
use trend::canvas::Role;
use trend::chart::line::{render, LineSpec};
use trend::chart::Options;
use trend::frame::{Frame, Surface};
use trend::theme::{luminance, Theme, Tone};

/// Standard output of `trend line` on `csv`.
fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/quiet-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Sixty rows: `a` swings about a level that drops at row 30, `b` steps up at
/// row 40 and is blank in rows 10 and 11.
fn dated(x: &dyn Fn(usize) -> String) -> String {
    let rows: String = (0..60)
        .map(|i| {
            let a = if i < 30 { 100 } else { 50 } + (i % 2) * 20;
            let b = match i {
                10 | 11 => String::new(),
                _ if i < 40 => "10".to_string(),
                _ => "200".to_string(),
            };
            format!("{},{a},{b}\n", x(i))
        })
        .collect();
    format!("t,a,b\n{rows}")
}

/// Every line of the stats writes the times of its rows as `x` does.
fn check(name: &str, csv: &str, args: &[&str], x: &dyn Fn(usize) -> String) {
    let mut all = vec!["-w", "100", "--color", "never", "--stats"];
    all.extend(args);
    let out = run(name, csv, &all);
    let start = out.find("\na: n=").expect(&out) + 1;
    let stats: Vec<&str> = out[start..].lines().collect();
    let line = |head: &str| {
        let found = stats.iter().find(|l| l.starts_with(head));
        found.copied().unwrap_or_else(|| panic!("{name}: no `{head}`\n{out}"))
    };
    let has = |head: &str, said: String| {
        assert!(line(head).contains(&said), "{name}: `{said}`\n{out}");
    };
    for (head, first, min, max, last) in [
        ("a: n=", (100, 0), (50, 30), (120, 1), (70, 59)),
        ("b: n=", (10, 0), (10, 0), (200, 40), (200, 59)),
    ] {
        for (word, (v, row)) in [("first", first), ("min", min), ("max", max), ("last", last)] {
            // A highest or lowest value held more than once says so after it.
            let said = format!("{word}={v} ({}", x(row));
            let found = line(head);
            let ends = |end: &str| found.contains(&format!("{said}{end}"));
            assert!(ends(") ") || ends(", first of "), "{name}: `{said}`\n{out}");
        }
    }
    has("a noisy:", format!("mean 110 before {}, 60 from then on", x(30)));
    has("a rise:", format!("from 100 ({}) to 120 ({})", x(0), x(1)));
    has("a fall:", format!("from 120 ({}) to 50 ({})", x(1), x(30)));
    assert_eq!(line("b gaps:"), format!("b gaps: {}..{}", x(9), x(12)), "{out}");
    has("b rise:", format!("from 10 ({}) to 200 ({})", x(0), x(40)));
    let step = "+190 from 10 to 200; level about 10 before, about 200 after";
    assert_eq!(line("b step:"), format!("b step: {} {step}", x(40)));
    assert_eq!(line("crosses:"), format!("crosses: b above a from {} on", x(40)));
}

/// Year, month and day of day `n` after January 1st 2026.
fn day(n: usize) -> (usize, usize, usize) {
    let mut left = n;
    for (month, length) in [31, 28, 31, 30].into_iter().enumerate() {
        if left < length {
            return (2026, month + 1, left + 1);
        }
        left -= length;
    }
    panic!("day {n}")
}

#[test]
fn stats_write_a_time_as_fine_as_the_data_is_dated_and_no_finer() {
    let years = |i: usize| format!("{}", 1900 + i);
    check("years", &dated(&|i| format!("{}-01-01", 1900 + i)), &[], &years);
    let months = |i: usize| format!("{}-{:02}", 2000 + i / 12, i % 12 + 1);
    check("months", &dated(&|i| format!("{}-01", months(i))), &[], &months);
    let days = |i: usize| {
        let (y, m, d) = day(i);
        format!("{y}-{m:02}-{d:02}")
    };
    check("days", &dated(&days), &[], &days);
    let hours = |i: usize| format!("2026-03-{:02}T{:02}:00", 2 + i / 24, i % 24);
    check("hours", &dated(&|i| format!("{}:00", hours(i))), &[], &hours);
    let seconds = |i: usize| format!("2026-03-02T10:00:{i:02}");
    check("seconds", &dated(&seconds), &[], &seconds);
}

#[test]
fn the_years_of_a_zoned_file_are_those_of_the_zone_it_is_shown_in() {
    // Midnight on January 1st nine hours east of Greenwich.
    let csv = dated(&|i| format!("{}-12-31T15:00:00Z", 1899 + i));
    check("tokyo", &csv, &["--tz", "+09:00"], &|i| format!("{}", 1900 + i));
}

/// Four days of hours: three calm series lie on each other, the third spikes.
fn errors() -> String {
    let mut rng = Rng::new(7);
    let mut rows = String::from("time,us,eu,ap,sa\n");
    for i in 0..96 {
        let mut v: Vec<f64> = (0..4).map(|_| (45.0 + rng.unit() * 25.0).round() / 100.0).collect();
        if (50..54).contains(&i) {
            v[2] = 7.71;
        }
        let time = format!("2026-03-{:02}T{:02}:00:00", 2 + i / 24, i % 24);
        rows += &format!("{time},{},{},{},{}\n", v[0], v[1], v[2], v[3]);
    }
    rows
}

fn draw(csv: &str, surface: Surface, theme: Theme) -> Frame {
    let read = table(csv);
    let spec = LineSpec { x: 0, ys: (1..read.columns.len()).collect(), by: None, auto_ys: false };
    let options = Options { width: 100, surface, theme, ..Options::default() };
    render(&read, &spec, &options).unwrap()
}

/// The series and tone of every cell of a line in the plot.
fn inked(frame: &Frame) -> Vec<(usize, Tone)> {
    let plot = &frame.meta.plots[0];
    let mut found = Vec::new();
    for y in plot.y - 1..=plot.y - 1 + plot.h {
        for x in plot.x..plot.x + plot.w {
            let cell = frame.canvas.get(x, y);
            if let (Some(series), Role::Paint { fg, .. }) = (cell.series, cell.role) {
                found.push((series, fg));
            }
        }
    }
    found
}

/// The tone of each end label, by its series.
fn label_tones(frame: &Frame) -> Vec<(usize, Role)> {
    let plot = &frame.meta.plots[0];
    let mut found: Vec<(usize, Role)> = Vec::new();
    for y in 0..frame.canvas.height {
        for x in plot.x + plot.w..frame.canvas.width {
            let cell = frame.canvas.get(x, y);
            if let Some(series) = cell.series.filter(|s| found.iter().all(|f| f.0 != *s)) {
                found.push((series, cell.role));
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found
}

fn notes(frame: &Frame) -> String {
    frame.meta.notes.join(" · ")
}

#[test]
fn beside_the_series_of_the_event_the_lines_too_close_to_tell_apart_are_fainter() {
    for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
        let frame = draw(&errors(), Surface::Colour, theme);
        let plain = frame.to_plain();
        assert!(plain.contains("ap peaked at 7.71 (4 times)"), "{plain}");
        let cells = inked(&frame);
        assert!(cells.iter().any(|c| c.0 == 2), "{plain}");
        assert!(cells.iter().any(|c| c.0 != 2), "{plain}");
        for (series, tone) in cells {
            let wanted = if series == 2 { Tone::Series(2) } else { if theme.light() { Tone::Quiet } else { Tone::Dim(series) } };
            assert_eq!(tone, wanted, "{theme:?} series {series}\n{plain}");
        }
        let beside = |i| if theme.light() { Tone::Quiet } else { Tone::Dim(i) };
        let quiet = |i| Role::Paint { fg: beside(i), bg: Tone::Ground };
        let labels = [(0, quiet(0)), (1, quiet(1)), (2, Role::Label), (3, quiet(3))];
        assert_eq!(label_tones(&frame), labels, "{plain}");
        // On a light card no hue is quieter than another and still read.
        let said = match theme.light() {
            true => "us, eu and sa are in one tone: they lie too close to tell apart",
            false => "us, eu and sa are drawn fainter: they lie too close to tell apart",
        };
        assert!(notes(&frame).contains(said), "{}", notes(&frame));
        assert!(!notes(&frame).contains("in places"), "{}", notes(&frame));
        let colours: Vec<u8> = frame.meta.plots[0].series.iter().map(|s| s.color).collect();
        let faint = |i: usize| theme.tone(beside(i));
        assert_eq!(colours, [faint(0), faint(1), theme.series(2), faint(3)]);
        // Each is read on the panel, and on a dark one is a tone of its own.
        for (i, &tone) in [faint(0), faint(1), faint(3)].iter().enumerate() {
            let (a, b) = (luminance(tone), luminance(theme.tone(Tone::Panel)));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(contrast >= 4.5, "{theme:?} {i}: {contrast}");
            assert_eq!(colours.iter().filter(|&&c| c == tone).count(), if theme.light() { 3 } else { 1 }, "{theme:?}");
        }
    }
}

#[test]
fn lines_that_are_apart_keep_their_hues_though_one_of_them_has_an_event() {
    let rows: String = (0..60)
        .map(|i| {
            let c = if (30..33).contains(&i) { 100 } else { 20 + i % 2 };
            format!("{i},{},{},{c}\n", 10 + i % 2, 30 + i % 2)
        })
        .collect();
    let frame = draw(&format!("x,a,b,c\n{rows}"), Surface::Colour, Theme::Ember);
    let plain = frame.to_plain();
    assert!(plain.contains("c peaked at 100"), "{plain}");
    for (series, tone) in inked(&frame) {
        assert_eq!(tone, Tone::Series(series), "{plain}");
    }
    assert_eq!(label_tones(&frame), [(0, Role::Label), (1, Role::Label), (2, Role::Label)]);
    assert!(!notes(&frame).contains("one tone"), "{}", notes(&frame));
}

#[test]
fn plain_text_has_no_grey_and_says_what_it_said() {
    let frame = draw(&errors(), Surface::Plain, Theme::Ember);
    let said = notes(&frame);
    assert!(!said.contains("one tone"), "{said}");
    assert!(said.contains("us, eu, ap and sa run over other lines"), "{said}");
    for y in 0..frame.canvas.height {
        for cell in frame.canvas.row(y) {
            let grey = matches!(cell.role, Role::Paint { fg: Tone::Quiet, .. });
            assert!(!grey, "{}", frame.to_plain());
        }
    }
}
