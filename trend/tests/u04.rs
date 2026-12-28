use trend::data::{load::parse_str, Kind, Value};

#[test]
fn psql_aligned_output_parses_cleanly() {
    let psql = "\
   day      | requests | errors | p95_ms \n\
------------+----------+--------+--------\n\
 2026-12-20 |     1240 |     12 |   42.5 \n\
 2026-12-21 |     1580 |      8 |   38.1 \n\
 2026-12-22 |     1410 |     25 |   61.0 \n\
(3 rows)\n";
    let t = parse_str(psql, "stdin").expect("psql table should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["day", "requests", "errors", "p95_ms"]);
    assert_eq!(t.row_count, 3);
    assert_eq!(t.columns[0].kind, Kind::Time);
    assert_eq!(t.columns[1].kind, Kind::Number);
    assert_eq!(t.columns[3].values[2], Value::Num(61.0));
    assert!(t.notes.iter().all(|n| !n.contains("ragged")), "notes: {:?}", t.notes);
}

#[test]
fn markdown_pipe_table_parses_cleanly() {
    let md = "\
| Service | Requests | P95 |\n\
|:--------|---------:|----:|\n\
| auth    | 12000    | 18  |\n\
| billing | 4500     | 42  |\n\
| search  | 31000    | 65  |\n";
    let t = parse_str(md, "stdin").expect("markdown table should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Service", "Requests", "P95"]);
    assert_eq!(t.row_count, 3);
    assert_eq!(t.columns[0].kind, Kind::Text);
    assert_eq!(t.columns[1].kind, Kind::Number);
    assert_eq!(t.columns[2].values[0], Value::Num(18.0));
}

#[test]
fn plain_pipe_csv_still_works() {
    let t = parse_str("region|sales\nnorth|10\nsouth|20\n", "stdin").unwrap();
    assert_eq!(t.row_count, 2);
    assert_eq!(t.columns[1].values[1], Value::Num(20.0));
}
