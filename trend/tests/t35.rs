use std::io::Write;
use std::process::{Command, Stdio};
use trend::canvas::Canvas;
use trend::frame::{Frame, Meta, Surface};
use trend::theme::Theme;

fn run_csv(args: &[&str], csv: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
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
fn bar_per_hour_does_not_duplicate_one_moment_note_and_end_note_wraps_inside_card() {
    let csv = "\
transaction_date;uhrzeit;v
2026-04-10;08:00;1
2026-04-10;09:00;2
2026-04-11;08:00;3
";
    let (code, out, err) = run_csv(&["bar", "--per", "hour", "-w", "40", "--color", "never"], csv);
    assert_eq!(code, 0, "{err}");
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(joined.matches("read as one moment").count(), 1, "note duplicated or clipped:\n{out}");
    assert!(!out.contains("read as one\n"), "clipped line:\n{out}");

    // Frame::end_note wraps long notes and keeps the 1-row bottom margin on Surface::Colour.
    let mut frame = Frame {
        canvas: Canvas::new(20, 4),
        theme: Theme::Ember,
        surface: Surface::Colour,
        meta: Meta::default(),
    };
    frame.end_note("alpha beta gamma delta epsilon");
    let plain = frame.to_plain();
    assert!(plain.contains("alpha") && plain.contains("epsilon"), "end_note clipped:\n{plain}");
    // Last row of a colour card must remain blank bottom margin.
    let last_row = frame.canvas.row(frame.canvas.height - 1);
    assert!(last_row.iter().all(|c| c.ch == ' '), "colour card lost bottom margin:\n{plain}");
    // Right margin column (width - 1) must stay blank on every note row.
    for y in 0..frame.canvas.height {
        assert_eq!(frame.canvas.get(frame.canvas.width - 1, y).ch, ' ', "row {y} touched right margin:\n{plain}");
    }
}
