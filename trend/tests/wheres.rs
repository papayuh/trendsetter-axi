//! `--where`: the rows kept, the note that counts them, and what is refused.

use std::process::Command;

/// `(exit code, stdout, stderr)` of `trend line` on `csv`.
fn trend(name: &str, csv: &str, args: &[&str]) -> (i32, String, String) {
    // One file name for all charts of a test, so that no title differs.
    let dir = format!("{}/wheres-{name}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/runs.csv");
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "-x", "run", "-y", "ms", "-w", "90"])
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

#[derive(Clone)]
struct Row {
    run: usize,
    status: &'static str,
    code: usize,
    ms: usize,
}

fn rows() -> Vec<Row> {
    let mut seed = 5u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) % n
    };
    (0..260)
        .map(|run| {
            let status = ["passed", "passed", "passed", "failed", "Passed", ""][next(6) as usize];
            Row { run, status, code: next(3) as usize, ms: 100 + next(400) as usize }
        })
        .collect()
}

fn csv_of(rows: &[Row]) -> String {
    let mut csv = String::from("run,status,code,ms\n");
    for r in rows {
        csv.push_str(&format!("{},{},{},{}\n", r.run, r.status, r.code, r.ms));
    }
    csv
}

/// All above the notes, which are the last block of a chart that has any: the
/// one without the ticks of the x axis.
fn chart(out: &str) -> String {
    let lines: Vec<&str> = out.trim_end().lines().collect();
    let gap = lines.iter().rposition(|l| l.trim().is_empty()).unwrap();
    let notes = !lines[gap..].iter().any(|l| l.contains('▏'));
    lines[..if notes { gap } else { lines.len() }].join("\n")
}

/// The chart with `args` is that of a file holding just the rows `keep`
/// accepts, and its note counts them.
#[track_caller]
fn keeps(name: &str, args: &[&str], keep: impl Fn(&Row) -> bool, notes: &[&str]) {
    let all = rows();
    let kept: Vec<Row> = all.iter().filter(|r| keep(r)).cloned().collect();
    assert!(!kept.is_empty() && kept.len() < all.len(), "{}", kept.len());
    let (code, out, err) = trend(name, &csv_of(&all), args);
    assert_eq!(code, 0, "{err}");
    let (code, want, err) = trend(name, &csv_of(&kept), &[]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(chart(&out), chart(&want), "{out}\n{want}");
    let said = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for note in notes {
        assert!(said.contains(note), "{note}: {out}");
    }
}

fn count(keep: impl Fn(&Row) -> bool) -> usize {
    rows().iter().filter(|r| keep(r)).count()
}

#[test]
fn text_is_matched_without_regard_to_case() {
    let passed = |r: &Row| r.status.eq_ignore_ascii_case("passed");
    let note = format!("passed only: {} of 260 rows", count(passed));
    keeps("is", &["--where", "status=PASSED"], passed, &[&note]);
}

#[test]
fn a_condition_can_be_what_a_row_is_not() {
    let other = |r: &Row| !r.status.eq_ignore_ascii_case("passed");
    let note = format!("all but passed: {} of 260 rows", count(other));
    keeps("not", &["--where", "status!=passed"], other, &[&note]);
}

#[test]
fn a_number_column_is_matched_as_numbers() {
    let note = format!("code 2 only: {} of 260 rows", count(|r| r.code == 2));
    keeps("number", &["--where", "code=2.0"], |r| r.code == 2, &[&note]);
}

#[test]
fn an_empty_value_is_a_missing_one() {
    let blank = |r: &Row| r.status.is_empty();
    let note = format!("rows without status only: {} of 260 rows", count(blank));
    keeps("missing", &["--where", "status="], blank, &[&note]);
}

#[test]
fn two_conditions_both_hold() {
    let first = |r: &Row| r.status.eq_ignore_ascii_case("passed");
    let both = |r: &Row| first(r) && r.code != 0;
    let note = format!("passed, code 1 and 2 only: {} of 260 rows", count(both));
    let args = ["--where", "status=passed", "--where", "code!=0"];
    keeps("two", &args, both, &[&note]);
}

#[test]
fn rows_are_kept_before_the_last_are_taken() {
    let passed: Vec<usize> =
        rows().iter().filter(|r| r.status == "failed").map(|r| r.run).collect();
    let from = passed[passed.len() - 20];
    // The last twenty rows of the file hold only a few failed ones.
    assert!(from < 240);
    let keep = move |r: &Row| r.status == "failed" && r.run >= from;
    let args = ["--where", "status=failed", "--last", "20"];
    let note = format!("failed only: {} of 260 rows", passed.len());
    keeps("last", &args, keep, &[&note]);
}

#[track_caller]
fn refused(name: &str, args: &[&str]) -> String {
    let (code, out, err) = trend(name, &csv_of(&rows()), args);
    assert_eq!(code, 2, "{out}{err}");
    assert!(out.is_empty(), "{out}");
    err
}

#[test]
fn a_condition_no_row_meets_names_what_the_column_holds() {
    let err = refused("none", &["--where", "status=pased"]);
    assert!(err.starts_with("trend: no row where status is pased\n"), "{err}");
    let held = err.lines().nth(1).unwrap().trim();
    let held = held.strip_prefix("status holds: ").expect(&err);
    let mut held: Vec<&str> = held.split(", ").collect();
    held.sort_unstable();
    let mut want: Vec<&str> = rows()
        .iter()
        .map(|r| if r.status.is_empty() { "(missing)" } else { r.status })
        .collect();
    want.sort_unstable();
    want.dedup();
    assert_eq!(held, want, "{err}");
}

#[test]
fn an_unknown_column_is_refused_with_the_columns_there_are() {
    let err = refused("column", &["--where", "state=passed"]);
    assert!(err.starts_with("trend: no column 'state'\n"), "{err}");
    for column in ["run", "status", "code", "ms"] {
        assert!(err.lines().skip(1).any(|l| l.contains(column)), "{column}: {err}");
    }
}

#[test]
fn a_condition_without_an_equals_sign_is_refused() {
    let err = refused("bare", &["--where", "status"]);
    assert!(err.starts_with("trend: --where status: no column and value\n"), "{err}");
    assert!(err.contains("--where status=passed"), "{err}");
}
