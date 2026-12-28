//! `-y 'a/b'`: a column computed from two others, row by row.

use std::process::Command;

// A ratio is kept to 6 significant digits, as every divided number is.
use trend::num::derived;

/// `(exit code, stdout, stderr)` of `trend` on the files given, the first as
/// its input. Every test has a directory, so that no title differs within one.
fn trend(test: &str, files: &[(&str, &str)], args: &[&str]) -> (i32, String, String) {
    let dir = format!("{}/ratios-{test}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(format!("{dir}/{name}"), text).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .current_dir(&dir)
        .args(args)
        .args(["-w", "90", "--color", "never"])
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

#[track_caller]
fn drawn(test: &str, csv: &str, args: &[&str]) -> String {
    let (code, out, err) = trend(test, &[("data.csv", csv)], args);
    assert_eq!(code, 0, "{err}");
    out
}

/// The number after `key=` on the `--stats` line of `series`.
#[track_caller]
fn stat(out: &str, series: &str, key: &str) -> f64 {
    let line = out
        .lines()
        .find(|l| l.starts_with(&format!("{series}: n=")))
        .unwrap_or_else(|| panic!("no stats of {series}: {out}"));
    let rest = line.split(&format!(" {key}=")).nth(1).unwrap();
    rest.split(' ').next().unwrap().parse().unwrap()
}

#[track_caller]
fn stats_are(out: &str, series: &str, want: &[f64]) {
    let low = want.iter().copied().fold(f64::INFINITY, f64::min);
    let high = want.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(stat(out, series, "n"), want.len() as f64, "{out}");
    assert_eq!(stat(out, series, "first"), want[0], "{out}");
    assert_eq!(stat(out, series, "last"), want[want.len() - 1], "{out}");
    assert_eq!(stat(out, series, "min"), low, "{out}");
    assert_eq!(stat(out, series, "max"), high, "{out}");
}

fn rows() -> Vec<(usize, f64, f64)> {
    (0..40)
        .map(|i| (i, 30.0 + ((i * 17) % 23) as f64 * 1.5, 5.0 + (i % 7) as f64 * 0.25))
        .collect()
}

fn csv(rows: &[(usize, f64, f64)]) -> String {
    let mut out = String::from("day,price,wage\n");
    for (day, price, wage) in rows {
        out.push_str(&format!("{day},{price},{wage}\n"));
    }
    out
}

/// A file that already holds the computed column, under its computed name.
fn ready(name: &str, op: impl Fn(f64, f64) -> f64) -> String {
    let mut out = format!("day,price,wage,{name}\n");
    for (day, price, wage) in rows() {
        out.push_str(&format!("{day},{price},{wage},{}\n", op(price, wage)));
    }
    out
}

#[test]
fn the_ratio_drawn_and_counted_is_that_of_each_row() {
    let args = ["line", "data.csv", "-x", "day", "--stats", "-y"];
    let out = drawn("rows", &csv(&rows()), &[&args[..], &["price/wage"]].concat());
    let want: Vec<f64> = rows().iter().map(|r| derived(r.1 / r.2)).collect();
    stats_are(&out, "price / wage", &want);
    let file = ready("price / wage", |a, b| derived(a / b));
    let same = drawn("rows", &file, &[&args[..], &["price / wage"]].concat());
    assert_eq!(out, same);
}

#[test]
fn every_operator_and_a_number_on_either_side_compute() {
    type Op = fn(f64, f64) -> f64;
    let cases: [(&str, &str, Op); 6] = [
        ("price*wage", "price * wage", |a, b| a * b),
        ("price+wage", "price + wage", |a, b| a + b),
        ("price - wage", "price - wage", |a, b| ((a - b) * 100.0).round() / 100.0),
        ("price/4", "price / 4", |a, _| derived(a / 4.0)),
        ("1000/wage", "1000 / wage", |_, b| derived(1000.0 / b)),
        ("wage*-1", "wage * -1", |_, b| -b),
    ];
    for (asked, name, op) in cases {
        let out = drawn("ops", &csv(&rows()), &["line", "data.csv", "-x", "day", "-y", asked, "--stats"]);
        let want: Vec<f64> = rows().iter().map(|r| op(r.1, r.2)).collect();
        stats_are(&out, name, &want);
    }
}

#[test]
fn every_chart_that_takes_y_draws_a_computed_column() {
    let file = ready("price / wage", |a, b| derived(a / b));
    for args in [
        &["line", "-x", "day"][..],
        &["bar", "-x", "day"],
        &["hist"],
        &["scatter", "-x", "day"],
        &["spark"],
    ] {
        let ask = |y: &str, data: &str| drawn("kinds", data, &[args, &["data.csv", "-y", y]].concat());
        assert_eq!(ask("price/wage", &csv(&rows())), ask("price / wage", &file), "{args:?}");
    }
}

#[test]
fn a_column_named_like_a_computation_is_that_column() {
    let file = "a,b,a/b,in-out\n10,2,100,7\n20,4,200,9\n30,5,300,8\n";
    let out = drawn("literal", file, &["line", "data.csv", "-y", "a/b", "--stats"]);
    stats_are(&out, "a/b", &[100.0, 200.0, 300.0]);
    let out = drawn("literal", file, &["line", "data.csv", "-y", "in-out", "--stats"]);
    stats_are(&out, "in-out", &[7.0, 9.0, 8.0]);
}

#[test]
fn in_minus_out_computes_where_no_column_has_that_name() {
    let file = "t,in,out\n1,10,2\n2,20,4\n3,30,5\n";
    let out = drawn("inout", file, &["line", "data.csv", "-x", "t", "-y", "in-out", "--stats"]);
    stats_are(&out, "in - out", &[8.0, 16.0, 25.0]);
}

#[test]
fn a_name_that_splits_two_ways_or_none_is_an_error_that_shows_the_computed_form() {
    // `a-b-c` is `a` less `b-c`, or `a-b` less `c`.
    let file = "a,b-c,a-b,c\n1,2,3,4\n2,3,4,5\n";
    for y in ["a-b-c", "a/nope", "a/b/c", "1/2"] {
        let (code, _, err) = trend("unsplit", &[("data.csv", file)], &["line", "data.csv", "-y", y]);
        assert_eq!(code, 2, "{y}");
        assert!(err.contains(&format!("no column '{y}'")), "{err}");
        assert!(err.contains("for a ratio pass two existing columns: -y 'A/B'"), "{err}");
    }
}

#[test]
fn a_zero_divisor_and_a_missing_cell_are_gaps_that_the_note_counts() {
    let mut file = String::from("day,price,wage\n");
    let mut want = Vec::new();
    let (mut zero, mut missing) = (0, 0);
    for i in 0..30 {
        let wage = match i {
            4 | 11 => "0".to_string(),
            20 => String::new(),
            _ => "4".to_string(),
        };
        let price = if i == 25 { String::new() } else { (i * 2 + 1).to_string() };
        zero += usize::from(wage == "0");
        missing += usize::from(wage.is_empty() || price.is_empty());
        if !price.is_empty() && wage == "4" {
            want.push((i * 2 + 1) as f64 / 4.0);
        }
        file.push_str(&format!("{i},{price},{wage}\n"));
    }
    let out = drawn("gaps", &file, &["line", "data.csv", "-x", "day", "-y", "price/wage", "--stats"]);
    stats_are(&out, "price / wage", &want);
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let note = format!(
        "{} rows left out: price is missing or wage is 0 or missing",
        zero + missing
    );
    assert!(said.contains(&note), "{note}: {out}");
    // Beside another series the rows are left out of the computed one only.
    let out = drawn("gaps", &file, &["line", "data.csv", "-x", "day", "-y", "price/wage,price"]);
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(said.contains("4 rows left out of price / wage: price is missing"), "{out}");
}

#[test]
fn a_ratio_is_split_by_a_column_and_kept_by_where() {
    let mut file = String::from("day,site,errors,requests\n");
    let mut of = [Vec::new(), Vec::new()];
    for day in 0..20 {
        for (k, site) in ["north", "south"].iter().enumerate() {
            let (errors, requests) = (day * (k + 2) + 1, 100 + day * 7);
            of[k].push(derived(errors as f64 / requests as f64));
            file.push_str(&format!("{day},{site},{errors},{requests}\n"));
        }
    }
    let ask = ["line", "data.csv", "-x", "day", "-y", "errors/requests", "--stats"];
    let out = drawn("by", &file, &[&ask[..], &["--by", "site"]].concat());
    stats_are(&out, "north", &of[0]);
    stats_are(&out, "south", &of[1]);
    let out = drawn("by", &file, &[&ask[..], &["--where", "site=south"]].concat());
    stats_are(&out, "errors / requests", &of[1]);
}

#[test]
fn the_old_file_of_vs_computes_the_same_column() {
    let old: Vec<(usize, f64, f64)> = rows().iter().map(|r| (r.0, r.1 + 3.0, r.2)).collect();
    let mut holed = csv(&old);
    holed = holed.replacen("\n3,", "\n3,9,0\n3,", 1);
    let files = [("data.csv", csv(&rows())), ("old.csv", holed)];
    let files: Vec<(&str, &str)> = files.iter().map(|f| (f.0, f.1.as_str())).collect();
    let args = ["line", "data.csv", "--vs", "old.csv", "-x", "day", "-y", "price/wage", "--stats"];
    let (code, out, err) = trend("vs", &files, &args);
    assert_eq!(code, 0, "{err}");
    let want: Vec<f64> = old.iter().map(|r| derived(r.1 / r.2)).collect();
    stats_are(&out, "before", &want);
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(said.contains("old.csv: 1 row left out: wage is 0"), "{out}");
    let (code, out, err) = trend("vs", &files, &["bar", "data.csv", "--vs", "old.csv", "-x", "day", "-y", "price/wage"]);
    assert_eq!(code, 0, "{err}");
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(said.contains("old.csv: 1 row left out: wage is 0"), "{out}");
}
