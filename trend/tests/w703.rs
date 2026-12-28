use std::io::Write;
use std::process::{Command, Stdio};
use trend::scale::{time_ticks, Grain, XScale};
use trend::time::{parse_time, Zone};

fn trend(args: &[&str], input: &str) -> (i32, String, String) {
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
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn fallback_dst_emits_both_instants_in_order() {
    let Ok(zone) = Zone::load("America/New_York") else {
        return;
    };
    let min = parse_time("2025-11-02T04:00:00Z", false).unwrap().ms;
    let max = parse_time("2025-11-02T08:45:00Z", false).unwrap().ms;
    let scale = XScale { min: min as f64, max: max as f64, cells: 70 };
    let ticks = time_ticks(&scale, Grain::Minute, &zone, 75);
    assert!(ticks.windows(2).all(|w| w[0].value < w[1].value), "ticks must be strictly ordered: {ticks:?}");
    let ones: Vec<_> = ticks.iter().filter(|t| t.label == "01:00").collect();
    assert_eq!(ones.len(), 2, "expected two 01:00 ticks across fall-back: {ticks:?}");
    let edt = parse_time("2025-11-02T05:00:00Z", false).unwrap().ms as f64;
    let est = parse_time("2025-11-02T06:00:00Z", false).unwrap().ms as f64;
    assert_eq!(ones[0].value, edt);
    assert_eq!(ones[1].value, est);

    // 30-minute step check: 01:00 EDT, 01:30 EDT, 01:00 EST, 01:30 EST in UTC order.
    let t0 = parse_time("2025-11-02T04:30:00Z", false).unwrap().ms;
    let t1 = parse_time("2025-11-02T06:30:00Z", false).unwrap().ms;
    let fine = XScale { min: t0 as f64, max: t1 as f64, cells: 60 };
    let ticks2 = time_ticks(&fine, Grain::Minute, &zone, 65);
    assert!(ticks2.windows(2).all(|w| w[0].value < w[1].value), "30m ticks must be sorted: {ticks2:?}");
    let one_thirty: Vec<_> = ticks2.iter().filter(|t| t.label == "01:30").collect();
    assert_eq!(one_thirty.len(), 2, "expected two 01:30 ticks: {ticks2:?}");
}

#[test]
fn cli_dst_fallback_non_ascii_and_spring_odd_cell() {
    // Non-ASCII series across fall-back.
    let mut csv = String::from("t,電力消費\n");
    for i in 0..20 {
        let h = 4 + (i * 15) / 60;
        let m = (i * 15) % 60;
        if i == 7 {
            csv.push_str(&format!("2025-11-02T{h:02}:{m:02}:00Z,\n"));
        } else {
            csv.push_str(&format!("2025-11-02T{h:02}:{m:02}:00Z,{}\n", 10 + i));
        }
    }
    let (code, out, err) = trend(&["line", "--tz", "America/New_York", "-w", "80"], &csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("電力消費"), "{out}");
    let axis = out.lines().find(|l| l.contains("00:00") && l.contains("02:00")).expect(&out);
    assert_eq!(axis.matches("01:00").count(), 2, "axis should show 01:00 twice:\n{out}");

    // Spring-forward skipped hour (02:00 does not exist) + missing cell.
    let mut spring = String::from("t,v\n");
    for i in 0..16 {
        let h = 5 + (i * 15) / 60;
        let m = (i * 15) % 60;
        if i == 5 {
            spring.push_str(&format!("2025-03-09T{h:02}:{m:02}:00Z,\n"));
        } else {
            spring.push_str(&format!("2025-03-09T{h:02}:{m:02}:00Z,{}\n", 10 + i));
        }
    }
    let (code, out, err) = trend(&["line", "--tz", "America/New_York", "-w", "80"], &spring);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("02:00"), "spring forward must not show 02:00:\n{out}");
}
