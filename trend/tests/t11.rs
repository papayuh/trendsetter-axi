use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The number in the row under a label, where the two overlap.
fn under(out: &str, label: &str) -> Option<String> {
    let lines: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
    let word: Vec<char> = label.chars().collect();
    lines.windows(2).find_map(|pair| {
        let at = pair[0].windows(word.len()).position(|w| w == word)?;
        if pair[0].iter().collect::<String>().trim() != label {
            return None;
        }
        let digit = (at..at + word.len()).find(|&x| pair[1].get(x).is_some_and(char::is_ascii_digit))?;
        let from = (0..digit).rev().find(|&x| !pair[1][x].is_ascii_digit()).map_or(0, |x| x + 1);
        Some(pair[1][from..].iter().take_while(|c| c.is_ascii_digit()).collect())
    })
}

#[test]
fn short_series_marks_work_on_unsorted_and_sorted_and_text_axes() {
    let unsorted = "date,v\n\
        2026-01-05,50\n\
        2026-01-01,10\n\
        2026-01-03,30\n\
        2026-01-02,20\n\
        2026-01-04,40\n";
    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "2026-01-03=midway"], unsorted);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("midway"), "{out}");

    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "last"], unsorted);
    assert_eq!(code, 0, "{err}");
    // The latest date, not the last row of the file; its value stands under it.
    assert_eq!(under(&out, "last").as_deref(), Some("50"), "{out}");

    // Sorted series and max/min still work.
    let sorted = "date,v\n2026-01-01,10\n2026-01-02,40\n2026-01-03,20\n2026-01-04,30\n";
    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "max"], sorted);
    assert_eq!(code, 0, "{err}");
    assert_eq!(under(&out, "max").as_deref(), Some("40"), "{out}");

    // Text x axis (seasons) still works in its own order.
    let seasons = "season,v\n2020/21,10\n2021/22,30\n2022/23,20\n2023/24,40\n";
    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "2021/22=strike"], seasons);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("strike"), "{out}");
    // 30 is no peak beside the 40 two seasons later.
    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "2021/22=peak"], seasons);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("highest until 2023/24") && !out.contains("peak"), "{out}");
    let (code, out, err) = run_csv(&["line", "--auto", "--mark", "2023/24=peak"], seasons);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("peak"), "{out}");
}

#[test]
fn a_date_is_not_called_the_peak_where_another_one_is() {
    // 2021/22 holds 30, 2023/24 holds 40.
    let seasons = "season,v\n2020/21,10\n2021/22,30\n2022/23,20\n2023/24,40\n";
    for style in [&["line"][..], &["line", "--style", "stroke"]] {
        for (mark, held) in [("2021/22=peak", false), ("2022/23=low", false), ("2023/24=peak", true), ("2020/21=the low", true), ("2021/22=first peak", true)] {
            let (code, out, err) = run_csv(&[style, &["--mark", mark]].concat(), seasons);
            assert_eq!(code, 0, "{err}");
            let label = mark.split_once('=').unwrap().1;
            assert_eq!(out.contains(label), held, "{mark}\n{out}");
            assert!(!out.contains("averaged") || !held, "{mark}\n{out}");
        }
    }
    let days = "day\n2026-01-01\n2026-01-01\n2026-01-02\n2026-01-03\n2026-01-03\n2026-01-03\n";
    let (code, out, err) = run_csv(&["bar", "--per", "day", "--mark", "2026-01-02=peak"], days);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("peak"), "{out}");
}
