//! The numbers `--stats` adds, each checked against the data worked out again
//! here.

use trend::cli::{run, Input, Output};

fn trend(args: &[&str], data: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = data.as_bytes();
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
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

/// The lines `--stats` put under the chart, which must be otherwise untouched.
fn stats(args: &[&str], data: &str) -> Vec<String> {
    let mut args = args.to_vec();
    args.extend(["--format", "text", "-w", "80"]);
    let plain = trend(&args, data);
    args.push("--stats");
    let full = trend(&args, data);
    let added = full
        .strip_prefix(&plain)
        .expect("--stats only adds below the chart");
    // How near the line is to its values is measured in tests/near.rs.
    let near = |l: &&str| !l.starts_with("drawn: each value within ");
    added.lines().skip(1).filter(near).map(str::to_string).collect()
}

/// The month of row `i`, as `--stats` writes it for a file of months.
fn month(i: usize) -> String {
    format!("2026-{:02}", i + 1)
}

fn series_csv(values: &[Option<i64>]) -> String {
    let mut csv = String::from("date,v\n");
    for (i, v) in values.iter().enumerate() {
        let v = v.map_or(String::new(), |v| v.to_string());
        csv.push_str(&format!("{}-01,{v}\n", month(i)));
    }
    csv
}

#[test]
fn a_line_gives_first_and_change() {
    let values = [412, 380, 655, 702];
    let lines = stats(&["line"], &series_csv(&values.map(Some)));
    let (first, last) = (values[0], values[values.len() - 1]);
    let change = last - first;
    let head = format!("v: n=4 first={first} ({}) min=380 (", month(0));
    assert!(lines[0].starts_with(&head), "{lines:?}");
    let tail = format!("last={last} ({}) change=+{change} (+", month(3));
    let percent = lines[0].split_once(&tail).expect("the change").1;
    let percent: f64 = percent.strip_suffix("%)").unwrap().parse().unwrap();
    assert!((percent - change as f64 * 100.0 / first as f64).abs() < 1e-4, "{lines:?}");
    assert_eq!(lines.len(), 1, "no gaps line without a gap");
}

#[test]
fn a_change_may_fall_be_nothing_or_start_at_zero() {
    let change = |csv: &str| {
        let line = stats(&["line"], csv).remove(0);
        line.split_once("change=").unwrap().1.to_string()
    };
    assert_eq!(change("x,v\n1,8\n2,2\n"), "-6 (-75%)");
    assert_eq!(change("x,v\n1,-8\n2,-2\n"), "+6");
    assert_eq!(change("x,v\n1,5\n2,5\n"), "+0 (+0%)");
    assert_eq!(change("x,v\n1,0\n2,3\n"), "+3");
    assert_eq!(change("x,v\n1,0.1\n2,0.3\n"), "+0.2 (+200%)");
}

#[test]
fn a_line_lists_each_gap_up_to_five() {
    // Six gaps over fifteen months, one of them two months long.
    let values: Vec<Option<i64>> = (0..12)
        .map(|i| (![1, 3, 4, 6, 8, 10].contains(&i)).then_some(i))
        .chain([None, Some(13)])
        .collect();
    let month = |i: usize| format!("{}-{:02}", 2026 + i / 12, i % 12 + 1);
    let mut csv = String::from("date,v\n");
    for (i, v) in values.iter().enumerate() {
        let v = v.map_or(String::new(), |v| v.to_string());
        csv.push_str(&format!("{}-01,{v}\n", month(i)));
    }
    let present: Vec<usize> = (0..values.len()).filter(|&i| values[i].is_some()).collect();
    let spans: Vec<String> = present
        .windows(2)
        .filter(|w| w[1] > w[0] + 1)
        .map(|w| format!("{}..{}", month(w[0]), month(w[1])))
        .collect();
    assert_eq!(spans.len(), 6);
    let lines = stats(&["line"], &csv);
    assert_eq!(
        lines[1],
        format!("v gaps: {}, +{} more", spans[..5].join(", "), spans.len() - 5)
    );

    // Missing at either end is no gap; each series has a line of its own.
    let csv = "x,a,b\n1,,1\n2,2,\n3,,3\n4,4,4\n5,5,\n";
    let lines = stats(&["line"], csv);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[1], "a gaps: 2..4");
    assert_eq!(lines[3], "b gaps: 1..3");
}

