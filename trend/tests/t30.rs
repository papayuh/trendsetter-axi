use std::io::Write;
use std::process::{Command, Stdio};

fn run_bytes(args: &[&str], bytes: &[u8]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn encode_utf16(s: &str, le: bool) -> Vec<u8> {
    let mut out = if le { vec![0xFF, 0xFE] } else { vec![0xFE, 0xFF] };
    for u in s.encode_utf16() {
        out.extend_from_slice(&if le { u.to_le_bytes() } else { u.to_be_bytes() });
    }
    out
}

#[test]
fn utf16_le_and_be_with_bom_parse_cleanly_while_utf8_and_latin1_still_work() {
    let csv = "date,city,val\n2026-01-01,München,10\n2026-01-02,Zürich,20\n";

    for (label, le) in [("utf16le", true), ("utf16be", false)] {
        let bytes = encode_utf16(csv, le);
        let (code, out, err) = run_bytes(&["bar", "-x", "city", "-y", "val"], &bytes);
        assert_eq!(code, 0, "{label} stdin failed: {err}");
        assert!(out.contains("München") && out.contains("Zürich"), "{label}: {out}");
        assert!(out.contains("total=30"), "{label}: {out}");
    }

    // Trailing odd byte becomes U+FFFD rather than an ASCII character.
    let mut odd = encode_utf16("city,val\nBerlin,10\nParis", true);
    odd.push(b'X');
    let mut slice = odd.as_slice();
    let table = trend::data::load::read(None, &mut slice).unwrap();
    assert_eq!(table.columns[0].label(1).as_deref(), Some("Paris\u{FFFD}"));

    // Also works from a file on disk.
    let dir = format!("{}/t30", env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/win.csv");
    std::fs::write(&path, encode_utf16(csv, true)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["bar", &path, "-x", "city", "-y", "val", "--color", "never", "--stats"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("total=30"), "{stdout}");

    // Existing behavior: UTF-8 with BOM and invalid UTF-8 fallback still work.
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(csv.as_bytes());
    let (code, out, err) = run_bytes(&["bar", "-x", "city", "-y", "val"], &utf8_bom);
    assert_eq!(code, 0, "utf8 bom: {err}");
    assert!(out.contains("total=30"), "{out}");

    let latin1 = b"city,val\nM\xfcnchen,10\nBerlin,20\n";
    let (code, out, err) = run_bytes(&["bar", "-x", "city", "-y", "val"], latin1);
    assert_eq!(code, 0, "latin1: {err}");
    assert!(out.contains("bytes that are not UTF-8 were replaced"), "{out}");
}
