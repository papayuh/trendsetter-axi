//! A value per period, `--from` and `--to`, and bars and scatters that say what
//! their figures are.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], csv: &str) -> (i32, String, String) {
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
    // A refusal can end the program before it has read.
    let _ = child.stdin.take().expect("stdin").write_all(csv.as_bytes());
    let out = child.wait_with_output().expect("trend ends");
    let text = |b: Vec<u8>| String::from_utf8(b).expect("utf-8");
    (out.status.code().unwrap_or(-1), text(out.stdout), text(out.stderr))
}

#[track_caller]
fn ok(args: &[&str], csv: &str) -> String {
    let (code, out, err) = run(args, csv);
    assert_eq!(code, 0, "{err}");
    out
}

/// The output with every run of blanks and line breaks as one blank.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 1903 to 1958, with no row for 1917 and none in the 1930s.
fn years() -> Vec<(u32, u32)> {
    (1903..=1958)
        .filter(|&y| y != 1917 && !(1930..1940).contains(&y))
        .map(|y| (y, 100 + (y * 7919) % 4001))
        .collect()
}

fn csv_of(rows: &[(u32, u32)]) -> String {
    rows.iter().fold("year,v\n".to_string(), |s, (y, v)| format!("{s}{y},{v}\n"))
}

/// `(sum, rows)` of each decade that has rows.
fn decades(rows: &[(u32, u32)]) -> BTreeMap<u32, (u32, u32)> {
    let mut all = BTreeMap::new();
    for &(y, v) in rows {
        let e: &mut (u32, u32) = all.entry(y / 10 * 10).or_default();
        *e = (e.0 + v, e.1 + 1);
    }
    all
}

