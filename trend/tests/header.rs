//! The summary sentence under the subtitle, and `live`.

use trend::chart::{bar, facet, heat, hist, line, scatter, spark, Options};
use trend::cli::{run, Input, Output};
use trend::data::load::parse_str;
use trend::frame::Frame;

fn trend(args: &[&str], stdin: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let input = Input {
        reader: &mut reader,
        is_terminal: false,
    };
    let output = Output {
        writer: &mut out,
        is_terminal: false,
    };
    let code = run(&args, input, output, &mut err);
    assert_eq!(code, 0, "{args:?}: {}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

const LINE: &str = "date,api\n2026-11-01,110\n2026-11-02,140\n2026-11-03,95\n";
const BAR: &str = "name,v\na,1\nb,3\n";
const HIST: &str = "ms\n1\n2\n2\n9\n";
const SCATTER: &str = "a,b\n1,3\n2,2\n3,1\n";
const HEAT: &str = "day,hour,n\nMon,9,1\nTue,10,2\n";

#[test]
fn every_kind_says_its_sentence_under_the_subtitle() {
    // (arguments, data, rows of header before the sentence, the sentence)
    let cases: [(&[&str], &str, usize, &str); 5] = [
        (
            &["line", "--auto"],
            LINE,
            2,
            "api peaked at 140 on Nov 2, with a low of 95 on Nov 3",
        ),
        (&["bar"], BAR, 2, "b is higher: 3 against 1 for a"),
        (
            &["hist"],
            HIST,
            2,
            "half are between 1.75 and 3.75",
        ),
        (&["scatter"], SCATTER, 2, "b falls as a rises"),
        (
            &["heat"],
            HEAT,
            1,
            "10:00, Tue is highest at 2",
        ),
    ];
    for (args, data, row, sentence) in cases {
        let with = trend(args, data);
        assert_eq!(with.matches(sentence).count(), 1, "{with}");
        assert_eq!(with.lines().nth(row), Some(sentence), "{with}");
        assert_eq!(with.lines().nth(row + 1), Some(""), "{with}");
        let mut off = args.to_vec();
        off.push("--no-summary");
        let without = trend(&off, data);
        assert!(!without.contains(sentence), "{without}");
        assert_eq!(without.lines().count() + 1, with.lines().count(), "{with}");
    }
}

#[test]
fn sparks_have_no_sentence() {
    let data = "date,s,v\n2026-01-01,a,1\n2026-01-02,a,2\n2026-01-01,b,3\n2026-01-02,b,2\n";
    assert_eq!(trend(&["spark"], data), trend(&["spark", "--no-summary"], data));
}

#[test]
fn panels_speak_of_every_series() {
    // More panels than are shown, and the lowest is among those left out.
    let mut data = String::from("x,s,v\n");
    for i in 0..14 {
        for x in 0..2 {
            data.push_str(&format!("{x},p{i},{}\n", 100 - i * 5 + x));
        }
    }
    let want = "p0 ends highest at 101, p13 lowest at 36";
    for args in [
        &["line", "-x", "x", "--by", "s", "-y", "v"][..],
        &["line", "-x", "x", "--facet", "s", "-y", "v"],
    ] {
        let out = trend(args, &data);
        assert_eq!(out.lines().nth(2), Some(want), "{out}");
        let mut off = args.to_vec();
        off.push("--no-summary");
        assert!(!trend(&off, &data).contains(want));
    }
}

#[test]
fn a_series_that_never_changes_is_not_ranked() {
    let data = "x,up,same\n1,5,0\n2,9,0\n";
    let out = trend(&["line", "-y", "up,same"], data);
    assert_eq!(out.lines().nth(2), Some("up went from 5 to 9, same from 0 to 0"), "{out}");
    let data = "x,a,b,same\n1,5,7,100\n2,9,8,100\n";
    let out = trend(&["line", "-y", "a,b,same"], data);
    assert_eq!(out.lines().nth(2), Some("a ends 1 above b: 9 against 8"), "{out}");
}

#[test]
fn a_time_is_as_short_as_the_range_allows() {
    let said = |times: [&str; 3]| {
        let data = format!("t,v\n{},1\n{},9\n{},2\n", times[0], times[1], times[2]);
        let out = trend(&["line", "--auto"], &data);
        let line = out.lines().nth(2).unwrap().to_string();
        // Where the high of 9 is: `at` a time, `on` a day.
        let (_, high) = line.split_once(" to 9 ").unwrap();
        high.split("; ").next().unwrap().to_string()
    };
    let day = ["2026-06-03T10:00", "2026-06-03T10:18", "2026-06-03T11:00"];
    assert_eq!(said(day), "at 10:18");
    let days = ["2026-06-02T10:00", "2026-06-03T10:18", "2026-06-04T11:00"];
    assert_eq!(said(days), "at Jun 3, 10:18");
    assert_eq!(said(["2026-06-02", "2026-06-03", "2026-09-04"]), "on Jun 3");
    assert_eq!(said(["2025-06-02", "2026-06-03", "2026-09-04"]), "on Jun 3, 2026");
}

#[test]
fn a_flattened_panel_is_offered_its_own_scale() {
    let hint = "hint: --free gives each panel its own scale";
    let data = |least: u32| format!("x,s,v\n1,a,100\n2,a,90\n1,b,{least}\n2,b,1\n");
    let facet = ["line", "--auto", "-x", "x", "--facet", "s", "-y", "v"];
    let trend = |args: &[&str], data: &str| trend(&[args, &["--stats"]].concat(), data);
    assert!(trend(&facet, &data(24)).contains(hint));
    assert!(!trend(&facet, &data(25)).contains(hint));
    assert!(!trend(&[&facet[..], &["--free"]].concat(), &data(24)).contains(hint));
    // Automatic panels take --free too.
    let mut many = data(2);
    for s in ["c", "d", "e"] {
        many.push_str(&format!("1,{s},50\n2,{s},60\n"));
    }
    let by = ["line", "--auto", "-x", "x", "--by", "s", "-y", "v"];
    assert!(trend(&by, &many).contains(hint));
    let free = trend(&[&by[..], &["--free"]].concat(), &many);
    assert!(free.contains("each panel on its own scale"), "{free}");
    assert!(!free.contains(hint), "{free}");
}

/// Data whose plots can give up rows.
fn tall() -> [(&'static str, String); 5] {
    let rows = |head: &str, row: &dyn Fn(usize) -> String| {
        let body: String = (0..60).map(row).collect();
        format!("{head}\n{body}")
    };
    [
        ("line", rows("x,v", &|i| format!("{i},{}\n", i * 7 % 31))),
        ("bar", rows("name,v", &|i| format!("n{i},{}\n", i + 1))),
        ("hist", rows("v", &|i| format!("{}\n", i * 7 % 31))),
        ("scatter", rows("a,b", &|i| format!("{i},{}\n", i * 7 % 31))),
        (
            "heat",
            rows("x,y,v", &|i| format!("c{},r{},{i}\n", i % 3, i / 3)),
        ),
    ]
}

#[test]
fn the_sentence_comes_out_of_the_height() {
    let mut two_lines = 0;
    for (kind, data) in tall() {
        for width in ["40", "80"] {
            for height in 6..32 {
                let h = height.to_string();
                let args = [kind, "--height", &h, "-w", width];
                let with = trend(&args, &data);
                let mut off = args.to_vec();
                off.push("--no-summary");
                let without = trend(&off, &data);
                let (a, b) = (with.lines().count(), without.lines().count());
                // Only a plot that cannot shrink may break the budget, and the
                // sentence never adds to it.
                assert!(a <= height.max(b), "{args:?} {a} {b}\n{with}");
                // Title, then the lines before the first blank one.
                let header = |s: &str| s.lines().take_while(|l| !l.is_empty()).count();
                two_lines += usize::from(header(&with) == header(&without) + 2);
            }
        }
    }
    assert!(two_lines > 0, "no sentence took two lines");
}

#[test]
fn the_freed_rows_go_to_the_plot() {
    let data = &tall()[1].1;
    let bars = |out: &str| out.lines().filter(|l| l.contains('█') || l.contains('▏')).count();
    let with = trend(&["bar", "--height", "20"], data);
    let without = trend(&["bar", "--height", "20", "--no-summary"], data);
    assert_eq!(bars(&with) + 1, bars(&without), "{with}{without}");
    assert_eq!(with.lines().count(), without.lines().count());
}

#[test]
fn a_long_sentence_loses_a_clause_never_part_of_a_number() {
    let name = "requests_per_second_of_the_public_interface";
    let data = format!("x,{name}\n1,100\n2,900\n3,200\n");
    let out = trend(&["line", "--auto", "-w", "40"], &data);
    let text = out.lines().collect::<Vec<_>>().join(" ");
    // The name alone is wider than the chart: no sentence rather than a cut one.
    assert!(!text.contains("rose"), "{out}");
    let data = "x,latency_of_the_public_interface\n1,100\n2,90000\n3,200\n";
    let out = trend(&["line", "--auto", "-w", "40"], data);
    assert_eq!(
        out.lines().skip(2).take(2).collect::<Vec<_>>(),
        // `; ends at 200` would need a third line.
        ["latency of the public interface ranged", "from 100 at 1 to 90,000 at 2"],
        "{out}"
    );
}

fn every_kind(options: &Options) -> Vec<Frame> {
    let table = |s: &str| parse_str(s, "t.csv").unwrap();
    let series = table("date,s,v\n2026-01-01,a,1\n2026-01-02,a,2\n2026-01-01,b,3\n2026-01-02,b,2\n");
    let line_spec = line::LineSpec {
        x: 0,
        ys: vec![2],
        by: Some(1),
        auto_ys: false,
    };
    let facet_spec = facet::FacetSpec {
        x: 0,
        y: 2,
        facet: 1,
        free: false,
    };
    let spark_spec = spark::SparkSpec {
        ys: vec![2],
        by: Some(1),
        x: Some(0),
        auto_ys: false,
    };
    let bar_spec = bar::BarSpec {
        name: 0,
        value: Some(1),
        sort: false,
    };
    let hist_spec = hist::HistSpec {
        column: 0,
        bins: None,
    };
    let scatter_spec = scatter::ScatterSpec {
        x: 0,
        y: 1,
        by: None,
    };
    let heat_spec = heat::HeatSpec { x: 0, y: 1, z: 2 };
    vec![
        line::render(&series, &line_spec, options).unwrap(),
        facet::render(&series, &facet_spec, options).unwrap(),
        spark::render(&series, &spark_spec, options).unwrap().0,
        bar::render(&table(BAR), &bar_spec, options).unwrap().0,
        hist::render(&table(HIST), &hist_spec, options).unwrap().0,
        scatter::render(&table(SCATTER), &scatter_spec, options).unwrap().0,
        heat::render(&table(HEAT), &heat_spec, options).unwrap().0,
    ]
}

#[test]
fn live_ends_every_subtitle() {
    let options = Options {
        live: true,
        ..Options::default()
    };
    for frame in every_kind(&options) {
        let plain = frame.to_plain();
        let marked = plain.lines().take(3).filter(|l| l.ends_with("live")).count();
        assert_eq!(marked, 1, "{plain}");
    }
    for frame in every_kind(&Options::default()) {
        assert!(!frame.to_plain().contains("live"));
    }
}

#[test]
fn a_log_without_times_draws_as_lines() {
    for log in ["loss=3 acc=1\nloss=2 acc=2\nloss=1 acc=3\n", "loss=3\nloss=2\nloss=1\n"] {
        let out = trend(&[], log);
        assert!(out.contains("loss"), "{out}");
        assert!(out.lines().nth(1).unwrap().starts_with("line 1 – 3"), "{out}");
    }
}

#[test]
fn a_log_draws_over_its_step() {
    let log = "step=1 loss=2.31 acc=0.12\nstep=2 loss=1.80 acc=0.30\nstep=3 loss=1.20 acc=0.55\n";
    let out = trend(&[], log);
    assert!(out.lines().nth(1).unwrap().starts_with("step 1 – 3"), "{out}");
    assert!(out.contains("loss") && out.contains("acc"), "{out}");
    assert!(!out.contains("line "), "{out}");
    let sentence = out.lines().nth(2).unwrap();
    assert!(sentence.contains("loss") && !sentence.contains("step"), "{out}");
    // A step column wins over the line's own time; one that goes back does not.
    let timed = "2026-01-01T10:00:00 step=5 loss=2\n2026-01-01T10:01:00 step=6 loss=1\n";
    let out = trend(&[], timed);
    assert!(out.lines().nth(1).unwrap().starts_with("step 5 – 6"), "{out}");
    let back = "step=2 loss=2\nstep=1 loss=1\nstep=3 loss=3\n";
    let out = trend(&["line", "-y", "loss"], back);
    assert!(out.lines().nth(1).unwrap().starts_with("line 1 – 3"), "{out}");
    let out = trend(&["line", "-y", "loss"], "Epoch=1 loss=2\nEpoch=1 loss=1\nEpoch=2 loss=3\n");
    assert!(out.lines().nth(1).unwrap().starts_with("Epoch 1 – 2"), "{out}");
}

/// `x,s,v` with `n` series of three points each.
fn by_series(n: usize) -> String {
    let rows: String = (0..n)
        .flat_map(|s| (1..=3).map(move |x| format!("{x},s{s},{}\n", s * 10 + x)))
        .collect();
    format!("x,s,v\n{rows}")
}

#[test]
fn many_series_become_panels() {
    let line = |n: usize, more: &[&str]| {
        let mut args = vec!["line", "--auto", "-x", "x", "-y", "v", "--by", "s"];
        args.extend(more);
        trend(&args, &by_series(n))
    };
    let out = line(5, &[]);
    assert!(!out.contains("--"), "{out}");
    let stats = line(5, &["--stats"]);
    assert!(stats.ends_with("hint: --overlay draws the series on one plot\n"), "{stats}");
    let joined = out.lines().collect::<Vec<_>>().join(" ");
    assert!(out.contains("shared scales"), "{out}");
    assert!(
        joined.contains("5 series as panels"),
        "{out}"
    );
    let facet = trend(&["line", "--auto", "-x", "x", "-y", "v", "--facet", "s"], &by_series(5));
    // Up to the notes, which differ.
    let drawn = facet.split("drawn within").next().unwrap().trim_end();
    assert!(out.starts_with(drawn), "{out}{facet}");
    // The count is of all the series, past the panels shown.
    let said = line(20, &[]).replace('\n', " ");
    assert!(said.contains("20 series as panels"), "{said}");
    for (n, more) in [(4, &[][..]), (5, &["--overlay"][..])] {
        let out = line(n, more);
        assert!(!out.contains("shared scales") && !out.contains("as panels"), "{out}");
    }
    let out = line(5, &["--top", "3"]);
    assert!(!out.contains("as panels"), "{out}");
    assert!(out.replace('\n', " ").contains("not shown: s0, s1 (lowest peaks)"), "{out}");
}

#[test]
fn a_line_by_group_counts_the_blank_ones_and_titles_itself_in_words() {
    let data = "date,team_name,p50_ms\n2026-01-01,,1\n2026-01-02,,2\n2026-01-01,(none),3\n2026-01-02,(none),4\n";
    let out = trend(&["line", "-x", "date", "-y", "p50_ms", "--by", "team_name", "--unit", "ms"], data);
    assert!(out.starts_with("p50 by team name\n"), "{out}");
    assert!(out.contains("2 rows have no team name"), "{out}");
    assert!(out.contains("(no team name)") && out.contains("(none)"), "{out}");
}

#[test]
fn panels_of_lines_count_the_blank_group_too() {
    let mut data = String::from("date,region,v\n");
    for region in ["", "a", "b", "c", "d"] {
        for day in 1..=3 {
            data.push_str(&format!("2026-01-0{day},{region},{day}\n"));
        }
    }
    let out = trend(&["line", "-x", "date", "-y", "v", "--by", "region"], &data);
    assert!(out.contains("3 rows have no region"), "{out}");
    assert!(out.contains("(no region)"), "{out}");
}
