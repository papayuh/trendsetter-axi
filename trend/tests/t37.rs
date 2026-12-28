use trend::chart::hist::{render, HistSpec};
use trend::chart::Options;
use trend::data::load::parse_str;

#[test]
fn hist_log_produces_multiple_bins_for_sub_micro_and_huge_ranges() {
    let tiny = "v\n1e-10\n3e-10\n1e-9\n3e-9\n1e-8\n3e-8\n1e-7\n";
    let table = parse_str(tiny, "tiny.csv").unwrap();
    let opts = Options { log: true, ..Options::default() };
    let (frame, meta) = render(&table, &HistSpec { column: 0, bins: None }, &opts).unwrap();
    assert!(meta.counts.len() >= 4, "tiny --log collapsed into {} bins:\n{}", meta.counts.len(), frame.to_plain());
    assert_eq!(meta.counts.iter().sum::<usize>(), 7);

    let huge = "v\n1e30\n1e32\n1e34\n1e36\n1e38\n";
    let table = parse_str(huge, "huge.csv").unwrap();
    let (frame, meta) = render(&table, &HistSpec { column: 0, bins: None }, &opts).unwrap();
    assert!(meta.counts.len() >= 4, "huge --log collapsed into {} bins:\n{}", meta.counts.len(), frame.to_plain());
    assert_eq!(meta.counts.iter().sum::<usize>(), 5);

    // Existing normal-range log histogram still works.
    let normal = "v\n1\n5\n20\n100\n500\n2000\n";
    let table = parse_str(normal, "normal.csv").unwrap();
    let (_, meta) = render(&table, &HistSpec { column: 0, bins: None }, &opts).unwrap();
    assert!(meta.counts.len() >= 4);
    assert_eq!(meta.counts.iter().sum::<usize>(), 6);
}
