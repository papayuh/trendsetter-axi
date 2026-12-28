use std::time::Instant;
use trend::chart::spark::{render, SparkSpec};
use trend::chart::Options;
use trend::data::load::parse_str;

#[test]
fn spark_by_truncates_before_allocating_dense_positions_and_preserves_order() {
    // Correctness: ties preserve first-seen order; multi-row last position uses mean; all-null group goes last.
    let small = "\
t,g,v
1,a,10
2,a,20
2,a,30
1,b,10
2,b,25
1,c,
2,c,
1,d,5
2,d,40
";
    let table = parse_str(small, "small.csv").unwrap();
    let spec = SparkSpec { ys: vec![2], by: Some(1), x: Some(0), auto_ys: false };
    let opts = Options { top: Some(3), ..Options::default() };
    let (_, meta) = render(&table, &spec, &opts).unwrap();
    let names: Vec<&str> = meta.rows.iter().map(|r| r.name.as_str()).collect();
    // d ends at 40; a ends at mean(20, 30)=25; b ends at 25 (tie with a -> a first); c has no values (dropped by top=3).
    assert_eq!(names, ["d", "a", "b"]);

    // Performance: 20,000 rows across 2,000 distinct groups and 20,000 unique x values.
    let mut big = String::from("t,g,v\n");
    for i in 0..20_000 {
        big.push_str(&format!("{i},g{},{}\n", i % 2000, (i * 37) % 1000));
    }
    let table = parse_str(&big, "big.csv").unwrap();
    let spec = SparkSpec { ys: vec![2], by: Some(1), x: Some(0), auto_ys: false };
    let opts = Options::default();
    let t0 = Instant::now();
    let (_, meta) = render(&table, &spec, &opts).unwrap();
    let elapsed = t0.elapsed();
    assert_eq!(meta.rows.len(), 12);
    assert!(elapsed.as_secs_f64() < 0.5, "spark --by took too long: {elapsed:?}");
}
