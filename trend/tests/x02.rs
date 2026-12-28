use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args).args(["--color", "never"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn mixed_durations_become_the_largest_unit() {
    let (code, out, err) = trend(&["bar"], "name,took\napi,450ms\nweb,1.2s\ndb,80 ms\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("1.2") && out.contains("0.45") && out.contains("0.08"), "{out}");
    assert!(!out.contains("every bar is 1"), "{out}");
    assert!(format!("{out}{err}").contains("took in s"), "{out}{err}");
}
#[test]
fn one_unit_keeps_its_numbers() {
    let (code, out, err) = trend(&["bar"], "name,took\napi,450ms\nweb,120ms\ndb,\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("450") && out.contains("120"), "{out}");
    assert!(format!("{out}{err}").contains("took in ms"), "{out}{err}");
}
#[test]
fn other_words_stay_text() {
    for input in ["name,v\na,5m\nb,2h\n", "name,v\na,5s\nb,soon\n", "name,v\na,1990s\nb,\n", "name,v\na,-5s\nb,3s\n"] {
        let (code, out, _) = trend(&["bar", "-x", "name"], input);
        assert_eq!(code, 0);
        assert!(out.contains("every bar is 1"), "{input}: {out}");
    }
}
#[test]
fn micro_signs_decades_and_a_single_cell() {
    let (_, out, _) = trend(&["bar"], "name,t\na,500µs\nb,2ms\n");
    assert!(out.contains("0.5") && !out.contains("every bar is 1"), "{out}");
    for input in ["name,t\na,1990s\nb,2000s\n", "name,t\na,5s\nb,\n"] {
        let (_, out, _) = trend(&["bar", "-x", "name"], input);
        assert!(out.contains("every bar is 1"), "{input}: {out}");
    }
}
