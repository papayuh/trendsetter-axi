use trend::data::{load::parse_str, Kind, Value};

fn names(t: &trend::data::Table) -> Vec<&str> {
    t.columns.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn training_logs_saved_as_txt_and_log_parse_as_logs() {
    let kv: String = (0..30)
        .map(|i| format!("step={i} loss={:.3} lr=0.1\n", 5.0 / (i + 1) as f64))
        .collect();
    let kv_words: String = (0..30)
        .map(|i| {
            format!(
                "epoch {i} finished, loss: {:.3}, took 3 s\n",
                5.0 / (i + 1) as f64
            )
        })
        .collect();
    let stamped: String = (0..30)
        .map(|i| format!("2026-12-25 10:{i:02}:00 INFO request took_ms={}\n", i * 7 % 40))
        .collect();
    let colon: String = (0..30)
        .map(|i| {
            format!(
                "Epoch {i}/30 - loss: {:.4} - acc: {:.3}\n",
                5.0 / (i + 1) as f64,
                i as f64 / 30.0
            )
        })
        .collect();
    let mixed_head = {
        let mut s = String::from("Starting training run\ndevice: cuda\n");
        for i in 0..30 {
            s.push_str(&format!("step {i} loss {:.3}\n", 5.0 / (i + 1) as f64));
        }
        s
    };
    let comma_log: String = (0..30)
        .map(|i| format!("10:{i:02}:00, step={i}, loss={:.3}, ok\n", 5.0 / (i + 1) as f64))
        .collect();
    let comma_words: String = (0..30)
        .map(|i| format!("iter {i}, loss {:.3}, lr 0.01\n", 5.0 / (i + 1) as f64))
        .collect();
    let noise_then_kv = {
        let mut s = String::from("hello, world, this is a, run\n");
        for i in 0..30 {
            s.push_str(&format!("step={i} loss={:.3}\n", 5.0 / (i + 1) as f64));
        }
        s
    };
    let pipe_log: String = (0..30)
        .map(|i| {
            format!(
                "2026-12-25 10:{i:02}:00 | INFO | loss={:.3}\n",
                5.0 / (i + 1) as f64
            )
        })
        .collect();

    for (label, text, want_col) in [
        ("kv", &kv, "loss"),
        ("kv in words", &kv_words, "loss"),
        ("stamped", &stamped, "took_ms"),
        ("colon", &colon, "loss"),
        ("mixed head", &mixed_head, "loss"),
        ("comma log", &comma_log, "loss"),
        ("comma words", &comma_words, "loss"),
        ("noise then kv", &noise_then_kv, "loss"),
        ("pipe log", &pipe_log, "loss"),
    ] {
        for ext in ["txt", "log"] {
            let t = parse_str(text, &format!("case.{ext}"))
                .unwrap_or_else(|e| panic!("{label}.{ext}: {e}"));
            assert!(
                t.log_x.is_some(),
                "{label}.{ext} should parse as a log, got columns {:?}",
                names(&t)
            );
            let col = t
                .columns
                .iter()
                .find(|c| c.name == want_col)
                .unwrap_or_else(|| panic!("{label}.{ext}: missing {want_col} in {:?}", names(&t)));
            assert_eq!(col.kind, Kind::Number, "{label}.{ext} {want_col}");
        }
    }

    // One number per line has no header and no log pairs.
    let one_num: String = (0..30).map(|i| format!("{}\n", i * 7 % 40)).collect();
    for ext in ["txt", "log"] {
        let err = parse_str(&one_num, &format!("nums.{ext}")).unwrap_err();
        assert_eq!(err.message, format!("no values found in nums.{ext}"));
    }
}

#[test]
fn txt_whitespace_table_parses_and_prose_or_chart_is_not_one_column_table() {
    let mut spaces = String::from("step  loss\n");
    for i in 0..30 {
        spaces.push_str(&format!("{i}     {:.3}\n", 5.0 / (i + 1) as f64));
    }
    let t = parse_str(&spaces, "two_col_spaces.txt").expect("two col spaces .txt should parse");
    assert_eq!(names(&t), ["step", "loss"]);
    assert_eq!(t.row_count, 30);
    assert_eq!(t.columns[0].kind, Kind::Number);
    assert_eq!(t.columns[1].values[0], Value::Num(5.0));

    // The same file with .log stays a log (and fails without kv pairs).
    assert!(parse_str(&spaces, "two_col_spaces.log").is_err());

    // Prose and chart pictures saved as .txt must not become a one-column table.
    let prose = "This is a plain paragraph.\nIt has no columns at all.\nJust normal sentences.\n";
    let err = parse_str(prose, "notes.txt").unwrap_err();
    assert_eq!(err.message, "no values found in notes.txt");

    let chart = "\
       Houston Gas Price\n\
    ┌──────────────────────┐\n\
6.0 │       ⢰⡇             │\n\
5.0 │      ⢸⣿⡇            │\n\
    └──────────────────────┘\n";
    let err = parse_str(chart, "chart.txt").unwrap_err();
    assert_eq!(err.message, "no values found in chart.txt");
}
