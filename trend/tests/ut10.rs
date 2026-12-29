//! A few bad cells do not stop a chart, and codes for missing can be named.
mod forms_help;
use forms_help::draw;

/// 40 temperatures with two words among them; `more` replaces the last ones.
fn temps(more: &[&str]) -> String {
    let mut cells: Vec<String> = (0..40).map(|i| (60 + i * 7 % 30).to_string()).collect();
    cells[8] = "sixty".to_string();
    cells[12] = " 66 F".to_string();
    let n = cells.len();
    for (i, m) in more.iter().enumerate() {
        cells[n - 1 - i] = m.to_string();
    }
    cells.iter().enumerate().fold("day,Temp\n".to_string(), |s, (i, c)| s + &format!("{},{c}\n", i + 1))
}

const LEFT: &str = "2 cells are not numbers, left out: 'sixty' (line 10), ' 66 F' (line 14)";

/// The text with its line breaks as spaces.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_few_words_are_left_out_and_named() {
    for args in [&["hist", "-y", "Temp"][..], &["line", "-x", "day", "-y", "Temp"], &["scatter", "-x", "Temp", "-y", "day"], &["fit", "-x", "day", "-y", "Temp"]] {
        let out = draw(&temps(&[]), args).unwrap();
        assert!(flat(&out).contains(&flat(LEFT)), "{args:?}\n{out}");
    }
}

#[test]
fn more_than_a_few_are_refused() {
    let err = draw(&temps(&["x", "y", "z"]), &["hist", "-y", "Temp"]).unwrap_err();
    assert!(err.contains("'Temp' is not numeric") && err.contains("--na VALUE"), "{err}");
    // Few numbers prove nothing.
    let short = "a,v\n1,2\n2,oops\n3,4\n";
    assert!(draw(short, &["line", "-x", "a", "-y", "v"]).unwrap_err().contains("not numeric"));
    let ids: String = (0..60).map(|i| if i % 3 == 0 { format!("{i},{i}\n") } else { format!("{i},K{i}\n") }).collect();
    assert!(draw(&format!("n,ref\n{ids}"), &["line", "-x", "n", "-y", "ref"]).is_err());
}

#[test]
fn a_named_code_is_missing() {
    let csv = temps(&["-999", "?"]).replace("sixty", "61").replace(" 66 F", "62");
    let out = draw(&csv, &["line", "-x", "day", "-y", "Temp", "--na", "-999", "--na", "?", "--stats"]).unwrap();
    assert!(out.contains("Temp: n=38 ") && !out.contains("−999"), "{out}");
    assert!(flat(&out).contains("1 cell is -999: read as missing") && flat(&out).contains("1 cell is ?: read as missing"), "{out}");
    let typo = draw(&csv, &["line", "-x", "day", "-y", "Temp", "--na=-998"]).unwrap();
    assert!(flat(&typo).contains("no cell is -998"), "{typo}");
}

#[test]
fn a_likely_code_is_pointed_out_and_kept() {
    for args in [&["line", "-x", "day", "-y", "Temp"][..], &["line"], &["hist", "-y", "Temp"]] {
        let csv = temps(&["-999"]).replace("sixty", "61").replace(" 66 F", "62");
        let out = draw(&csv, args).unwrap();
        assert!(flat(&out).contains("Temp is -999 in 1 row, far below its other values: if that means missing, add --na -999"), "{out}");
    }
    // One of many low values is no code.
    let cold = "x,v\n1,-120\n2,-99\n3,-80\n4,-60\n5,-70\n6,-20\n7,5\n";
    assert!(!draw(cold, &["line", "-x", "x", "-y", "v"]).unwrap().contains("--na"));
}
