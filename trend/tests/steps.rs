//! A series with a few lasting steps is marked and told by them; a noisy one on
//! a log scale is judged by its logs, and a long run of years is summed up by
//! decades.

use trend::cli::{run, Input, Output};

fn drawn(args: &[&str], csv: &str) -> String {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    assert_eq!(code, 0, "{args:?}: {}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

/// The chart of `commit,build,size`, a row an hour or so apart.
fn chart(sizes: &[f64], id: impl Fn(usize) -> String, extra: &[&str]) -> String {
    let rows: String = sizes
        .iter()
        .enumerate()
        .map(|(i, v)| {
            format!("{},2026-11-{:02} {:02}:00,{v}\n", id(i), 1 + i / 8, (i % 8) * 3)
        })
        .collect();
    let mut args = vec!["line", "-x", "at", "-y", "kb", "--unit", "KB"];
    args.extend(["-w", "100", "--color", "never", "--stats"]);
    args.extend(extra);
    drawn(&args, &format!("commit,at,kb\n{rows}"))
}

/// Levels of `(rows, size)`, each row a little off its level.
fn levels(parts: &[(usize, f64)]) -> Vec<f64> {
    parts
        .iter()
        .flat_map(|&(n, v)| std::iter::repeat_n(v, n))
        .enumerate()
        .map(|(i, v)| v + (i % 3) as f64 / 10.0)
        .collect()
}

fn hash(i: usize) -> String {
    format!("c{i:06x}")
}

fn line<'a>(out: &'a str, head: &str) -> &'a str {
    out.lines().find(|l| l.starts_with(head)).unwrap_or_else(|| panic!("no {head}\n{out}"))
}

#[test]
fn two_sharp_steps_are_marked_with_their_sizes_and_both_are_told() {
    // 400.0.. then 600.0.. from row 60, 450.0.. from row 100.
    let v = levels(&[(60, 400.0), (40, 600.0), (40, 450.0)]);
    let out = chart(&v, hash, &["--auto"]);
    // Rows 59 and 60 are 400.2 and 600; rows 99 and 100 are 600 and 450.1.
    assert_eq!((v[59], v[60], v[99], v[100]), (400.2, 600.0, 600.0, 450.1));
    for said in [
        "kb jumped 199.8 KB at Nov 8, 12:00 and fell 149.9 KB at Nov 13, 12:00",
        "+199.8 KB, Nov 8, 12:00 · c00003c",
        "−149.9 KB, Nov 13, 12:00 · c000064",
    ] {
        assert!(out.contains(said), "{said}\n{out}");
    }
    assert!(!out.contains("low ") && !out.contains("high "), "{out}");
    assert_eq!(
        line(&out, "step: 2026-11-08"),
        "step: 2026-11-08T12:00 +199.8 from 400.2 to 600 (commit c00003c); \
         level about 400.1 before, about 600.1 after"
    );
}

#[test]
fn a_lone_step_is_told_from_what_to_what() {
    let out = chart(&levels(&[(60, 400.0), (60, 300.0)]), hash, &["--auto"]);
    let said = "kb fell 100.2 KB at Nov 8, 12:00, from 400.2 to 300";
    assert!(out.contains(said), "{out}");
    assert!(out.contains("−100.2 KB, Nov 8, 12:00 · c00003c"), "{out}");
}

#[test]
fn rows_are_named_only_by_a_column_of_different_short_values() {
    let v = levels(&[(60, 400.0), (60, 300.0)]);
    for id in [
        &(|i: usize| format!("v{}", i % 7)) as &dyn Fn(usize) -> String,
        &|i| format!("a commit message far too long {i}"),
    ] {
        let out = chart(&v, id, &["--auto"]);
        assert!(out.contains("−100.2 KB, Nov 8, 12:00"), "{out}");
        assert!(!out.contains(" · v") && !out.contains("(commit"), "{out}");
    }
}

#[test]
fn four_steps_are_too_many_to_mark() {
    let v = levels(&[(30, 100.0), (30, 400.0), (30, 200.0), (30, 600.0), (30, 300.0)]);
    let out = chart(&v, hash, &[]);
    assert!(!out.contains("jumped") && !out.contains("+300 KB"), "{out}");
    assert_eq!(out.lines().filter(|l| l.starts_with("step: ")).count(), 4, "{out}");
}

#[test]
fn a_ramp_is_no_step() {
    let v: Vec<f64> = (0..120).map(|i| 100.0 + 2.0 * i as f64).collect();
    let out = chart(&v, hash, &[]);
    assert!(!out.contains("jumped") && !out.contains("step:"), "{out}");
}

