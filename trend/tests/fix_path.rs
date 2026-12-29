//! A path is told through its turns, never up to the bottom of a slump.

use std::process::Command;

fn draw(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/path-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args([args[0], &path, "--color", "never"]).args(&args[1..]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The rows between the title's own and the plot.
fn head(out: &str) -> String {
    out.split("\n\n").next().unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Straight runs through the corners, a row for every whole x.
fn legs(corners: &[(usize, f64)]) -> String {
    let mut csv = String::from("game,rating\n");
    for w in corners.windows(2) {
        let ((a, u), (b, v)) = (w[0], w[1]);
        for i in a..b {
            csv.push_str(&format!("{i},{}\n", (u + (v - u) * (i - a) as f64 / (b - a) as f64).round()));
        }
    }
    let end = corners[corners.len() - 1];
    csv + &format!("{},{}\n", end.0, end.1)
}

#[test]
fn a_climb_is_never_told_up_to_the_bottom_of_a_slump() {
    let csv = legs(&[(1, 1191.0), (90, 1420.0), (120, 1310.0), (210, 1660.0), (307, 1480.0), (350, 1590.0), (400, 1505.0)]);
    for mark in [&[][..], &["--mark", "max"], &["--mark", "min", "--mark", "max"], &["--mark", "210=best day"]] {
        for width in ["60", "80", "120", "200"] {
            let out = draw("slump", &csv, &[&["line", "-x", "game", "-y", "rating", "-w", width], mark].concat());
            let said = head(&out);
            assert!(!said.contains("to 1,480 at 307,") && !said.contains("to 1,480 at 307 and") || said.contains("1,660"), "{mark:?}\n{out}");
            assert!(!said.contains("rose from 1,191 at 1 to 1,480"), "{out}");
            assert!(!said.contains("among other turns"), "{out}");
        }
    }
    let out = draw("slump", &csv, &["line", "--auto", "-x", "game", "-y", "rating", "-w", "120", "--mark", "max"]);
    assert!(head(&out).contains("rose from 1,191 at 1 to 1,660 at 210"), "{out}");
}

/// The leg to 66 passed 1,359 on its way to 1,235.
#[test]
fn a_leg_ends_at_the_furthest_value_it_reached() {
    let csv = legs(&[(1, 1191.0), (63, 1359.0), (66, 1235.0), (106, 1480.0), (204, 1366.0), (400, 1611.0)]);
    let out = draw("leg", &csv, &["line", "-x", "game", "-y", "rating", "-w", "80", "--mark", "max"]);
    assert!(!head(&out).contains("1,235 at 66") && !head(&out).contains("to 1,366 at 204,"), "{out}");
}
