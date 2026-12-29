//! `--format live`: what the chats read out under the mouse.

use std::io::Write;
use std::process::{Command, Stdio};

fn live(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--format", "live", "-w", "80"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The units as text, each from its bracket on.
fn units(json: &str) -> Vec<&str> {
    let all = json.split("\"units\":[").nth(1).unwrap();
    let all = &all[..all.find("]]]").map_or(all.len(), |i| i + 2)];
    all.split("]],").collect()
}

#[test]
fn a_bar_says_its_rows_and_every_value() {
    let out = live(&["bar", "-x", "k", "-y", "v"], "k,v\na,1\na,3\nb,8\n");
    assert!(out.contains("\"ys\":[\"v\"]"), "{out}");
    let units = units(&out);
    assert_eq!(units.len(), 2, "{out}");
    // Two rows, each value given.
    assert!(units.iter().any(|u| u.contains("],2,[0,1,3")), "{out}");
    assert!(!out.contains("\"thin\""));
}

#[test]
fn panels_keep_their_rows_apart() {
    let rows: String = (0..40).map(|i| format!("{},{}\n", if i < 30 { "p" } else { "q" }, i)).collect();
    let out = live(&["hist", "-y", "v", "--facet", "g"], &format!("g,v\n{rows}"));
    assert_eq!(out.split("\"areas\":[").nth(1).unwrap().split("]]").next().unwrap().matches('[').count(), 2);
    assert!(out.contains("\"p\"") && out.contains("\"q\""), "{out}");
}

#[test]
fn a_large_file_is_thinned_to_what_a_chat_takes() {
    let rows: String = (0..60_000u64).map(|i| format!("{i},{}\n", i * 7919 % 10_007)).collect();
    let out = live(&["scatter", "-x", "a", "-y", "b"], &format!("a,b\n{rows}"));
    assert!(out.len() <= 95_000 && out.contains("\"thin\":true"), "{}", out.len());
}

#[test]
fn a_kind_without_a_read_out_says_so() {
    // A running total: a column stands for all the rows before it too.
    let out = live(&["line", "-x", "a", "-y", "v", "--cumulative"], "a,v\n1,2\n2,3\n3,5\n");
    assert!(out.contains("\"units\":[]") && out.contains("\"note\":"), "{out}");
}

#[test]
fn both_chats_hold_the_same_code() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let read = |p: &str| std::fs::read_to_string(format!("{root}/{p}"));
    // The crate alone, without the repository around it, has neither.
    if let (Ok(a), Ok(b)) = (read("plugin/hooks/live.ts"), read("pi/live.ts")) {
        assert!(a == b, "copy plugin/hooks/live.ts to pi/live.ts");
    }
}

fn rows_of(json: &str) -> usize {
    // The first number after each unit's list of words.
    let all = json.split("\"units\":[").nth(1).unwrap();
    all.split("],").filter_map(|p| p.split([',', ']']).next()?.parse::<usize>().ok()).sum()
}

#[test]
fn every_point_of_a_density_lies_under_a_cell() {
    let rows: String = (1..=500u64).map(|i| format!("{},{}\n", i * 7919 % 101, i * 104_729 % 97)).collect();
    for extra in [&["density", "-x", "a", "-y", "b"][..], &["density", "-x", "a", "-y", "b", "--where", "a>0", "--where", "b>0", "--log"]] {
        let out = live(extra, &format!("a,b\n{rows}"));
        let kept = (1..=500u64).filter(|i| extra.len() == 5 || i * 7919 % 101 > 0 && i * 104_729 % 97 > 0).count();
        assert_eq!(rows_of(&out), kept, "{extra:?}");
        assert!(out.contains(",1]],"), "painted whole: {extra:?}");
    }
}

#[test]
fn overlapping_density_panels_read_their_own_exact_rows() {
    use trend::data::json::{parse, Json};
    let csv = "a,b,team\n1,1,red\n1,1,red\n1,1,red\n1,1,blue\n1,1,blue\n1,1,\n1,1,(none)\n0,1,red\n1,,blue\n";
    let args = ["density", "-x", "a", "-y", "b", "--by", "team", "--log"];
    let out = live(&args, csv);
    let Json::Object(fields) = parse(&out).unwrap() else { panic!("{out}") };
    let array = |name| {
        let (_, Json::Array(rows)) = fields.iter().find(|(key, _)| key == name).unwrap() else { panic!("{out}") };
        rows
    };
    let areas = array("areas");
    let units = array("units");
    let words = array("words");
    assert_eq!(areas.len(), 4, "{out}");
    assert_eq!(units.len(), 4, "{out}");
    for (i, (group, count)) in [("red", 3.), ("blue", 2.), ("no value", 1.), ("(none)", 1.)].iter().enumerate() {
        let Json::Array(unit) = &units[i] else { panic!("{out}") };
        assert_eq!(unit[0], Json::Num(i as f64), "{out}");
        assert_eq!(unit[6], Json::Num(*count), "{out}");
        let relative = |area: &Json, unit: &Json| {
            let (Json::Array(area), Json::Array(unit)) = (area, unit) else { panic!("{out}") };
            [0, 1].map(|axis| match (&area[axis], &unit[axis + 1]) {
                (Json::Num(start), Json::Num(cell)) => cell - start,
                _ => panic!("{out}"),
            })
        };
        assert_eq!(relative(&areas[i], &units[i]), relative(&areas[0], &units[0]), "{out}");
        let Json::Array(labels) = &unit[5] else { panic!("{out}") };
        assert!(labels.iter().any(|id| match id {
            Json::Num(id) => matches!(&words[*id as usize], Json::Str(word) if word.contains(group)),
            _ => false,
        }), "{group}: {out}");
    }
    assert_eq!(rows_of(&out), 7);
    let capped = live(&[&args[..], &["--top", "2"]].concat(), csv);
    assert_eq!(rows_of(&capped), 5, "{capped}");
}

#[test]
fn a_calendar_is_a_run_of_days() {
    let days: String = (1..=28).map(|d| format!("2026-02-{d:02},{d}\n2026-02-{d:02},1\n")).collect();
    let out = live(&["calendar", "-y", "v"], &format!("day,v\n{days}"));
    assert_eq!(rows_of(&out), 56);
    assert!(out.contains(",3]],") && out.contains("\"ys\":[\"v\"]"), "{out}");
    let at = |d: &str| out.find(d).unwrap();
    assert!(at("2026-02-01") < at("2026-02-02") && at("2026-02-08") < at("2026-02-09"), "{out}");
}

#[test]
fn a_pair_of_a_correlation_says_its_r_and_no_rows() {
    let out = live(&["corr"], "a,b,c\n2,4,9\n5,10,1\n7,14,5\n");
    assert!(out.contains("a and b") && out.contains("r 1\"") && out.contains("\"ys\":[]"), "{out}");
    assert_eq!(rows_of(&out), 0);
}

#[test]
fn the_halves_of_a_violin_keep_to_their_own_rows() {
    let rows: String = (0..80).map(|i| format!("{},{},{}\n", ["n", "s"][i % 2], ["a", "b"][i / 2 % 2], i * 37 % 50)).collect();
    let out = live(&["violin", "-y", "v", "-x", "g", "--by", "h"], &format!("g,h,v\n{rows}"));
    assert_eq!(out.split("\"areas\":[").nth(1).unwrap().split("]]").next().unwrap().matches('[').count(), 4);
    assert_eq!(rows_of(&out), 80);
}
