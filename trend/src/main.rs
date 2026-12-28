use std::io::{self, IsTerminal, Write};

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let stdin_tty = stdin.is_terminal();
    let stdout_tty = stdout.is_terminal();
    // Not locked: --follow reads it from another thread.
    let mut reader = stdin;
    let mut out = stdout.lock();
    let mut err = io::stderr().lock();
    let code = trend::cli::run_stdin(
        &args,
        trend::cli::Input {
            reader: &mut reader,
            is_terminal: stdin_tty,
        },
        trend::cli::Output {
            writer: &mut out,
            is_terminal: stdout_tty,
        },
        &mut err,
    );
    let _ = out.flush();
    std::process::exit(code);
}
