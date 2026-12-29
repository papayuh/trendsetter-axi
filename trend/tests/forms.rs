//! What the kinds asked for by name share: hard inputs, widths, themes, and
//! nothing drawn past the edge.

mod forms_help;
use forms_help::draw;
use trend::width::str_width;

/// Tables that ask for trouble: the right columns for every kind.
fn hard() -> Vec<(&'static str, String)> {
    let head = "day,name,to,v,w,open,high,low,close\n";
    let row = |i: usize, name: &str, v: String, w: String| {
        let (y, m, d) = (2024 + i / 336, i / 28 % 12 + 1, i % 28 + 1);
        format!("{y}-{m:02}-{d:02},{name},t{},{v},{w},{},{},{},{}\n", i % 3, 10 + i % 4, 15 + i % 4, 8, 11 + i % 3)
    };
    let table = |n: usize, f: &dyn Fn(usize) -> (String, String, String)| {
        let mut out = head.to_string();
        for i in 0..n {
            let (name, v, w) = f(i);
            out.push_str(&row(i, &name, v, w));
        }
        out
    };
    let s = |v: f64| v.to_string();
    vec![
        ("empty", head.to_string()),
        ("one row", table(1, &|_| ("a".into(), "5".into(), "2".into()))),
        ("all alike", table(40, &|_| ("a".into(), "5".into(), "5".into()))),
        ("all zero", table(40, &|i| (format!("n{}", i % 4), "0".into(), "0".into()))),
        ("blanks", table(60, &|i| (format!("n{}", i % 4), if i % 3 == 0 { String::new() } else { s(i as f64) }, s((i * 7 % 13) as f64)))),
        ("negative", table(60, &|i| (format!("n{}", i % 4), s(-(i as f64) - 1.0), s(-((i * 7 % 13) as f64))))),
        ("both signs", table(60, &|i| (format!("n{}", i % 6), s((i as f64 * 1.7).sin() * 90.0), s((i as f64).cos())))),
        ("thirty groups", table(900, &|i| (format!("group {}", i % 30), s((i * i % 97) as f64), s((i % 11) as f64)))),
        ("long names", table(90, &|i| (format!("a very long name that nobody can fit 日本語 in its place {}", i % 5), s((i % 17) as f64), s(i as f64)))),
        ("huge", table(30, &|i| (format!("n{}", i % 3), if i == 4 { "1e301".into() } else { s(i as f64 * 1e298) }, s(1e-300 * i as f64)))),
        ("tiny", table(30, &|i| (format!("n{}", i % 3), s(i as f64 * 1e-12), s(i as f64 * 1e-9)))),
    ]
}

/// Every kind with the columns of [`hard`].
const KINDS: &[&[&str]] = &[
    &["calendar", "-x", "day", "-y", "v"],
    &["calendar", "-x", "day", "-y", "v", "--mean"],
    &["corr"],
    &["corr", "-y", "v,w,open"],
    &["pairs", "-y", "v,w,open"],
    &["density", "-x", "w", "-y", "v"],
    &["density", "-x", "day", "-y", "v", "--logy"],
    &["candle"],
    &["contour", "-x", "v", "-y", "w"],
    &["cluster", "-x", "name"],
    &["map", "-x", "v", "-y", "w"],
    &["network", "-x", "name", "-y", "to", "-z", "v"],
    &["flow", "-x", "name", "-y", "to", "-z", "v"],
    &["flow", "-x", "name", "-y", "to"],
    &["treemap", "-x", "name", "-y", "v"],
    &["treemap", "-x", "name", "-y", "w", "--by", "to"],
    &["waterfall", "-x", "name", "-y", "v"],
    &["bump", "-x", "to", "--by", "name", "-y", "v"],
    &["bump", "-x", "day", "--by", "name", "-y", "w"],
    &["candle", "-x", "name", "-y", "open,high,low,close"],
];

#[test]
fn hard_tables_are_drawn_within_the_width_or_refused_in_words() {
    // A thread for each table: a thousand charts in all.
    std::thread::scope(|s| {
        for (what, csv) in hard() {
            s.spawn(move || every_way(what, &csv));
        }
    });
}

fn every_way(what: &str, csv: &str) {
    {
        for kind in KINDS.iter().copied().chain([&["contour", "-z", "v"][..], &["surface"][..]]) {
            for width in ["48", "80", "100", "200"] {
                for more in [&[][..], &["--ascii"], &["--color", "always"], &["--theme", "paper", "--color", "always", "--stats"], &["--height", "20"]] {
                    let args = [kind, &["-w", width][..], more].concat();
                    match draw(csv, &args) {
                        Err(e) => assert!(e.starts_with("trend: ") && !e.contains("panicked"), "{what} {args:?}: {e}"),
                        Ok(out) if more.is_empty() || more[0] == "--ascii" => {
                            let most: usize = width.parse().unwrap();
                            for line in out.lines() {
                                assert!(str_width(line) <= most, "{what} {args:?}: {line}");
                            }
                            assert!(!out.contains("NaN") && !out.contains("inf"), "{what} {args:?}\n{out}");
                            if more == ["--ascii"] {
                                assert!(out.chars().all(|c| c.is_ascii() || c.is_alphanumeric()), "{what} {args:?}\n{out}");
                            }
                        }
                        Ok(_) => {}
                    }
                }
            }
        }
    }
}

#[test]
fn a_kind_comes_only_when_asked_for() {
    let (_, csv) = &hard()[6];
    for kind in KINDS {
        let named = draw(csv, kind).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        let mut all: Vec<&str> = kind[1..].to_vec();
        all.insert(0, "line");
        if let Ok(line) = draw(csv, &all) {
            assert_ne!(named, line);
        }
    }
}

#[test]
fn a_flag_of_another_kind_is_refused_by_name() {
    let (_, csv) = &hard()[6];
    let e = draw(csv, &["calendar", "--log"]).unwrap_err();
    assert!(e.contains("--log does not work with calendar"), "{e}");
}

#[test]
fn grids_of_every_shape_draw_at_every_width() {
    let grid = |n: i32, m: i32, h: fn(i32, i32) -> f64| {
        let mut csv = "x,y,h\n".to_string();
        (0..n).for_each(|x| (0..m).filter(|y| x * 7 % 11 != 3 || y % 5 != 2).for_each(|y| csv += &format!("{},{},{}\n", x as f64 * 1.5, y - 3, h(x, y))));
        csv
    };
    for csv in [grid(2, 2, |x, y| (x + y) as f64), grid(40, 3, |x, y| (x * y) as f64 - 20.0), grid(9, 60, |x, y| 1e9 * (x - y) as f64), grid(12, 12, |x, _| -1e-7 * x as f64)] {
        for kind in ["contour", "surface"] {
            for (width, more) in [("48", "--ascii"), ("80", "--stats"), ("100", "--color=always"), ("200", "--no-summary")] {
                let out = draw(&csv, &[kind, "-x", "x", "-y", "y", "-z", "h", "-w", width, more]).unwrap();
                if more != "--color=always" {
                    let wide = out.lines().take_while(|l| !l.contains("n=")).map(|l| l.chars().count()).max().unwrap();
                    assert!(wide <= width.parse().unwrap(), "{wide} of {width}\n{out}");
                }
            }
        }
    }
}
