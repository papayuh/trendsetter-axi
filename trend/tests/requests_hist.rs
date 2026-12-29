//! Distributions and relations show where the values are.

mod blocks;

use blocks::Rng;
use trend::cli::{run, Input, Output};

fn trend(args: &[&str], stdin: &str) -> (i32, String, String) {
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
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

#[track_caller]
fn ok(args: &[&str], stdin: &str) -> String {
    let (code, out, err) = trend(args, stdin);
    assert_eq!(code, 0, "{args:?}: {err}");
    out
}

/// The text with the sentence's wrapping undone.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn column(name: &str, values: &[f64]) -> String {
    let rows: Vec<String> = values.iter().map(f64::to_string).collect();
    format!("{name}\n{}\n", rows.join("\n"))
}

/// The counts of the rows of a histogram of rows, in order.
fn row_counts(out: &str) -> Vec<usize> {
    out.lines()
        .filter(|l| l.ends_with('%'))
        .map(|l| {
            let mut words = l.split_whitespace().rev().skip(1);
            words.next().unwrap().replace(',', "").parse().unwrap()
        })
        .collect()
}

fn normal(rng: &mut Rng) -> f64 {
    let r = (-2.0 * (1.0 - rng.unit()).ln()).sqrt();
    r * (std::f64::consts::TAU * rng.unit()).cos()
}

/// 1,840 amounts: median 25, the largest 10,000.
fn donations() -> Vec<f64> {
    let mut rng = Rng::new(5);
    let mut all: Vec<f64> = (0..1839)
        .map(|_| (25.0 * (1.2 * normal(&mut rng)).exp()).round().clamp(1.0, 900.0))
        .collect();
    all.push(10_000.0);
    all
}

#[test]
fn a_long_tail_gets_rows_of_doubling_bins_with_every_value() {
    let values = donations();
    let csv = column("amount", &values);
    for width in ["40", "76", "200"] {
        let out = ok(&["hist", "-w", width], &csv);
        assert!(flat(&out).contains("bins double in width"), "{out}");
        assert!(!out.contains("not shown"), "{out}");
        let counts = row_counts(&out);
        assert!((4..=12).contains(&counts.len()), "{out}");
        assert_eq!(counts.iter().sum::<usize>(), 1840, "{out}");
        assert!(out.lines().all(|l| l.chars().count() <= width.parse().unwrap()), "{out}");
    }
    assert!(!ok(&["hist", "--even"], &csv).contains("double"));
    assert!(!ok(&["hist", "--bins", "20"], &csv).contains("double"));
}

#[test]
fn each_row_holds_what_its_label_says() {
    let values: Vec<f64> = (1..=300).map(|i| f64::from(i * i / 30 + 1)).chain([50_000.0]).collect();
    let out = ok(&["hist", "-w", "76"], &column("v", &values));
    for line in out.lines().filter(|l| l.ends_with('%')) {
        let mut words = line.split_whitespace();
        let label = words.next().unwrap().replace(',', "");
        let count: usize = line.split_whitespace().rev().nth(1).unwrap().parse().unwrap();
        let (a, b) = label.split_once('–').unwrap_or((&label, &label));
        let (a, b): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
        assert_eq!(values.iter().filter(|&&v| v >= a && v <= b).count(), count, "{line}\n{out}");
    }
}

#[test]
fn log_forces_rows_and_needs_values_above_zero() {
    let even: Vec<f64> = (1..=100).map(f64::from).collect();
    assert!(!ok(&["hist"], &column("v", &even)).contains("double"));
    assert!(ok(&["hist", "--log"], &column("v", &even)).contains("bins double"));
    // No kind named: a single column is still a distribution.
    assert!(ok(&["--log"], &column("v", &[5.0, 1.0, 9.0, 2.0, 800.0])).contains("double"));
    let (code, _, err) = trend(&["hist", "--log"], "v\n0\n2\n3\n");
    assert_eq!(code, 2);
    assert_eq!(err, "trend: --log needs values above zero, the smallest is 0\n  leave --log out\n");
    assert_eq!(trend(&["hist", "--log", "--bins", "4"], "v\n1\n2\n").0, 2);
    assert_eq!(trend(&["hist", "--log", "--even"], "v\n1\n2\n").0, 2);
}

#[test]
fn the_largest_few_and_their_share_of_the_total() {
    // 38 values from 10 to 47 add up to 1,083; two of 1,000 are 5% of 40 and
    // 2,000 of 3,083 is 64.87%.
    let values: Vec<f64> = (10..48).map(f64::from).chain([1000.0, 1000.0]).collect();
    let said = "the largest 5% (2 values) hold 65% of the total";
    let out = ok(&["hist", "--stats"], &column("amount", &values));
    assert_eq!(flat(&out).matches(said).count(), 1, "{out}");
    // Times taken do not add up.
    assert!(!ok(&["hist"], &column("latency_ms", &values)).contains("largest 5%"));
    // Half or less of the total is not said.
    let flat_tail: Vec<f64> = (10..48).map(f64::from).chain([500.0, 500.0]).collect();
    assert!(!ok(&["hist"], &column("amount", &flat_tail)).contains("largest 5%"));
}

#[test]
fn words_on_a_histogram() {
    let values: Vec<f64> = (31..=99).map(f64::from).collect();
    let out = ok(&["hist"], &column("score", &values));
    assert!(out.starts_with("score\n69 values · median 65 · bins of "), "{out}");
    assert!(flat(&out).contains("half are between 48 and 82"), "{out}");
    for short in ["n =", "p95", "r ="] {
        assert!(!out.contains(short), "{short}: {out}");
    }
    // The upright form is 12 rows of columns: title, subtitle, sentence, a
    // blank, the top rule, 12 rows and the axis.
    assert!(out.lines().count() <= 18, "{out}");
}

