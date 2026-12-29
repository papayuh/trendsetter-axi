mod forms_help;
use forms_help::draw;

const QQ: &[&str] = &["qq", "-y", "v"];
const NORMAL: &str = "v\n8.36\n8.96\n9.33\n9.61\n9.87\n10.13\n10.39\n10.67\n11.04\n11.64\n";

#[test]
fn a_normal_sample_is_drawn_with_its_quartile_line() {
    let chart = draw(NORMAL, &[QQ, &["--stats"]].concat()).unwrap();
    assert!(chart.contains("normal Q–Q"), "{chart}");
    assert!(chart.contains("line through the quartiles"), "{chart}");
    assert!(chart.contains("qq: n=10, skipped=0, quartile line slope="), "{chart}");
    assert!(chart.contains("intercept=10"), "{chart}");
}

#[test]
fn blank_cells_are_counted() {
    let chart = draw("v,w\n1,a\n,b\n2,c\n3,d\n", &[QQ, &["--stats"]].concat()).unwrap();
    assert!(chart.contains("n=3, skipped=1"), "{chart}");
    assert!(chart.contains("1 row skipped without a number"), "{chart}");
}

#[test]
fn a_constant_sample_is_drawn_without_a_line() {
    let chart = draw("v\n4\n4\n4\n4\n", &[QQ, &["--stats"]].concat()).unwrap();
    assert!(chart.contains("every value is 4: no reference line"), "{chart}");
    assert!(chart.contains("n=4, skipped=0, no line"), "{chart}");
    assert!(!chart.contains("line through"), "{chart}");
}

#[test]
fn too_few_values_and_other_roles_are_refused() {
    let e = draw("v,w\n1,a\n,b\n", QQ).unwrap_err();
    assert!(e.contains("at least two"), "{e}");
    for flag in [&["-x", "v"][..], &["--by", "v"], &["--log"], &["--mean"]] {
        let e = draw(NORMAL, &[QQ, flag].concat()).unwrap_err();
        assert!(e.contains(flag[0]), "{e}");
    }
    let e = draw(NORMAL, &["qq"]).unwrap_err();
    assert!(e.contains("one explicit numeric -y"), "{e}");
}