/// xorshift64*, normal by Box and Muller.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (a, b) = (1.0 - self.unit(), self.unit());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// 120 years from 1900 whose logs are normal around `centre(i)`.
fn years(rng: &mut Rng, centre: impl Fn(usize) -> f64) -> Vec<f64> {
    (0..120).map(|i| (centre(i) + 1.5 * rng.normal()).exp().round().max(1.0)).collect()
}

fn yearly(v: &[f64], extra: &[&str]) -> String {
    let rows: String = v.iter().enumerate().map(|(i, v)| format!("{},{v}\n", 1900 + i)).collect();
    let mut args = vec!["line", "-x", "year", "-y", "deaths", "--log", "-w", "100"];
    args.extend(["--color", "never"]);
    args.extend(extra);
    drawn(&args, &format!("year,deaths\n{rows}"))
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// `1,234` for a whole number below a million.
fn grouped(v: f64) -> String {
    let mut s = format!("{v:.0}");
    let mut at = s.len();
    while at > 3 {
        at -= 3;
        s.insert(at, ',');
    }
    s
}

#[test]
fn a_fall_over_orders_of_magnitude_is_told_by_the_means_of_its_ends() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let v = years(&mut rng, |i| 11.0 - 4.0 * i as f64 / 119.0);
    let out = yearly(&v, &[]);
    let (first, last) = (mean(&v[..24]), mean(&v[96..]));
    assert!(last < first && first < 999_999.0, "{first} {last}");
    let head = format!("deaths averages {} up to 1923", grouped(first));
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains(&head), "{head}\n{out}");
    assert!(words.contains("from 1996 on"), "{out}");
}

#[test]
fn heavy_tailed_noise_with_no_drift_is_told_of_none() {
    let mut rng = Rng(0x0123_4567_89AB_CDEF);
    let claimed = (0..200)
        .filter(|_| {
            let out = yearly(&years(&mut rng, |_| 9.0), &[]);
            out.contains(" up to ") || out.contains("from then on")
        })
        .count();
    assert!(claimed <= 2, "{claimed} of 200");
}

#[test]
fn a_long_noisy_run_of_years_has_its_means_by_decade() {
    let mut rng = Rng(0x5555_AAAA_1234_9876);
    let v = years(&mut rng, |_| 8.0);
    let out = yearly(&v[..118], &["--stats"]);
    let said = line(&out, "deaths mean by decade: ");
    let first = format!("1900s {}", grouped_or_short(mean(&v[..10])));
    let last = format!("2010s (8 years) {}", grouped_or_short(mean(&v[110..118])));
    assert!(said.contains(&first) && said.ends_with(&last), "{first} {last}\n{said}");
    assert_eq!(said.split(", ").count(), 12, "{said}");
    // A shorter run has none.
    assert!(!yearly(&v[..30], &["--stats"]).contains("by decade"));
}

/// As the stats write a mean of whole numbers.
fn grouped_or_short(v: f64) -> String {
    if v >= 1000.0 {
        grouped(v.round())
    } else {
        format!("{}", (v * 10.0).round() / 10.0)
    }
}

/// `year,v`, a row every five years from 1955.
fn five_yearly(v: &[f64]) -> String {
    let rows: String =
        v.iter().enumerate().map(|(i, v)| format!("{},{v}\n", 1955 + 5 * i)).collect();
    drawn(&["line", "-w", "100", "--color", "never", "--stats"], &format!("year,v\n{rows}"))
}

#[test]
fn a_smooth_decline_in_few_rows_is_no_step() {
    let out = five_yearly(&[6.49, 6.77, 6.84, 6.88, 6.74, 6.32, 5.54, 4.48, 3.61, 3.22, 2.81]);
    assert!(out.contains("v fell 57%, from 6.49 to 2.81"), "{out}");
    assert!(!out.contains("steps ") && !out.contains("step:") && !out.contains("about"), "{out}");
}

#[test]
fn a_change_over_several_rows_is_no_step_and_no_level() {
    // Level, five rows up, then climbing on.
    let v: Vec<f64> = (0..200)
        .map(|i| match i {
            0..=119 => 300.0 + (i % 3) as f64,
            120..=124 => 300.0 + 340.0 * (i - 119) as f64,
            _ => 2000.0 + 12.0 * (i - 124) as f64,
        })
        .collect();
    let out = chart(&v, hash, &[]);
    for never in ["jumped", "rose about", "about +", "step:", "level about"] {
        assert!(!out.contains(never), "{never}\n{out}");
    }
}

