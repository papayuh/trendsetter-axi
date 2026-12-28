use std::time::Instant;
use trend::chart::hist::{render, HistSpec};
use trend::chart::Options;
use trend::data::{Column, Kind, Table, Value};

#[test]
fn hist_render_is_fast_on_250k_values() {
    let n = 250_000usize;
    let values: Vec<Value> = (0..n)
        .map(|i| Value::Num(((i * 37) % 1000) as f64 + ((i % 7) as f64) * 0.1))
        .collect();
    let table = Table {
        columns: vec![Column {
            name: "latency".to_string(),
            kind: Kind::Number,
            values,
            unit: None,
        }],
        row_count: n,
        source_name: "bench.csv".to_string(),
        notes: Vec::new(),
        lines: Vec::new(),
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    let spec = HistSpec {
        column: 0,
        bins: None,
    };
    let opts = Options::default();
    let t0 = Instant::now();
    let (frame, meta) = render(&table, &spec, &opts).expect("hist render should succeed");
    let elapsed = t0.elapsed();
    assert_eq!(meta.counts.iter().sum::<usize>(), n);
    assert!(!frame.to_plain().is_empty());
    assert!(
        elapsed.as_millis() < 450,
        "hist::render on {n} values took {}ms (target < 450ms)",
        elapsed.as_millis()
    );
}