#[test]
fn a_scatter_gives_extremes_and_bands() {
    let points: Vec<(f64, f64)> = (0..40)
        .map(|i| {
            // Nothing falls in the fourth band.
            let x = f64::from(if i < 30 { i * 2 } else { 90 + i - 30 });
            (100.0 + x, f64::from((i * 37) % 41))
        })
        .collect();
    let mut csv = String::from("weight,mpg\n");
    for (x, y) in &points {
        csv.push_str(&format!("{x},{y}\n"));
    }
    let lines = stats(&["scatter"], &csv);
    let at = lines.iter().position(|l| l.starts_with("max ")).unwrap();
    assert!(lines[at - 1].starts_with("mpg: min="), "{lines:?}");

    let mut by_y = points.clone();
    by_y.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut by_x = points.clone();
    by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (low_y, high_y) = (by_y[0], by_y[by_y.len() - 1]);
    let (low_x, high_x) = (by_x[0], by_x[by_x.len() - 1]);
    assert_eq!(
        lines[at..at + 5],
        [
            format!("max mpg={} at weight={}", high_y.1, high_y.0),
            format!("min mpg={} at weight={}", low_y.1, low_y.0),
            format!("max weight={} at mpg={}", high_x.0, high_x.1),
            format!("min weight={} at mpg={}", low_x.0, low_x.1),
            "mpg by weight:".to_string(),
        ]
    );

    let (lo, hi) = (low_x.0, high_x.0);
    let width = (hi - lo) / 5.0;
    let mut expected = Vec::new();
    for band in 0..5 {
        let from = lo + width * f64::from(band);
        let to = from + width;
        let mut ys: Vec<f64> = points
            .iter()
            .filter(|p| p.0 >= from && (p.0 < to || band == 4))
            .map(|p| p.1)
            .collect();
        if ys.is_empty() {
            continue;
        }
        ys.sort_by(f64::total_cmp);
        let n = ys.len();
        let mean = ys.iter().sum::<f64>() / n as f64;
        let median = (ys[(n - 1) / 2] + ys[n / 2]) / 2.0;
        // Edges print with two decimals below 100, one from there; means and
        // medians in full.
        let short = |v: f64| {
            let places = if v >= 100.0 { 1 } else { 2 };
            let text = format!("{v:.places$}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        expected.push(format!(
            "  {}–{}: mean {mean} median {median} n={n}",
            short(from),
            short(to),
        ));
    }
    assert_eq!(expected.len(), 4, "one band is empty");
    assert_eq!(lines[at + 5..], expected);

    // Groups do not split the bands.
    let grouped: String = std::iter::once("weight,mpg,g\n".to_string())
        .chain(
            points
                .iter()
                .enumerate()
                .map(|(i, (x, y))| format!("{x},{y},g{}\n", i % 2)),
        )
        .collect();
    let lines = stats(&["scatter", "-x", "weight", "-y", "mpg", "--by", "g"], &grouped);
    assert_eq!(lines[lines.len() - 4..], expected);
}

#[test]
fn bars_end_with_the_total_and_both_ends() {
    let rows = [("search", 912), ("export", 2875), ("health", 3), ("pay", 1240)];
    let csv = |rows: &[(&str, i64)]| {
        let body: String = rows.iter().map(|(n, v)| format!("{n},{v}\n")).collect();
        format!("name,v\n{body}")
    };
    let total: i64 = rows.iter().map(|r| r.1).sum();
    let high = rows.iter().max_by_key(|r| r.1).unwrap();
    let low = rows.iter().min_by_key(|r| r.1).unwrap();
    // 2,875 of 5,030, to six significant digits.
    let share = "57.1571";
    let lines = stats(&["bar"], &csv(&rows));
    assert_eq!(total, 5030);
    assert_eq!(
        lines.last().unwrap(),
        &format!(
            "total=5,030 largest={} 2,875 ({share}%) smallest={} {}",
            high.0, low.0, low.1
        )
    );

    let lines = stats(&["bar"], &csv(&[("a", 10), ("b", -4)]));
    assert_eq!(lines.last().unwrap(), "total=6 largest=a 10 smallest=b -4");
}

