//! The first chart is the one that was asked: nothing averaged, split, marked,
//! summed or left out without saying so, and no sentence says more than the
//! rows do.

use trend::cli::{run, Input, Output};

fn trend(args: &[&str], csv: &str) -> (i32, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).chain(["-w".into(), "100".into()]).collect();
    let mut reader = csv.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &args,
        Input { reader: &mut reader, is_terminal: false },
        Output { writer: &mut out, is_terminal: false },
        &mut err,
    );
    out.extend(err);
    (code, String::from_utf8(out).unwrap())
}

/// The chart, and its words on one line.
#[track_caller]
fn ok(args: &[&str], csv: &str) -> (String, String) {
    let (code, out) = trend(args, csv);
    assert_eq!(code, 0, "{args:?}: {out}");
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (out, flat)
}

fn day(i: usize) -> String {
    format!("2025-{:02}-{:02}", 1 + i / 28, 1 + i % 28)
}

/// 200 days that jump by a third from one to the next.
fn jumpy() -> String {
    (0..200).fold("date,ms\n".to_string(), |s, i| s + &format!("{},{}\n", day(i), 100 + (i * 37) % 41))
}

#[test]
fn a_line_is_its_rows_and_means_are_asked_for() {
    let (_, said) = ok(&["line", "-x", "date", "-y", "ms"], &jumpy());
    assert!(!said.contains("mean of each"), "{said}");
    let (_, said) = ok(&["line", "--auto", "-x", "date", "-y", "ms"], &jumpy());
    assert!(said.contains("mean of each"), "{said}");
}

#[test]
fn a_line_has_no_mark_nobody_asked_for() {
    let csv = (0..60).fold("n,v\n".to_string(), |s, i| s + &format!("{i},{}\n", if i == 30 { 90 } else { 10 + i % 3 }));
    let (out, _) = ok(&["line", "-x", "n", "-y", "v"], &csv);
    assert!(!out.contains('┊'), "{out}");
    let (out, _) = ok(&["line", "-x", "n", "-y", "v", "--mark", "auto"], &csv);
    assert!(out.contains("90"), "{out}");
}

#[test]
fn a_change_is_told_with_the_ends_between() {
    let (_, said) = ok(&["line"], "date,v\n2025-01-01,31\n2025-01-02,33\n2025-01-03,37\n2025-01-04,14\n2025-01-05,4\n");
    assert!(said.contains("v fell 87%, from 31 to 4; high 37 on Jan 3"), "{said}");
}

#[test]
fn a_wandering_line_is_told_by_the_values_it_shows() {
    let csv = (0..60).fold("date,v\n".to_string(), |s, i| {
        s + &format!("{},{}\n", day(i), (100.0 + i as f64 + 20.0 * (i as f64 / 8.0).sin()).round())
    });
    let (_, said) = ok(&["line"], &csv);
    // Its first value and its last, no mean of a month unnamed.
    assert!(said.contains("v rose 77%, from 100 to 177"), "{said}");
}

#[test]
fn unlike_columns_are_each_told_and_never_ranked() {
    let csv = (0..40).fold("day,alpha,beta\n".to_string(), |s, i| s + &format!("{i},{},{}\n", 100 + 5 * i, 4000 - i * 20));
    let (_, said) = ok(&["line", "-x", "day", "-y", "alpha,beta"], &csv);
    assert!(said.contains("alpha went from 100 to 295, beta from 4,000 to 3,220"), "{said}");
}

#[test]
fn rows_that_share_an_x_are_a_mean_that_is_told() {
    let csv = "year,team,wins\n2020,a,10\n2020,b,20\n2021,a,30\n2021,b,50\n2022,a,1\n2022,b,3\n";
    let (_, said) = ok(&["line", "-x", "year", "-y", "wins"], csv);
    assert!(said.contains("mean of 2 rows at each year"), "{said}");
    assert!(said.contains("--by team draws a line for each"), "{said}");
}

