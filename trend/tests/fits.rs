mod forms_help;
use forms_help::draw;

const FIT: &[&str] = &["fit", "-x", "x", "-y", "y"];
const EXACT: &str = "x,y\n1.125,3.25\n2.125,5.25\n3.125,7.25\n";

#[test]
fn known_line_is_drawn_only_between_the_extreme_observations() {
    let chart = draw(EXACT, &[FIT, &["--stats"]].concat()).unwrap();
    assert!(chart.contains("fit: n=3, skipped=0, slope=2, intercept=1"), "{chart}");
    assert!(chart.contains("least squares on linear axes"), "{chart}");
    let columns = |mark: fn(char) -> bool| {
        let mut columns = chart
            .lines()
            .filter(|line| !line.contains("fitted line"))
            .flat_map(|line| line.chars().enumerate().filter(move |&(_, c)| mark(c)).map(|(i, _)| i))
            .collect::<Vec<_>>();
        columns.sort_unstable();
        columns
    };
    let observations = columns(|c| c == '•');
    let stroke = columns(|c| ('\u{2801}'..='\u{28ff}').contains(&c));
    assert_eq!(observations.len(), 3, "{chart}");
    assert!(!stroke.is_empty(), "{chart}");
    assert!(stroke[0].abs_diff(observations[0]) <= 1, "{chart}");
    assert!(stroke.last().unwrap().abs_diff(observations[2]) <= 1, "{chart}");
}

#[test]
fn only_complete_pairs_contribute_to_the_fit() {
    let chart = draw("x,y\n0,1\n,100\n2,5\n20,\n", &[FIT, &["--stats"]].concat()).unwrap();
    assert!(chart.contains("n=2, skipped=2, slope=2, intercept=1"), "{chart}");
    assert!(chart.contains("2 rows skipped without a numeric pair"), "{chart}");
}

#[test]
fn invalid_fits_are_refused_explicitly() {
    for csv in ["x,y\n1,3\n1,5\n", "x,y\n1,3\n2,\n"] {
        let e = draw(csv, FIT).unwrap_err();
        assert!(e.contains("distinct x values"), "{e}");
    }
    let e = draw("x,y\n-1e200,-1\n1e200,1\n", FIT).unwrap_err();
    assert!(e.contains("could not compute finite least squares"), "{e}");
}

#[test]
fn unsupported_column_roles_and_transformations_are_refused() {
    for flag in [&["--by", "x"][..], &["-z", "y"], &["--logx"], &["--per", "month"], &["--mean"], &["--index"]] {
        let e = draw(EXACT, &[FIT, flag].concat()).unwrap_err();
        assert!(e.contains(flag[0]), "{e}");
    }
    for args in [&["fit", "-y", "y"][..], &["fit", "-x", "x", "-y", "x,y"]] {
        let e = draw(EXACT, args).unwrap_err();
        assert!(e.contains("an explicit numeric -x and one numeric -y"), "{e}");
    }
}
