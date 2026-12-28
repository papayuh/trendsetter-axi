use std::io::Write;
use std::process::{Command, Stdio};

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--color", "never", "--stats"])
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

#[test]
fn pooled_ratio_handles_a_div_b_times_n_and_case_insensitive_names() {
    // Weighted pooled ratio for api: (1+3)/(10+30)*100 = 10; for web: (2+2)/(10+10)*100 = 20.
    // Unweighted mean for api if rows have unequal denominators (1/10=10%, 9/90=10% vs 1/10=10%, 0/90=0% -> pooled 1% vs mean 5%).
    let csv = "\
svc,err,req
api,1,10
api,0,90
web,2,10
web,2,10
";
    for expr in ["100*err/req", "err*100/req", "err/req*100", "ERR/REQ*100", "100*ERR/REQ"] {
        let (code, out, err) = run_csv(&["bar", "-x", "svc", "-y", expr], csv);
        assert_eq!(code, 0, "{expr}: {err}");
        assert!(out.contains("web: 20") && out.contains("api: 1\n"), "{expr} gave wrong pooled ratio:\n{out}");
        assert!(out.contains("added up over 2 rows"), "{expr} did not pool:\n{out}");
    }

    // Plain case-insensitive ratio without multiplier also pools.
    let (code, out, err) = run_csv(&["bar", "-x", "svc", "-y", "ERR/REQ"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("web: 0.2") && out.contains("api: 0.01"), "ERR/REQ did not pool:\n{out}");
    assert!(out.contains("added up over 2 rows"), "{out}");

    // Existing --unit % still works.
    let (code, out, err) = run_csv(&["bar", "-x", "svc", "-y", "err/req", "--unit", "%"], csv);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("web: 20\n") && out.contains("api: 1\n"), "{out}");
}
