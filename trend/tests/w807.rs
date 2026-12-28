use std::io::Write;
use std::process::{Command, Stdio};

fn trend(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn bar_mean_prints_row_counts_per_bar_when_counts_differ() {
    let mut csv = String::from("shop,rating\n");
    for _ in 0..12 { csv.push_str("North,4.6\n"); }
    for _ in 0..35 { csv.push_str("South,4.1\n"); }
    for _ in 0..8 { csv.push_str("East,3.5\n"); }
    for _ in 0..20 { csv.push_str("West,2.9\n"); }

    let out = trend(&["bar", "-x", "shop", "-y", "rating", "--mean", "-w", "80"], &csv);
    let north = out.lines().find(|l| l.contains("North") && l.contains("4.6") && !l.contains(" is ")).expect("North bar");
    let south = out.lines().find(|l| l.contains("South") && l.contains("4.1") && !l.contains(" is ")).expect("South bar");
    let east = out.lines().find(|l| l.contains("East") && l.contains("3.5") && !l.contains(" is ")).expect("East bar");
    assert!(north.contains("n=12"), "expected n=12 on North bar:\n{out}");
    assert!(south.contains("n=35"), "expected n=35 on South bar:\n{out}");
    assert!(east.contains("n=8"), "expected n=8 on East bar:\n{out}");
}

#[test]
fn auto_mean_on_close_zoomed_dots_also_prints_counts_when_room() {
    // Ratings 4.3, 4.4, 4.5 (all within 90% of max -> zoomed dots!) with differing counts.
    let mut csv = String::from("cafe,score\n");
    for _ in 0..50 { csv.push_str("Alpha,4.5\n"); }
    for _ in 0..14 { csv.push_str("Beta,4.4\n"); }
    for _ in 0..9 { csv.push_str("Gamma,4.3\n"); }

    let out = trend(&["bar", "-x", "cafe", "-y", "score", "--mean", "-w", "80"], &csv);
    let alpha = out.lines().find(|l| l.contains("Alpha") && l.contains("4.5") && !l.contains(" is ")).expect("Alpha row");
    let beta = out.lines().find(|l| l.contains("Beta") && l.contains("4.4") && !l.contains(" is ")).expect("Beta row");
    assert!(alpha.contains("n=50"), "expected n=50 on Alpha dot row:\n{out}");
    assert!(beta.contains("n=14"), "expected n=14 on Beta dot row:\n{out}");
}

#[test]
fn bar_mean_counts_are_faint_in_runs_format_and_fit_width() {
    let mut csv = String::from("team,ms\n");
    for _ in 0..15 { csv.push_str("api,120\n"); }
    for _ in 0..4 { csv.push_str("web,80\n"); }

    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["bar", "-x", "team", "-y", "ms", "--mean", "--format", "runs", "-w", "80"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned();
    assert!(out.contains("n=15") && out.contains("n=4"), "{out}");

    // Narrow width stays within 40 columns without crashing.
    let narrow = trend(&["bar", "-x", "team", "-y", "ms", "--mean", "-w", "40"], &csv);
    assert!(narrow.lines().all(|l| l.chars().count() <= 40), "{narrow}");
}
