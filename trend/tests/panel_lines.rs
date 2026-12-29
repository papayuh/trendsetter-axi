//! `--facet` with several lines in each panel, and on bars.
mod forms_help;
use forms_help::draw;

fn hours() -> String {
    let mut csv = "day,hour,series,demand\n".to_string();
    for (day, peak) in [("Days off", 14.0), ("Working days", 17.0)] {
        for hour in 0..24 {
            let v = 500.0 - 30.0 * (hour as f64 - peak).abs();
            csv += &format!("{day},{hour},actual,{v}\n{day},{hour},predicted,{}\n", v * 0.8);
        }
    }
    csv
}

fn wide() -> String {
    let mut csv = "day,hour,actual,predicted\n".to_string();
    for (day, peak) in [("Days off", 14.0), ("Working days", 17.0)] {
        for hour in 0..24 {
            let v = 500.0 - 30.0 * (hour as f64 - peak).abs();
            csv += &format!("{day},{hour},{v},{}\n", v * 0.8);
        }
    }
    csv
}

#[test]
fn by_draws_its_lines_in_every_panel() {
    let out = draw(&hours(), &["line", "-x", "hour", "-y", "demand", "--by", "series", "--facet", "day", "-w", "90"]).unwrap();
    for name in ["Days off", "Working days"] {
        assert_eq!(out.lines().filter(|l| l.trim() == name).count(), 1, "{out}");
    }
    let labelled = |s: &str| out.lines().filter(|l| l.contains(&format!("{s} "))).count();
    assert!(labelled("actual") >= 2 && labelled("predicted") >= 2, "{out}");
    assert!(out.contains("shared scales"), "{out}");
}

#[test]
fn two_columns_are_the_lines_of_every_panel() {
    let out = draw(&wide(), &["line", "-x", "hour", "-y", "actual,predicted", "--facet", "day", "-w", "90"]).unwrap();
    assert!(out.lines().any(|l| l.trim() == "Days off") && out.lines().any(|l| l.trim() == "Working days"), "{out}");
}

#[test]
fn free_panels_say_so() {
    let out = draw(&hours(), &["line", "-x", "hour", "-y", "demand", "--by", "series", "--facet", "day", "--free"]).unwrap();
    assert!(out.contains("each panel on its own scale") && !out.contains("shared scales"), "{out}");
}

#[test]
fn a_panel_without_one_of_the_lines_is_refused_by_name() {
    let csv: String = hours().lines().filter(|l| !l.starts_with("Days off") || !l.contains("predicted")).map(|l| format!("{l}\n")).collect();
    let said = draw(&csv, &["line", "-x", "hour", "-y", "demand", "--by", "series", "--facet", "day"]).unwrap_err();
    assert!(said.contains("Days off has no rows of predicted"), "{said}");
}

#[test]
fn bars_of_a_facet_stand_side_by_side() {
    let csv = "visibility,day,delay\nunder 1,Mar 8,30\nunder 1,Mar 18,122\n1 to 3,Mar 8,12\n1 to 3,Mar 18,40\n";
    let facet = draw(csv, &["bar", "-x", "day", "-y", "delay", "--facet", "visibility", "-w", "80"]).unwrap();
    let by = draw(csv, &["bar", "-x", "day", "-y", "delay", "--by", "visibility", "-w", "80"]).unwrap();
    assert_eq!(facet, by);
}

#[test]
fn rows_that_share_a_day_are_averaged_in_every_panel() {
    let mut csv = "day,device,variant,converted\n".to_string();
    for day in 1..=10 {
        for device in ["desktop", "mobile"] {
            for (variant, yes) in [("A", 1), ("B", 2)] {
                for i in 0..5 {
                    csv += &format!("2026-11-{day:02},{device},{variant},{}\n", u8::from(i < yes + day % 2));
                }
            }
        }
    }
    let args = ["line", "-x", "day", "-y", "converted", "--by", "variant", "--facet", "device", "-w", "90"];
    let out = draw(&csv, &args).unwrap();
    assert!(out.contains("mean of 5 rows at each day"), "{out}");
    assert!(out.contains("A 0.2") && out.contains("B 0.4"), "{out}");
}

#[test]
fn a_line_keeps_its_stroke_in_every_panel_whoever_leads() {
    let mut csv = "day,region,shop,sales\n".to_string();
    for (region, lift) in [("east", 40), ("west", -40)] {
        for day in 1..=12 {
            csv += &format!("{day},{region},ann,{}\n{day},{region},bob,{}\n", 100 + lift + day, 100 - lift + day);
        }
    }
    let args = ["line", "-x", "day", "-y", "sales", "--by", "shop", "--facet", "region", "-w", "90"];
    let out = draw(&csv, &[&args[..], &["--better", "higher"]].concat()).unwrap();
    assert_eq!(out.lines().filter(|l| l.contains("─ ann ") && !l.contains("━ ann ")).count(), 2, "{out}");
    assert_eq!(out.lines().filter(|l| l.contains("━ bob ")).count(), 2, "{out}");
}

#[test]
fn a_percent_is_not_written_on_the_counts_of_a_panel_beside_it() {
    let csv = "month,measure,partner,value\n2026-09,rate,P,67.2\n2026-10,rate,P,65.4\n2026-09,rate,Q,67.1\n2026-10,rate,Q,49.2\n\
               2026-09,incomes,P,431\n2026-10,incomes,P,430\n2026-09,incomes,Q,544\n2026-10,incomes,Q,2\n";
    let args = ["line", "-x", "month", "-y", "value", "--by", "partner", "--facet", "measure", "--free", "--unit", "%"];
    let out = draw(csv, &args).unwrap();
    assert!(out.contains("Q 49.2%") && out.contains("P 430") && !out.contains("430%"), "{out}");
    // A panel of percents past 100 beside none that fits stays one.
    let grown = csv.replace("67.", "167.").replace("65.", "165.").replace("49.", "149.");
    let out = draw(&grown, &args).unwrap();
    assert!(out.contains("Q 149.2%") && out.contains("430%"), "{out}");
}
