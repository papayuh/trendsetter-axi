//! Draw through the command line, from a table given as text.
use trend::cli::{run, Input, Output};
pub fn draw(csv: &str, args: &[&str]) -> Result<String, String> {
    let mut all: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    all.insert(1, "-".to_string());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut reader = std::io::Cursor::new(csv.as_bytes().to_vec());
    let code = run(
        &all,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    if code == 0 { Ok(out) } else { Err(err) }
}
