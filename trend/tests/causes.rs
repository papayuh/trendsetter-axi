//! Requests that are plain are drawn, not refused; and what the judge's
//! readers tripped on.

use trend::chart::split::{self, Groups, SplitMeta, SplitSpec};
use trend::chart::Options;
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::frame::Frame;

fn trend(args: &[&str], csv: &str) -> (i32, String, String) {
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
            is_terminal: false,
        },
        &mut err,
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// The output of a call that must succeed.
fn drawn(args: &[&str], csv: &str) -> String {
    let (code, out, err) = trend(args, csv);
    assert_eq!(code, 0, "{args:?}: {err}");
    out
}

/// The same chart as the call spelled out.
fn same(asked: &[&str], spelled: &[&str], csv: &str) {
    assert_eq!(drawn(asked, csv), drawn(spelled, csv), "{asked:?}");
}

/// `(group, value)` rows: groups of the given sizes around their centres.
fn grouped(groups: &[(&str, usize, f64)]) -> (String, Vec<(String, Vec<f64>)>) {
    let mut csv = String::from("g,v\n");
    let mut all = Vec::new();
    for &(name, n, centre) in groups {
        let values: Vec<f64> = (0..n).map(|i| centre + (i * 7 % 11) as f64 - 5.0).collect();
        for v in &values {
            csv.push_str(&format!("{name},{v}\n"));
        }
        all.push((name.to_string(), values));
    }
    (csv, all)
}

fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
}

fn groups_of(csv: &str, options: &Options) -> (Frame, SplitMeta) {
    let table = parse_str(csv, "test.csv").unwrap();
    let spec = SplitSpec {
        groups: Groups::By { value: 1, by: 0 },
        bins: None,
        free: false,
    };
    split::render(&table, &spec, options).unwrap()
}

#[test]
fn hist_takes_x_as_its_values() {
    let csv = "a,b\n1,2\n3,4\n5,4\n";
    same(&["hist", "-x", "b"], &["hist", "-y", "b"], csv);
}

#[test]
fn grouped_histograms_share_bins_and_count_every_value() {
    let (csv, data) = grouped(&[("miss", 60, 210.0), ("hit", 140, 40.0)]);
    let (frame, meta) = groups_of(&csv, &Options::default());
    let text = frame.to_plain();
    // From the lowest median up.
    let names: Vec<&str> = meta.panels.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["hit", "miss"], "{text}");
    assert_eq!(meta.panels[0].edges, meta.panels[1].edges, "{text}");
    for group in &meta.panels {
        let values = &data.iter().find(|d| d.0 == group.name).unwrap().1;
        let counts: Vec<usize> = group
            .edges
            .windows(2)
            .map(|e| values.iter().filter(|&&v| v >= e[0] && v < e[1]).count())
            .collect();
        assert_eq!(group.counts, counts, "{text}");
        assert_eq!(counts.iter().sum::<usize>(), values.len(), "{text}");
        let header = format!("{}  {} values · median {}", group.name, values.len(), median(values));
        assert!(text.contains(&header), "{header}: {text}");
    }
    assert_eq!(meta.panels[0].full, meta.panels[1].full, "{text}");
    // The columns drawn stand where their bins are, to half a row.
    let lines: Vec<Vec<char>> = text.lines().map(|l| l.chars().collect()).collect();
    for group in &meta.panels {
        for (bin, &count) in group.counts.iter().enumerate() {
            let cell = group.x + bin * group.cells_per_bin;
            let eighths: usize = (group.y..group.y + group.h)
                .map(|row| {
                    let c = lines[row].get(cell).copied().unwrap_or(' ');
                    "▁▂▃▄▅▆▇█".chars().position(|l| l == c).map_or(0, |p| p + 1)
                })
                .sum();
            let exact = count as f64 / group.full as f64 * (group.h * 8) as f64;
            assert!((eighths as f64 - exact).abs() <= 1.0, "{bin}: {text}");
        }
    }
}

#[test]
fn a_small_far_group_is_not_cut_as_a_tail() {
    let (csv, _) = grouped(&[("most", 2000, 40.0), ("few", 6, 900.0)]);
    let (frame, meta) = groups_of(&csv, &Options::default());
    let few = &meta.panels[1];
    assert_eq!(few.counts.iter().sum::<usize>(), 6, "{}", frame.to_plain());
}