#[test]
fn a_limit_leads_with_the_share_past_it() {
    let values: Vec<f64> = (1..=100).map(f64::from).collect();
    let csv = column("v", &values);
    let over = ok(&["hist", "--target", "90"], &csv);
    assert!(flat(&over).contains("10% are over 90 (10 of 100)"), "{over}");
    assert!(over.contains("median 50.5") && !over.contains("median is"), "{over}");
    assert!(over.contains('┊'), "{over}");
    let under = ok(&["hist", "--target", "5", "--better", "higher"], &csv);
    assert!(flat(&under).contains("4.0% are under 5 (4 of 100)"), "{under}");
    let none = ok(&["hist", "--target", "100"], &csv);
    assert!(flat(&none).contains("none of 100 values are over 100"), "{none}");
    // In rows the limit is the end of a bin.
    let tail = ok(&["hist", "--target", "400"], &column("v", &donations()));
    let past = donations().iter().filter(|&&v| v > 400.0).count();
    assert!(flat(&tail).contains(&format!("({past} of 1,840)")), "{tail}");
    assert!(tail.lines().any(|l| l.trim_start().starts_with("401–800 ")), "{tail}");
    for (args, say) in [
        (&["hist", "--better", "up"][..], "use --better higher or lower"),
        (&["hist", "--target", "x"][..], "takes a number"),
    ] {
        let (code, _, err) = trend(args, &csv);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(say), "{err}");
    }
}

/// How many of 100 samples are told as two groups.
fn told(draw: impl Fn(&mut Rng) -> f64) -> usize {
    (0..100)
        .filter(|&seed| {
            let mut rng = Rng::new(1000 + seed);
            let n = rng.between(80, 2000);
            let values: Vec<f64> = (0..n).map(|_| draw(&mut rng)).collect();
            flat(&ok(&["hist", "-y", "v"], &column("v", &values))).contains("two groups")
        })
        .count()
}

#[test]
fn two_clusters_are_told_and_one_hump_is_not() {
    assert!(told(|r| 50.0 + 10.0 * normal(r)) <= 2);
    assert!(told(|r| normal(r).exp()) <= 2);
    assert!(told(Rng::unit) <= 2);
    assert!(told(|r| -(1.0 - r.unit()).ln()) <= 2);
    let mixed = (0..100)
        .filter(|&seed| {
            let mut rng = Rng::new(2000 + seed);
            let n = rng.between(80, 2000);
            let part = 0.3 + 0.4 * rng.unit();
            let values: Vec<f64> = (0..n)
                .map(|_| normal(&mut rng) + if rng.chance(part) { 30.0 } else { 20.0 })
                .collect();
            let out = flat(&ok(&["hist", "-y", "v"], &column("v", &values)));
            out.contains("two groups: ")
        })
        .count();
    assert!(mixed >= 95, "{mixed}");
}

/// Amounts people give: lognormal, then the nearest of the round ones.
#[test]
fn round_amounts_are_one_group() {
    let round = [5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0];
    let amount = |r: &mut Rng| {
        let v: f64 = 30.0 * (1.1 * normal(r)).exp();
        *round
            .iter()
            .min_by(|a, b| (v / **a).ln().abs().total_cmp(&(v / **b).ln().abs()))
            .unwrap()
    };
    let two = |args: &[&str]| {
        (0..100)
            .filter(|&seed| {
                let mut rng = Rng::new(3000 + seed);
                let n = rng.between(80, 2000);
                let values: Vec<f64> = (0..n).map(|_| amount(&mut rng)).collect();
                flat(&ok(args, &column("amount", &values))).contains("two groups")
            })
            .count()
    };
    for args in [&["hist"][..], &["hist", "--even"], &["hist", "--bins", "40"]] {
        let found = two(args);
        assert!(found <= 2, "{args:?}: {found}");
    }
}

#[test]
fn groups_are_compared_by_their_medians_on_the_same_bins() {
    let mut csv = String::from("ms,cache\n");
    for i in 0..60 {
        csv.push_str(&format!("{},hit\n{},miss\n", 20 + i % 30, 400 + i * 7));
    }
    let out = ok(&["hist", "-y", "ms", "--by", "cache"], &csv);
    assert!(flat(&out).contains("the median is 34.5 for hit and 606.5 for miss"), "{out}");
    assert!(out.contains("bins double in width"), "{out}");
    assert_eq!(row_counts(&out).iter().sum::<usize>(), 120, "{out}");
    let labels: Vec<&str> = out
        .lines()
        .filter(|l| l.ends_with('%'))
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    let (hit, miss) = labels.split_at(labels.len() / 2);
    assert_eq!(hit, miss, "{out}");
}

/// Incomes from 500 to 100,000, most of them low, with a name a row.
fn countries() -> String {
    let mut csv = String::from("country,income_usd,life_years\n");
    for i in 0..60 {
        let income = 500.0 * 1.093f64.powi(i);
        let odd = match i {
            20 => 25.0,
            30 => -25.0,
            _ => f64::from(i % 3),
        };
        let life = 40.0 + 8.0 * (income / 500.0).ln() + odd;
        csv.push_str(&format!("Cty{i:02},{income:.0},{life:.1}\n"));
    }
    csv
}

#[test]
fn a_crowded_axis_is_logarithmic_and_says_so() {
    let csv = countries();
    // Values two hundred times apart, spread well enough on a plain axis, are
    // drawn on one; a log scale is asked for.
    let plain = ["scatter", "-x", "income_usd", "-y", "life_years"];
    assert!(!ok(&plain, &csv).contains("log scale"));
    let args = ["scatter", "-x", "income_usd", "-y", "life_years", "--logx"];
    let out = ok(&args, &csv);
    assert!(out.contains("60 points"), "{out}");
    assert!(flat(&out).contains("income usd on a log scale"), "{out}");
    assert!(out.contains("▏1k") && out.contains("▏10k"), "{out}");
    let both = ok(&[&args[..], &["--logy"]].concat(), &csv);
    assert!(flat(&both).contains("both on log scales"), "{both}");
}

#[test]
fn points_that_stand_out_are_named() {
    let csv = countries();
    let out = ok(&["scatter", "-x", "income_usd", "-y", "life_years", "--stats"], &csv);
    let said = flat(&out);
    assert!(said.contains("fit: life_years = "), "{out}");
    assert!(said.contains("furthest above: Cty20: "), "{out}");
    // Both names stand on the plot, beside their points.
    let plot: Vec<&str> = out.lines().filter(|l| l.contains("Cty20") || l.contains("Cty30")).collect();
    assert!(plot.iter().any(|l| l.contains("• Cty20") || l.contains("Cty20 •")), "{out}");
    let (code, _, err) = trend(&["hist", "--label", "country"], &csv);
    assert_eq!(code, 2, "{err}");
}

