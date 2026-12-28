use std::process::Command;

fn run_file(filename: &str, content: &str, args: &[&str]) -> (i32, String, String) {
    let dir = format!("{}/t01-{}", env!("CARGO_TARGET_TMPDIR"), filename.replace('.', "_"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/{filename}");
    std::fs::write(&path, content).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .arg(&path)
        .args(["--color", "never"])
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn by_period_works_on_tsv_jsonl_json_and_log_inputs() {
    let tsv = "date\tsvc\n\
        2026-01-05\tapi\n2026-01-20\tapi\n2026-01-25\tweb\n\
        2026-02-05\tapi\n2026-02-15\tweb\n2026-02-25\tweb\n\
        2026-03-05\tapi\n2026-03-20\tweb\n";
    let (code, out, err) = run_file("events.tsv", tsv, &["bar", "--by", "svc", "--per", "month"]);
    assert_eq!(code, 0, "tsv failed: {err}");
    assert!(out.contains("api") && out.contains("web"), "{out}");

    let jsonl = "\
        {\"date\":\"2026-01-05\",\"svc\":\"api\"}\n\
        {\"date\":\"2026-01-20\",\"svc\":\"web\"}\n\
        {\"date\":\"2026-02-10\",\"svc\":\"api\"}\n\
        {\"date\":\"2026-02-20\",\"svc\":\"web\"}\n\
        {\"date\":\"2026-03-10\",\"svc\":\"api\"}\n";
    let (code, out, err) = run_file("events.jsonl", jsonl, &["bar", "--by", "svc", "--per", "month"]);
    assert_eq!(code, 0, "jsonl failed: {err}");
    assert!(out.contains("api") && out.contains("web"), "{out}");

    let json = r#"[
        {"date":"2026-01-05","svc":"api","n":10},
        {"date":"2026-02-05","svc":"web","n":20},
        {"date":"2026-03-05","svc":"api","n":30}
    ]"#;
    let (code, out, err) = run_file("events.json", json, &["bar", "--by", "svc", "--per", "month", "-y", "n", "--sum"]);
    assert_eq!(code, 0, "json failed: {err}");
    assert!(out.contains("api") && out.contains("web"), "{out}");

    let log = "\
        2026-01-01 10:00:00 START svc=api\n\
        2026-01-01 11:00:00 STOP svc=web\n\
        2026-01-02 10:00:00 START svc=api\n\
        2026-01-03 10:00:00 STOP svc=web\n";
    let (code, out, err) = run_file("app.log", log, &["bar", "--by", "svc", "--per", "day"]);
    assert_eq!(code, 0, "log failed: {err}");
    assert!(out.contains("api") && out.contains("web"), "{out}");
}
