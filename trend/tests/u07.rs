use trend::data::{load::parse_str, Kind, Value};

#[test]
fn spreadsheet_and_bank_title_rows_above_header_are_skipped() {
    let padded = "\
Quarterly Revenue Report,,,\n\
Prepared for Board Meeting,,,\n\
,,,\n\
Month,Revenue,Expenses,Profit\n\
2026-01,120000,80000,40000\n\
2026-02,135000,82000,53000\n";
    let t = parse_str(padded, "report.csv").expect("padded title csv should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Month", "Revenue", "Expenses", "Profit"]);
    assert_eq!(t.row_count, 2);
    assert_eq!(t.columns[0].kind, Kind::Time);
    assert_eq!(t.columns[1].values[1], Value::Num(135000.0));

    let bank = "\
Account: Checking ****1234\n\
Period: 2026-12-01 to 2026-12-25\n\
\n\
Date,Description,Amount,Balance\n\
2026-12-01,Deposit,\"$3,500.00\",\"$5,200.00\"\n\
2026-12-03,Grocery,\"($142.35)\",\"$5,057.65\"\n";
    let t2 = parse_str(bank, "bank.csv").expect("bank csv should parse");
    let names2: Vec<&str> = t2.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names2, ["Date", "Description", "Amount", "Balance"]);
    assert_eq!(t2.row_count, 2);
    assert_eq!(t2.columns[2].values[1], Value::Num(-142.35));

    let semi = "Export 2026\nregion;sales\nnorth;10\nsouth;20\n";
    let t3 = parse_str(semi, "eu.csv").expect("semicolon csv after title should sniff");
    assert_eq!(t3.columns.len(), 2);
    assert_eq!(t3.columns[1].values[1], Value::Num(20.0));
}

#[test]
fn single_column_csv_unchanged() {
    let t = parse_str("latency\n10\n20\n30\n", "one.csv").unwrap();
    assert_eq!(t.columns.len(), 1);
    assert_eq!(t.columns[0].name, "latency");
    assert_eq!(t.row_count, 3);
}
