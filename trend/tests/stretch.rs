//! A stretch of a lone series that stands at another level than all the rest is
//! told first: its mean, from when to when, and the mean of the rest.

/// 300 rows about 20, those from 150 to 179 about 60.
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

fn slow() -> String {
    let mut csv = String::from("frame,frame_ms\n");
    for i in 0..300 {
        let level = if (150..180).contains(&i) { 60 } else { 20 };
        csv.push_str(&format!("{i},{}\n", level + i * 7 % 5));
    }
    csv
}

fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/stretch-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    text(&path, args)
}

fn text(path: &str, args: &[&str]) -> String {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", path, "--color", "never"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_sentence_leads_with_the_stretch_and_stats_says_it() {
    // Each five rows hold 0 to 4 once, so the means are 62 and 22.
    let out = flat(&run("slow", &slow(), &["-w", "116", "--stats"]));
    assert!(out.contains("frame ms averages 62 from frame 150 to 179 and 22 before and after"), "{out}");
    let line = "stretch: mean 62 from 150 to 179 (30 rows), 22 over the other 270: 22 before, 22 after";
    assert!(out.contains(line), "{out}");
}

#[test]
fn none_on_a_log_scale_or_beside_another_series() {
    let out = run("log", &slow(), &["--log", "--stats"]);
    assert!(!out.contains("before and after") && !out.contains("stretch:"), "{out}");
    let two: String = slow().lines().map(|l| format!("{l},{}\n", l.split(',').nth(1).unwrap())).collect();
    let two = two.replacen("frame_ms,frame_ms", "frame_ms,again", 1);
    let out = run("two", &two, &["--stats"]);
    assert!(!out.contains("before and after") && !out.contains("stretch:"), "{out}");
}

/// Files of pings and frame times; the means were worked out from them by
/// hand.
#[test]
fn the_slow_stretches_of_the_ping_and_frame_files() {
    let ping = format!("{DATA}/ping.csv");
    let out = flat(&text(&ping, &["-x", "at", "-y", "latency_ms", "--unit", "ms", "-w", "116", "--stats"]));
    let said = "latency averages 189.8 from 20:14:05 to 20:31:55 and 23.79 before and after";
    assert!(out.contains(said), "{out}");
    let line = "stretch: mean 189.75 from 2026-12-22T20:14:05 to 2026-12-22T20:31:55 (157 rows), \
                23.79 over the other 1,939: 23.69 before, 23.87 after";
    assert!(out.contains(line), "{out}");
    let frames = format!("{DATA}/frametimes.csv");
    let out = flat(&text(&frames, &["-x", "frame", "-y", "frame_ms", "--unit", "ms", "-w", "76", "--stats"]));
    let said = "frame ms averages 27.15 from frame 2101 to 2400 and 16.51 before and after";
    assert!(out.contains(said), "{out}");
    let line = "stretch: mean 27.146 from 2101 to 2400 (300 rows), 16.51 over the other 3,300: 16.554 before, 16.432 after";
    assert!(out.contains(line), "{out}");
    let housing = format!("{DATA}/starts.csv");
    let out = text(&housing, &["-w", "116", "--stats"]);
    assert!(!out.contains("stretch:"), "{out}");
}

/// Before and after are one figure only where the two means agree within a
/// tenth; a stretch is the last thing a narrow chart gives up.
#[test]
fn two_means_where_before_and_after_differ_and_the_stretch_survives_narrow() {
    let csv: String = (0..300)
        .map(|i| {
            let level = if (150..180).contains(&i) { 60 } else if i < 150 { 24 } else { 20 };
            format!("{i},{}\n", level + i * 7 % 5)
        })
        .collect();
    let out = flat(&run("uneven", &format!("frame,frame_ms\n{csv}"), &["-w", "116"]));
    assert!(out.contains("from frame 150 to 179 and 26 before, 22 after"), "{out}");
    let ping = format!("{DATA}/ping.csv");
    for width in ["48", "64", "76"] {
        let out = flat(&text(&ping, &["-x", "at", "-y", "latency_ms", "--unit", "ms", "-w", width]));
        let said = "latency averages 189.8 from 20:14:05 to 20:31:55 and 23.79 before and after";
        assert!(out.contains(said), "{width}: {out}");
    }
    let out = flat(&text(&format!("{DATA}/pageviews.csv"), &["-w", "100", "--stats"]));
    assert!(out.contains("and 10,419 before, 3,493 after"), "{out}");
}
