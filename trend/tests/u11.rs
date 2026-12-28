use std::io::Write;
use std::process::{Command, Stdio};
use trend::data::load::parse_str;

#[test]
fn ping_output_with_summary_line_parses_and_plots_cleanly() {
    let ping = "\
PING 1.1.1.1 (1.1.1.1): 56 data bytes\n\
64 bytes from 1.1.1.1: icmp_seq=0 ttl=57 time=11.421 ms\n\
64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=12.083 ms\n\
64 bytes from 1.1.1.1: icmp_seq=2 ttl=57 time=45.910 ms\n\
64 bytes from 1.1.1.1: icmp_seq=3 ttl=57 time=11.890 ms\n\
\n\
--- 1.1.1.1 ping statistics ---\n\
4 packets transmitted, 4 packets received, 0.0% packet loss\n";

    let t = parse_str(ping, "stdin").expect("ping should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(t.row_count, 4, "summary line must not become a row; names={names:?}");
    assert!(!names.contains(&"transmitted"), "bogus column: {names:?}");
    assert!(!names.contains(&"received"), "bogus column: {names:?}");

    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["--color", "never"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(ping.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "trend on ping should succeed, stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn word_pair_logs_without_kv_still_work() {
    let t = parse_str("epoch 1 loss 0.8\nepoch 2 loss 0.4\n", "train.log").unwrap();
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["line", "epoch", "loss"]);
    assert_eq!(t.row_count, 2);
}