#[test]
fn eight_groups_by_default_and_the_rest_named() {
    let names = ["ash", "bay", "elm", "fir", "fig", "oak", "yew", "box", "gum", "may"];
    let groups: Vec<(&str, usize, f64)> = names
        .iter()
        .enumerate()
        .map(|(i, &n)| (n, 20 + i, 10.0 * i as f64))
        .collect();
    let (csv, _) = grouped(&groups);
    let out = drawn(&["hist", "-", "-y", "v", "--by", "g"], &csv);
    assert!(out.contains("not drawn: ash, bay (41 values)"), "{out}");
    for (name, n) in [("elm", 22), ("may", 29)] {
        assert!(out.contains(&format!("{name}  {n} values")), "{out}");
    }
    let two = drawn(&["hist", "-y", "v", "--by", "g", "--top", "2"], &csv);
    assert_eq!(two.matches(" values · median ").count(), 2, "{two}");
    same(
        &["hist", "-y", "v", "--facet", "g"],
        &["hist", "-y", "v", "--by", "g"],
        &csv,
    );
    // The value column is what is left beside the groups.
    same(&["hist", "--by", "g"], &["hist", "-y", "v", "--by", "g"], &csv);
}

#[test]
fn grouped_stats_give_a_line_per_group() {
    let (csv, data) = grouped(&[("hit", 30, 40.0), ("miss", 10, 200.0)]);
    let out = drawn(&["hist", "-y", "v", "--by", "g", "--stats"], &csv);
    for (name, values) in &data {
        let line = out
            .lines()
            .find(|l| l.starts_with(&format!("{name}: n=")))
            .unwrap_or_else(|| panic!("{name}: {out}"));
        assert!(line.contains(&format!("n={} ", values.len())), "{line}");
        assert!(line.contains(&format!("median={} ", median(values))), "{line}");
    }
}

#[test]
fn height_holds_for_groups() {
    let (csv, _) = grouped(&[("a", 30, 10.0), ("b", 20, 60.0)]);
    let out = drawn(&["hist", "--by", "g", "--height", "20"], &csv);
    assert!(out.lines().count() <= 20, "{out}");
}

#[test]
fn flags_of_another_kind_do_what_they_plainly_ask() {
    let sales = "region,year,sales\nn,2024,5\ns,2025,9\n";
    let one = "region,sales\nn,5\ns,9\n";
    // --by or --facet names the bars where nothing else does.
    same(&["bar", "--by", "region"], &["bar", "-x", "region"], one);
    same(&["bar", "--facet", "region"], &["bar", "-x", "region"], one);
    same(&["change", "-y", "a,b", "--by", "n"], &["change", "-y", "a,b"], "n,a,b\nx,1,2\n");
    // -z is the value column.
    same(&["bar", "-z", "sales"], &["bar", "-y", "sales"], one);
    same(&["hist", "-z", "sales"], &["hist", "-y", "sales"], one);
    // A scale or mark the chart already has.
    same(&["bar", "--linear"], &["bar"], one);
    same(&["bar", "--style", "block"], &["bar"], one);
    same(&["hist", "--style", "area"], &["hist"], one);
    // --facet splits points and sparks as --by does.
    let points = "a,b,g\n1,2,x\n2,3,y\n";
    same(&["scatter", "--facet", "g"], &["scatter", "--by", "g"], points);
    same(&["spark", "-y", "a", "--facet", "g"], &["spark", "-y", "a", "--by", "g"], points);
    // --free with --by asks for panels.
    let series = "t,g,v\n2026-01-01,x,2\n2026-01-02,x,3\n2026-01-01,y,20\n2026-01-02,y,30\n";
    let free = drawn(&["line", "--by", "g", "--free"], series);
    assert!(free.contains("each panel on its own scale"), "{free}");
    // Splits that would draw a wrong chart are still refused.
    for args in [
        &["bar", "-x", "region", "-y", "sales", "--by", "year"][..],
        &["bar", "--log"],
        &["scatter", "--mark", "max"],
    ] {
        assert_eq!(trend(args, sales).0, 2, "{args:?}");
    }
}

#[test]
fn the_one_column_left_is_taken() {
    let csv = "size,sales\n24,5\n31,9\n";
    same(&["bar", "-y", "sales"], &["bar", "-x", "size", "-y", "sales"], csv);
    same(&["scatter", "-x", "size"], &["scatter", "-x", "size", "-y", "sales"], csv);
    same(&["scatter", "-y", "sales"], &["scatter", "-x", "size", "-y", "sales"], csv);
}

