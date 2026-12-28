use trend::cli::{run, Input, Output};

fn run_tty(args: &[&str], csv: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: false,
        },
        Output {
            writer: &mut out,
            is_terminal: true,
        },
        &mut err,
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn empty_no_color_env_does_not_disable_ansi_on_tty() {
    let csv = "day,v\n2026-01-01,10\n2026-01-02,20\n";
    let prev = std::env::var_os("NO_COLOR");

    unsafe { std::env::set_var("NO_COLOR", ""); }
    let (code1, out1, err1) = run_tty(&["line"], csv);

    unsafe { std::env::set_var("NO_COLOR", "1"); }
    let (code2, out2, err2) = run_tty(&["line"], csv);

    match prev {
        Some(v) => unsafe { std::env::set_var("NO_COLOR", v); },
        None => unsafe { std::env::remove_var("NO_COLOR"); },
    }

    assert_eq!(code1, 0, "{err1}");
    assert!(out1.contains("\x1b["), "empty NO_COLOR should allow ANSI on TTY:\n{out1}");

    assert_eq!(code2, 0, "{err2}");
    assert!(!out2.contains("\x1b["), "NO_COLOR=1 should disable ANSI on TTY:\n{out2}");
}
