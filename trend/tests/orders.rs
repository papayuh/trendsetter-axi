//! `--order A,B`: groups in the order asked for, in every kind with groups.
mod forms_help;
use forms_help::draw;

const ASKED: &str = "Fair,Good,very good,Premium,Ideal";
const NAMES: [&str; 5] = ["Fair", "Good", "Very Good", "Premium", "Ideal"];

/// Five cuts whose sizes, medians and places in the file are not in this order.
fn cuts() -> String {
    let mut csv = "carat,cut,color,price\n".to_string();
    for i in 0..200 {
        let (cut, base) = [("Ideal", 60), ("Premium", 90), ("Good", 50), ("Very Good", 70), ("Fair", 80)]
            [[0, 1, 0, 2, 3, 0, 1, 4, 0, 3][i % 10]];
        csv += &format!("{},{cut},{},{}\n", 1 + i % 17, ["D", "E"][i % 2], base + i * 7 % 23);
    }
    csv
}

/// The groups in the order their rows, or their places in a key, come.
fn order(out: &str) -> Vec<&'static str> {
    let mut seen = Vec::new();
    for line in out.lines() {
        let line = line.trim_start();
        // The longer name first: `Very Good` holds `Good`.
        let starts = NAMES.iter().filter(|n| line.strip_prefix(**n).is_some_and(|r| r.is_empty() || r.starts_with("  ")));
        if let Some(name) = starts.max_by_key(|n| n.len()) {
            if !seen.contains(name) {
                seen.push(*name);
            }
        }
    }
    seen
}

#[test]
fn every_kind_draws_the_groups_in_the_order_asked() {
    let kinds: [&[&str]; 8] = [
        &["box", "-x", "cut", "-y", "price"],
        &["violin", "-x", "cut", "-y", "price"],
        &["ridge", "-x", "cut", "-y", "price"],
        &["swarm", "-x", "cut", "-y", "price"],
        &["hist", "-y", "price", "--by", "cut"],
        &["bar", "-x", "cut"],
        &["bar", "-x", "cut", "--by", "color"],
        &["heat", "-x", "color", "-y", "cut", "-z", "price", "--mean"],
    ];
    for kind in kinds {
        let out = draw(&cuts(), &[kind, &["-w", "90", "--order", ASKED]].concat()).unwrap();
        assert_eq!(order(&out), NAMES, "{kind:?}\n{out}");
    }
}

#[test]
fn a_scatter_key_follows_the_order() {
    let out = draw(&cuts(), &["scatter", "-x", "carat", "-y", "price", "--by", "cut", "-w", "90", "--order", ASKED]).unwrap();
    let at: Vec<usize> = NAMES.iter().zip("ox+*#".chars()).map(|(n, mark)| out.find(&format!("{mark} {n}")).unwrap_or_else(|| panic!("{n}\n{out}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{out}");
}

#[test]
fn names_not_listed_follow_in_their_usual_order() {
    let args = ["bar", "-x", "cut", "-w", "90"];
    let usual: Vec<&str> = order(&draw(&cuts(), &args).unwrap()).into_iter().filter(|n| *n != "Fair").collect();
    let out = draw(&cuts(), &[&args[..], &["--order", "Fair"]].concat()).unwrap();
    assert_eq!(order(&out), [vec!["Fair"], usual].concat(), "{out}");
}

#[test]
fn distributions_keep_the_order_of_the_file() {
    for kind in ["box", "hist"] {
        let out = draw(&cuts(), &[kind, "-y", "price", "--by", "cut", "-w", "90", "--as-is"]).unwrap();
        assert_eq!(order(&out), ["Ideal", "Premium", "Good", "Very Good", "Fair"], "{out}");
    }
}

#[test]
fn a_name_the_data_lacks_is_an_error_with_the_real_ones() {
    let error = draw(&cuts(), &["box", "-x", "cut", "-y", "price", "--order", "Fair,Goood"]).unwrap_err();
    assert!(error.contains("no group is called 'Goood'"), "{error}");
    assert!(NAMES.iter().all(|n| error.contains(n)), "{error}");
    assert!(error.contains("did you mean Good?"), "{error}");
}

#[test]
fn a_name_may_hold_a_comma() {
    let csv = "city,n\n\"Paris, TX\",5\nOslo,9\n\"Rome, GA\",7\n";
    let out = draw(csv, &["bar", "-x", "city", "-y", "n", "-w", "80", "--order", "Rome, GA,Paris, TX"]).unwrap();
    let at = |n: &str| out.lines().position(|l| l.trim_start().starts_with(n)).unwrap();
    assert!(at("Rome, GA  ") < at("Paris, TX  ") && at("Paris, TX  ") < at("Oslo  "), "{out}");
}

#[test]
fn it_is_refused_where_there_is_no_group() {
    let refused = |args: &[&str]| draw(&cuts(), args).unwrap_err();
    assert!(refused(&["hist", "-y", "price", "--order", "Fair"]).contains("this chart has none"));
    assert!(refused(&["line", "-x", "carat", "-y", "price", "--order", "Fair"]).contains("does not work with line"));
    assert!(refused(&["bar", "-x", "cut", "--sort", "--order", "Fair"]).contains("cannot be used together"));
}
