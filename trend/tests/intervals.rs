//! `--ci`: the 95% t interval of each mean, on bars and behind lines. The
//! figures are those of `scipy.stats.t.interval`.
mod forms_help;
use forms_help::draw;

/// Tips: the first is 1.5 1.75 2 2.25 2.5, whose interval is 2 ± 0.4908.
const DAYS: &str = "day,tip\nFri,1.5\nFri,1.75\nFri,2\nFri,2.25\nFri,2.5\nSat,3\nSat,4\nSat,5\nSat,4\nMon,3\nMon,2.5\n";
const BARS: &[&str] = &["bar", "-x", "day", "-y", "tip", "--mean", "--ci", "-w", "90"];

fn line_of<'a>(out: &'a str, start: &str) -> &'a str {
    out.lines().find(|l| l.trim_start().starts_with(start)).unwrap_or_else(|| panic!("{start}\n{out}"))
}

#[test]
fn bars_have_whiskers_and_the_half_beside_the_mean() {
    let out = draw(DAYS, &[BARS, &["--stats"]].concat()).unwrap();
    for (day, said) in [("Fri", "2.00 ± 0.49"), ("Sat", "4.00 ± 1.30")] {
        let line = line_of(&out, &format!("{day}  "));
        assert!(line.contains(said) && line.contains('├') && line.contains('┤'), "{out}");
    }
    // Two rows have none, and are named.
    assert!(!line_of(&out, "Mon  ").contains('±'), "{out}");
    let flat = out.replace('\n', " ");
    assert!(flat.contains("Mon has under 3 rows and none"), "{out}");
    assert!(flat.contains("the two do not overlap") && !flat.contains("significant"), "{out}");
    assert!(out.contains("Fri: mean=2 ci95=1.50919 to 2.49081 n=5"), "{out}");
    assert!(out.contains("Sat: mean=4 ci95=2.70077 to 5.29923 n=4"), "{out}");
}

#[test]
fn a_whisker_covers_the_cells_of_its_ends() {
    let out = draw(DAYS, BARS).unwrap();
    let cell = |line: &str, c: char| line.chars().position(|k| k == c).unwrap() as f64;
    // Sat reaches the right end: 5.299 there and 2.701 at its left.
    let sat = line_of(&out, "Sat  ");
    let zero = cell(sat, '█');
    let per = (cell(sat, '┤') - zero + 1.0) / 5.29923;
    assert!((cell(sat, '├') - zero - 2.70077 * per).abs() <= 1.0, "{out}");
    let fri = line_of(&out, "Fri  ");
    assert!((cell(fri, '├') - zero - 1.50919 * per).abs() <= 1.0, "{out}");
    assert!((cell(fri, '┼') - zero - 2.0 * per).abs() <= 1.0, "{out}");
    assert!((cell(fri, '┤') - zero - 2.49081 * per).abs() <= 1.0, "{out}");
}

#[test]
fn a_whisker_over_zero_leaves_every_label_whole() {
    let csv = "d,v\na,1\na,2\na,4\nb,3\nb,5\nb,4\nc,7\nc,5\nc,9\nd,-3\nd,-5\nd,-1\n";
    let args = ["bar", "-x", "d", "-y", "v", "--mean", "--ci", "-w", "80"];
    let out = draw(csv, &args).unwrap();
    for (name, said) in [("a", "2.333 ± 3.795"), ("b", "4.000 ± 2.484"), ("c", "7.000 ± 4.968"), ("d", "−3.000 ± 4.968")] {
        assert!(out.lines().any(|l| l.starts_with(&format!("{name}  ")) && l.contains(said)), "{said}\n{out}");
    }
    // Plain characters have a sign of their own for it, not a product's.
    let out = draw(csv, &[&args[..], &["--ascii"]].concat()).unwrap();
    assert!(out.contains("7.000 +- 4.968") && out.is_ascii(), "{out}");
}

/// Two groups of five chicks that spread as they grow.
fn chicks() -> String {
    let mut csv = "Time,weight,Diet\n".to_string();
    for (diet, rate) in [("a", 5), ("b", 9)] {
        for chick in 0..5 {
            for time in 0..12 {
                csv += &format!("{time},{},{diet}\n", 40 + time * rate + (chick - 2) * time);
            }
        }
    }
    csv
}

const LINES: &[&str] = &["line", "-x", "Time", "-y", "weight", "--by", "Diet", "-w", "90"];

#[test]
fn a_line_of_means_has_a_band_that_widens() {
    let out = draw(&chicks(), &[LINES, &["--ci", "--stats"]].concat()).unwrap();
    assert!(line_of(&out, "a at 0:").contains("mean=40 ci95=40 to 40 n=5"), "{out}");
    // 11 × 1.96324 each side of the mean.
    assert!(line_of(&out, "a at 11:").contains("mean=95 ci95=73.4043 to 116.596 n=5"), "{out}");
    assert!(line_of(&out, "b at 11:").contains("mean=139 ci95=117.404 to 160.596 n=5"), "{out}");
    let flat = out.replace('\n', " ");
    assert!(flat.contains("mean of 5 rows at each Time, shaded: its 95% interval"), "{out}");
    assert!(flat.contains("intervals at Time 11: the two do not overlap"), "{out}");
    // Shaded cells: many on the right of the plot, none at its left end.
    let shaded = |from: usize, to: usize| {
        let plot = out.lines().take_while(|l| !l.contains('▏') && !l.contains("mean of"));
        plot.flat_map(|l| l.chars().skip(from).take(to - from)).filter(|c| ('\u{2801}'..='\u{28ff}').contains(c)).count()
    };
    assert!(shaded(60, 78) > 3 * shaded(4, 22).max(1), "{out}");
    // Nothing changes unasked.
    assert!(!draw(&chicks(), LINES).unwrap().contains("95% interval"));
}

#[test]
fn it_is_refused_where_there_is_no_mean() {
    let refused = |args: &[&str]| draw(DAYS, args).unwrap_err();
    assert!(refused(&["bar", "-x", "day", "--ci"]).contains("rows are counted here"));
    assert!(refused(&["bar", "-x", "day", "-y", "tip", "--sum", "--ci"]).contains("--ci and --sum"));
    assert!(refused(&["hist", "-y", "tip", "--ci"]).contains("not with hist"));
    assert!(refused(&["line", "-x", "day", "-y", "tip", "--ci"]).contains("needs numbers or times on x"));
    let single = "x,y\n1,2\n2,3\n3,5\n";
    assert!(draw(single, &["line", "-x", "x", "-y", "y", "--ci"]).unwrap_err().contains("3 or more rows"));
}
