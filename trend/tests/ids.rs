//! What is never added up: ids nobody named, and columns that do not add up.
//! Where a name has several rows they are counted, averaged or totalled, and
//! the chart says which.

use trend::cli::{run, Input, Output};

fn trend(args: &[&str], csv: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut reader = csv.as_bytes();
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
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// The output of a call that must succeed.
fn ok(args: &[&str], csv: &str) -> String {
    let (code, out, err) = trend(args, csv);
    assert_eq!(code, 0, "{args:?}: {err}");
    out
}

/// The output with its wrapped lines joined, to find a note in.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_line(out: &str, line: &str) -> bool {
    out.lines().any(|l| l == line)
}

/// Tickets as a tracker exports them: an id a row, and a category.
fn tickets() -> String {
    let mut csv = String::from("ticket_id,category,via\n");
    let counts = [("shipping delay", 187), ("billing", 118), ("how-to", 92)];
    let mut id = 5000;
    for (category, n) in counts {
        for _ in 0..n {
            id += 1;
            csv.push_str(&format!("{id},{category},email\n"));
        }
    }
    csv
}

#[test]
fn rows_are_counted_where_a_name_repeats() {
    let out = ok(&["bar", "-x", "category", "--unit", "tickets", "--stats"], &tickets());
    for line in ["shipping delay: 187", "billing: 118", "how-to: 92", "397 rows counted"] {
        assert!(has_line(&out, line), "{line}: {out}");
    }
    assert!(out.contains("shipping delay is most common: 187 of 397 tickets (47%)"), "{out}");
    assert!(out.contains("total=397 "), "{out}");
    // Ids are no numbers to pass with -y.
    assert!(!out.contains("y: none given"), "{out}");
}

#[test]
fn several_number_columns_still_count() {
    let csv = "name,priority,hours\na,1,4\na,2,5\nb,3,6\n";
    let out = ok(&["bar", "-x", "name", "--stats"], csv);
    assert!(has_line(&out, "a: 2") && has_line(&out, "b: 1"), "{out}");
    let hint = "y: none given, so rows were counted; to add a column up per name pass -y COL \
                (numbers here: priority, hours)";
    assert!(has_line(&out, hint), "{out}");
}

#[test]
fn an_id_named_with_y_is_counted_not_added() {
    let out = ok(&["bar", "-x", "category", "-y", "ticket_id", "--stats"], &tickets());
    assert!(has_line(&out, "shipping delay: 187"), "{out}");
    assert!(has_line(&out, "397 rows counted: ticket id is an id and is not added up"), "{out}");
    assert_eq!(out.matches("rows counted").count(), 1, "{out}");
}

#[test]
fn an_id_is_no_value_where_every_name_is_on_one_row() {
    let out = ok(&["bar", "--stats"], "user_id,name,score\n10,ann,4\n20,bob,9\n");
    assert!(has_line(&out, "bob: 9"), "{out}");
    let (code, _, err) = trend(&["bar"], "ticket_id,title\n10,ann\n20,bob\n");
    assert_eq!(code, 2);
    assert!(err.contains("ticket_id is an id"), "{err}");
    assert!(err.contains("columns: ticket_id (number), title (text)"), "{err}");
    assert!(err.contains("-y COL"), "{err}");
    // A row number stands first; counts that rise by one are counts.
    let (code, _, err) = trend(&["bar"], "n,name\n1,ann\n2,bob\n3,cy\n");
    assert_eq!(code, 2, "{err}");
    let out = ok(&["bar", "--stats"], "name,apples\nann,1\nbob,2\ncy,3\n");
    assert!(has_line(&out, "cy: 3"), "{out}");
}

#[test]
fn names_say_what_is_an_id() {
    use trend::data::id_name;
    for name in ["id", "ID", "ticket_id", "Ticket ID", "ticketId", "userID", "uuid", "guid", "key"] {
        assert_eq!(id_name(name), Some("an id"), "{name}");
    }
    for name in ["index", "idx", "seq", "icmp_seq", "order_no", "line_number", "#", "rownum", "row"] {
        assert_eq!(id_name(name), Some("a running number"), "{name}");
    }
    for name in ["paid", "Paid", "bid", "monkey", "rows", "humid", "number", "sequence", "PAID"] {
        assert_eq!(id_name(name), None, "{name}");
    }
}