/// Whether a scatter of these columns names its outliers.
fn names_them(header: &str, names: &dyn Fn(usize) -> String, extra: &[&str]) -> String {
    let mut csv = format!("{header},x,y\n");
    for i in 0..30 {
        let y = i + if i == 7 { 40 } else { i % 3 };
        csv.push_str(&format!("{},{i},{y}\n", names(i)));
    }
    flat(&ok(&[&["scatter", "-x", "x", "-y", "y"][..], extra].concat(), &csv))
}

#[test]
fn outliers_are_named_only_by_the_one_column_of_names() {
    let said = "• ";
    // A file of bikes: one column of names.
    let bikes = names_them("Model", &|i| format!("Cargo {i}"), &[]);
    assert!(bikes.contains(&format!("{said}Cargo 7")), "{bikes}");
    // A survey of lakes: a site id beside the lake's name. Neither is taken.
    let site = |i: usize| format!("WI-{},Lake {i}", 1000 + 7 * i);
    let lakes = names_them("site_id,lake_name", &site, &[]);
    assert!(!lakes.contains("Lake ") && !lakes.contains("WI-"), "{lakes}");
    let asked = names_them("site_id,lake_name", &site, &["--label", "lake_name"]);
    assert!(asked.contains(&format!("{said}Lake 7")), "{asked}");
    let by_site = names_them("site_id,lake_name", &site, &["--label", "site_id"]);
    assert!(by_site.contains(&format!("{said}WI-1049")), "{by_site}");
    // Ids alone are no names, by the column's name or by their shape.
    for header in ["id", "ticket_id", "site"] {
        let out = names_them(header, &|i| format!("WI-{}", 1000 + i), &[]);
        assert!(!out.contains("WI-"), "{header}: {out}");
    }
}

#[test]
fn log_on_a_scatter_takes_the_axes_that_want_it() {
    let narrow = "a,b\n10,1\n11,2\n12,3\n13,4\n14,5\n";
    let (code, _, err) = trend(&["scatter", "--log"], narrow);
    assert_eq!(code, 2);
    assert!(err.starts_with("trend: --log: neither axis"), "{err}");
    let wide = "a,b\n1,5\n5,6\n9,7\n13,8\n";
    assert!(ok(&["scatter", "--log"], wide).contains("a on a log scale"));
    let (code, _, err) = trend(&["scatter", "--logx"], "a,b\n0,1\n2,2\n");
    assert_eq!(code, 2);
    assert!(err.contains("--logx needs values above zero"), "{err}");
}

#[test]
fn a_heat_map_of_counts_names_the_busiest_and_quietest() {
    let csv = "day,hour,commits\nTue,14,312\nTue,4,40\nSun,14,9\nSun,4,3\n";
    let out = ok(&["heat", "-x", "hour", "-y", "day", "-z", "commits"], csv);
    assert!(flat(&out).contains("Tue 14:00 is busiest with 312"), "{out}");
}

/// Orders delivered 30, 40 and 50 minutes after they were placed, in turn, and
/// two with no delivery time.
fn orders() -> String {
    let mut csv = String::from("Order Id,Placed At,Delivered At\n");
    for i in 0..90 {
        let (hour, took) = (i % 10, 30 + 10 * (i % 3));
        csv.push_str(&format!(
            "{i},2026-11-02 {hour:02}:00:00,2026-11-02 {hour:02}:{took}:00\n"
        ));
    }
    csv.push_str("90,2026-11-02 01:00:00,\n91,2026-11-02 01:00:00,\n");
    csv
}

#[test]
fn the_time_between_two_columns_is_a_value() {
    let csv = orders();
    let spec = "Delivered At-Placed At";
    let out = ok(&["hist", "-y", spec, "--unit", "min", "--target", "45", "-w", "76"], &csv);
    assert!(flat(&out).contains("33% are over 45 min (30 of 90)"), "{out}");
    assert!(out.contains("Delivered At − Placed At"), "{out}");
    assert!(flat(&out).contains("2 missing values skipped"), "{out}");
    // Without --unit the unit is chosen and said.
    let out = ok(&["hist", "-y", spec, "-w", "76"], &csv);
    assert!(flat(&out).contains("median 40 minutes"), "{out}");
    let out = ok(&["hist", "-y", spec, "--unit", "h", "-w", "76"], &csv);
    assert!(flat(&out).contains("median 0.7 h"), "{out}");
    // Times taken are averaged, not added.
    let out = ok(&["bar", "-x", "Placed At", "-y", spec, "-w", "76"], &csv);
    assert!(!flat(&out).contains("total of"), "{out}");
    let (code, _, err) = trend(&["hist", "-y", spec, "--unit", "ms2"], &csv);
    assert_ne!(code, 0);
    assert!(err.contains("s, min, h or days"), "{err}");
}

/// Three sections whose scores fall by 2, rise by 1 and have too few students.
fn grades() -> String {
    let mut csv = String::from("section,absences,final_score\n");
    for i in 0..30 {
        csv.push_str(&format!("A,{},{}\n", i % 10, 90 - 2 * (i % 10)));
    }
    for i in 0..20 {
        csv.push_str(&format!("B,{},{}\n", i % 5, 60 + i % 5));
    }
    for i in 0..5 {
        csv.push_str(&format!("C,{i},70\n"));
    }
    csv
}

#[test]
fn a_few_groups_of_a_scatter_get_a_panel_and_a_slope_each() {
    let csv = grades();
    let args = ["scatter", "-x", "absences", "-y", "final_score", "--facet", "section"];
    for width in ["40", "76", "200"] {
        let out = ok(&[&args[..], &["-w", width, "--stats"]].concat(), &csv);
        let said = flat(&out);
        assert!(said.contains("final score falls about 2 per absence"), "{out}");
        assert!(said.contains("A: n=30 slope=-2"), "{out}");
        assert!(said.contains("same scales in every panel"), "{out}");
    }
    let out = ok(&["scatter", "-x", "absences", "-y", "final_score", "--by", "section", "-w", "76"], &csv);
    assert!(!out.contains("straight-line"), "{out}");
    assert!(out.contains("o A  x B") || out.contains("o B  x A"), "{out}");
}

