//! The command line: the library entry point and a few runs of the binary.

mod readback;

use std::io::Write;
use std::process::{Command, Stdio};

use trend::cli::{run, Input, Output};
use trend::data::json::{parse, Json};

const DAILY: &str = "date,revenue,cost\n2026-11-01,10,4\n2026-11-02,14,6\n2026-11-03,9,5\n";

/// `(exit code, stdout, stderr)`; `stdin` of `None` is a terminal.
fn trend(args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = stdin.unwrap_or_default().as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input {
            reader: &mut reader,
            is_terminal: stdin.is_none(),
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

fn ok(args: &[&str], stdin: &str) -> String {
    let (code, out, err) = trend(args, Some(stdin));
    assert_eq!(code, 0, "{args:?}: {err}");
    assert!(err.is_empty());
    out
}

#[track_caller]
fn fails(args: &[&str], stdin: Option<&str>, expected: &str) {
    let (code, out, err) = trend(args, stdin);
    assert_eq!(code, 2, "{args:?}: {out}{err}");
    assert!(out.is_empty());
    assert_eq!(err, format!("{expected}\n"), "{args:?}");
}

const COLUMNS: &str = "  columns: date (time), revenue (number), cost (number)";

#[test]
fn file_errors() {
    fails(
        &["/no/such/file.csv"],
        None,
        "trend: file not found: /no/such/file.csv\n  check the path, or pipe the data in: cat data.csv | trend",
    );
    fails(
        &[],
        None,
        "trend: no input file\n  trend data.csv\n  cat data.csv | trend",
    );
    fails(
        &[],
        Some(""),
        "trend: stdin is empty\n  give a file with a header row and at least one data row",
    );
    fails(
        &[],
        Some("date,v\n"),
        "trend: stdin has no data rows\n  give a file with a header row and at least one data row",
    );
    fails(
        &[],
        Some("1,2\n3,oops\n"),
        "trend: stdin has no header row\n  add a first line that names the columns, such as: date,value",
    );
}

#[test]
fn numeric_stdin_keeps_its_first_row() {
    let table = trend::data::load::read(None, &mut "1,10\n2,20\n3,30\n".as_bytes()).unwrap();
    assert_eq!(table.row_count, 3);
    assert_eq!(table.columns[0].name, "1");
    assert_eq!(table.columns[1].name, "2");
    assert_eq!(table.columns[1].label(0).as_deref(), Some("10"));
}

#[test]
fn column_errors() {
    fails(
        &["-y", "revnue"],
        Some(DAILY),
        &format!("trend: no column 'revnue'\n{COLUMNS}\n  did you mean -y revenue?"),
    );
    fails(
        &["-x", "dat_", "-y", "cost"],
        Some(DAILY),
        &format!("trend: no column 'dat_'\n{COLUMNS}\n  did you mean -x date?"),
    );
    fails(
        &["-y", "date"],
        Some(DAILY),
        &format!("trend: column 'date' holds times, not numbers\n{COLUMNS}\n  pass a number column to -y"),
    );
    let bad = "date,sales\n2026-11-01,1\n2026-11-02,oops\n2026-11-03,n.a.\n2026-11-04,?\n2026-11-05,x\n";
    fails(
        &["-y", "sales"],
        Some(bad),
        "trend: column 'sales' is not numeric\n  row 2 (line 3): 'oops'\n  row 3 (line 4): 'n.a.'\n  row 4 (line 5): '?'\n  leave the cell empty for a gap\n  or name what stands for missing: --na VALUE",
    );
    fails(
        &["--by", "date", "-y", "revenue,cost"],
        Some(DAILY),
        "trend: --by needs exactly one y column, got 2: revenue, cost\n  pass one: -y revenue",
    );
    fails(
        &["-y", "Ca"],
        Some("date,ca,CA\n2026-01-01,1,2\n"),
        "trend: 'Ca' matches several columns\n  they are: ca, CA\n  give the exact name, such as -y ca",
    );
}

#[test]
fn column_names_are_not_guessed() {
    let data = "month,revenue,cost,region\n2026-01,1,2,a\n2026-02,3,4,b\n";
    let columns = "  columns: month (time), revenue (number), cost (number), region (text)";
    for (flag, word, meant) in [
        ("-y", "rev", "revenue"),
        ("-y", "revenu", "revenue"),
        ("-x", "mont", "month"),
        ("--by", "regio", "region"),
        ("--facet", "regon", "region"),
    ] {
        let mut args = vec![flag, word];
        if flag != "-y" {
            args.extend(["-y", "cost"]);
        }
        fails(
            &args,
            Some(data),
            &format!("trend: no column '{word}'\n{columns}\n  did you mean {flag} {meant}?"),
        );
    }
    // Case and surrounding spaces do not matter.
    let (code, out, err) = trend(&["-y", " REVENUE ", "-x", "Month"], Some(data));
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("revenue\n"), "{out}");
}

#[test]
fn flag_errors() {
    fails(
        &["--widht", "90"],
        Some(DAILY),
        "trend: unknown flag '--widht'\n  did you mean --width?\n  see trend --help",
    );
    fails(
        &["--width"],
        Some(DAILY),
        "trend: --width needs a value\n  see trend --help",
    );
    fails(
        &["--width", "wide"],
        Some(DAILY),
        "trend: --width needs a whole number, got 'wide'\n  for example: --width 100",
    );
    fails(
        &["--theme", "blue"],
        Some(DAILY),
        "trend: unknown value 'blue' for --theme\n  use --theme ember|ink|paper",
    );
    fails(
        &["--tz", "Mars/Base"],
        Some(DAILY),
        "trend: unknown time zone 'Mars/Base'\n  use utc, local, an offset such as --tz -06:00, or a name such as --tz America/Chicago",
    );
    fails(
        &["lines", "f.csv"],
        None,
        "trend: unknown chart kind 'lines'\n  did you mean trend line f.csv?\n  kinds: line, bar, hist, scatter, heat, spark, change, range, timeline, checks, violin, ridge, box, swarm, ecdf, calendar, corr, density, candle, waterfall, bump, flow, treemap, contour, cluster, network, map, surface, fit, qq, overview, pairs, survival, roc, pr, confusion, calibration, residuals, loss",
    );
}

#[test]
fn log_without_positive_values() {
    fails(
        &["--log"],
        Some("date,v\n2026-01-01,0\n2026-01-02,-3\n"),
        "trend: --log needs positive values, column 'v' has none\n  drop --log to draw zero and negative values",
    );
}

#[test]
fn ambiguous_data_lists_columns() {
    let (code, _, err) = trend(&["-x", "a"], Some("a,b\nx,y\n"));
    assert_eq!(code, 2);
    assert!(err.starts_with("trend: cannot tell which chart to draw\n  columns: a (text), b (text)\n"));
}

#[test]
fn choosing_columns() {
    // A time column and numbers: a line chart of all of them.
    let out = ok(&[], DAILY);
    assert!(out.starts_with("revenue, cost\n"), "{out}");
    // Case-insensitive names.
    for args in [
        &["-y", "REVENUE"][..],
        &["-y=revenue"][..],
        &["line", "-", "-x", "Date", "-y", "Revenue"][..],
    ] {
        assert!(ok(args, DAILY).starts_with("revenue\n"));
    }
    assert!(ok(&["-y", "cost", "-y", "revenue"], DAILY).starts_with("cost, revenue\n"));
    // Long data.
    let long = "day,who,n\n2026-01-01,ann,1\n2026-01-01,bob,2\n2026-01-02,ann,3\n2026-01-02,bob,1\n";
    let out = ok(&["--by", "who"], long);
    assert!(out.starts_with("n by who\n"), "{out}");
    assert!(out.contains("ann 3") && out.contains("bob 1"), "{out}");
}

#[test]
fn top_limits_series() {
    let mut header = String::from("date");
    let mut row = String::from("2026-01-0N");
    for i in 0..23 {
        header.push_str(&format!(",s{i}"));
        row.push_str(&format!(",{i}"));
    }
    let csv = format!(
        "{header}\n{}\n{}\n",
        row.replace('N', "1"),
        row.replace('N', "2")
    );
    assert!(ok(&[], &csv).replace('\n', " ").contains("showing 8 of 23 series (highest peaks), not s0, s1, s2, s3 and 11 more"));
    assert!(ok(&["--top", "3"], &csv).contains("showing 3 of 23 series (highest peaks)"));
}

#[test]
fn formats_and_width() {
    let text = ok(&[], DAILY);
    assert!(!text.contains('\x1b'));
    assert!(ok(&["--color", "always"], DAILY).contains("\x1b[38;5;"));
    assert!(!ok(&["--color", "never"], DAILY).contains('\x1b'));
    assert!(ok(&["--format", "ansi"], DAILY).contains('\x1b'));
    let runs = ok(&["--format", "runs", "--stats"], DAILY);
    let Ok(Json::Object(members)) = parse(&runs) else {
        panic!("{runs}");
    };
    assert_eq!(members[0], ("width".to_string(), Json::Num(80.0)));
    assert!(members.iter().any(|m| m.0 == "stats"));
    assert!(runs.contains("\"fg\":\"#ffaf00\""), "{runs}");

    for (given, used) in [("5", 40), ("-3", 40), ("40", 40), ("9999", 200)] {
        let runs = ok(&["-w", given, "--format", "runs"], DAILY);
        assert!(
            runs.starts_with(&format!("{{\"width\":{used},")),
            "{given}: {runs}"
        );
    }
}

#[test]
fn fine_draws_braille() {
    let braille = |s: &str| s.chars().any(|c| ('\u{2800}'..'\u{2900}').contains(&c));
    assert!(!braille(&ok(&[], DAILY)));
    assert!(braille(&ok(&["--fine"], DAILY)));
    assert!(trend(&["--help"], None).1.contains("--fine"));
}

#[test]
fn stats_follow_the_chart() {
    let out = ok(&["--stats"], DAILY);
    assert!(out.ends_with(
        "\n\nrevenue: n=3 first=10 (2026-11-01) min=9 (2026-11-03) max=14 (2026-11-02) mean=11 last=9 (2026-11-03) change=-1 (-10%)\ncost: n=3 first=4 (2026-11-01) min=4 (2026-11-01) max=6 (2026-11-02) mean=5 last=5 (2026-11-03) change=+1 (+25%)\ndrawn: each value within half a row (0.333) of the line\n"
    ), "{out}");
}

#[test]
fn help_and_version() {
    let (code, out, _) = trend(&["--help"], None);
    assert_eq!(code, 0);
    let examples: Vec<&str> = out.lines().rev().take(5).collect();
    assert!(examples.iter().all(|l| l.contains("trend")), "{out}");
    assert!(out.lines().all(|l| l.len() <= 80));
    assert!(out.lines().count() < 66);
    for word in [
        "-x", "-y", "-z", "--by", "--facet", "--free", "--top", "--sort", "--bins", "--width",
        "--height", "--title", "--unit", "--log", "--fine", "--tz", "--theme", "--color",
        "--format", "runs", "--stats", "--help", "--version",
    ] {
        assert!(out.contains(word), "{word}");
    }
    for kind in ["line", "bar", "hist", "scatter", "heat", "spark"] {
        assert!(out.contains(&format!("\n  trend {kind} ")), "{kind}");
    }
    assert_eq!(trend(&["--version"], None).1, "trend 0.2.0\n");
}

fn binary(args: &[&str], stdin: &str, env: &[(&str, &str)]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .env_remove("TREND_WIDTH")
        .env_remove("NO_COLOR")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The child may exit before reading, on a bad flag.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn binary_pipe_is_plain_text() {
    let (code, out, err) = binary(&[], DAILY, &[]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!out.contains('\x1b'));
    assert!(out.lines().all(|l| trend::width::str_width(l) <= 80));
}

#[test]
fn binary_width_from_environment() {
    let (_, out, _) = binary(
        &["--format", "runs"],
        DAILY,
        &[("TREND_WIDTH", "120"), ("COLUMNS", "90")],
    );
    assert!(out.starts_with("{\"width\":120,"), "{out}");
    // COLUMNS counts only on a terminal.
    let (_, out, _) = binary(&["--format", "runs"], DAILY, &[("COLUMNS", "90")]);
    assert!(out.starts_with("{\"width\":80,"), "{out}");
}

#[test]
fn binary_reads_a_file_and_reports_errors() {
    let path = std::env::temp_dir().join(format!("trend-cli-{}.tsv", std::process::id()));
    std::fs::write(&path, DAILY.replace(',', "\t")).unwrap();
    let (code, out, _) = binary(&[path.to_str().unwrap()], "", &[]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 0);
    assert!(out.starts_with("revenue, cost\n"));

    let (code, out, err) = binary(&["--nope"], DAILY, &[]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("trend: unknown flag '--nope'"), "{err}");
}

/// The calls that were refused in recorded sessions, now drawn.
#[test]
fn calls_that_were_refused() {
    let rows: String = (0..90)
        .map(|i| format!("{},{}\n", if i % 4 == 0 { "miss" } else { "hit" }, 20 + i % 40 + (i % 4 == 0) as i32 * 300))
        .collect();
    let csv = format!("cache,ms\n{rows}");
    for args in [
        vec!["hist", "-x", "ms", "--by", "cache"],
        vec!["hist", "-x", "ms", "--facet", "cache"],
        vec!["histogram", "-y", "ms", "--by", "cache"],
    ] {
        assert!(ok(&args, &csv).starts_with("ms by cache\n"), "{args:?}");
    }
    assert_eq!(ok(&["hist", "-x", "ms"], &csv), ok(&["hist", "-y", "ms"], &csv));
    let csv = "hour,p50_ms,p95_ms\n1,2,9\n2,3,11\n3,2,12\n";
    assert_eq!(ok(&["line", "-y", "p50,p95"], csv), ok(&["line", "-y", "p50_ms,p95_ms"], csv));
    let sorted = "2026-01-01,4\n2026-01-02,5\n2026-01-03,9\nday,errors\n";
    assert!(ok(&["line", "-x", "day", "-y", "errors"], sorted).starts_with("errors\n"));
}

/// A short series nobody named a kind for: bars. A flag for lines keeps a line.
#[test]
fn a_short_series_is_drawn_as_bars() {
    let csv = "month,profit\n2026-01,-300\n2026-02,-100\n2026-03,250\n2026-04,400\n";
    assert!(ok(&[], csv).starts_with("profit by month\n2026 · profit\n2 of 4 above zero\n"));
    assert_eq!(ok(&[], csv), ok(&["bar"], csv));
    // Asked as a line, a few points are columns under the line's sentence.
    assert!(ok(&["line", "--auto"], csv).starts_with("profit by month\n2026 · profit\n"), "{}", ok(&["line", "--auto"], csv));
    assert!(ok(&["--style", "stroke"], csv).starts_with("profit\nJan 2026"));
}

/// One line through the rows of several groups says things that are not so.
#[test]
fn groups_at_the_same_times_are_a_line_each() {
    let csv = "month,service,usd\n2026-01,ec2,90\n2026-01,s3,10\n2026-02,ec2,95\n2026-02,s3,12\n2026-03,ec2,99\n2026-03,s3,14\n";
    let split = ok(&["line", "--auto", "--by", "service"], csv);
    assert!(split.starts_with("usd by service\n"), "{split}");
    for args in [&["--auto"][..], &["line", "--auto"], &["--auto", "-y", "usd"], &["line", "--auto", "-x", "month", "-y", "usd"]] {
        // A split nobody asked for says so in a note.
        assert_eq!(ok(args, csv).replace("\none line per service\n", ""), split, "{args:?}");
    }
    // A remark beside each row of one series is no group.
    let notes = "day,remark,usd\n2026-01-01,ok,90\n2026-01-02,ok,10\n2026-01-03,late,95\n";
    assert!(ok(&["line"], notes).starts_with("usd\n"));
}

#[test]
fn bars_of_two_number_columns() {
    let csv = "size,rate\n16,9\n32,15\n64,24\n128,35\n";
    assert_eq!(ok(&["bar"], csv), ok(&["bar", "-x", "size", "-y", "rate"], csv));
}

/// `round,a,b` over `rows` rows: `a` and `b` are running totals that keep
/// changing places.
fn rounds(rows: usize) -> String {
    let body: String = (1..=rows)
        .map(|i| {
            let (a, b) = (i * 20, if i / 3 % 2 == 0 { i * 20 + 3 } else { i * 20 - 3 });
            format!("{i},{a},{b}\n")
        })
        .collect();
    format!("round,a,b\n{body}")
}

#[test]
fn number_columns_over_a_rising_first_one_are_lines() {
    let subtitle = |out: &str| out.lines().nth(1).unwrap().to_string();
    // Lines over the first column; a race of them is drawn as gaps.
    let out = ok(&[], &rounds(8));
    assert_eq!(subtitle(&out), "round 1 – 8 · behind the leader", "{out}");
    assert_eq!(subtitle(&ok(&["--no-gap"], &rounds(8))), "round 1 – 8");
    assert_eq!(subtitle(&ok(&["-x", "round"], &rounds(8))), "round 1 – 8 · behind the leader");
    // Too few rows, or a first column that does not rise at every row.
    // No line chart: all the columns are looked over.
    let refused = |csv: &str| {
        let out = ok(&[], csv);
        assert!(out.starts_with("Overview\n"), "{out}");
    };
    refused(&rounds(7));
    let level = rounds(8).replace("\n8,", "\n7,");
    refused(&level);
    let unsorted = rounds(8).replace("\n8,", "\n0,");
    refused(&unsorted);
    // Two number columns draw as before: a short series stands as columns.
    let two = "a,b\n1,5\n2,3\n3,8\n4,1\n5,9\n6,2\n7,7\n8,4\n";
    assert!(ok(&[], two).starts_with("b by a\n"), "{}", ok(&[], two));
    // A flag only a line takes settles it.
    let marked = ok(&["--mark", "max"], two);
    let lines: Vec<&str> = marked.lines().collect();
    let at = lines.iter().position(|l| l.trim() == "max").unwrap_or_else(|| panic!("{marked}"));
    // It stands over the column of 9.
    let nine = lines[at + 1].find('9').unwrap_or_else(|| panic!("{marked}"));
    let max = lines[at].find("max").unwrap();
    assert!((max..max + 3).contains(&nine), "{marked}");
    for flag in [&["--log"][..], &["--style", "stroke"]] {
        assert!(ok(flag, two).starts_with("b\n"), "{flag:?}: {}", ok(flag, two));
    }
    assert_eq!(subtitle(&ok(&["--gap"], &level)), "round 1 – 7 · behind the leader");
    assert_eq!(subtitle(&ok(&["--no-gap"], &level)), "round 1 – 7");
    let (code, _, err) = trend(&["--gap", "--no-gap"], Some(&rounds(8)));
    assert!(code != 0 && err.contains("cannot be used together"), "{err}");
}

#[test]
fn a_list_of_mark_words_is_several_marks() {
    let csv: String = (0..40).map(|i| format!("{i},{}\n", 50 + (i * 7 % 23) - i / 2)).collect();
    let csv = format!("minute,temp\n{csv}");
    assert_eq!(
        ok(&["line", "--mark", "max,min"], &csv),
        ok(&["line", "--mark", "max", "--mark", "min"], &csv)
    );
    assert_eq!(ok(&["line", "--mark", "max, last"], &csv), ok(&["line", "--mark", "max", "--mark", "last"], &csv));
}

/// Text with colour asked for is the colour drawing without its paint: a tool
/// hands it to an assistant, whose notes are then those the person sees.
#[test]
fn text_of_the_colour_drawing() {
    let rows: String = (0..200)
        .map(|i| format!("{i},{},{}\n", 50 + (i * 37 % 41), 20 + (i * 17 % 29)))
        .collect();
    let csv = format!("t,a,b\n{rows}");
    let strip = |out: &str| {
        let mut plain = String::new();
        let mut chars = out.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for d in chars.by_ref() {
                    if d == 'm' {
                        break;
                    }
                }
            } else {
                plain.push(c);
            }
        }
        plain
    };
    let lines = |out: &str| -> Vec<String> { out.lines().map(|l| l.trim_end().to_string()).collect() };
    let seen = ok(&["line", "--color", "always", "-w", "80"], &csv);
    let told = ok(&["line", "--format", "text", "--color", "always", "-w", "80"], &csv);
    assert!(seen.contains('\u{1b}') && !told.contains('\u{1b}'));
    assert_eq!(lines(&strip(&seen)), lines(&told));
    // Without the asking, text is the drawing for a terminal with no colour.
    assert_ne!(told, ok(&["line", "--format", "text", "-w", "80"], &csv));
}