#[test]
fn a_histogram_states_its_spread() {
    let values: Vec<f64> = (1..=21).map(f64::from).collect();
    let body: String = values.iter().map(|v| format!("{v}\n")).collect();
    let lines = stats(&["hist"], &format!("v\n{body}"));
    let n = values.len();
    let mean = values.iter().sum::<f64>() / n as f64;
    // With 21 values the median and p95 fall on the 11th and the 20th.
    assert_eq!(
        lines[0],
        format!(
            "v: n={n} min={} max={} mean={mean} median={} p95={}",
            values[0],
            values[n - 1],
            values[10],
            values[19]
        )
    );
}

#[test]
fn the_scatter_sentence_counts_both_ends() {
    let body: String = (0..60)
        .map(|i| format!("{},{}\n", 700 + i * 27, 500.0 / f64::from(10 + i)))
        .collect();
    let out = trend(
        &["scatter", "--stats", "--format", "text", "-w", "100"],
        &format!("kg,mpg\n{body}"),
    );
    let said: String = out.lines().skip(2).take_while(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    // A fifth of 60 at each end: up to 700 + 11 × 27, and from 700 + 48 × 27.
    let mean = |from: u32, to: u32| (from..to).map(|i| 500.0 / f64::from(10 + i) / 12.0).sum::<f64>();
    let want = format!(
        "mpg averages {:.2} where kg is 997 or less, {:.1} where it is 1,996 or more",
        mean(0, 12),
        mean(48, 60)
    );
    assert_eq!(said, want, "{out}");
}

/// The sentence under a line chart: the lines from the third to the blank one.
fn sentence(args: &[&str], data: &str) -> String {
    let mut all = vec!["line", "--format", "text", "-w", "100"];
    all.extend(args);
    let out = trend(&all, data);
    let lines: Vec<&str> = out.lines().skip(2).take_while(|l| !l.is_empty()).collect();
    lines.join(" ")
}

#[test]
fn stats_give_a_change_of_percents_in_points() {
    let data = "x,rate\n1,4.34\n2,7.00\n3,6.31\n";
    let out = trend(&["line", "--unit", "%", "--stats"], data);
    assert!(out.contains(" change=+1.97 points\n"), "{out}");
    let out = trend(&["line", "--stats"], data);
    assert!(out.contains(" change=+1.97 (+45.3917%)\n"), "{out}");
}

fn curve(ys: &[i32]) -> String {
    let body: String = ys.iter().enumerate().map(|(x, y)| format!("{x},{y}\n")).collect();
    format!("x,v\n{body}")
}

#[test]
fn a_peak_on_a_mark_is_left_out_of_the_sentence() {
    let mut ys = vec![20; 40];
    ys[17] = 500;
    ys[39] = 10;
    let data = curve(&ys);
    // The low is the end: said once, and by the low.
    let short = "v rose from 20 to 500 at 17, then fell to 10";
    let long = "v rose from 20 to 500 at 17, then fell to 10";
    // The automatic note states it, as does the mark asked for.
    assert_eq!(sentence(&["--auto"], &data), short);
    assert_eq!(sentence(&["--auto", "--mark", "max"], &data), short);
    // No mark, or a mark of something else.
    assert_eq!(sentence(&["--auto", "--mark", "none"], &data), long);
    // The end is the low the mark states.
    let other = "v rose from 20 to 500 at 17, then fell to 10";
    assert_eq!(sentence(&["--auto", "--mark", "min"], &data), other);
    // An x with a name of its own says no value.
    assert!(sentence(&["--auto", "--mark", "17=deploy"], &data).starts_with("averaged ") && sentence(&["--auto", "--mark", "17=deploy"], &data).contains(" (deploy) and "));
}

#[test]
fn a_low_on_a_mark_is_left_out_of_the_sentence() {
    let data = curve(&[20, 22, 21, 2, 23, 22, 30]);
    let low_stated = "v fell from 20 to 2 at 3, then rose to 30";
    assert_eq!(sentence(&["--auto", "--mark", "min"], &data), low_stated);
    let long = "v fell from 20 to 2 at 3, then rose to 30";
    assert_eq!(sentence(&["--auto", "--mark", "none"], &data), long);
    let peak_stated = "v fell from 20 to 2 at 3, then rose to 30";
    assert_eq!(sentence(&["--auto", "--mark", "max"], &data), peak_stated);
}

#[test]
fn the_peak_of_several_series_is_said_once() {
    // `b` reaches far enough that the peak of `a` does not lead the sentence.
    let body: String = (0..30)
        .map(|x| format!("{x},{},{}\n", if x == 11 { 900 } else { 40 }, 60 + 20 * x))
        .collect();
    let data = format!("x,a,b\n{body}");
    let said = sentence(&["--unit", "ms", "--mark", "max"], &data);
    assert!(said.starts_with("b ends ") && !said.contains("peak"), "{said}");
    let said = sentence(&["--unit", "ms", "--mark", "none"], &data);
    assert!(said.starts_with("b ends 600 above a: 640 against 40"), "{said}");
}

/// The lines of means `--stats` gives for these rows.
fn period_means(rows: &[(i64, u32, u32, f64)]) -> Vec<String> {
    let mut csv = String::from("day,v\n");
    for (year, month, day, v) in rows {
        csv.push_str(&format!("{year}-{month:02}-{day:02},{v}\n"));
    }
    let mut lines = stats(&["line"], &csv);
    lines.retain(|line| line.contains(" mean by "));
    lines
}

/// `name` and its number, for each entry of a line of means.
fn entries(line: &str) -> Vec<(String, f64)> {
    let (_, listed) = line.split_once(": ").unwrap();
    listed
        .split(", ")
        .map(|entry| {
            let (name, value) = entry.rsplit_once(' ').unwrap();
            (name.to_string(), value.parse().unwrap())
        })
        .collect()
}

/// The mean of the values in the rows `inside` picks.
fn average(rows: &[(i64, u32, u32, f64)], inside: impl Fn(i64, u32) -> bool) -> f64 {
    let values: Vec<f64> = rows.iter().filter(|r| inside(r.0, r.1)).map(|r| r.3).collect();
    values.iter().sum::<f64>() / values.len() as f64
}

const NAMES: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `n` values a month from January of `year`, for `months` months.
fn daily(year: i64, months: u32, n: u32) -> Vec<(i64, u32, u32, f64)> {
    (0..months)
        .flat_map(|m| {
            (1..=n).map(move |day| {
                let v = f64::from((m * 37 + day * 11) % 23) + 0.5 * f64::from(m);
                (year + i64::from(m / 12), m % 12 + 1, day, v)
            })
        })
        .collect()
}

#[test]
fn means_by_month_cover_3_to_24_months_of_4_values() {
    for (months, years_named) in [(3, false), (12, false), (13, true), (24, true)] {
        let rows = daily(2025, months, 5);
        let lines = period_means(&rows);
        let line = lines.iter().find(|l| l.starts_with("v mean by month: ")).unwrap();
        let got = entries(line);
        assert_eq!(got.len(), months as usize, "{line}");
        for (i, (name, value)) in got.iter().enumerate() {
            let (year, month) = (2025 + i as i64 / 12, i as u32 % 12 + 1);
            let want = if years_named {
                format!("{} {year}", NAMES[i % 12])
            } else {
                NAMES[i % 12].to_string()
            };
            assert_eq!(*name, want, "{line}");
            let mean = average(&rows, |y, m| (y, m) == (year, month));
            assert!((value - mean).abs() <= 0.005 + 1e-9, "{name}: {value} {mean}");
        }
    }
    let by_month = |rows: &[(i64, u32, u32, f64)]| {
        period_means(rows).iter().any(|l| l.contains(" by month: "))
    };
    assert!(!by_month(&daily(2025, 2, 20)));
    assert!(!by_month(&daily(2025, 25, 5)));
    assert!(!by_month(&daily(2025, 6, 3)));
    assert!(by_month(&daily(2025, 6, 4)));
    // Numbers on x have no months.
    let lines = stats(&["line"], "x,v\n1,2\n2,3\n3,4\n");
    assert!(lines.iter().all(|l| !l.contains(" mean by ")), "{lines:?}");
}

#[test]
fn means_by_year_list_every_year_up_to_60_and_always_the_first_and_last() {
    for (years, listed) in [(3, 3), (12, 12), (13, 13), (30, 30), (60, 60), (69, 35)] {
        let rows = daily(1950, years * 12, 1);
        let lines = period_means(&rows);
        let line = lines.iter().find(|l| l.starts_with("v mean by year: ")).unwrap();
        let got = entries(line);
        assert_eq!(got.len(), listed, "{years}: {line}");
        assert_eq!(got[0].0, "1950", "{line}");
        assert_eq!(got[got.len() - 1].0, (1950 + years - 1).to_string(), "{line}");
        for (name, value) in &got {
            let year: i64 = name.parse().unwrap();
            let mean = average(&rows, |y, _| y == year);
            assert!((value - mean).abs() <= 0.005 + 1e-9, "{name}: {value} {mean}");
        }
    }
    let by_year = |rows: &[(i64, u32, u32, f64)]| {
        period_means(rows).iter().any(|l| l.contains(" by year: "))
    };
    assert!(!by_year(&daily(1950, 24, 1)));
    assert!(!by_year(&daily(1950, 36, 1)[..11]));
}

/// The value of every bar's line, by name.
fn bar_values(rows: &[(String, String)]) {
    let body: String = rows.iter().map(|(n, v)| format!("{n},{v}\n")).collect();
    let lines = stats(&["bar", "-x", "name", "-y", "v"], &format!("name,v\n{body}"));
    for (name, written) in rows {
        let head = format!("{name}: ");
        let line = lines.iter().find(|l| l.starts_with(&head)).unwrap_or_else(|| panic!("{lines:?}"));
        let got: f64 = line[head.len()..].replace(',', "").parse().unwrap();
        assert_eq!(got, written.parse::<f64>().unwrap(), "{line}");
    }
}

#[test]
fn every_bar_is_quoted_as_the_file_has_it() {
    let uptime = [
        ("api", "99.982"),
        ("web", "99.995"),
        ("search", "99.871"),
        ("billing", "99.964"),
        ("auth", "100"),
        ("exports", "99.743"),
    ];
    bar_values(&uptime.map(|(n, v)| (n.to_string(), v.to_string())));
    let mut seed = 1u64;
    let mut next = move |m: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % m
    };
    for _ in 0..200 {
        let rows: Vec<(String, String)> = (0..2 + next(20))
            .map(|i| {
                let places = next(6) as usize;
                let size = 10u64.pow(next(10) as u32);
                let v = (next(size) as f64 - (size / 4) as f64) / 10f64.powi(places as i32);
                (format!("n{i}"), format!("{v:.places$}"))
            })
            .collect();
        bar_values(&rows);
    }
}