#[test]
fn a_bound_at_the_lowest_value_is_said_as_such() {
    let mut csv = String::from("absences,score\n");
    for i in 0..100 {
        let a = if i < 40 { 0 } else { i % 10 + 1 };
        csv.push_str(&format!("{a},{}\n", 90 - 3 * a));
    }
    let out = ok(&["scatter", "-w", "76"], &csv);
    assert!(flat(&out).contains("where absences is 0"), "{out}");
}

/// Eight weeks of hourly use: 2 at 19:00 on Tuesdays, 0.5 elsewhere, and half
/// as much again on one of those weeks.
fn meter() -> String {
    let mut csv = String::from("Meter ID,Interval Start,Usage (kWh)\n");
    for day in 0..56 {
        // 2026-03-02 is a Monday.
        let (month, date) = if day < 30 { (3, 2 + day) } else { (4, day - 29) };
        for hour in 0..24 {
            let use_ = if day % 7 == 1 && hour == 19 { 2.0 + f64::from(day / 49) } else { 0.5 };
            csv.push_str(&format!("817,2026-{month:02}-{date:02} {hour:02}:00,{use_}\n"));
        }
    }
    csv
}

#[test]
fn a_value_folded_by_hour_is_a_mean_and_says_so() {
    let csv = meter();
    for args in [&["heat", "--mean"][..], &["heat", "-x", "Interval Start", "-z", "Usage (kWh)"]] {
        let out = ok(&[args, &["-w", "76"]].concat(), &csv);
        let said = flat(&out);
        assert!(said.contains("average Usage (kWh) in that hour of the week, over 8 weeks"), "{out}");
        assert!(said.contains("Tue 19:00 is highest at 2.13 on average"), "{out}");
    }
    let out = ok(&["heat", "--sum", "-w", "76"], &csv);
    let said = flat(&out);
    assert!(said.contains("total Usage (kWh) in that hour of the week, over 8 weeks"), "{out}");
    assert!(said.contains("Tue 19:00 is highest at 17") && said.contains("in total"), "{out}");
}

#[test]
fn a_time_with_no_y_is_folded_and_an_id_is_no_axis() {
    let csv = meter();
    let out = ok(&["heat", "-x", "Interval Start", "-z", "Usage (kWh)", "--unit", "kWh", "-w", "76"], &csv);
    let said = flat(&out);
    assert!(out.contains("Usage (kWh) by weekday and hour"), "{out}");
    assert!(said.contains("Tue 19:00 is highest at 2.13 kWh on average"), "{out}");
    assert!(!said.contains("817"), "{out}");
    // A value column that is all dates is folded too, and no id is crossed.
    let mut days = String::from("Meter ID,day,use\n");
    for d in 1..=28 {
        days.push_str(&format!("817,2026-03-{d:02},{}\n", d % 5 + 1));
    }
    let out = ok(&["heat", "-x", "day", "-z", "use", "-w", "76"], &days);
    assert!(out.contains("use by weekday and hour") && !out.contains("817"), "{out}");
}

#[test]
fn any_heat_map_of_several_rows_a_cell_says_mean_or_total() {
    let csv = "shop,day,revenue,temperature\nA,Mon,10,20\nA,Mon,30,30\nB,Tue,5,10\n";
    let out = ok(&["heat", "-x", "day", "-y", "shop", "-z", "revenue", "--sum"], csv);
    assert!(flat(&out).contains("total revenue of the rows in each cell"), "{out}");
    let out = ok(&["heat", "-x", "day", "-y", "shop", "-z", "temperature"], csv);
    assert!(flat(&out).contains("average temperature of the rows in each cell"), "{out}");
    let out = ok(&["heat", "-x", "day", "-y", "shop", "-z", "revenue"], csv);
    assert!(flat(&out).contains("average revenue of the rows in each cell"), "{out}");
}

#[test]
fn very_wide_ranges_get_edges_at_ones_and_threes() {
    let mut rng = Rng::new(9);
    let mut all: Vec<f64> = (0..2000)
        .map(|_| (18.0 * normal(&mut rng).exp() * 10.0).round() / 10.0)
        .map(|v: f64| v.clamp(0.4, 900.0))
        .collect();
    all.extend([0.4, 5000.0, 13731.2]);
    let csv = column("duration_ms", &all);
    for width in ["40", "76", "200"] {
        let out = ok(&["hist", "-w", width], &csv);
        let said = flat(&out);
        assert!(said.contains("about 3 times as wide"), "{out}");
        for label in ["under 3 ", "3 to 10 ", "300 to 1,000", "10,000 and over", "smallest value is 0.4"] {
            assert!(said.contains(label), "{label}: {out}");
        }
        assert!(!said.contains("0.625"), "{out}");
        assert_eq!(row_counts(&out).iter().sum::<usize>(), all.len(), "{out}");
    }
}

/// A row's edge as its label says it: the upper one of `3 to 10` or `25–49`
/// (one past it for whole numbers).
fn upper_edge(line: &str) -> Option<f64> {
    let label = line.split(['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█']).next()?.trim();
    let number = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
    match label.split_once('–') {
        Some((_, to)) => Some(number(to)? + 1.0),
        None => number(label.split_once(" to ")?.1),
    }
}

#[test]
fn the_subtitle_states_the_factor_of_the_edges_drawn() {
    for (seed, spread, centre) in [(1, 0.7, 40.0), (2, 1.2, 25.0), (3, 2.0, 18.0), (4, 3.0, 50.0)] {
        let mut rng = Rng::new(seed);
        for whole in [true, false] {
            let all: Vec<f64> = (0..3000)
                .map(|_| centre * (spread * normal(&mut rng)).exp())
                .map(|v| if whole { v.round().max(1.0) } else { (v * 10.0).round().max(1.0) / 10.0 })
                .collect();
            let out = ok(&["hist", "--log", "-w", "100"], &column("v", &all));
            let said = flat(&out);
            let factor = if said.contains("bins double") {
                2.0
            } else if said.contains("about 3 times as wide") {
                3.0
            } else if said.contains("10 times as wide") {
                10.0
            } else {
                assert!(said.contains("bins widen as the values grow"), "{out}");
                continue;
            };
            let edges: Vec<f64> = out.lines().filter(|l| l.ends_with('%')).filter_map(upper_edge).collect();
            // The last row ends at the largest value, which is no edge.
            let inner = &edges[..edges.len() - usize::from(factor == 2.0)];
            for pair in inner.windows(2) {
                let found = pair[1] / pair[0];
                assert!((found / factor - 1.0).abs() < 0.12, "{found} is not {factor}: {out}");
            }
        }
    }
}