/// `name: value (n rows…)` from the stats lines.
fn stated(out: &str) -> Vec<(String, String)> {
    out.lines()
        .skip_while(|l| !l.contains(": periods="))
        .skip(1)
        .map(|l| l.split_once(": ").expect(l))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn every_decade_is_the_mean_or_the_total_of_its_rows() {
    let rows = years();
    let want = decades(&rows);
    for sum in [false, true] {
        for width in ["40", "64", "76", "120", "200"] {
            let mut args = vec!["-x", "year", "-y", "v", "--per", "decade", "--stats", "-w", width];
            args.extend(sum.then_some("--sum"));
            let out = ok(&args, &csv_of(&rows));
            let got = stated(&out);
            let names: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
            assert_eq!(names, ["1900s", "1910s", "1920s", "1930s", "1940s", "1950s"], "{out}");
            for (name, text) in &got {
                let decade: u32 = name.trim_end_matches('s').parse().unwrap();
                let Some(&(total, n)) = want.get(&decade) else {
                    assert_eq!(text, "no value", "{out}");
                    continue;
                };
                let value: f64 = text.split(' ').next().unwrap().replace(',', "").parse().unwrap();
                let exact = if sum { f64::from(total) } else { f64::from(total) / f64::from(n) };
                assert!((value - exact).abs() <= exact * 5e-6, "{name}: {value} {exact}");
                // The first and last decade do not reach their ends.
                let part = if decade == 1900 || decade == 1950 { ", not full" } else { "" };
                assert!(text.ends_with(&format!("({n} rows{part})")), "{name}: {text}");
            }
            let said = flat(&out);
            let how = if sum { "sum" } else { "mean" };
            assert!(said.contains(&format!("{how} of v per decade")), "{out}");
            assert!(said.contains("7 to 10 years a decade"), "{out}");
            assert!(said.contains("–: no value in 1930s"), "{out}");
            assert!(said.contains("1900s is not full: rows run from 1903"), "{out}");
            assert!(said.contains("1950s is not full: rows run to 1958"), "{out}");
        }
    }
}

#[test]
fn a_total_that_is_not_full_is_not_ranked() {
    // The last decade has the largest total though two of its rows are missing.
    let rows: Vec<(u32, u32)> =
        (1900..=1927).map(|y| (y, if y < 1910 { 1 } else if y < 1920 { 2 } else { 50 })).collect();
    let csv = csv_of(&rows);
    let args = ["-x", "year", "-y", "v", "--per", "decade", "-w", "100"];
    let out = flat(&ok(&[&args[..], &["--sum"]].concat(), &csv));
    assert!(
        out.contains(
            "v rose 100% from 10 in the 1900s to 20 in the 1910s"
        ),
        "{out}"
    );
    assert!(out.contains("each decade holds 10 years; the 1920s hold 8 (rows run to 1927)"), "{out}");
    // A mean is compared, and says how many rows it holds.
    let out = flat(&ok(&args, &csv));
    assert!(out.contains("v rose 50.0× from 1 in the 1900s to 50 in the 1920s (8 years)"), "{out}");
}

#[test]
fn a_column_of_dates_is_averaged_by_month_and_year() {
    let mut csv = String::from("date,v\n");
    let mut months = BTreeMap::new();
    for year in [2024, 2025] {
        for month in 1..=12 {
            // Nothing at all in March 2024; December 2025 stops on the 2nd.
            if (year, month) == (2024, 3) {
                continue;
            }
            let days = if (year, month) == (2025, 12) { 2 } else { 28 };
            for day in 1..=days {
                let v = year - 2000 + month * day % 17;
                csv.push_str(&format!("{year}-{month:02}-{day:02},{v}\n"));
                let e: &mut (i32, i32) = months.entry((year, month)).or_default();
                *e = (e.0 + v, e.1 + 1);
            }
        }
    }
    let out = ok(&["-x", "date", "-y", "v", "--per", "month", "--stats", "-w", "200"], &csv);
    let got = stated(&out);
    assert_eq!(got.len(), 24, "{out}");
    assert_eq!(got[2], ("Mar 2024".to_string(), "no value".to_string()), "{out}");
    assert!(got[23].1.ends_with("(2 rows, not full)"), "{out}");
    for (at, (_, text)) in got.iter().enumerate().filter(|g| g.0 != 2) {
        let (total, n) = months[&(2024 + at as i32 / 12, at as i32 % 12 + 1)];
        let value: f64 = text.split(' ').next().unwrap().parse().unwrap();
        let exact = f64::from(total) / f64::from(n);
        assert!((value - exact).abs() <= exact * 5e-6, "{value} {exact}\n{out}");
    }
    assert!(flat(&out).contains("Dec 2025 holds 2 (rows run to Dec 2, 2025)"), "{out}");

    let out = ok(&["-x", "date", "-y", "v", "--per", "year", "--sum", "--stats"], &csv);
    let total = |y: i32| months.iter().filter(|m| m.0 .0 == y).map(|m| m.1 .0).sum::<i32>();
    let got = stated(&out);
    let grouped = |v: i32| trend::num::group_thousands(&v.to_string());
    assert!(got[0].1.starts_with(&format!("{} (", grouped(total(2024)))), "{out}");
    assert!(got[1].1.starts_with(&format!("{} (", grouped(total(2025)))), "{out}");
}

#[test]
fn values_per_period_refuse_what_they_cannot_say() {
    let csv = "year,v,w\n2001,1,2\n2002,3,4\n";
    for (args, want) in [
        (&["--per", "decade", "-y", "v", "--share"][..], "--share does not apply to means"),
        (&["--sum", "-y", "v"][..], "--sum totals -y per name or period"),
        (&["bar", "--per", "year", "--sum"][..], "--sum totals -y per name or period"),
        (&["--per", "year", "-y", "v,w"][..], "--per draws one y column"),
        (&["--per", "year", "-y", "v/w", "--sum"][..], "a ratio cannot be added up"),
        (&["--per", "era", "-y", "v"][..], "day, week, month, quarter, year, decade, weekday or hour"),
    ] {
        let (code, out, err) = run(args, csv);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
}

/// The chart without its notes.
fn chart(out: &str) -> String {
    let lines: Vec<&str> = out.lines().collect();
    let notes = lines.iter().rposition(|l| l.is_empty()).unwrap_or(lines.len());
    lines[..notes].join("\n")
}

/// The chart of `csv` cut by `range` is that of the rows `keep` accepts.
#[track_caller]
fn keeps(csv: &str, args: &[&str], range: &[&str], keep: impl Fn(&str) -> bool, note: &str) {
    let mut lines = csv.lines();
    let head = lines.next().unwrap();
    let all: Vec<&str> = lines.collect();
    let kept: Vec<&str> = all.iter().copied().filter(|l| keep(l.split(',').next().unwrap())).collect();
    assert!(!kept.is_empty() && kept.len() < all.len(), "{}", kept.len());
    let cut = ok(&[args, range].concat(), csv);
    let want = ok(args, &format!("{head}\n{}\n", kept.join("\n")));
    let said = flat(&cut);
    let note = format!("{note}: {} of {}", kept.len(), all.len());
    assert!(said.contains(&note), "{note}: {cut}");
    // The stats follow the notes, and are of the kept rows too.
    if args.contains(&"--stats") {
        let stats = |out: &str| out.rsplit_once("\n\n").unwrap().1.to_string();
        assert_eq!(stats(&cut), stats(&want), "{cut}\n{want}");
    }
    let drawn = |out: &str| flat(&chart(out)).split(&format!(" {note}")).next().unwrap().trim_end_matches(" ·").to_string();
    assert_eq!(drawn(&cut), drawn(&want), "{cut}\n{want}");
}

#[test]
fn a_range_keeps_both_ends_and_all_of_a_time() {
    let mut months = String::from("month,v\n");
    for i in 0..60 {
        months.push_str(&format!("{}-{:02},{}\n", 1949 + i / 12, i % 12 + 1, 100 + i * i % 71));
    }
    let args = ["line", "--auto", "--stats", "-w", "90"];
    let in_years = |x: &str| ("1950".."1952").contains(&x);
    keeps(&months, &args, &["--from", "1950", "--to", "1951"], in_years, "month from 1950 to 1951 only");
    let some = |x: &str| ("1950-03".."1951-08").contains(&x);
    keeps(&months, &args, &["--from=1950-03", "--to=1951-07"], some, "month from 1950-03 to 1951-07 only");
    keeps(&months, &args, &["--from", "1952"], |x| x >= "1952", "month from 1952 only");
    keeps(&months, &args, &["--to", "March 1950"], |x| x <= "1950-03", "month to March 1950 only");
    keeps(&months, &args, &["--to", "1950Q2"], |x| x <= "1950-06", "month to 1950Q2 only");

    let mut days = String::from("at,v\n");
    for d in 1..=28 {
        days.push_str(&format!("2026-02-{d:02} 23:30,{d}\n"));
    }
    let week = |x: &str| ("2026-02-05".."2026-02-12").contains(&x);
    keeps(&days, &args, &["--from", "2026-02-05", "--to", "2026-02-11"], week, "at from 2026-02-05 to 2026-02-11 only");

    let numbers: String = (0..50).fold("n,v\n".to_string(), |s, i| format!("{s}{i},{}\n", i * 3 % 11));
    let mid = |x: &str| (10..=20).contains(&x.parse::<i32>().unwrap());
    keeps(&numbers, &args, &["--from", "10", "--to", "20"], mid, "n from 10 to 20 only");
    keeps(&numbers, &["scatter", "-x", "n", "-y", "v", "--stats"], &["--from", "10", "--to", "20"], mid, "n from 10 to 20 only");

    let years = csv_of(&years());
    let fifties = |x: &str| x >= "1950";
    keeps(&years, &["-x", "year", "-y", "v", "--per", "year", "--stats"], &["--from", "1950"], fifties, "year from 1950 only");
}

#[test]
fn a_range_that_cannot_be_kept_says_why() {
    let months = "month,v\n1949-01,1\n1949-02,2\n1950-01,3\n";
    let names = "name,v\na,1\nb,2\n";
    for (csv, args, want) in [
        (names, &["--auto", "--from", "1950"][..], "--from needs a time or number x"),
        (names, &["--auto", "-x", "name", "--to", "1950"][..], "--to needs a time or number x"),
        (months, &["--auto", "--from", "195o"][..], "cannot read '195o' as a time\n  write it like 1950 or 1950-03-01"),
        (months, &["--auto", "--from", "3/4/1949"][..], "cannot read '3/4/1949' as a time"),
        (months, &["--auto", "--from", "1950", "--to", "1949"][..], "--from 1950 is after --to 1949"),
        (months, &["--auto", "--from", "1960"][..], "no row where month is from 1960\n  month runs from 1949-01-01 to 1950-01-01"),
        ("n,v\n1,2\n2,3\n", &["--auto", "--to", "x"][..], "cannot read 'x' as a number"),
        ("year,v\n1949,1\n1950,2\n", &["--auto", "--to", "1900"][..], "year runs from 1949 to 1950"),
    ] {
        let (code, out, err) = run(args, csv);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
}

#[test]
fn bars_name_what_they_measure_and_write_five_digits_whole() {
    let csv = "endpoint,cpu_seconds\n/a,12907\n/b,18422\n/c,3821\n/d,402\n";
    let out = ok(&["bar", "--share", "-w", "80"], csv);
    assert!(out.contains("\ncpu seconds and share of the total · largest first\n"), "{out}");
    assert!(out.contains("/b takes 52% of the total"), "{out}");
    for text in ["18,422", "12,907", "3,821", "402"] {
        assert!(out.lines().any(|l| l.contains('█') && l.contains(text)), "{text}: {out}");
    }
    // A unit says what they are: the column is not named.
    let out = ok(&["bar", "--unit", "s", "-w", "80"], csv);
    assert!(!out.contains("cpu seconds ·") && out.contains("18,422 s"), "{out}");
    // Six digits keep their suffix.
    let out = ok(&["bar"], "n,v\na,182345\nb,90000\n");
    assert!(out.contains("182.3k"), "{out}");
    // Columns name their values too.
    let out = ok(&["bar"], "month,users\n2026-01,11200\n2026-02,15300\n2026-03,12100\n2026-04,18250\n");
    assert_eq!(out.lines().nth(1), Some("2026 · users"), "{out}");
    assert!(out.contains("at 18,250,") && out.contains("11,200"), "{out}");
}

#[test]
fn a_scatter_says_what_its_two_figures_are() {
    let mut csv = String::from("bill,tip\n");
    let points: Vec<(f64, f64)> = (0..90)
        .map(|i| {
            let x = f64::from(300 + (i * i * 7) % 4700) / 100.0;
            (x, (x * 16.0 + f64::from(i % 5) * 20.0).round() / 100.0)
        })
        .collect();
    for (x, y) in &points {
        csv.push_str(&format!("{x},{y}\n"));
    }
    for width in ["64", "120"] {
        let out = ok(&["scatter", "--unit", "$", "--stats", "-w", width], &csv);
        let said: Vec<&str> = out.lines().skip(2).take_while(|l| !l.is_empty()).collect();
        assert!(said.len() <= 2, "{out}");
        let said = said.join(" ");
        let words: Vec<&str> = said.split(' ').collect();
        assert_eq!(words[..2], ["tip", "averages"], "{said}");
        // The end is the largest x of the low group, which it holds.
        let at = words.windows(2).position(|w| w[0] == "or" && w[1].starts_with("less")).unwrap() - 1;
        let to: f64 = words[at].trim_start_matches('$').parse().unwrap();
        let under: Vec<f64> = points.iter().filter(|p| p.0 <= to).map(|p| p.1).collect();
        assert!(under.len() >= points.len() / 5, "{said}");
        let mean = under.iter().sum::<f64>() / under.len() as f64;
        assert_eq!(words[2], format!("${mean:.2}"), "{said}");
    }
}

/// Big means: `(year, v)` over 1900 to 2017, one of them missing.
fn big() -> String {
    let mut csv = String::from("year,deaths\n");
    for y in (1900..=2017u32).filter(|&y| y != 1904) {
        let decade = (y - 1900) / 10;
        let v = [499, 332, 872, 470, 387, 212, 175, 98, 79, 52, 83, 56][decade as usize] * 1000
            + (y % 10) * 137;
        csv.push_str(&format!("{y},{v}\n"));
    }
    csv
}

/// The whole figures of a text: those with a thousands comma.
fn figures(text: &str) -> Vec<&str> {
    text.split([' ', '\n', ';'])
        .map(|w| w.trim_end_matches(','))
        .filter(|w| w.contains(',') && w.chars().all(|c| c.is_ascii_digit() || c == ','))
        .collect()
}

#[test]
fn bars_and_sentence_write_the_same_figures_at_every_width() {
    let csv = big();
    for width in [56, 64, 72, 76, 80, 90, 100, 120] {
        for sum in [false, true] {
            let width = width.to_string();
            let mut args = vec!["-x", "year", "-y", "deaths", "--per", "decade", "-w", &width];
            args.extend(sum.then_some("--sum"));
            let out = ok(&args, &csv);
            let mut blocks = out.split("\n\n");
            let (head, bars) = (blocks.next().unwrap(), blocks.next().unwrap());
            assert!(!out.contains("thousand") && !out.contains("million"), "{out}");
            let bars = figures(bars);
            assert_eq!(bars.len(), 12, "{width}\n{out}");
            let said = figures(head);
            assert!(said.len() >= 2, "{out}");
            assert!(said.iter().all(|f| bars.contains(f)), "{width}: {said:?}\n{out}");
            // Columns only where every whole figure fits over one.
            let upright = out.lines().any(|l| l.trim_start().starts_with("1900s   1910s"));
            let rows = out.lines().any(|l| l.starts_with("1900s  "));
            let fits = !sum && width.parse::<usize>().unwrap() >= 96;
            assert_eq!((upright, rows), (fits, !fits), "{width}\n{out}");
        }
    }
}

#[test]
fn the_subtitle_is_plain_and_the_note_counts_the_rows() {
    let out = ok(&["-x", "year", "-y", "deaths", "--per", "decade", "-w", "100"], &big());
    assert_eq!(out.lines().nth(1), Some("mean of deaths per decade"), "{out}");
    let said = flat(&out);
    let note = "each decade holds 10 years; the 1900s hold 9 and the 2010s 8 (rows run to 2017)";
    assert!(said.ends_with(note), "{out}");
    assert!(!said.contains("is not full"), "{out}");
    // Two rows a year are not years.
    let twice: String = (2000..2020).fold("year,v\n".into(), |s, y| format!("{s}{y},1\n{y},3\n"));
    let out = flat(&ok(&["-x", "year", "-y", "v", "--per", "decade"], &twice));
    assert!(out.ends_with("each decade holds 20 rows"), "{out}");
}

/// The sentence for decades of ten equal years each, `None` for a decade with
/// no rows, and `short` rows in the last.
fn told(values: &[Option<u32>], short: usize, sum: bool) -> String {
    let mut csv = String::from("year,v\n");
    for (d, v) in values.iter().enumerate() {
        let years = if d + 1 == values.len() { short } else { 10 };
        for y in 0..years {
            if let Some(v) = v {
                csv.push_str(&format!("{},{v}\n", 1900 + 10 * d + y));
            }
        }
    }
    let mut args = vec!["-x", "year", "-y", "v", "--per", "decade", "-w", "200"];
    args.extend(sum.then_some("--sum"));
    let out = ok(&args, &csv);
    out.lines().skip(2).take_while(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

#[test]
fn the_sentence_tells_the_change_and_then_the_extremes() {
    assert_eq!(
        told(&[Some(100), Some(400), Some(50), Some(200)], 10, false),
        "v rose 100% from 100 in the 1900s to 200 in the 1930s"
    );
    // An end that is an extreme is not said twice.
    assert_eq!(
        told(&[Some(400), Some(300), Some(100)], 10, false),
        "v fell 75% from 400 in the 1900s to 100 in the 1920s"
    );
    assert_eq!(
        told(&[Some(5), Some(9), Some(5)], 10, false),
        "v was 5 both in the 1900s and in the 1920s"
    );
    assert_eq!(told(&[Some(5), Some(5), Some(5)], 10, false), "v stayed at 5 in every decade");
    // Ties are named.
    assert_eq!(
        told(&[Some(2), Some(9), Some(9), Some(4)], 10, false),
        "v rose 100% from 2 in the 1900s to 4 in the 1930s"
    );
    // A mean of a decade that is not full is compared and says what it holds.
    assert_eq!(
        told(&[Some(100), Some(80), Some(11)], 4, false),
        "v fell 89% from 100 in the 1900s to 11 in the 1920s (4 years)"
    );
    // A total of one is not.
    assert_eq!(
        told(&[Some(10), Some(8), Some(900)], 4, true),
        "v fell 20% from 100 in the 1900s to 80 in the 1910s"
    );
    assert_eq!(
        told(&[Some(10), Some(30), Some(20), Some(1)], 4, true),
        "v rose 100% from 100 in the 1900s to 200 in the 1920s"
    );
    // A decade with no value.
    assert_eq!(
        told(&[Some(100), None, Some(300), Some(200)], 10, false),
        "v rose 100% from 100 in the 1900s to 200 in the 1930s"
    );
}
