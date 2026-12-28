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
fn binary_sizes_are_numbers_in_the_largest_unit() {
    let (code, out, err) = trend(&["bar", "--stats"], "name,mem\napi,512Mi\nweb,1.5Gi\ndb,256Mi\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("1.5") && out.contains("0.5") && out.contains("0.25"), "{out}");
    assert!(!out.contains("every bar is 1"), "{out}");
    assert!(format!("{out}{err}").contains("mem in Gi"), "{out}{err}");
}
#[test]
fn decimal_sizes_with_a_space_and_bytes() {
    let (code, out, _) = trend(&["bar"], "name\tsize\na\t3 MB\nb\t500 kB\nc\t0 B\n");
    assert_eq!(code, 0);
    assert!(out.contains(" 3") && out.contains("0.5") && !out.contains("every bar is 1"), "{out}");
}
#[test]
fn single_letters_mixed_families_and_one_cell_stay_text() {
    for input in ["name,v\na,450M\nb,12K\n", "name,v\na,1MB\nb,1MiB\n", "name,v\na,1Mi\nb,big\n", "name,v\na,-1Mi\nb,2Mi\n"] {
        let (code, out, _) = trend(&["bar", "-x", "name"], input);
        assert_eq!(code, 0);
        assert!(out.contains("every bar is 1"), "{input}: {out}");
    }
}
#[test]
fn an_odd_cell_leaves_the_whole_column_text() {
    let (_, out, _) = trend(&["bar", "-x", "name"], "name,v\na,1Mi\nb,2Mi\nc,big\n");
    assert!(out.contains("every bar is 1") && !out.contains("in Mi"), "{out}");
    let (_, out, _) = trend(&["bar", "-x", "name"], "name,v\na,1Mi\nb,\n");
    assert!(out.contains("every bar is 1"), "{out}");
}
#[test]
fn sizes_that_name_the_rows_stay_as_written() {
    let (_, out, _) = trend(&["bar"], "size,ms\n1KB,3\n64KB,20\n1MB,60\n");
    assert!(out.contains("64KB") && out.contains("1MB") && !out.contains("0.064"), "{out}");
}