#[test]
fn the_axis_ends_at_the_largest_value_where_it_is_on_an_edge() {
    let mut rng = Rng::new(11);
    let mut all: Vec<f64> = (0..400)
        .map(|_| (72.0 + 12.0 * normal(&mut rng)).round().clamp(36.0, 99.0))
        .collect();
    all.extend([100.0, 100.0, 35.0]);
    let out = ok(&["hist", "-w", "76"], &column("score", &all));
    assert!(flat(&out).contains("bins of 5"), "{out}");
    assert!(!out.contains("105"), "{out}");
    assert!(flat(&out).contains("the last bin, 95–100, includes 100"), "{out}");
    assert!(!flat(&out).contains("not shown"), "{out}");
}

#[test]
fn the_ends_of_a_scatter_are_said_plainly_with_one_unit() {
    let mut csv = String::from("area,fish_species_count\n");
    for i in 0..50 {
        csv.push_str(&format!("{},{}\n", i + 1, 5 + i / 3));
    }
    let out = ok(&["scatter", "-w", "76", "--unit", "fish species"], &csv);
    let said = flat(&out);
    assert!(said.contains("where area is 10 or less"), "{out}");
    assert!(said.contains("19.5 where it is 41 or more"), "{out}");
    assert!(!said.contains("fish species where"), "{out}");
    let out = ok(&["scatter", "-w", "76", "--unit", "kinds"], &csv);
    assert_eq!(flat(&out).matches(" kinds where").count(), 1, "{out}");
    assert!(flat(&out).contains("area is 10 or less, 19.5 at 41 or more"), "{out}");
}

/// The colour of every cell of the runs format, with its character: of its ink,
/// or of its paint where that is all it has.
fn painted(args: &[&str], stdin: &str) -> Vec<Vec<(char, String)>> {
    let out = ok(&[args, &["--format", "runs"]].concat(), stdin);
    let body = out.split_once("\"lines\":").expect("lines").1;
    let mut rows = Vec::new();
    for line in body.split("],[") {
        let mut cells = Vec::new();
        for run in line.split("{\"t\":\"").skip(1) {
            let (text, rest) = run.split_once('"').unwrap();
            let style = rest.split('}').next().unwrap();
            let of = |key: &str| style.split(key).nth(1).map_or("", |c| &c[..7]);
            let (fg, bg) = (of("\"fg\":\""), of("\"bg\":\""));
            // A cell painted in a colour of its own, not the card's ground or
            // panel, is a full block.
            let full = !["", "#1c1c1c", "#262626"].contains(&bg);
            cells.extend(text.chars().map(|ch| match ch {
                ' ' if full => ('█', bg.to_string()),
                _ => (ch, fg.to_string()),
            }));
        }
        rows.push(cells);
    }
    rows
}

/// The columns of the bottom row of bars, by colour: `true` for lit.
fn lit_columns(rows: &[Vec<(char, String)>]) -> (Vec<usize>, Vec<usize>) {
    let bars = |r: &Vec<(char, String)>| r.iter().filter(|c| c.0 == '█').count();
    let bottom = rows.iter().rposition(|r| bars(r) > 10).expect("bars");
    let mut colours: Vec<(&String, Vec<usize>)> = Vec::new();
    for (x, (ch, fg)) in rows[bottom].iter().enumerate() {
        if *ch == '█' {
            match colours.iter_mut().find(|c| c.0 == fg) {
                Some(c) => c.1.push(x),
                None => colours.push((fg, vec![x])),
            }
        }
    }
    assert_eq!(colours.len(), 2, "{colours:?}");
    (colours[0].1.clone(), colours[1].1.clone())
}

#[test]
fn the_bins_past_a_limit_are_the_lit_ones() {
    // Every value from 10 to 69, 20 times: each bin of 5 is full.
    let all: Vec<f64> = (0..1200).map(|i| f64::from(10 + i % 60)).collect();
    let csv = column("minutes", &all);
    for (better, past) in [("lower", 25.0 / 60.0), ("higher", 35.0 / 60.0)] {
        let args = ["hist", "--target", "45", "--better", better, "-w", "76"];
        let (first, second) = lit_columns(&painted(&args, &csv));
        let (lit, calm) = match better {
            "lower" => (second, first),
            _ => (first, second),
        };
        let lit_share = lit.len() as f64 / (lit.len() + calm.len()) as f64;
        assert!((lit_share - past).abs() < 0.02, "{better}: {lit_share}");
        match better {
            "lower" => assert!(lit.iter().min() > calm.iter().max()),
            _ => assert!(lit.iter().max() < calm.iter().min()),
        }
    }
    // Without a limit the bars are all one colour.
    let rows = painted(&["hist", "-w", "76"], &csv);
    let colours: std::collections::HashSet<&String> =
        rows.iter().flatten().filter(|c| c.0 == '█').map(|c| &c.1).collect();
    assert_eq!(colours.len(), 1);
}

#[test]
fn the_rows_past_a_limit_are_the_lit_ones() {
    let mut all: Vec<f64> = donations();
    all.sort_by(f64::total_cmp);
    let csv = column("amount", &all);
    let rows = painted(&["hist", "--log", "--target", "100", "-w", "76"], &csv);
    let bars: Vec<(String, String)> = rows
        .iter()
        .filter_map(|r| {
            let bar = r.iter().find(|c| "█▉▊▋▌▍▎▏".contains(c.0))?;
            let label: String = r.iter().take_while(|c| !"█▉▊▋▌▍▎▏".contains(c.0)).map(|c| c.0).collect();
            Some((label.trim().to_string(), bar.1.clone()))
        })
        .collect();
    let lit = &bars.last().unwrap().1;
    assert_ne!(lit, &bars[0].1);
    for (label, colour) in &bars {
        let from: f64 = label
            .trim_start_matches("over ")
            .trim_start_matches("up to ")
            .split(['–', ' '])
            .next()
            .unwrap()
            .replace(',', "")
            .parse()
            .unwrap();
        let past = from > 100.0 || (label.starts_with("over ") && from >= 100.0);
        assert_eq!(colour == lit, past, "{label}");
    }
}

