use std::io::Write;
use std::process::{Command, Stdio};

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
fn timeline_and_checks_accept_explicit_y() {
    let tl = "task,start,end\nbuild,2025-01-01T10:00:00Z,2025-01-01T10:05:00Z\ntest,2025-01-01T10:05:00Z,2025-01-01T10:12:00Z\n";
    let (code, out, err) = trend(&["timeline", "-x", "task", "-y", "start,end", "-w", "60"], tl);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("build") && out.contains("test") && out.contains("7m 00s"), "{out}");

    let ck = "test,run,status\nauth,1,pass\nauth,2,fail\npay,1,pass\npay,2,pass\n";
    let (code, out, err) = trend(&["checks", "-x", "test", "-y", "run,status", "-w", "60"], ck);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("auth") && out.contains("pay") && out.contains("1 of 2"), "{out}");
}

#[test]
fn non_ascii_headers_work_with_explicit_y() {
    let tl = "タスク,開始,終了\n設計レビュー,2025-01-01T10:00:00Z,2025-01-01T10:05:00Z\n実装工程,2025-01-01T10:05:00Z,2025-01-01T10:15:00Z\n";
    let (code, out, err) = trend(&["timeline", "-x", "タスク", "-y", "開始,終了", "-w", "60"], tl);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("設計レビュー") && out.contains("実装工程"), "{out}");

    let ck = "テスト,回,状態\n認証確認,1,pass\n認証確認,2,fail\n決済確認,1,pass\n決済確認,2,pass\n";
    let (code, out, err) = trend(&["checks", "-x", "テスト", "-y", "回,状態", "-w", "60"], ck);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("認証確認") && out.contains("決済確認"), "{out}");
}

#[test]
fn odd_cells_and_invalid_columns_handled() {
    // Missing end (still running) and backward end < start in timeline.
    let tl = "task,start,end\ngood,2025-01-01T10:00:00Z,2025-01-01T10:10:00Z\nbad,2025-01-01T10:10:00Z,2025-01-01T10:05:00Z\nopen,2025-01-01T10:02:00Z,\n";
    let (code, out, err) = trend(&["timeline", "-x", "task", "-y", "start,end", "-w", "60"], tl);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("good"), "{out}");

    // Empty status cell and skip status in checks.
    let ck = "test,run,status\na,1,pass\na,2,\nb,1,skip\nb,2,fail\n";
    let (code, out, err) = trend(&["checks", "-x", "test", "-y", "run,status", "-w", "60"], ck);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("a") && out.contains("b"), "{out}");

    // Invalid: text column as timeline start still fails cleanly.
    let (code, _, _) = trend(&["timeline", "-x", "task", "-y", "task,end"], tl);
    assert_eq!(code, 2);

    // Existing: line -y time column still fails with holds times.
    let (code, _, err) = trend(&["line", "-y", "start"], tl);
    assert_eq!(code, 2);
    assert!(err.contains("holds times, not numbers"), "{err}");
}
