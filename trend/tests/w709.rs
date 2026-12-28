use std::io::Write;
use std::process::{Command, Stdio};
use trend::width::str_width;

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
fn checks_long_run_names_keep_axis_at_width_40() {
    let csv = "test,run,status\n\
        auth_service_test,release-2025-01-01-rc1,pass\n\
        auth_service_test,release-2025-01-02-rc2,fail\n";
    let (code, out, err) = trend(&["checks", "-w", "40"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.lines().all(|l| str_width(l) <= 40), "overflowed width 40:\n{out}");
    assert!(
        out.lines().any(|l| (l.contains('│') || l.contains('▏')) && l.contains("release-")),
        "x-axis dropped all long run labels:\n{out}"
    );
}

#[test]
fn checks_non_ascii_and_odd_cells_at_width_40() {
    let csv = "test,run,status\n\
        認証テスト,本番環境リリース第1回統合テスト確認完了,pass\n\
        認証テスト,本番環境リリース第2回統合テスト確認完了,fail\n\
        決済テスト,本番環境リリース第1回統合テスト確認完了,skip\n\
        決済テスト,本番環境リリース第2回統合テスト確認完了,\n";
    let (code, out, err) = trend(&["checks", "-w", "40"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.lines().all(|l| str_width(l) <= 40), "overflowed width 40:\n{out}");
    assert!(
        out.lines().any(|l| (l.contains('│') || l.contains('▏')) && l.contains("本番")),
        "x-axis dropped long CJK run labels:\n{out}"
    );

    // Later runs should use true cell position (not 2x dot position) for room.
    let multi = "test,run,status\na,r1,pass\na,r2,pass\na,r3,pass\na,release-4,fail\n";
    let (code, out, err) = trend(&["checks", "-w", "60"], multi);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("release-4"), "later run label over-truncated:\n{out}");
}
