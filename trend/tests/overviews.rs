//! `trend overview`, and what a file passed alone gets where no one chart
//! fits its columns.
mod forms_help;
use forms_help::draw;
use trend::cli::{run, Input, Output};

fn alone(csv: &str, flags: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut reader = std::io::Cursor::new(csv.as_bytes().to_vec());
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// Two columns of names, three of numbers, some of it blank.
fn birds() -> String {
    let rows: String = (0..40)
        .map(|i| {
            let kind = ["Adelie", "Gentoo", "Adelie", "Chinstrap"][i % 4];
            let deck = if i % 4 == 0 { "C" } else { "" };
            format!("{kind},{deck},{},{},{}\n", 30 + i, i % 2, 1000 * (i + 1))
        })
        .collect();
    format!("species,deck,bill_mm,egg,mass_g\n{rows}")
}

fn line<'a>(chart: &'a str, column: &str) -> &'a str {
    chart.lines().find(|l| l.split_whitespace().next() == Some(column) && !l.contains(" has the ")).unwrap_or_else(|| panic!("{column}: {chart}"))
}

#[test]
fn a_file_passed_alone_is_looked_over() {
    let (code, out, err) = alone(&birds(), &["-w", "80"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out, draw(&birds(), &["overview", "-w", "80"]).unwrap());
    assert!(out.contains("40 rows · 5 columns · 1 with missing values"), "{out}");
    assert!(out.contains("deck has the most missing: 30 of 40 rows (75%)."), "{out}");
    assert!(line(&out, "species").ends_with("Adelie 50%, Gentoo 25%, Chinstrap 25%"), "{out}");
    let deck: Vec<&str> = line(&out, "deck").split_whitespace().collect();
    assert_eq!(deck, ["deck", "text", "75%", "C", "100%"]);
    let bill: Vec<&str> = line(&out, "bill_mm").split_whitespace().collect();
    assert_eq!((bill[1], &bill[bill.len() - 3..]), ("number", &["30", "49.5", "69"][..]), "{out}");
    assert!(out.lines().all(|l| l.chars().count() <= 80), "{out}");
}

#[test]
fn what_it_says_to_try_next_draws() {
    let two_names = "a,b\nx,y\nz,w\n".to_string();
    let times = "when,who,n,m\n2026-01-01,a,1,5\n2026-01-02,b,2,3\n2026-01-03,a,4,4\n".to_string();
    for csv in [birds(), two_names, times] {
        let out = draw(&csv, &["overview", "-w", "120"]).unwrap();
        let after = out.split("try next\n").nth(1).unwrap();
        let next: Vec<&str> = after.lines().map(str::trim).filter(|l| l.starts_with("trend ")).collect();
        assert_eq!(next.len(), 2, "{out}");
        for command in next {
            let words: Vec<&str> = command.split(' ').skip(1).collect();
            draw(&csv, &words).unwrap_or_else(|e| panic!("{command}: {e}"));
        }
    }
}

#[test]
fn thirty_columns_then_how_many_more() {
    let head: Vec<String> = (0..34).map(|i| format!("c{i}")).collect();
    let row: Vec<String> = (0..34).map(|i| i.to_string()).collect();
    let csv = format!("{}\n{}\n{}\n", head.join(","), row.join(","), row.join(","));
    let out = draw(&csv, &["overview"]).unwrap();
    assert!(out.contains("4 more columns not shown; --top 34 shows all"), "{out}");
    assert!(out.contains("\nc29 ") && !out.contains("\nc30 "), "{out}");
    assert!(draw(&csv, &["overview", "--top", "34"]).unwrap().contains("\nc33 "));
}

#[test]
fn it_fits_a_narrow_terminal_and_plain_ascii() {
    for width in ["40", "60", "200"] {
        let out = draw(&birds(), &["overview", "-w", width]).unwrap();
        let most: usize = width.parse().unwrap();
        assert!(out.lines().all(|l| l.chars().count() <= most), "{out}");
        assert!(line(&out, "bill_mm").contains("49.5"), "{out}");
    }
    let out = draw(&birds(), &["overview", "--ascii"]).unwrap();
    assert!(out.is_ascii(), "{out}");
}

#[test]
fn a_flag_of_a_chart_keeps_the_error() {
    for flags in [&["--target", "5"][..], &["-y", "bill_mm,egg"], &["--unit", "mm"]] {
        let (code, _, err) = alone(&birds(), flags);
        assert!(code == 2 && err.contains("cannot tell which chart to draw"), "{flags:?} {err}");
    }
    assert!(draw(&birds(), &["overview", "-x", "species"]).unwrap_err().contains("does not take -x"));
}

#[test]
fn stats_give_the_counts() {
    let out = draw(&birds(), &["overview", "--stats"]).unwrap();
    assert!(out.contains("deck: text, n=10, missing=30, different=1, most: C 10"), "{out}");
    assert!(out.contains("bill_mm: number, n=40, missing=0, low=30, median=49.5, high=69, different=40"), "{out}");
}
