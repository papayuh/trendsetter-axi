//! The last look at a finished chart: what a reader would trip over is drawn
//! again, and a headline that leaves out what the chart shows is written anew.

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], csv: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn colour(args: &[&str], csv: &str) -> String {
    run(&[args, &["--color", "always"]].concat(), csv)
}

/// The words of a chart without its colours, on one line.
fn words(out: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in out.chars() {
        match c {
            '\x1b' => inside = true,
            'm' if inside => inside = false,
            _ if inside => {}
            c => text.push(c),
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn day(i: usize) -> String {
    let (mut month, mut day) = (0, i % 365);
    let long = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while day >= long[month] {
        day -= long[month];
        month += 1;
    }
    format!("{}-{:02}-{:02}", 2025 + i / 365, month + 1, day + 1)
}

/// A number between -1 and 1 that looks like chance and is always the same.
fn chance(i: usize, of: usize) -> f64 {
    let v = ((i * 7919 + of * 104_729 + 13) as f64 * 12.9898).sin() * 43_758.545_3;
    2.0 * (v - v.floor()) - 1.0
}

/// Daily values of three places whose years cross.
fn places() -> String {
    let mut csv = "date,city,temp\n".to_string();
    for (k, (name, middle, swing)) in [("Oslo", 7.0, 11.0), ("Lisbon", 17.0, 6.0), ("Perth", 19.0, -6.0)].iter().enumerate() {
        // Warm and cold spells last some days.
        let mut spell = 0.0;
        for i in 0..365 {
            spell = 0.75 * spell + 6.0 * chance(i, k);
            let season = -(2.0 * std::f64::consts::PI * (i as f64 - 15.0) / 365.0).cos();
            csv += &format!("{},{name},{:.1}\n", day(i), middle + swing * season + spell);
        }
    }
    csv
}

#[test]
fn a_thicket_of_daily_lines_is_drawn_as_means() {
    for width in ["66", "80", "150"] {
        for theme in ["ember", "paper"] {
            let out = words(&colour(&["line", "--auto", "-y", "temp", "--by", "city", "-w", width, "--theme", theme], &places()));
            assert!(out.contains("mean of each"), "{width} {theme}: {out}");
            // One last day out of 365 is no answer.
            assert!(!out.contains(" ends highest"), "{width} {theme}: {out}");
            assert!(out.contains(" averages "), "{width} {theme}: {out}");
        }
    }
    // Asked for, every value is drawn.
    let raw = words(&colour(&["line", "--auto", "-y", "temp", "--by", "city", "-w", "80", "--raw"], &places()));
    assert!(!raw.contains("mean of each"), "{raw}");
}

/// Three services, one of which climbs.
fn services(slow: &str) -> String {
    let mut csv = "date,service,ms\n".to_string();
    for (k, name) in ["search", "login", "checkout"].iter().enumerate() {
        for i in 0..30 {
            let rise = if *name == slow { 3.0 * i as f64 } else { 0.0 };
            csv += &format!("{},{name},{:.1}\n", day(i), 100.0 + 20.0 * k as f64 + rise + chance(i, k));
        }
    }
    csv
}

#[test]
fn the_line_that_got_worse_is_lit_and_told() {
    for slow in ["search", "login", "checkout"] {
        let out = colour(&["line", "--auto", "-y", "ms", "--by", "service", "--better", "lower", "-w", "90"], &services(slow));
        assert!(words(&out).contains(&format!("{slow} rose ")), "{}", words(&out));
        assert!(out.contains(&format!("5;214;48;5;234m{slow}")), "{slow} has the first hue: {out}");
    }
    // What the caller asked to lead stays.
    let asked = words(&colour(&["line", "--auto", "-y", "ms", "--by", "service", "--better", "lower", "--lead", "lowest"], &services("login")));
    assert!(asked.contains("search ends lowest"), "{asked}");
}

/// Relative luminance of an xterm colour.
fn light(index: u32) -> f64 {
    let level = [0.0, 95.0, 135.0, 175.0, 215.0, 255.0];
    let (r, g, b) = if index >= 232 {
        let v = f64::from(8 + 10 * (index - 232));
        (v, v, v)
    } else {
        let i = index as usize - 16;
        (level[i / 36], level[i / 6 % 6], level[i % 6])
    };
    let linear = |c: f64| if c / 255.0 <= 0.04045 { c / 255.0 / 12.92 } else { ((c / 255.0 + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

#[test]
fn every_name_stands_out_from_its_ground() {
    for theme in ["ember", "ink", "paper"] {
        let out = colour(&["line", "-y", "ms", "--by", "service", "--better", "lower", "--theme", theme], &services("login"));
        for part in out.split("\x1b[").filter(|p| p.contains('m')) {
            let (codes, text) = part.split_once('m').unwrap();
            let of = |start: &str| codes.split_once(start).map(|c| c.1.split(';').next().unwrap().parse::<u32>().unwrap());
            let (Some(ink), Some(ground)) = (of("38;5;"), of("48;5;")) else { continue };
            if text.chars().any(char::is_alphanumeric) {
                let (a, b) = (light(ink), light(ground));
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(contrast >= 3.0, "{theme} {ink} on {ground}: {contrast:.1} for {text}");
            }
        }
    }
}

#[test]
fn a_headline_does_not_pass_over_a_peak() {
    let mut csv = "game,rating\n".to_string();
    for i in 0..400 {
        let t = i as f64;
        let v = if i < 200 { 1191.0 + 2.3 * t } else if i < 307 { 1651.0 - 1.7 * (t - 200.0) } else { 1469.0 + 0.9 * (t - 307.0) };
        csv += &format!("{},{v:.0}\n", i + 1);
    }
    for mark in [&[][..], &["--mark", "max"], &["--mark", "min"], &["--mark", "last"]] {
        let out = words(&colour(&[&["line", "--auto", "-x", "game", "-y", "rating", "-w", "100"], mark].concat(), &csv));
        assert!(out.contains("1,651"), "{mark:?}: {out}");
    }
}

#[test]
fn a_count_beside_its_whole_is_told_as_a_share_too() {
    let csv = "test,failures,runs\nupload,41,2000\nlogin,30,1000\nsync,12,60\nexport,4,900\n";
    let out = words(&colour(&["bar", "-x", "test", "-y", "failures"], csv));
    assert!(out.contains("as a share of runs, sync is highest: 20%"), "{out}");
    // The same name leads both ways: nothing to add.
    let same = "test,failures,runs\nupload,41,200\nlogin,30,1000\nsync,2,60\nexport,4,900\n";
    let out = words(&colour(&["bar", "-x", "test", "-y", "failures"], same));
    assert!(!out.contains("as a share of"), "{out}");
}

/// Hundreds of random questions, drawn, and read by a counter that shares no
/// code with the program (`eye/count.py`; more by hand).
#[test]
fn few_of_many_charts_have_a_fault() {
    let count = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/eye/count.py");
    let out = match Command::new("python3").args([count, env!("CARGO_BIN_EXE_trend"), "240", "5000"]).output() {
        Ok(out) => out,
        // No Python here: nothing to count with.
        Err(_) => return,
    };
    let said = String::from_utf8_lossy(&out.stdout);
    let faults = said.split("charts, ").nth(1).and_then(|s| s.split(' ').next()?.parse::<usize>().ok());
    assert!(faults.is_some_and(|n| n <= 8), "{said}{}", String::from_utf8_lossy(&out.stderr));
}