/// A wide table of `peaks.len()` series over five days, each rising to its peak.
fn wide(peaks: &[u32]) -> String {
    let mut csv = String::from("day");
    for i in 0..peaks.len() {
        csv.push_str(&format!(",s{i}"));
    }
    csv.push('\n');
    for day in 1..=5 {
        csv.push_str(&format!("2026-01-0{day}"));
        for p in peaks {
            csv.push_str(&format!(",{}", p * day / 5));
        }
        csv.push('\n');
    }
    csv
}

#[test]
fn up_to_eight_series_share_a_plot() {
    let csv = wide(&[900, 400, 150, 75, 30, 45, 80]);
    let out = drawn(&["--color", "never"], &csv);
    for i in 0..7 {
        assert!(out.contains(&format!(" s{i} ")), "s{i}: {out}");
    }
    assert!(!out.contains("showing") && !out.contains("not shown"), "{out}");
}

#[test]
fn past_eight_the_lowest_peaks_go_whatever_their_place() {
    // The two lowest peaks stand first and in the middle, not last.
    let csv = wide(&[10, 900, 400, 150, 20, 75, 300, 450, 800, 700]);
    for args in [&[][..], &["-y", "s0,s1,s2,s3,s4,s5,s6,s7,s8,s9"]] {
        let out = drawn(args, &csv);
        let said = out.replace('\n', " ");
        assert!(
            said.contains("not shown: s0, s4 (lowest peaks)") && !said.contains("--top"),
            "{out}"
        );
        assert!(out.contains(" s9 ") && !out.contains(" s4 ─"), "{out}");
    }
    let out = drawn(&["--top", "3"], &csv).replace('\n', " ");
    assert!(out.contains("showing 3 of 10 series (highest peaks), not s0, s2, s3, s4 and 3 more"), "{out}");
    let stats = drawn(&["--top", "3", "--stats"], &csv);
    assert!(stats.ends_with("hint: --top 10 shows the rest\n"), "{stats}");
    for name in [" s1 ", " s8 ", " s9 "] {
        assert!(out.contains(name), "{name}: {out}");
    }
    let all = drawn(&["--top", "10"], &csv);
    assert!(all.contains(" s0 ") && !all.contains("not shown"), "{all}");
    // A named point is read off a series that is drawn.
    let marked = drawn(&["--top", "3", "--mark", "max"], &csv);
    assert!(marked.contains("900"), "{marked}");
}

/// The names of the bars, top to bottom.
fn bar_names(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| l.contains(['█', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '▐']))
        .map(|l| {
            let end = l.find(['█', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '▐']).unwrap();
            let head = l[..end].trim();
            // A negative value stands before its bar.
            match head.rsplit_once(' ') {
                Some((name, value)) if value.starts_with('−') => name.trim().to_string(),
                _ => head.to_string(),
            }
        })
        .collect()
}

fn table(names: &[&str], values: &[f64]) -> String {
    let mut csv = String::from("k,v\n");
    for (n, v) in names.iter().zip(values) {
        csv.push_str(&format!("{n},{v}\n"));
    }
    csv
}

#[test]
fn sizes_that_run_one_way_keep_the_files_order() {
    let names = ["256 MB", "512 MB", "1 GB", "2 GB"];
    // Values in no order: the names alone decide.
    let out = drawn(&["bar"], &table(&names, &[4.0, 9.0, 1.0, 7.0]));
    assert_eq!(bar_names(&out), names, "{out}");
    assert!(!out.contains("largest first"), "{out}");
    let sorted = drawn(&["bar", "--sort"], &table(&names, &[4.0, 9.0, 1.0, 7.0]));
    assert_eq!(bar_names(&sorted), ["512 MB", "2 GB", "256 MB", "1 GB"], "{sorted}");
    assert_eq!(sorted.matches("largest first").count(), 1, "{sorted}");
}

#[test]
fn values_that_climb_over_five_bars_keep_the_files_order() {
    let names = ["ant", "bee", "cat", "dog", "eel"];
    let out = drawn(&["bar"], &table(&names, &[1.0, 2.0, 2.0, 5.0, 9.0]));
    assert_eq!(bar_names(&out), names, "{out}");
    assert!(!out.contains("largest first"), "{out}");
    // Four bars are too few to be a finding, and a dip is not a run.
    for values in [&[1.0, 2.0, 3.0, 4.0][..], &[1.0, 3.0, 2.0, 5.0, 9.0]] {
        let out = drawn(&["bar"], &table(&names[..values.len()], values));
        assert_eq!(bar_names(&out)[0], names[values.len() - 1], "{out}");
        assert_eq!(out.matches("largest first").count(), 1, "{out}");
    }
    // Where not all fit, the largest are what to keep.
    let cut = drawn(&["bar", "--top", "3"], &table(&names, &[1.0, 2.0, 3.0, 5.0, 9.0]));
    assert_eq!(bar_names(&cut), ["eel", "dog", "cat"], "{cut}");
}

