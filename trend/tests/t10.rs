use std::process::Command;

fn run_files(args: &[&str], files: &[(&str, &str)]) -> (i32, String) {
    let dir = format!("{}/t10-{}", env!("CARGO_TARGET_TMPDIR"), args.join("_").replace(['/', '-'], ""));
    std::fs::create_dir_all(&dir).unwrap();
    let mut resolved = Vec::new();
    for (name, content) in files {
        let p = format!("{dir}/{name}");
        std::fs::write(&p, content).unwrap();
        resolved.push((name.to_string(), p));
    }
    let final_args: Vec<String> = args
        .iter()
        .map(|a| {
            resolved
                .iter()
                .find(|(n, _)| n == a)
                .map_or_else(|| (*a).to_string(), |(_, p)| p.clone())
        })
        .collect();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(&final_args)
        .args(["--color", "never"])
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn per_weekday_or_hour_with_by_gives_specific_error() {
    let csv = "date,svc\n2026-01-01 10:00,api\n2026-01-02 14:00,web\n";
    for period in ["weekday", "hour"] {
        let (code, err) = run_files(
            &["bar", "e.csv", "--per", period, "--by", "svc"],
            &[("e.csv", csv)],
        );
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--by") && err.contains(period), "expected --by/{period} error, got: {err}");
        assert!(!err.contains("bar and a column of times"), "misleading error: {err}");
    }
}

#[test]
fn per_with_vs_reports_flag_conflict() {
    let csv = "date,v\n2026-01-05,10\n2026-02-05,20\n";
    for period in ["month", "weekday"] {
        let (code, err) = run_files(
            &["bar", "a.csv", "--vs", "b.csv", "--per", period],
            &[("a.csv", csv), ("b.csv", csv)],
        );
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--per") && err.contains("--vs"), "expected --per/--vs error for {period}, got: {err}");
        assert!(!err.contains("bar and a column of times"), "misleading error: {err}");
    }
}
