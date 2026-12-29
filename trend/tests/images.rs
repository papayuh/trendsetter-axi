use std::{fs, path::Path, process::Command};

fn trend(path: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_trend"))
        .args([
            "line",
            "gallery/data/revenue.tsv",
            "--title",
            "Revenue & <cost>",
            "--out",
        ])
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn saves_svg_and_png_without_overwriting() {
    let dir = std::env::temp_dir().join(format!("trend-images-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let svg = dir.join("chart.svg");
    let png = dir.join("chart.png");
    let result = trend(&svg);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("Revenue & <cost>"));
    let text = fs::read_to_string(&svg).unwrap();
    assert!(
        text.starts_with("<svg")
            && text.contains("Revenue &amp; &lt;cost&gt;")
            && text.contains("<rect")
    );
    let result = trend(&png);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(&png).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()) >= 1200);
    assert_eq!(trend(&svg).status.code(), Some(2));
    assert_eq!(fs::read_to_string(&svg).unwrap(), text);
    assert_eq!(trend(&dir.join("chart.jpg")).status.code(), Some(2));
    fs::remove_dir_all(dir).unwrap();
}