#[test]
fn time_names_are_written_as_the_axis_would() {
    let months = table(&["2026-01", "2026-02", "2026-03"], &[-5.0, 3.0, 9.0]);
    let out = drawn(&["bar"], &months);
    assert_eq!(bar_names(&out), ["Jan", "Feb", "Mar"], "{out}");
    assert_eq!(out.lines().nth(1), Some("2026 · v"), "{out}");
    assert!(!out.contains("2026-0"), "{out}");
    // Over two years each name says its own.
    let years = table(&["2025-12", "2026-01"], &[1.0, 2.0]);
    let out = drawn(&["bar"], &years);
    assert_eq!(bar_names(&out), ["Dec 2025", "Jan 2026"], "{out}");
    // Days, out of order in the file, are drawn earliest first.
    let days = table(&["2026-03-09", "2026-03-02", "2026-03-05"], &[1.0, 2.0, 3.0]);
    let out = drawn(&["bar"], &days);
    assert_eq!(bar_names(&out), ["Mar 2", "Mar 5", "Mar 9"], "{out}");
    let sorted = drawn(&["bar", "--sort"], &days);
    assert_eq!(bar_names(&sorted), ["Mar 5", "Mar 2", "Mar 9"], "{sorted}");
}

/// Minutes from 10:00 and their values.
fn run_of(values: &[&[f64]]) -> String {
    let mut csv = String::from("minute");
    for i in 0..values.len() {
        csv.push_str(&format!(",s{i}"));
    }
    csv.push('\n');
    for m in 0..values[0].len() {
        csv.push_str(&format!("{m}"));
        for v in values {
            csv.push_str(&format!(",{}", v[m]));
        }
        csv.push('\n');
    }
    csv
}

/// Lines of `--stats` that speak of steps and crossings.
fn changes(csv: &str) -> Vec<String> {
    drawn(&["line", "-", "-x", "minute", "--stats"], csv)
        .lines()
        .filter(|l| l.contains("step: ") || l.starts_with("crosses: "))
        .map(str::to_string)
        .collect()
}

fn noise(i: usize) -> f64 {
    (i * 7 % 5) as f64 - 2.0
}

#[test]
fn stats_time_the_phases_of_a_load_test() {
    // Idle to minute 20, up over five minutes, level to 260, down at once.
    let v: Vec<f64> = (0..300)
        .map(|m| {
            let base = match m {
                0..=19 => 100.0,
                20..=24 => 100.0 + 100.0 * (m - 19) as f64,
                25..=259 => 700.0,
                _ => 100.0,
            };
            base + noise(m)
        })
        .collect();
    assert_eq!(
        changes(&run_of(&[&v])),
        [
            // The climb of five minutes is no step: rise and fall lines have
            // its ends.
            "step: 260 −603 from 701 to 98",
        ]
    );
}

#[test]
fn stats_give_no_step_to_noise_or_a_steady_climb() {
    let flat: Vec<f64> = (0..200).map(|m| 50.0 + noise(m)).collect();
    assert_eq!(changes(&run_of(&[&flat])), [] as [String; 0]);
    let climb: Vec<f64> = (0..200).map(|m| m as f64 * 3.0 + noise(m)).collect();
    assert_eq!(changes(&run_of(&[&climb])), [] as [String; 0]);
}

#[test]
fn stats_keep_the_four_largest_steps_in_time_order() {
    // Six levels of 40 minutes: the step of 10 is the smallest.
    let levels = [100.0, 400.0, 410.0, 900.0, 200.0, 600.0];
    let v: Vec<f64> = (0..240).map(|m| levels[m / 40]).collect();
    assert_eq!(
        changes(&run_of(&[&v])),
        [
            "step: 40 +300 from 100 to 400; level about 100 before, about 400 up to 79",
            "step: 120 +490 from 410 to 900; level about 410 since 80, about 900 after",
            "step: 160 −700 from 900 to 200; level about 900 before, about 200 after",
            "step: 200 +400 from 200 to 600; level about 200 before, about 600 after",
        ]
    );
}