#[test]
fn stats_only_gives_the_lines_stats_adds_and_no_chart() {
    let line = series_csv(&[412, 380, 655, 702].map(Some));
    let bars = "name,n\na,1\na,2\nb,3\n";
    let checks = "run,test,status\n1,a,pass\n2,a,fail\n";
    for (args, data) in [
        (vec!["line"], line.as_str()),
        (vec!["bar"], bars),
        (vec!["checks"], checks),
        (vec!["hist", "--ascii"], line.as_str()),
    ] {
        let with = |flags: &[&str]| trend(&[&args[..], &["-w", "80"], flags].concat(), data);
        let plain = with(&[]);
        let full = with(&["--stats"]);
        let added = full.strip_prefix(&plain).unwrap().strip_prefix('\n').unwrap();
        assert!(!added.is_empty(), "{args:?}");
        assert_eq!(with(&["--stats-only"]), added, "{args:?}");
    }
}

#[test]
fn stats_only_refuses_what_is_not_one_piece_of_text() {
    // `explore` is a word of its own only at the front.
    for extra in [
        &["--follow"][..],
        &["--format", "runs"],
        &["--format", "live"],
        &["explore"],
    ] {
        let mut args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        args.push("--stats-only".to_string());
        let mut reader = "a,b\n1,2\n".as_bytes();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            &args,
            Input { reader: &mut reader, is_terminal: false },
            Output { writer: &mut out, is_terminal: false },
            &mut err,
        );
        assert_eq!(code, 2, "{args:?}");
        assert!(out.is_empty(), "{args:?}");
        assert!(String::from_utf8(err).unwrap().contains("--stats-only"), "{args:?}");
    }
}
