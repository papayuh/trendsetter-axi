//! Text logs, how a format is chosen, and `--last`.

use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::data::{Kind, Table, Value};
use trend::num::Unit;

fn names(t: &Table) -> Vec<&str> {
    t.columns.iter().map(|c| c.name.as_str()).collect()
}

fn column<'a>(t: &'a Table, name: &str) -> &'a [Value] {
    &t.columns[names(t).iter().position(|n| *n == name).expect(name)].values
}

fn nums(t: &Table, name: &str) -> Vec<Option<f64>> {
    column(t, name)
        .iter()
        .map(|v| match v {
            Value::Num(n) => Some(*n),
            Value::Null => None,
            other => panic!("{name}: {other:?}"),
        })
        .collect()
}

fn log(text: &str) -> Table {
    parse_str(text, "x.log").unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn leading_times() {
    for line in [
        "2026-12-23T10:00:01Z loss=1",
        "2026-12-23 10:00:01 loss=1",
        "2026-12-23T10:00:01.250+02:00 loss=1",
        "2026-12-23 10:00:01 +0200 INFO loss=1",
        "2026-12-23 10:00:01,250 - trainer - loss=1",
        "[2026-12-23 10:00:01] loss=1",
        "[2026-12-23T10:00:01.5Z] INFO: loss: 1",
        "2026-12-23T10:00:01Z: loss=1",
    ] {
        let t = log(line);
        assert_eq!(names(&t)[0], "time", "{line}");
        assert_eq!(t.columns[0].kind, Kind::Time, "{line}");
        assert_eq!(nums(&t, "loss"), [Some(1.0)], "{line}");
        assert!(!names(&t).contains(&"line"));
    }
}

#[test]
fn pair_forms() {
    let t = log("step=1200, loss: 0.532; lr: 3e-4 \"acc\": 0.9, name='run a' tag=\"b\"\n");
    assert_eq!(names(&t), ["line", "step", "loss", "lr", "acc", "name", "tag"]);
    assert_eq!(nums(&t, "step"), [Some(1200.0)]);
    assert_eq!(nums(&t, "loss"), [Some(0.532)]);
    assert_eq!(nums(&t, "lr"), [Some(3e-4)]);
    assert_eq!(column(&t, "name"), [Value::Text("run a".into())]);
    assert_eq!(column(&t, "tag"), [Value::Text("b".into())]);
    let t = log("{\"loss\":0.5,\"train/acc\":1,204} (gpu.0-mem=45%) [eta = 3] --lr=2\n");
    assert_eq!(
        names(&t),
        ["line", "loss", "train/acc", "gpu.0-mem", "eta", "lr"]
    );
    assert_eq!(nums(&t, "train/acc"), [Some(1204.0)]);
    assert_eq!(nums(&t, "gpu.0-mem"), [Some(45.0)]);
    assert_eq!(t.columns[3].unit, Some(Unit::Percent));
    assert_eq!(nums(&t, "eta"), [Some(3.0)]);
    let t = log("INFO: loss: 2 {\"train\": {\"acc\": 1}} shape=[3, 4]\n");
    assert_eq!(names(&t), ["line", "loss", "acc"]);
}

#[test]
fn not_pairs() {
    for line in [
        "see http://host:8080/a?b=1",
        "if a == 3 then",
        "at 12:30:00 nothing",
        "1st=4",
        "epoch 3",
        "key= ",
    ] {
        let e = parse_str(line, "x.log").unwrap_err();
        assert_eq!(e.message, "no values found in x.log", "{line}");
        assert!(e.hints[0].starts_with("a log line needs pairs like loss=0.53"));
    }
}

#[test]
fn word_pairs_units_and_missing_keys() {
    let t = log("epoch 3 step 1200 loss 0.532\r\n\r\nstarting up\r\nepoch 4 step 1300\r\n");
    assert_eq!(names(&t), ["line", "epoch", "step", "loss"]);
    assert_eq!(nums(&t, "line"), [Some(1.0), Some(4.0)]);
    assert_eq!(nums(&t, "epoch"), [Some(3.0), Some(4.0)]);
    assert_eq!(nums(&t, "loss"), [Some(0.532), None]);
    assert_eq!(t.notes, ["1 line of the log holds no value and is no row"]);
    assert_eq!(t.lines, [1, 4]);
    // As in CSV, a unit that is not $ or % makes text.
    let t = log("took=12ms cost=$3\nx\ny\n");
    assert_eq!(column(&t, "took"), [Value::Text("12ms".into())]);
    assert_eq!(t.columns[2].unit, Some(Unit::Prefix('$')));
    assert_eq!(t.notes, ["2 lines of the log hold no value and are no rows"]);
}

#[test]
fn a_time_key_and_mixed_lines() {
    let t = log("2026-12-23T10:00:00Z time=4 v=1\nv=2\n");
    assert_eq!(names(&t), ["time", "time_2", "v"]);
    assert_eq!(column(&t, "time")[1], Value::Null);
    let t = log("ts=2026-12-23T10:00:00Z v=1\n");
    assert_eq!(names(&t), ["ts", "v"]);
    let t = log("line=7 v=1\n");
    assert_eq!(names(&t), ["line_", "line", "v"]);
}

#[test]
fn choosing_the_format() {
    let log_text = "2026-12-23 10:00:00 loss=1\n2026-12-23 10:00:01 loss=2\n";
    for name in ["stdin", "data", "a.log", "a.out", "a.TXT"] {
        assert_eq!(names(&parse_str(log_text, name).unwrap()), ["time", "loss"]);
    }
    let bracket = "[2026-12-23T10:00:00Z] loss=1\n";
    assert_eq!(names(&parse_str(bracket, "stdin").unwrap()), ["time", "loss"]);
    let bare = "Starting the run\nstep=1 loss=2\nstep=2 loss: 1\n";
    assert_eq!(
        names(&parse_str(bare, "stdin").unwrap()),
        ["line", "step", "loss"]
    );
    for json in [
        "{\"loss\": 1}\n{\"loss\": 2}\n",
        "[{\"loss\": 1}, {\"loss\": 2}]",
    ] {
        for name in ["stdin", "x.jsonl"] {
            assert_eq!(names(&parse_str(json, name).unwrap()), ["loss"]);
        }
    }
    for (csv, header) in [
        ("a,b\n1,2\n", ["a", "b"]),
        ("a\tb\n1\t2\n", ["a", "b"]),
        ("name,note\nx,loss=1\ny,loss=2\n", ["name", "note"]),
        ("the name,the note\nx,k: 1\n", ["the name", "the note"]),
    ] {
        assert_eq!(names(&parse_str(csv, "stdin").unwrap()), header, "{csv}");
    }
    // A known extension wins.
    assert_eq!(names(&parse_str("loss=1\n2\n", "x.csv").unwrap()), ["loss=1"]);
}

#[test]
fn a_long_log() {
    let text: String = (0..50_000)
        .map(|i| {
            format!(
                "2026-12-23T10:{:02}:{:02}Z step={i} loss={} lr: 3e-4 status=ok\n",
                i / 60 % 60,
                i % 60,
                1.0 / (i + 1) as f64
            )
        })
        .collect();
    let start = std::time::Instant::now();
    let t = log(&text);
    let took = start.elapsed();
    assert_eq!(t.row_count, 50_000);
    assert_eq!(names(&t), ["time", "step", "loss", "lr", "status"]);
    if !cfg!(debug_assertions) {
        assert!(took.as_secs_f64() < 1.0, "{took:?}");
    }
}

fn trend(args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: false,
        },
        Output {
            writer: &mut out,
            is_terminal: false,
        },
        &mut err,
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn last_rows_on_the_command_line() {
    // Out of order: the last two by time are the 3rd and the 4th.
    let csv = "date,v\n2026-01-03,30\n2026-01-01,10\n2026-01-04,40\n2026-01-02,20\n";
    let (code, out, err) = trend(&["--last", "2", "--stats"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("last 2 of 4 rows"), "{out}");
    assert!(out.contains("v: n=2 first=30 (2026-01-03) min=30 (2026-01-03) max=40 (2026-01-04)"), "{out}");
    // A number x orders; with names only, file order stands.
    let (_, out, _) = trend(&["line", "-x", "a", "--last=2", "--stats"], "a,b\n3,30\n1,10\n2,20\n");
    assert!(out.contains("b: n=2 first=20 (2) min=20 (2) max=30 (3)"), "{out}");
    let (_, out, _) = trend(&["bar", "--last", "2", "--stats"], "n,v\nz,1\na,2\nm,3\n");
    assert!(out.contains("m: 3\na: 2\ntotal=5 largest=m 3 (60%) smallest=a 2"), "{out}");
    // More than there are: nothing changes.
    let (_, out, _) = trend(&["--last", "9"], csv);
    assert!(!out.contains("last 9"), "{out}");
    for bad in ["0", "-3"] {
        let (code, _, err) = trend(&["--last", bad], csv);
        assert_eq!(code, 2);
        assert!(err.starts_with("trend: --last needs at least 1 row"), "{err}");
    }
}

#[test]
fn a_log_draws() {
    let text = "step=1 loss=3\nstep=2 loss=2\nstep=3 loss=1\n";
    let (code, out, err) = trend(&["line", "-y", "loss", "--last", "2"], text);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("last 2 of 3 rows"), "{out}");
}

#[test]
fn a_time_beside_the_line_s_time_is_named_for_its_unit() {
    let text = "2026-12-22 19:00:00 icmp_seq=1 time=18.0 ms\n\
                2026-12-22 19:00:05 icmp_seq=2 time=22.3 ms\n";
    let t = log(text);
    assert_eq!(names(&t), ["time", "icmp_seq", "time_ms"]);
}