#[test]
fn stats_say_when_two_series_change_places_for_good() {
    // b overtakes at 30, a takes the lead back at 70; one stray point at 50.
    let a: Vec<f64> = (0..100).map(|m| 50.0 + noise(m)).collect();
    let b: Vec<f64> = (0..100)
        .map(|m| match m {
            50 => 30.0,
            30..=69 => 70.0,
            _ => 30.0,
        })
        .collect();
    // The changes of places of the values themselves, not of period means.
    let out = drawn(&["line", "-", "-x", "minute", "--stats", "--raw"], &run_of(&[&a, &b]));
    let said: Vec<String> = out.lines().map(str::to_string).collect();
    let crossed: Vec<&String> = said.iter().filter(|l| l.starts_with("crosses")).collect();
    // The stray point is two changes of places more: counted, not listed.
    assert_eq!(
        crossed,
        [
            "crosses: s1 above s0 from 30 to 49",
            "crosses: s0 above s1 from 70 on",
            "crosses: 2 more changes of places are not listed",
        ]
    );
    assert!(said.iter().any(|l| l == "s1 step: 30 +40 from 30 to 70"), "{said:?}");
}

/// The list of crossings never ends on a line that the last values contradict:
/// a change of places in the very last point is listed although it is short,
/// and a flip as short in the middle is not.
#[test]
fn the_last_crossing_agrees_with_how_the_series_end() {
    let level: Vec<f64> = vec![50.0; 100];
    let ends_above: Vec<f64> = (0..100)
        .map(|i| match i {
            0..=39 => 40.0,
            40 => 60.0,
            41..=59 => 40.0,
            60..=98 => 60.0,
            _ => 40.0,
        })
        .collect();
    // Named, since a series that never changes is not drawn unasked.
    let said: Vec<String> = drawn(
        &["line", "-", "-x", "minute", "-y", "s0,s1", "--stats"],
        &run_of(&[&level, &ends_above]),
    )
    .lines()
    .filter(|l| l.starts_with("crosses: "))
    .map(str::to_string)
    .collect();
    let crossed: Vec<&String> = said.iter().filter(|l| l.starts_with("crosses")).collect();
    // The flip at 40 is there and back: two changes that are counted only.
    assert_eq!(
        crossed,
        [
            "crosses: s1 above s0 from 60 to 98",
            "crosses: s0 above s1 from 99 on",
            "crosses: 2 more changes of places are not listed",
        ]
    );
}

#[test]
fn stats_time_a_short_outage() {
    // 12 of 400 minutes; the point before it is low, as others are.
    let v: Vec<f64> = (0..400)
        .map(|m| if (200..212).contains(&m) { 12.0 } else { 50.0 + noise(m) })
        .collect();
    assert_eq!(
        changes(&run_of(&[&v])),
        [
            "step: 200 −39 from 51 to 12; level about 50 before, about 12 after",
            "step: 212 +40 from 12 to 52; level about 12 before, about 50 after",
        ]
    );
}

#[test]
fn a_short_chart_still_hugs_its_data_and_fills_its_height() {
    // Two series between 60 and 310.
    let mut csv = String::from("day,a,b\n");
    for d in 1..=28 {
        csv.push_str(&format!("2026-02-{d:02},{},{}\n", 60 + d * 2, 280 + d));
    }
    let table = parse_str(&csv, "test.csv").unwrap();
    let spec = trend::chart::line::LineSpec {
        x: 0,
        ys: vec![1, 2],
        by: None,
        auto_ys: true,
    };
    for height in [16, 18, 20, 22, 24] {
        let options = Options {
            width: 110,
            height: Some(height),
            ..Options::default()
        };
        let frame = trend::chart::line::render(&table, &spec, &options).unwrap();
        let text = frame.to_plain();
        let lines = text.lines().count();
        // Three rows short at most: no note stands under the plot.
        assert!(lines <= height && lines + 3 >= height, "{height}: {lines}\n{text}");
        let y = &frame.meta.plots[0].y_scale;
        assert!(y.lo <= 62.0 && y.hi >= 308.0, "{height}: {text}");
        assert!(y.hi - y.lo <= 300.0, "{height}: {} to {}\n{text}", y.lo, y.hi);
        // Every label sits on the row of its value.
        for tick in &y.ticks {
            let at = (y.hi - tick.value) / (y.hi - y.lo) * y.body_rows as f64;
            assert!((at - tick.row as f64).abs() < 1e-6, "{height}: {text}");
        }
    }
}
