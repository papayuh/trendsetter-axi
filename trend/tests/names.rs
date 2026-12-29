//! A column's name as people write it, in sentences and labels; `--stats` and
//! the values of a `--by` column keep theirs.

fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/names-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "never", "-w", "100"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn underscores_are_spaces_and_the_unit_is_not_said_twice() {
    let csv = "day,used_kWh,sold_kwh\n2026-01-01,5,1\n2026-01-02,7,2\n2026-01-03,12,2\n";
    let out = run("unit", csv, &["--unit", "kWh", "--stats"]);
    let (chart, stats) = out.split_once("used_kWh: n=3").expect(&out);
    // The title, the first line, is the columns' own names.
    let under = chart.split_once('\n').unwrap().1;
    assert!(!under.contains('_') && !under.to_lowercase().contains("used kwh"), "{out}");
    assert!(chart.contains("─ used 12") && chart.contains("sold 2"), "{out}");
    assert!(stats.contains("sold_kwh: n=3"), "{out}");
    // Without a unit the sentence has the name, without its underscore.
    let out = run("none", csv, &[]);
    assert!(out.contains("used kWh went from 5 to 12, sold kwh from 1 to 2"), "{out}");
}

#[test]
fn a_name_of_one_word_and_a_value_of_a_column_stay() {
    let csv = "day,ms\n2026-01-01,5\n2026-01-02,7\n2026-01-03,12\n";
    let out = run("one", csv, &["--auto", "--unit", "ms"]);
    assert!(out.contains("\nrose 140% from 5 to 12"), "{out}");
    let csv = "day,zone,load\n2026-01-01,us_east,5\n2026-01-02,us_east,7\n\
               2026-01-01,eu_west,2\n2026-01-02,eu_west,3\n";
    let out = run("by", csv, &["--auto", "-y", "load", "--by", "zone"]);
    assert!(out.contains("us_east") && out.contains("eu_west"), "{out}");
    assert!(!out.contains("us east"), "{out}");
}

#[test]
fn a_name_never_turns_into_that_of_the_x_column() {
    let csv = "Frame,frame_ms\n1,5\n2,7\n3,12\n";
    let out = run("frame", csv, &["--auto", "--unit", "ms"]);
    assert!(out.contains("\nrose 140% from 5 to 12"), "{out}");
}