#[test]
fn a_line_chart_leaves_ids_and_constants_out() {
    let csv = "t,icmp_seq,ttl,ms\n2026-01-01 10:00,1,57,18\n2026-01-01 10:01,3,57,22\n\
               2026-01-01 10:02,4,57,19\n";
    let out = ok(&["line", "--stats"], csv);
    assert!(
        flat(&out).contains("left out: icmp_seq (a running number), ttl (always 57)"),
        "{out}"
    );
    assert!(out.contains("ms: n=3") && !out.contains("ttl: n="), "{out}");
    // Named, it is drawn.
    let out = ok(&["line", "-y", "ttl", "--stats"], csv);
    assert!(out.contains("ttl: n=3") && !out.contains("left out"), "{out}");
}

/// Two rows a name: percentiles, and counts.
const ENDPOINTS: &str = "endpoint,hits,p95_ms\n/a,1,120\n/a,2,130\n/b,4,80\n/b,8,90\n";

#[test]
fn what_does_not_add_up_is_averaged() {
    let out = ok(&["bar", "-x", "endpoint", "-y", "p95_ms", "--unit", "ms", "--stats"], ENDPOINTS);
    for line in [
        "/a: 125",
        "/b: 85",
        "each bar is the mean of 2 rows",
        "y: p95_ms is the mean of each name's rows (it does not add up); --sum gives totals",
        "largest=/a 125 smallest=/b 85",
    ] {
        assert!(has_line(&out, line), "{line}: {out}");
    }
    assert!(out.contains("mean p95 ms"), "{out}");
    assert!(!out.contains("sum=") && !out.contains("total="), "{out}");
}

#[test]
fn what_adds_up_is_totalled() {
    let out = ok(&["bar", "-x", "endpoint", "-y", "hits", "--sum", "--stats"], ENDPOINTS);
    for line in [
        "/a: 3",
        "/b: 12",
        "each bar is the total of 2 rows",
        "y: hits is the total of each name's rows; --mean gives means",
    ] {
        assert!(has_line(&out, line), "{line}: {out}");
    }
}

#[test]
fn sum_and_mean_are_as_asked() {
    let out = ok(&["bar", "-x", "endpoint", "-y", "p95_ms", "--sum", "--stats"], ENDPOINTS);
    assert!(has_line(&out, "/a: 250") && has_line(&out, "/b: 170"), "{out}");
    assert!(has_line(&out, "each bar is the total of 2 rows"), "{out}");
    let out = ok(&["bar", "-x", "endpoint", "-y", "hits", "--mean", "--stats"], ENDPOINTS);
    assert!(has_line(&out, "/a: 1.5") && has_line(&out, "/b: 6"), "{out}");
    assert!(has_line(&out, "each bar is the mean of 2 rows"), "{out}");
    let why = "y: hits is the mean of each name's rows, as --mean asks; --sum gives totals";
    assert!(has_line(&out, why), "{out}");
    let (code, _, err) = trend(&["bar", "-y", "hits", "--mean", "--sum"], ENDPOINTS);
    assert_eq!(code, 2);
    assert!(err.contains("cannot be used together"), "{err}");
}

#[test]
fn a_mean_has_no_share_of_a_total() {
    let (code, out, err) = trend(&["bar", "-y", "p95_ms", "--share"], ENDPOINTS);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("--share does not apply to means"), "{err}");
    assert!(err.contains("add --sum for totals, or drop --share"), "{err}");
}

#[test]
fn a_percent_column_over_dates_is_averaged_in_columns() {
    let csv = "month,fail_pct\nJan,1.5\nJan,2.5\nFeb,3\nMar,5\n";
    let out = ok(&["bar", "--stats", "-y", "fail_pct"], csv);
    assert!(has_line(&out, "Jan: 2"), "{out}");
    assert!(flat(&out).contains("each bar is the mean of 1 to 2 rows"), "{out}");
    assert!(out.contains("mean fail pct") && !out.contains("sum="), "{out}");
}

const FLAKY: &str = "test,runs,failures\nws,418,61\nup,420,50\nrank,420,2\n";

#[test]
fn a_ratio_in_percent_is_times_a_hundred() {
    for unit in ["%", "percent", "pct"] {
        let out = ok(&["bar", "-x", "test", "-y", "failures/runs", "--unit", unit, "--stats"], FLAKY);
        assert!(has_line(&out, "ws: 14.5933"), "{out}");
        assert!(has_line(&out, "rank: 0.47619"), "{out}");
        assert!(has_line(&out, "y: failures/runs × 100, because the unit is %"), "{out}");
        assert!(out.starts_with("failures / runs, in percent by test\n"), "{out}");
        assert!(out.contains("ws is highest at 14.6%"), "{out}");
    }
    // A title of the caller's own leaves the subtitle to say it.
    let out = ok(&["bar", "-y", "failures/runs", "--unit", "%", "--title", "Flaky"], FLAKY);
    assert!(out.contains("failures / runs, in percent"), "{out}");
    for kind in ["line", "hist"] {
        let out = ok(&[kind, "-y", "failures/runs", "--unit", "%", "--stats"], FLAKY);
        assert!(out.contains("failures / runs, in percent"), "{kind}: {out}");
        assert!(out.contains("14.5933"), "{kind}: {out}");
    }
    let out = ok(&["scatter", "-x", "runs", "-y", "failures/runs", "--unit", "%", "--stats"], FLAKY);
    assert!(out.contains("max failures / runs, in percent=14.5933"), "{out}");
}

