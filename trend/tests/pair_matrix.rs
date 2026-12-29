//! The scatterplot matrix, read back: its panels, their counts, and what it
//! refuses.

mod forms_help;
use forms_help::draw;
use trend::width::str_width;

/// Three columns that differ in size, with `gone` left out of b.
fn table(gone: &[usize]) -> String {
    let mut csv = "id,a,b,c\n".to_string();
    for i in 0..40 {
        let b = if gone.contains(&i) { String::new() } else { (100 + i * 7 % 40).to_string() };
        csv += &format!("{i},{},{b},{}\n", i % 13, 5000 + i * i);
    }
    csv
}

fn ask(csv: &str, more: &[&str]) -> Result<String, String> {
    draw(csv, &[&["pairs", "--no-summary"], more].concat())
}

/// The lines over the panels: names and counts.
fn heads(out: &str) -> Vec<String> {
    out.lines().filter(|l| l.contains("n ") && l.trim_end().ends_with(char::is_numeric) && !l.contains('▏')).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

#[test]
fn three_columns_make_three_scatters_and_three_named_spreads() {
    let out = ask(&table(&[]), &["-y", "a,b,c"]).unwrap();
    assert_eq!(heads(&out), ["a n 40", "b ↑ n 40 b n 40", "c ↑ n 40 n 40 c n 40"], "{out}");
    let foot: Vec<&str> = out.lines().find(|l| l.contains("a →")).unwrap().split('→').map(str::trim).collect();
    assert_eq!(foot, ["a", "b", "c", ""], "{out}");
}

#[test]
fn the_order_is_the_one_asked_for() {
    for ys in [&["-y", "c,a,b"][..], &["-y", "c", "-y", "a", "-y", "b"]] {
        let out = ask(&table(&[]), ys).unwrap();
        assert_eq!(heads(&out), ["c n 40", "a ↑ n 40 a n 40", "b ↑ n 40 n 40 b n 40"], "{out}");
    }
}

/// The marks of the panels in `lines`, from column `from` to `to`.
fn cut(out: &str, lines: std::ops::Range<usize>, from: usize, to: usize) -> Vec<String> {
    out.lines().skip(lines.start).take(lines.len()).map(|l| l.chars().skip(from).take(to - from).collect()).collect()
}

#[test]
fn a_missing_value_changes_only_the_plots_of_its_column() {
    // Neither the least nor the greatest b goes, so the scales stay.
    let whole = ask(&table(&[]), &["-y", "a,b,c"]).unwrap();
    let holed = ask(&table(&[1, 2, 3]), &["-y", "a,b,c"]).unwrap();
    assert_eq!(heads(&holed), ["a n 40", "b ↑ n 37 b n 37", "c ↑ n 40 n 37 c n 40"], "{holed}");
    assert!(holed.contains("the rows that hold both its columns: 37 to 40 of 40"), "{holed}");
    let line = |out: &str, what: &str| out.lines().position(|l| l.contains(what)).unwrap();
    let (a, b, c, foot) = (line(&whole, "a n 40"), line(&whole, "b ↑"), line(&whole, "c ↑"), line(&whole, "a →"));
    assert_eq!([a, b, c, foot], [line(&holed, "a n 40"), line(&holed, "b ↑"), line(&holed, "c ↑"), line(&holed, "a →")]);
    let (second, third) = {
        let foot = whole.lines().find(|l| l.contains("a →")).unwrap();
        let at = |s: &str| foot.chars().collect::<String>().split(s).next().unwrap().chars().count();
        (at("b →"), at("c →"))
    };
    // a's spread, a with c, and c's spread are the same to the cell.
    assert_eq!(cut(&whole, a..b, 0, 80), cut(&holed, a..b, 0, 80));
    assert_eq!(cut(&whole, c + 1..foot, 0, second), cut(&holed, c + 1..foot, 0, second));
    assert_eq!(cut(&whole, c + 1..foot, third, 80), cut(&holed, c + 1..foot, third, 80));
    // Those of b are not.
    assert_ne!(cut(&whole, b + 1..c, 0, second), cut(&holed, b + 1..c, 0, second));
    assert_ne!(cut(&whole, c + 1..foot, second, third), cut(&holed, c + 1..foot, second, third));
}

#[test]
fn a_pair_that_shares_no_row_is_an_empty_panel() {
    let csv = "a,b,c\n1,,3\n2,,5\n,4,6\n,8,7\n";
    let out = ask(csv, &["-y", "a,b,c"]).unwrap();
    assert_eq!(heads(&out)[1], "b ↑ n 0 b n 2", "{out}");
}

#[test]
fn a_width_without_room_is_refused_with_the_one_that_has_it() {
    for ys in ["a,b", "a,b,c", "a,b,c,id"] {
        let e = match ask(&table(&[]), &["-y", ys, "-w", "40"]) {
            Err(e) => e,
            Ok(out) => {
                assert_eq!(ys, "a,b", "{out}");
                continue;
            }
        };
        let needed = e.split("needs ").nth(1).unwrap().split(' ').next().unwrap();
        let out = ask(&table(&[]), &["-y", ys, "-w", needed]).unwrap();
        assert!(out.lines().all(|l| str_width(l) <= needed.parse().unwrap()), "{out}");
        let under = (needed.parse::<usize>().unwrap() - 1).to_string();
        assert!(ask(&table(&[]), &["-y", ys, "-w", &under]).is_err(), "{ys} {under}");
    }
    let e = ask(&table(&[]), &["-y", "a,b,c", "--height", "12"]).unwrap_err();
    assert!(e.contains("does not fit in --height 12"), "{e}");
}

#[test]
fn a_list_that_cannot_be_drawn_is_refused_not_mended() {
    for (args, why) in [
        (&["-y", "a,b,a"][..], "a is named twice"),
        (&["-y", "a"], "two to four columns, -y names 1"),
        (&["-y", "a,b,c,id,e"], "two to four columns, -y names 5"),
        (&["-y", "a,word"], "it holds text"),
        (&[], "needs its columns named with -y"),
        (&["-x", "a", "-y", "b,c"], "-x does not work with pairs"),
        (&["--by", "word", "-y", "b,c"], "--by does not work with pairs"),
        (&["-y", "a,b", "--top", "3"], "--top does not work with pairs"),
    ] {
        let csv = "id,a,b,c,word,e\n1,2,3,4,x,9\n2,4,1,9,y,8\n3,3,5,2,z,4\n";
        let e = ask(csv, args).unwrap_err();
        assert!(e.contains(why), "{args:?}: {e}");
    }
}