#[test]
fn a_named_rising_x_draws_lines() {
    let title = |out: &str| out.lines().next().unwrap().to_string();
    // Two numbers over a named x that rises: lines, at any number of rows.
    let run = "minute,temp,power\n0,35,44\n1,36,45\n2,78,285\n3,77,284\n";
    assert_eq!(title(&ok(&["-x", "minute", "-y", "temp,power"], run)), "temp, power");
    assert_eq!(
        ok(&["-x", "minute", "-y", "temp,power"], run),
        ok(&["line", "-x", "minute", "-y", "temp,power"], run)
    );
    // One number over an even step is a run, not a cloud of points (a short
    // one stands as columns, a long one is a line); over uneven values a scatter.
    assert!(ok(&["-x", "minute", "-y", "temp"], run).starts_with("temp by minute\n"));
    let long: String = (0..60).map(|i| format!("{i},{}\n", 40 + i * 7 % 13)).collect();
    let long = format!("minute,temp\n{long}");
    assert_eq!(ok(&["-x", "minute", "-y", "temp"], &long), ok(&["line", "-x", "minute", "-y", "temp"], &long));
    let uneven: String = (0..60).map(|i| format!("{},{}\n", i * i + i, 40 + i * 7 % 13)).collect();
    let uneven = format!("size,ms\n{uneven}");
    assert_eq!(ok(&["-x", "size", "-y", "ms"], &uneven), ok(&["scatter", "-x", "size", "-y", "ms"], &uneven));
    // An x that does not rise at every row is still refused for two numbers.
    let back = run.replace("\n3,", "\n1,");
    let (code, _, err) = trend(&["-x", "minute", "-y", "temp,power"], Some(&back));
    assert!(code != 0 && err.contains("cannot tell which chart to draw"), "{err}");
}

/// Rounds that come back for every group are a line each over the rounds,
/// with no time on the x and nothing named.
#[test]
fn groups_at_the_same_rounds_are_a_line_each() {
    let mut csv = String::from("epoch,run,loss\n");
    for epoch in 1..=12 {
        for (run, rate) in [("slow", 0.95f64), ("fast", 0.8)] {
            csv.push_str(&format!("{epoch},{run},{:.3}\n", rate.powi(epoch)));
        }
    }
    let split = ok(&["line", "-x", "epoch", "-y", "loss", "--by", "run"], &csv);
    assert!(split.starts_with("loss by run\nepoch 1 – 12\n"), "{split}");
    for args in [&[][..], &["line"]] {
        assert_eq!(ok(args, &csv).replace("\none line per run\n", ""), split, "{args:?}");
    }
    // A number that does not come back is no round: asked for a line, the
    // rows are one line and the names are no groups.
    let ranks = "rank,name,score\n1,ann,90\n2,bob,80\n3,cy,70\n";
    // Nor is it a value beside the score, so the scores are bars.
    let (code, out, err) = trend(&[], Some(ranks));
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("score by name\n"), "{out}");
}
