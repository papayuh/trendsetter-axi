//! A column nobody named is never added up: rows that fall together are
//! counted, or the kind refuses and names the choice.
mod forms_help;
use forms_help::draw;

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Three trips from a to p, one from b to p; the fares are 10 to 40.
const TRIPS: &str = "from,to,fare,tip\na,p,10,1.5\na,p,20,2.5\na,p,30,1.5\nb,p,40,3.5\n";
const ONE: &str = "from,to,fare\na,p,10\na,p,20\na,p,30\nb,p,40\n";

#[test]
fn flow_network_and_treemap_count_rows() {
    let out = flat(&draw(TRIPS, &["flow", "--stats"]).unwrap());
    assert!(out.contains("Rows by from and to") && out.contains("4 rows in all"), "{out}");
    assert!(out.contains("a to p: 3, 75% of all"), "{out}");
    assert!(out.contains("-z takes one of fare, tip"), "{out}");
    let out = flat(&draw(TRIPS, &["network"]).unwrap());
    assert!(out.contains("the strongest is a and p at 3"), "{out}");
    assert!(out.contains("-z takes one of fare, tip"), "{out}");
    let out = flat(&draw(TRIPS, &["treemap", "-x", "from"]).unwrap());
    assert!(out.contains("Rows by from") && out.contains("4 rows in all"), "{out}");
    assert!(out.contains("-y takes one of fare, tip"), "{out}");
    // One column that could be meant is still not named.
    let out = flat(&draw(ONE, &["flow"]).unwrap());
    assert!(out.contains("4 rows in all") && out.contains("-z fare takes that"), "{out}");
}

#[test]
fn a_named_column_and_a_column_of_counts_are_added_up() {
    let out = flat(&draw(TRIPS, &["flow", "-z", "fare"]).unwrap());
    assert!(out.contains("100 fare in all") && !out.contains("counted"), "{out}");
    let out = flat(&draw(TRIPS, &["network", "-z", "fare"]).unwrap());
    assert!(out.contains("the strongest is a and p at 60"), "{out}");
    let out = flat(&draw(ONE, &["flow", "--sum"]).unwrap());
    assert!(out.contains("100 fare in all"), "{out}");
    let out = flat(&draw(&ONE.replace("fare", "count"), &["flow"]).unwrap());
    assert!(out.contains("100 count in all"), "{out}");
}

#[test]
fn one_row_to_a_place_shows_its_value_and_a_whole_of_two_columns_asks() {
    let links = "from,to,fare\na,p,10\nb,p,40\n";
    assert!(flat(&draw(links, &["flow"]).unwrap()).contains("50 fare in all"));
    let two = "from,to,fare,tip\na,p,10,2.5\nb,p,40,1.5\n";
    for kind in ["flow", "network"] {
        let err = draw(two, &[kind]).unwrap_err();
        assert!(err.contains("found 2: fare, tip") && err.contains("-z fare"), "{err}");
    }
    let err = draw(two, &["treemap", "-x", "from"]).unwrap_err();
    assert!(err.contains("found 2: fare, tip") && err.contains("-y fare"), "{err}");
}

#[test]
fn days_and_countries_count_rows() {
    let csv = "day,sales,tax\n2025-03-03,10,1.5\n2025-03-03,20,2.5\n2025-03-05,5,0.5\n";
    let out = flat(&draw(csv, &["calendar", "--unit", "$"]).unwrap());
    assert!(out.contains("Rows by day") && out.contains("the highest is 2 on Mar 3"), "{out}");
    assert!(out.contains("-y takes one of sales, tax") && !out.contains('$'), "{out}");
    let out = flat(&draw(csv, &["calendar", "-y", "sales"]).unwrap());
    assert!(out.contains("the highest is 30 on Mar 3"), "{out}");
    let csv = "land,sales\nFrance,10\nFrance,20\nSpain,5\n";
    let out = flat(&draw(csv, &["map"]).unwrap());
    assert!(out.contains("France 2") || out.contains("France at 2") || out.contains("France highest at 2"), "{out}");
    assert!(out.contains("-y sales takes that") && !out.contains("added up"), "{out}");
}

#[test]
fn kinds_that_cannot_count_refuse_and_name_the_choice() {
    let err = draw(ONE, &["waterfall", "-x", "from"]).unwrap_err();
    assert!(err.contains("several rows share a name") && err.contains("-y fare"), "{err}");
    let out = flat(&draw(ONE, &["waterfall", "-x", "from", "-y", "fare"]).unwrap());
    assert!(out.contains("100 in all"), "{out}");
    let ranks = "year,team,points\n2024,a,1\n2024,a,2\n2024,b,9\n2025,a,3\n2025,b,1\n";
    let err = draw(ranks, &["bump"]).unwrap_err();
    assert!(err.contains("several rows share a name and period") && err.contains("-y points"), "{err}");
    let twice = "k,v,w\na,1,5\na,2,6\nb,3,7\n";
    let err = draw(twice, &["change"]).unwrap_err();
    assert!(err.contains("several rows share a name") && err.contains("-y v,w"), "{err}");
    assert!(draw(twice, &["change", "-y", "v,w"]).is_ok());
    let spots = "x,y,h,t\n0,0,1.5,9.5\n0,0,2.5,8.5\n0,1,3.5,1.5\n1,0,9.5,2.5\n1,1,1.5,3.5\n";
    let err = draw(spots, &["surface", "-x", "x", "-y", "y"]).unwrap_err();
    assert!(err.contains("several rows share a spot") && err.contains("-z: h, t"), "{err}");
}

#[test]
fn heat_counts_whichever_axes_are_named() {
    let csv = "k,g,v\na,p,1.5\nb,p,3.5\nb,p,9.5\na,q,2.5\n";
    for args in [&["heat"][..], &["heat", "-x", "k"], &["heat", "-x", "k", "-y", "g"]] {
        let out = flat(&draw(csv, args).unwrap());
        assert!(out.contains("rows by g and k") && out.contains("p, b is busiest with 2"), "{args:?}\n{out}");
    }
    let out = flat(&draw(csv, &["heat", "-z", "v", "--sum"]).unwrap());
    assert!(out.contains("13"), "{out}");
}