/// Forty lakes on a rising trend, two far above it and two far below.
fn lakes() -> String {
    let mut csv = String::from("area,species,lake\n");
    for i in 0..40 {
        let off = match i {
            8 => 14,
            30 => 11,
            12 => -9,
            33 => -12,
            _ => i % 3,
        };
        let name = match i {
            8 => "West Loon Lake".to_string(),
            30 => "Long Lake".to_string(),
            12 => "Lower Bass Lake".to_string(),
            33 => "Big Loon Lake".to_string(),
            _ => format!("Pond {i}"),
        };
        csv.push_str(&format!("{},{},{name}\n", i * 10, 12 + i / 2 + off));
    }
    csv
}

#[test]
fn every_name_in_a_scatter_sentence_is_beside_its_dot_or_numbered() {
    let csv = lakes();
    for width in ["40", "76", "130", "200"] {
        let out = ok(&["scatter", "-x", "area", "-y", "species", "--label", "lake", "-w", width], &csv);
        let said = flat(&out);
        let lines: Vec<&str> = out.lines().collect();
        let axis = lines.iter().rposition(|l| l.contains('▏')).unwrap();
        let top = lines.iter().position(|l| l.trim_start().starts_with(char::is_numeric) && !l.contains("points")).unwrap();
        let (plot, under) = (lines[top..axis].join("\n"), lines[axis..].join(" "));
        for name in ["West Loon Lake", "Long Lake", "Lower Bass Lake", "Big Loon Lake"] {
            let head = lines[..top].join(" ");
            if flat(&head).contains(name) {
                assert!(plot.contains(name) || under.contains(name), "{name} at {width}: {out}");
            }
        }
        let above = said.split("furthest above the trend: ").nth(1).map(|s| s.split(';').next().unwrap());
        assert!(above.is_none_or(|s| s.matches("Lake").count() <= 4), "{out}");
    }
}

#[test]
fn group_sizes_are_rows_where_the_unit_is_points() {
    let args = ["scatter", "-x", "absences", "-y", "final_score", "--facet", "section", "-w", "76"];
    let csv = grades();
    let out = ok(&[&args[..], &["--unit", "points"]].concat(), &csv);
    assert!(flat(&out).contains("falls about 2 points per absence in section A"), "{out}");
    assert!(!out.contains("30 points"), "{out}");
    let out = ok(&args, &csv);
    assert!(flat(&out).contains("A · 30 points"), "{out}");
}

#[test]
fn a_folded_heat_map_gives_a_figure_per_row_and_the_three_highest_cells() {
    // Calls: 3 on Mondays at 11:00, 2 at 10:00, 1 on Tuesdays at 11:00, over
    // three weeks; 2026-03-02 is a Monday.
    let mut csv = String::from("id,started_at\n");
    let mut id = 0;
    for week in 0..3 {
        for (day, hour, calls) in [(2, 11, 3), (2, 10, 2), (3, 11, 1), (8, 0, 0)] {
            for _ in 0..calls {
                id += 1;
                csv.push_str(&format!("{id},2026-03-{:02} {hour:02}:15\n", day + 7 * week));
            }
        }
    }
    let out = ok(&["heat", "-x", "started_at", "--unit", "calls", "-w", "76"], &csv);
    let said = flat(&out);
    assert!(said.contains("calls in each hour of the week, added up over 1"), "{out}");
    assert!(said.contains("Mon 11:00 9 · Mon 10:00 6 · Tue 11:00 3"), "{out}");
    assert!(said.contains("total"), "{out}");
    let row = out.lines().find(|l| l.starts_with("Mon ") && !l.contains(':')).unwrap();
    assert!(row.trim_end().ends_with("15"), "{out}");
    let out = ok(&["heat", "-x", "started_at", "-w", "76"], &csv);
    assert!(flat(&out).contains("rows in each hour of the week, added up over"), "{out}");
    // With no -y and no -z the rows are counted: no number is taken unasked.
    let out = ok(&["heat", "-w", "76"], &meter());
    assert!(flat(&out).contains("rows in each hour of the week"), "{out}");
    let out = ok(&["heat", "-z", "Usage (kWh)", "-w", "76"], &meter());
    assert!(flat(&out).contains("mean") && flat(&out).contains("Tue 19:00 2.13"), "{out}");
}

#[test]
fn a_folded_cell_is_the_mean_of_its_own_rows_however_many_there_are() {
    use trend::chart::{heat, Combine, Options};
    use trend::data::{load, Value};
    for seed in 1..25 {
        let mut rng = Rng::new(seed);
        let scale = [1.0, 10.0, 400.0][seed as usize % 3];
        let places = if seed % 2 == 0 { 0 } else { 2 };
        // 2026-03-02 is a Monday; three weeks, 1 to 6 rows in an hour.
        let mut csv = String::from("when,z\n");
        let mut held = vec![Vec::new(); 7 * 24];
        for day in 0..21 {
            for hour in 0..24 {
                for i in 0..1 + rng.below(6) {
                    let raw = scale * (rng.below(1000) as f64 / 100.0);
                    let z: f64 = format!("{raw:.places$}").parse().unwrap();
                    csv.push_str(&format!("2026-03-{:02} {hour:02}:{:02},{z}\n", 2 + day, i * 7));
                    held[day % 7 * 24 + hour].push(z);
                }
            }
        }
        let table = load::parse_str(&csv, "x.csv").unwrap();
        for combine in [Combine::Auto, Combine::Mean, Combine::Sum] {
            let options = Options { combine, ..Options::default() };
            let (grid, _, _) = heat::values_by_hour(&table, 0, 1, &options).unwrap();
            for (cell, value) in grid.columns[2].values.iter().enumerate() {
                let &Value::Num(said) = value else {
                    panic!("an empty cell");
                };
                let rows = &held[cell];
                let sum: f64 = rows.iter().sum();
                if combine == Combine::Sum {
                    assert!((said - sum).abs() < 1e-6, "{said} {rows:?}");
                    continue;
                }
                let mean = sum / rows.len() as f64;
                let low = rows.iter().copied().fold(f64::INFINITY, f64::min);
                let high = rows.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                assert!(said >= low - 0.005 * low && said <= high + 0.005 * high, "{said} {rows:?}");
                let slack = if mean >= 100.0 { 0.5 } else { 0.05 };
                assert!((said - mean).abs() <= slack + 1e-9, "{said} for {mean}: {rows:?}");
            }
        }
        // The figure right of a weekday is the mean of all its rows.
        let out = ok(&["heat", "-z", "z", "-w", "120"], &csv);
        for (day, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].iter().enumerate() {
            let line = out.lines().find(|l| l.starts_with(&format!("{name} ")) && !l.contains(':'));
            let said: f64 = line.unwrap().split_whitespace().last().unwrap().replace(',', "").parse().unwrap();
            let rows: Vec<f64> = held[day * 24..][..24].concat();
            let mean = rows.iter().sum::<f64>() / rows.len() as f64;
            assert!((said - mean).abs() <= 0.51, "{name}: {said} for {mean}\n{out}");
        }
    }
}