#[test]
fn a_written_factor_is_not_scaled_again() {
    for y in ["100*failures/runs", "failures/runs*100", "failures*100/runs"] {
        let out = ok(&["bar", "-x", "test", "-y", y, "--unit", "%", "--stats"], FLAKY);
        assert!(has_line(&out, "ws: 14.5933"), "{y}: {out}");
        assert!(!out.contains("because the unit"), "{y}: {out}");
    }
    let out = ok(&["bar", "-x", "test", "-y", "failures/100", "--unit", "%", "--stats"], FLAKY);
    assert!(has_line(&out, "ws: 0.61"), "{out}");
    // Without a percent unit a ratio is the ratio.
    let out = ok(&["bar", "-x", "test", "-y", "failures/runs", "--stats"], FLAKY);
    assert!(has_line(&out, "ws: 0.145933"), "{out}");
}

#[test]
fn a_scatter_compares_a_fifth_at_each_end() {
    let girth = [
        8.3, 8.6, 8.8, 10.5, 10.7, 10.8, 11.0, 11.0, 11.1, 11.2, 11.3, 11.4, 11.4, 11.7, 12.0,
        12.9, 12.9, 13.3, 13.7, 13.8, 14.0, 14.2, 14.5, 16.0, 16.3, 17.3, 17.5, 17.9, 18.0, 18.0,
        20.6,
    ];
    let volume = [
        10.3, 10.3, 10.2, 16.4, 18.8, 19.7, 15.6, 18.2, 22.6, 19.9, 24.2, 21.0, 21.4, 21.3, 19.1,
        22.2, 33.8, 27.4, 25.7, 24.9, 34.5, 31.7, 36.3, 38.3, 42.6, 55.4, 55.7, 58.3, 51.5, 51.0,
        77.0,
    ];
    let rows: String = girth.iter().zip(volume).map(|(g, v)| format!("{g},{v}\n")).collect();
    let out = ok(&["scatter"], &format!("girth_in,volume_ft3\n{rows}"));
    // By hand: (10.3+10.3+10.2+16.4+18.8+19.7)/6 = 14.28 and
    // (55.4+55.7+58.3+51.5+51.0+77.0)/6 = 58.15.
    let want = "volume ft3 averages 14.28 where girth in is 10.8 or less, 58.15 where it is 17.3 or more";
    assert!(flat(&out).contains(want), "{out}");
}

#[test]
fn a_lone_column_of_counts_is_added_up() {
    let csv = "message,day,count\ntimeout,Mon,5\ntimeout,Tue,7\nreset,Mon,2\nreset,Tue,1\n";
    let out = ok(&["bar", "-x", "message", "-y", "count", "--sum", "--stats"], csv);
    assert!(has_line(&out, "timeout: 12") && has_line(&out, "reset: 3"), "{out}");
    assert!(has_line(&out, "each bar is the total of 2 rows"), "{out}");
    assert!(!out.contains("counted") && !out.contains("y: none given"), "{out}");
    // An id beside it changes nothing.
    let csv = "id,message,hits\n7,a,5\n9,a,7\n12,b,2\n";
    let out = ok(&["bar", "-x", "message", "-y", "hits", "--sum", "--stats"], csv);
    assert!(has_line(&out, "a: 12") && out.contains("each bar is the total of 1 to 2 rows"), "{out}");
    // Any other name, or two number columns, and the rows are counted.
    for csv in ["message,ms\na,5\na,7\nb,2\n", "message,count,bytes_total\na,5,1\na,7,1\nb,2,1\n"] {
        let out = ok(&["bar", "-x", "message", "--stats"], csv);
        assert!(has_line(&out, "a: 2") && has_line(&out, "3 rows counted"), "{out}");
    }
}

