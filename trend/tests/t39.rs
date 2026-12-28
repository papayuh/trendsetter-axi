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

fn parse_tick_decade(s: &str) -> Option<i32> {
    let s = s.replace(',', "");
    let (num, mult) = if let Some(n) = s.strip_suffix('k') {
        (n, 1e3)
    } else if let Some(n) = s.strip_suffix('M') {
        (n, 1e6)
    } else if let Some(n) = s.strip_suffix('B') {
        (n, 1e9)
    } else if let Some(n) = s.strip_suffix('T') {
        (n, 1e12)
    } else {
        (s.as_str(), 1.0)
    };
    let v: f64 = num.parse::<f64>().ok()? * mult;
    (v > 0.0).then(|| v.log10().round() as i32)
}

#[test]
fn wide_log_range_axis_uses_even_multi_decade_ticks() {
    let csv = "g,v\na,1\na,1e5\na,1e10\nb,1e10\nb,1e15\nb,1e20\n";
    for w in ["40", "60"] {
        let (code, out, err) = run_csv(&["range", "-x", "g", "-y", "v", "-w", w], csv);
        assert_eq!(code, 0, "w={w}: {err}");
        let axis = out.lines().find(|l| l.contains('│')).expect("axis line");
        let decades: Vec<i32> = axis
            .split('│')
            .skip(1)
            .map(|part| part.split_whitespace().next().unwrap_or(""))
            .map(|tok| parse_tick_decade(tok).unwrap_or_else(|| panic!("bad tick {tok:?} in {axis:?}")))
            .collect();
        assert!(decades.len() >= 2, "w={w}: too few ticks in {axis:?}");
        let diffs: Vec<i32> = decades.windows(2).map(|p| p[1] - p[0]).collect();
        assert!(
            diffs.iter().all(|&d| d == diffs[0] && d > 0),
            "w={w}: uneven decade gaps {diffs:?} from {decades:?} in {axis:?}"
        );
    }

    // Existing narrow log range (3 decades) still works cleanly.
    let narrow = "g,v\na,1\na,10\na,100\nb,50\nb,500\nb,1000\n";
    let (code, out, err) = run_csv(&["range", "-x", "g", "-y", "v", "-w", "60"], narrow);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("│1") && out.contains("│100"), "{out}");
}