#[test]
fn a_slope_is_told_over_a_step_people_use() {
    for (scale, step, tens) in [(1usize, "10,000 km", 1), (2, "10,000 km", 1), (5, "50,000 km", 5)] {
        let mut csv = String::from("kind,odometer_km,price_gbp\n");
        for i in 0..40 {
            // Kind a loses 0.07 a km, b 0.11; c does not move but for noise.
            let km = i * 2_500 * scale;
            let per = |p: usize| 40_000 * scale - km * p / 100;
            csv.push_str(&format!("a,{km},{}\n", per(7)));
            csv.push_str(&format!("b,{km},{}\n", per(11)));
            csv.push_str(&format!("c,{km},{}\n", 20_000 * scale + i % 3));
        }
        let args = ["scatter", "-x", "odometer_km", "-y", "price_gbp", "--facet", "kind", "--unit", "£"];
        let said = flat(&ok(&[&args[..], &["-w", "100"]].concat(), &csv));
        let lost = |p: usize| {
            let v = p * 100 * tens;
            match v >= 1000 {
                true => format!("£{},{:03}", v / 1000, v % 1000),
                false => format!("£{v}"),
            }
        };
        let first = format!("price falls about {} per {step} in kind a", lost(7));
        assert!(said.contains(&first), "{said}");
        assert!(said.contains(&format!(", {} in b", lost(11))), "{said}");
    }
}