#[test]
fn ids_alone_are_never_drawn_over_time() {
    let csv = "ticket_id,opened,category\n101,2026-01-05,billing\n102,2026-01-20,refund\n\
               103,2026-02-03,billing\n104,2026-02-10,billing\n105,2026-02-25,refund\n\
               106,2026-03-02,billing\n";
    let out = ok(&["--stats"], csv);
    assert_eq!(out, ok(&["bar", "-x", "opened", "--stats"], csv));
    assert!(out.starts_with("rows per "), "{out}");
    assert!(!out.contains("ticket_id"), "{out}");
    let out = ok(&["--per", "month", "--stats"], csv);
    for line in ["Jan: 2", "Feb: 3", "Mar: 1"] {
        assert!(out.lines().any(|l| l.starts_with(line)), "{line}: {out}");
    }
    // One text column and one time each: still rows, not an id per group.
    let grouped = "id,day,team\n1,2026-01-01,a\n2,2026-01-01,b\n3,2026-01-02,a\n4,2026-01-02,b\n";
    let out = ok(&["--stats"], grouped);
    assert!(out.starts_with("rows per "), "{out}");
}

#[test]
fn ids_and_no_time_are_counted_by_name() {
    let csv = "ticket_id,category\n1,billing\n2,refund\n3,billing\n4,billing\n";
    let out = ok(&["--stats"], csv);
    assert!(has_line(&out, "billing: 3") && has_line(&out, "refund: 1"), "{out}");
    assert!(has_line(&out, "4 rows counted"), "{out}");
    let out = ok(&["--stats"], "ticket_id,title\n10,ann\n20,bob\n");
    assert!(has_line(&out, "ann: 1") && has_line(&out, "bob: 1"), "{out}");
}

#[test]
fn a_flat_limit_stays_in_the_line_chart() {
    let csv = "day,latency_ms,slo_ms,zone\n2026-01-01,180,200,3\n2026-01-02,230,200,3\n\
               2026-01-03,190,200,3\n";
    let out = ok(&["line", "--stats"], csv);
    assert!(out.contains("latency_ms: n=3") && out.contains("slo_ms: n=3"), "{out}");
    assert!(flat(&out).contains("left out: zone (always 3)"), "{out}");
}

#[test]
fn ratios_and_means_have_no_total_and_say_they_are_of_the_bars() {
    let csv = "test,failures,runs\na,1,3\nb,1,7\n";
    let out = ok(&["bar", "-x", "test", "-y", "failures/runs", "--unit", "%", "--stats"], csv);
    // 100/3 = 33.3333 and 100/7 = 14.2857; their mean is 23.8095.
    let line = "failures / runs, in percent: bars=2 from 2 rows min=14.2857 (b) max=33.3333 (a) \
                mean of the bars=23.8095";
    assert!(has_line(&out, line), "{out}");
    for word in ["sum=", "total=", "%)"] {
        assert!(!out.contains(word), "{word}: {out}");
    }
    // Means per name: 2 bars of 3 rows, their mean 3 and the column's 8 / 3.
    let csv = "name,score\na,1\na,3\nb,4\n";
    let out = ok(&["bar", "-x", "name", "-y", "score", "--mean", "--stats"], csv);
    assert!(has_line(&out, "score: bars=2 from 3 rows min=2 (a) max=4 (b) mean of the bars=3"), "{out}");
    assert!(!out.contains("sum=") && !out.contains("total="), "{out}");
}

/// Three teams a date, their wins and losses to date.
fn teams(both: bool) -> String {
    let mut csv = String::from(if both { "date,team,wins,losses\n" } else { "date,team,wins\n" });
    for d in 1..=20 {
        for (team, k) in [("Astros", 3), ("Mariners", 2), ("Rangers", 1)] {
            let tail = if both { format!(",{}", d * (4 - k)) } else { String::new() };
            csv.push_str(&format!("2025-04-{d:02},{team},{}{tail}\n", d * k));
        }
    }
    csv
}

#[test]
fn one_column_of_rows_that_share_a_date_is_a_line_per_group() {
    let out = ok(&[], &teams(false));
    assert!(flat(&out).contains("one line per team"), "{out}");
    for label in ["Astros 60", "Mariners 40", "Rangers 20"] {
        assert!(out.contains(label), "{label}: {out}");
    }
}

#[test]
fn pooled_lines_say_so_and_give_no_row_as_their_value() {
    let out = ok(&["line", "--raw", "--stats"], &teams(true));
    let said = flat(&out);
    assert!(said.contains("60 rows on 20 dates: several rows share a date and the line pools them"), "{out}");
    for word in ["last value", "last=", "first=", "change=", "ranged", "wins 20", "rise:", "crosses:"] {
        assert!(!out.contains(word), "{word}: {out}");
    }
    // 1 + 2 + … + 20 = 210, times 6 teams' shares, over 60 rows: 21.
    assert!(out.contains("wins: n=60 min=1 ") && out.contains("mean=21"), "{out}");
}