#[test]
fn a_level_is_about_only_where_the_stretch_is_flat() {
    // A sharp step, then a climb of as much again: no level to speak of.
    let v: Vec<f64> = (0..120)
        .map(|i| if i < 60 { 100.0 } else { 300.0 + 2.0 * (i - 60) as f64 })
        .collect();
    let out = chart(&v, hash, &[]);
    let step = line(&out, "step: ");
    assert!(step.contains("+200 from 100 to 300") && !step.contains("about"), "{step}");
}

#[test]
fn a_cycle_of_logs_says_so() {
    let rows = |logs: bool| -> String {
        (0..120)
            .map(|i| {
                let turn = (f64::from(i) * std::f64::consts::TAU / 10.0).sin();
                let v = if logs { (4.0 + 2.0 * turn).exp() } else { 100.0 + 20.0 * turn };
                format!("{},{v:.2}\n", 1800 + i)
            })
            .collect()
    };
    let out = |logs| {
        let args = ["line", "-w", "100", "--color", "never", "--stats"];
        drawn(&args, &format!("year,v\n{}", rows(logs)))
    };
    let logged = out(true);
    let said = line(&logged, "v cycle: ");
    assert!(said.contains("(autocorrelation of the logs "), "{said}");
    let plain = out(false);
    let said = line(&plain, "v cycle: ");
    assert!(said.contains("(autocorrelation ") && !said.contains("logs"), "{said}");
}

#[test]
fn the_columns_line_makes_the_exception_the_note_makes() {
    // Swinging values with one far above and one far below.
    let mut rng = Rng(0x7777_1234_ABCD_0001);
    let rows: String = (0..300)
        .map(|i| {
            let v = match i {
                100 => 5000.0,
                200 => 5.0,
                _ => (1000.0 + 300.0 * rng.normal()).round(),
            };
            format!("{i},{v}\n")
        })
        .collect();
    let args = ["line", "--auto", "-w", "80", "--color", "never", "--stats"];
    let out = drawn(&args, &format!("t,v\n{rows}"));
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let columns = line(&out, "columns: ");
    let (_, but) = columns.split_once("of the values in it").unwrap_or_default();
    let but = but.split(';').next().unwrap_or_default();
    assert!(but.starts_with(", but ") && but.ends_with("own height"), "{columns}");
    assert_eq!(words.matches(but).count(), 2, "{but}\n{out}");
}

#[test]
fn a_shared_extreme_of_a_scatter_says_how_many_hold_it() {
    let csv = "a,b\n3,1\n5,1\n7,4\n9,1\n9,2\n";
    let out = drawn(&["scatter", "-x", "a", "-y", "b", "--stats", "--color", "never"], csv);
    for said in ["min b=1 at a=3 (first of 3)", "max a=9 at b=1 (first of 2)"] {
        assert!(out.lines().any(|l| l == said), "{said}\n{out}");
    }
    assert!(out.lines().any(|l| l == "max b=4 at a=7"), "{out}");
    assert!(out.lines().any(|l| l == "min a=3 at b=1"), "{out}");
}

#[test]
fn the_leader_of_a_step_stops_at_its_upper_end() {
    let braille = |c: char| ('\u{2800}'..='\u{28ff}').contains(&c);
    let v = levels(&[(60, 400.0), (40, 600.0), (40, 450.0)]);
    for width in ["64", "76", "100"] {
        let out = chart(&v, hash, &["-w", width, "--color", "always"]);
        // The cells without their colours.
        let mut plain = String::new();
        let mut code = false;
        for c in out.chars() {
            match c {
                '\u{1b}' => code = true,
                'm' if code => code = false,
                c if !code => plain.push(c),
                _ => {}
            }
        }
        let grid: Vec<Vec<char>> = plain.lines().map(|l| l.chars().collect()).collect();
        let at = |x: usize, y: usize| grid.get(y).and_then(|r| r.get(x)).copied().unwrap_or(' ');
        let mut leaders = 0;
        for (y, row) in grid.iter().enumerate() {
            for x in 1..row.len() {
                if at(x, y) != '│' || !row.contains(&'─') && !row.iter().any(|&c| braille(c)) {
                    continue;
                }
                leaders += 1;
                assert!(
                    !braille(at(x - 1, y)) && !braille(at(x + 1, y)),
                    "{width}: a leader beside the run at {x},{y}\n{plain}"
                );
            }
        }
        assert!(leaders >= 2, "{width}\n{plain}");
    }
}
