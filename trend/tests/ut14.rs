//! Lines of a table without an x stand on its row numbers.
mod forms_help;
use forms_help::draw;

fn wide(names: &str) -> String {
    (0..50).fold(format!("{names}\n"), |s, i| s + &format!("{},{}\n", 100 + i * 7 % 11, 50 + i * 5 % 13))
}

#[test]
fn rows_are_counted_from_one() {
    let csv = wide("dax,smi");
    for args in [&["line"][..], &["line", "-y", "dax,smi"], &["line", "-x", "row", "-y", "dax,smi"]] {
        let out = draw(&csv, args).unwrap();
        assert!(out.contains("row 1 – 50 · x is the row number"), "{args:?}\n{out}");
        assert!(out.contains("dax") && out.contains("smi"), "{out}");
    }
}

#[test]
fn a_column_called_row_is_the_files_own() {
    let out = draw("row,v\n5,1\n9,2\n12,4\n", &["line", "-x", "row", "-y", "v"]).unwrap();
    assert!(out.contains("row 5 – 12") && !out.contains("row number"), "{out}");
}

#[test]
fn the_kind_is_picked_as_before() {
    // Three numbers and no x: nothing says that these are lines.
    let csv = (0..9).fold("a,b,c\n".to_string(), |s, i| s + &format!("{},{},{}\n", i * 7 % 5, i * 3 % 4, i * 5 % 7));
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut reader = csv.as_bytes();
    let code = trend::cli::run(
        &["-".to_string()],
        trend::cli::Input { reader: &mut reader, is_terminal: false },
        trend::cli::Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    // So all of the file is shown, a line for each column, and no line chart.
    let out = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    assert!(out.contains("9 rows · 3 columns") && !out.contains("row number"), "{out}");
}
