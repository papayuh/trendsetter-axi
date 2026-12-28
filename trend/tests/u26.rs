use std::time::Instant;
use trend::cli::{run, Input, Output};

#[test]
fn multi_column_large_line_chart_avoids_x_key_allocation_blowup() {
    let mut csv = String::with_capacity(4_500_000);
    csv.push_str("i,a,b,c,d,e\n");
    for i in 0..120_000usize {
        csv.push_str(&format!("{i},{},{},{},{},{}\n", i, i + 1, i + 2, i + 3, i + 4));
    }
    let args: Vec<String> = ["line", "-x", "i", "-y", "a,b,c,d,e", "--no-summary", "--color", "never"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let t0 = Instant::now();
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    let elapsed = t0.elapsed();
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(!out.is_empty());
    assert!(
        elapsed.as_millis() < 2500,
        "120k x 5 line took {}ms (target < 2500ms)",
        elapsed.as_millis()
    );
}