#[test]
fn a_bar_of_several_rows_is_their_mean() {
    let csv = "region,sales\nn,10\nn,20\nn,30\ns,50\n";
    let (_, said) = ok(&["bar", "-x", "region", "-y", "sales"], csv);
    assert!(said.contains("mean sales") && said.contains("s is higher: 50 against 20 for n"), "{said}");
    assert!(said.contains("each bar is the mean of 1 to 3 rows; --sum adds them up"), "{said}");
    let (_, said) = ok(&["bar", "-x", "region", "-y", "sales", "--sum"], csv);
    assert!(said.contains("total sales") && said.contains("n is higher: 60 against 50 for s"), "{said}");
}

#[test]
fn a_filter_that_finds_nothing_says_what_is_there() {
    let csv = "region,sales\nnorth,10\nsouth,20\n";
    let (code, out) = trend(&["bar", "-x", "region", "-y", "sales", "--where", "region=west"], csv);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("north") && out.contains("south"), "{out}");
}

#[test]
fn numbers_that_are_times_are_read_as_times_and_it_is_told() {
    let csv = (0..50).fold("a,v\n".to_string(), |s, i| s + &format!("{},{}\n", 1_700_000_000u64 + i * 86_400, i * 2));
    let (_, said) = ok(&["line", "-x", "a", "-y", "v"], &csv);
    assert!(said.contains("a read as seconds since 1970") && said.contains("Nov 14, 2023"), "{said}");
    // Ids of ten digits in no order are numbers.
    let ids = (0..50u64).fold("a,v\n".to_string(), |s, i| s + &format!("{},{}\n", 1_700_000_000 + (i * 7919) % 50 * 86_400, i));
    let (_, said) = ok(&["scatter", "-x", "a", "-y", "v"], &ids);
    assert!(!said.contains("since 1970"), "{said}");
}

/// Three groups: within each y falls as x rises, over all it rises.
fn reversed() -> String {
    let mut csv = "kind,x,y\n".to_string();
    for (g, name) in ["a", "b", "c"].iter().enumerate() {
        for i in 0..30 {
            let along = (i * 7 % 30) as f64;
            csv += &format!("{name},{},{}\n", 40.0 * g as f64 + along, 60.0 * g as f64 - along + (i % 3) as f64);
        }
    }
    csv
}

#[test]
fn groups_that_go_the_other_way_are_told() {
    let (out, said) = ok(&["scatter", "-x", "x", "-y", "y", "--by", "kind"], &reversed());
    assert!(said.contains("y falls as x rises within each kind, but rises over all"), "{said}");
    assert!(!out.contains("same scales in every panel"), "{out}");
    let (_, said) = ok(&["scatter", "-x", "x", "-y", "y"], &reversed());
    assert!(!said.contains("within"), "{said}");
    let (_, said) = ok(&["scatter", "-x", "x", "-y", "y", "--facet", "kind"], &reversed());
    assert!(said.contains("same scales in every panel"), "{said}");
}

#[test]
fn measures_by_group_are_points_and_a_step_is_a_line() {
    let (out, _) = ok(&["-x", "x", "-y", "y", "--by", "kind"], &reversed());
    assert!(out.contains("o a"), "{out}");
    let csv = "epoch,run,loss\n1,a,5\n1,b,6\n2,a,4\n2,b,5\n3,a,3\n3,b,4\n";
    let (_, said) = ok(&["-x", "epoch", "-y", "loss", "--by", "run"], csv);
    assert!(said.contains("epoch 1 – 3"), "{said}");
}

#[test]
fn a_heat_map_of_one_row_a_cell_keeps_its_values() {
    let (_, said) = ok(&["heat", "-x", "x", "-y", "y", "-z", "v", "--stats"], "x,y,v\na,r,0.3333333333\nb,r,2\na,s,3\nb,s,4\n");
    assert!(said.contains("min=0.3333333333") && !said.contains("average"), "{said}");
}

#[test]
fn no_place_is_told_along_an_axis_the_points_fill_evenly() {
    // The same spread of y at every one of 100 x.
    let csv = (0..20_000).fold("x,y\n".to_string(), |s, i: i64| {
        let (a, b) = (i * 7919 % 101, i * 104_729 % 97);
        s + &format!("{},{}\n", i * 7919 % 10_007, 50 + (a + b) / 4)
    });
    let (_, said) = ok(&["density", "-x", "x", "-y", "y"], &csv);
    let said = said.replace('\n', " ");
    assert!(said.contains("densest near y ") && said.contains("at any x"), "{said}");
}