/// `n` draws of a normal, by Box and Muller.
fn normals(rng: &mut Rng, n: usize, mean: f64, sd: f64) -> Vec<f64> {
    let mut unit = || (rng.below(1_000_000) + 1) as f64 / 1_000_001.0;
    (0..n)
        .map(|_| {
            let (a, b) = (unit(), unit());
            let z = (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos();
            ((mean + sd * z) * 2.0).round() / 2.0
        })
        .collect()
}

fn hist_said(values: &[f64]) -> String {
    flat(&ok(&["hist", "--even", "-w", "90"], &column("score", values)))
}

#[test]
fn two_humps_are_told_and_one_hump_or_a_long_tail_never() {
    for seed in 1..40 {
        let mut rng = Rng::new(seed);
        let apart = [10.0, 11.0, 12.0][seed as usize % 3];
        let first = [120, 200, 300][seed as usize / 3 % 3];
        let mut values = normals(&mut rng, first, 50.0, 6.0);
        values.extend(normals(&mut rng, 400 - first, 50.0 + apart * 6.0, 6.0));
        let said = hist_said(&values);
        assert!(said.contains("two groups"), "{seed} {apart} {first}: {said}");
        // Humps that run into each other are for the eye: nothing is claimed.
        let mut touching = normals(&mut rng, first, 50.0, 6.0);
        touching.extend(normals(&mut rng, 400 - first, 68.0, 6.0));
        assert!(!hist_said(&touching).contains("two groups"), "{seed} {first}");
        for n in [60, 250, 1500] {
            let one = hist_said(&normals(&mut rng, n, 50.0, 8.0));
            assert!(!one.contains("two groups"), "{seed} {n}: {one}");
            let tail: Vec<f64> = (0..n)
                .map(|_| {
                    let u = (rng.below(1_000_000) + 1) as f64 / 1_000_001.0;
                    (-u.ln() * 200.0).round() / 2.0
                })
                .collect();
            let long = hist_said(&tail);
            assert!(!long.contains("two groups"), "{seed} {n}: {long}");
            let flat: Vec<f64> = (0..n).map(|_| rng.below(600) as f64 / 2.0).collect();
            let level = hist_said(&flat);
            assert!(!level.contains("two groups"), "{seed} {n}: {level}");
        }
    }
}

#[test]
fn a_long_unit_is_said_once_and_quartiles_keep_the_datas_decimals() {
    let mut rng = Rng::new(4);
    let values = normals(&mut rng, 201, 30.0, 5.0);
    let args = ["hist", "--unit", "points out of 50", "-w", "90"];
    let out = flat(&ok(&args, &column("score", &values)));
    assert_eq!(out.matches("points out of 50").count(), 1, "{out}");
    let (_, tail) = out.split_once("between ").expect("a middle half");
    for word in tail.split_whitespace().filter(|w| w.starts_with(|c: char| c.is_ascii_digit())).take(1) {
        let places = word.trim_end_matches([';', ',']).split_once('.').map_or(0, |p| p.1.len());
        assert!(places <= 1, "{word}: {out}");
    }
}

#[test]
fn a_target_is_one_unbroken_rule_at_every_width() {
    for seed in 1..5 {
        let mut rng = Rng::new(seed);
        let values: Vec<f64> = (0..400)
            .map(|i| (rng.below(20) + rng.below(20) + i % 3 * rng.below(8)) as f64)
            .collect();
        let target = [8.0, 20.0, 33.0, 2.0][seed as usize % 4].to_string();
        let csv = column("wait", &values);
        for width in 40..=200 {
            let width = width.to_string();
            let out = ok(&["hist", "--target", &target, "--better", "lower", "-w", &width], &csv);
            let lines: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
            let label = lines
                .iter()
                .position(|l| l.contains(&'┊') && l.iter().collect::<String>().contains("over "))
                .expect("the rule is named");
            // The label may stand on either side of the rule.
            let text: String = lines[label].iter().collect();
            let marks: Vec<usize> = (0..lines[label].len()).filter(|&i| lines[label][i] == '┊').collect();
            assert_eq!(marks.len(), 1, "{text}");
            let axis = (label..lines.len()).find(|&i| lines[i].contains(&'▏')).unwrap();
            for row in &lines[label + 1..axis] {
                assert_eq!(row.get(marks[0]), Some(&'┊'), "width {width}:\n{out}");
            }
        }
    }
}

#[test]
fn a_difference_of_clocks_prints_one_decimal_at_most_and_each_figure_once() {
    let mut csv = String::from("in,out\n");
    for i in 0..101 {
        let seconds = 300 + i * 37 % 1500;
        csv.push_str(&format!("2026-11-02 09:00:00,2026-11-02 09:{:02}:{:02}\n", seconds / 60, seconds % 60));
    }
    let out = ok(&["hist", "-y", "out-in", "--unit", "min", "--target", "20", "--better", "lower", "-w", "76"], &csv);
    let said = flat(&out);
    assert_eq!(said.matches("median").count(), 1, "{out}");
    let (_, tail) = said.split_once("median ").unwrap();
    let number = tail.split_whitespace().next().unwrap();
    assert!(number.split_once('.').is_none_or(|p| p.1.len() == 1), "{out}");
}

#[test]
fn long_times_in_seconds_are_read_in_minutes() {
    let mut rng = Rng::new(8);
    let mut values: Vec<f64> = (0..300).map(|_| (35 + rng.below(20)) as f64).collect();
    values.extend((0..200).map(|_| (380 + rng.below(70)) as f64));
    let csv = column("took", &values);
    for width in ["50", "76", "140"] {
        let out = ok(&["hist", "--unit", "s", "-w", width], &csv);
        let said = flat(&out);
        assert!(said.contains("two groups") && said.contains(" min ") && said.contains("up"), "{out}");
        let axis = out.lines().find(|l| l.contains('▏')).unwrap();
        assert!(axis.contains("min") && !axis.contains("400"), "{out}");
    }
    let short = column("took", &values[..300]);
    let out = ok(&["hist", "--unit", "s", "-w", "76"], &short);
    assert!(!out.contains("min"), "{out}");
}

#[test]
fn with_no_relation_only_points_clearly_apart_in_y_are_named() {
    let table = |odd: &[(usize, f64)]| {
        let mut csv = String::from("district,spend,rate\n");
        for i in 0..28 {
            let rate = odd.iter().find(|o| o.0 == i).map_or(75.0 + (i * 17 % 11) as f64 / 2.0, |o| o.1);
            csv.push_str(&format!("Town{},{},{rate}\n", "a".repeat(i + 1), 10_000 + i * 13 % 28 * 400));
        }
        csv
    };
    let args = ["scatter", "-x", "spend", "-y", "rate", "-w", "90"];
    let plain = flat(&ok(&args, &table(&[])));
    assert!(plain.contains("no linear relation"), "{plain}");
    assert!(!plain.contains("highest:") && !plain.contains("trend"), "{plain}");
    let apart = flat(&ok(&args, &table(&[(3, 95.0), (20, 55.0)])));
    assert!(apart.contains("• Townaaaa 90"), "{apart}");
    assert!(!apart.contains("furthest"), "{apart}");
}

#[test]
fn a_tall_scatter_places_lone_points_on_braille_dots() {
    let mut csv = String::from("a,b\n");
    for i in 0..30 {
        csv.push_str(&format!("{i},{}\n", i * 37 % 41));
    }
    let braille = |out: &str| out.chars().any(|c| ('\u{2800}'..='\u{28ff}').contains(&c));
    let tall = ok(&["scatter", "-x", "a", "-y", "b", "-w", "80"], &csv);
    assert!(braille(&tall), "{tall}");
    let short = ok(&["scatter", "-x", "a", "-y", "b", "-w", "48"], &csv);
    assert!(!braille(&short), "{short}");
}

/// Events of a week in the hours `open`, `busy` of them in the two weekend
/// hours, else one to five.
fn events(open: std::ops::Range<usize>, busy: usize) -> String {
    let mut csv = String::from("at\n");
    for day in 2..9 {
        for hour in open.clone() {
            let weekend = day >= 7 && (hour == open.start + 3 || hour == open.start + 4);
            for i in 0..if weekend { busy } else { 1 + (day * hour) % 5 } {
                csv.push_str(&format!("2026-11-{day:02}T{hour:02}:{:02}:00\n", i % 60));
            }
        }
    }
    csv
}

#[test]
fn closed_hours_are_left_out_at_the_ends_of_the_day_only() {
    let args = ["heat", "-w", "90"];
    let out = flat(&ok(&args, &events(7..22, 3)));
    assert!(out.contains("no rows before 07:00 or from 22:00 on"), "{out}");
    assert!(!out.contains("cells are 0"), "{out}");
    let late = flat(&ok(&args, &events(9..24, 3)));
    assert!(late.contains("no rows before 09:00") && !late.contains(":00 on"), "{late}");
    let all = flat(&ok(&args, &events(0..24, 3)));
    assert!(!all.contains("no rows"), "{all}");
    // A closed hour at noon stays.
    let mut noon = events(7..12, 3);
    noon.push_str(&events(13..18, 3)[3..]);
    let out = ok(&args, &noon);
    let axis = out.lines().find(|l| l.contains("11") && l.contains("13")).unwrap_or_default();
    assert!(axis.contains("12"), "{out}");
}

#[test]
fn a_few_far_cells_do_not_flatten_the_scale() {
    for width in ["50", "90", "140"] {
        let far = flat(&ok(&["heat", "-w", width], &events(7..22, 60)));
        assert!(far.contains("the top colour is "), "{far}");
        assert!(far.contains("60"), "{far}");
        let near = flat(&ok(&["heat", "-w", width], &events(7..22, 7)));
        assert!(!near.contains("the top colour"), "{near}");
    }
}
