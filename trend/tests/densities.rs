//! Density plots, read back from their glyphs and their key.

mod forms_help;
use forms_help::*;

#[test]
fn one_crowd_is_drawn_where_it_is_and_every_point_is_counted() {
    let mut csv = "x,y\n0,0\n100,100\n".to_string();
    for i in 0..500 {
        csv += &format!("{},{}\n", 80.0 + (i % 7) as f64 * 0.01, 20.0 + (i % 5) as f64 * 0.01);
    }
    let out = draw(&csv, &["density", "-x", "x", "-y", "y", "-w", "60", "--stats"]).unwrap();
    assert!(out.replace('\n', " ").contains("densest near x 80, y 20"), "{out}");
    assert!(out.contains("500 points in a cell") && out.contains("the fullest 500 of 502"), "{out}");
    let lines: Vec<Vec<char>> = out.lines().map(|l| l.chars().collect()).collect();
    let axis = lines.iter().rposition(|l| l.iter().filter(|c| **c == '▏').count() > 2).unwrap();
    let full: Vec<(usize, usize)> = lines[..axis]
        .iter()
        .enumerate()
        .flat_map(|(y, l)| l.iter().enumerate().filter(|c| *c.1 == '█').map(move |(x, _)| (y, x)).collect::<Vec<_>>())
        .collect();
    assert_eq!(full.len(), 1, "{out}");
    // Between the ticks its values say: 80 of 0 to 100 across.
    let ticks: Vec<usize> = lines[axis].iter().enumerate().filter(|c| *c.1 == '▏').map(|c| c.0).collect();
    let (a, b) = (ticks[0] as f64, ticks[ticks.len() - 1] as f64);
    // The last label with room is 80.
    let across = (full[0].1 as f64 - a) / (b - a) * 0.8;
    assert!((0.76..=0.82).contains(&across), "{across}\n{out}");
}

#[test]
fn seven_density_panels_use_one_grid_and_one_count_key() {
    let mut csv = String::from("a,b,team\n");
    for i in 1..=7 {
        let location = if i < 6 { "5,5" } else { "10,10" };
        for _ in 0..if i == 7 { 9 } else { 2 } {
            csv.push_str(&format!("{location},Team {i}\n"));
        }
    }
    for format in [&["--color", "never"][..], &["--ascii"]] {
        for width in ["40", "80"] {
            let args = [&["density", "-x", "a", "-y", "b", "--by", "team", "-w", width][..], format].concat();
            let out = draw(&csv, &args).unwrap();
            assert_eq!(out.matches("Points per cell:").count(), 1, "{out}");
            assert!(out.lines().find(|l| l.starts_with("Points per cell:")).unwrap().ends_with('9'), "{out}");
            let lines: Vec<_> = out.lines().collect();
            let headers: Vec<_> = (1..=7).map(|i| {
                lines.iter().position(|l| l.starts_with(&format!("Team {i}  "))).unwrap_or_else(|| panic!("{out}"))
            }).collect();
            assert_eq!(lines[headers[0] + 1..headers[1]], lines[headers[1] + 1..headers[2]], "{out}");
            assert!(lines[headers[6] + 1..].iter().take_while(|l| !l.starts_with("Points per cell:")).any(|l| l.contains(if format == ["--ascii"] { '@' } else { '█' })), "{out}");
            let (dark, light) = if format == ["--ascii"] { ('@', '.') } else { ('█', '·') };
            // Only one light cell in the plot; grid rules and x ticks are not data.
            let lighter = &lines[headers[0] + 1..headers[1] - 3];
            let marked = lighter.iter().filter_map(|line| line.trim_start().split_once(' '))
                .map(|(_, body)| body.matches(light).count()).sum::<usize>();
            assert_eq!(marked, 1, "{out}");
            assert!(!lighter.iter().any(|l| l.contains(dark)), "{out}");
        }
    }
}

#[test]
fn grouped_density_discloses_omitted_and_ineligible_points() {
    let csv = "a,b,team\n1,1,A\n1,1,A\n1,1,B\n1,1,(none)\n1,1,\n-1,1,B\n,1,B\n";
    let args = ["density", "-x", "a", "-y", "b", "--by", "team", "--log", "--top", "1", "--ascii"];
    let out = draw(csv, &args).unwrap();
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for text in ["A 2 points", "3 groups not drawn (3 eligible points)", "B: 1 point", "(none): 1 point", "(no team) [blank]: 1 point", "1 row with a missing value skipped", "1 point at or below 0"] {
        assert!(flat.contains(text), "{text}: {out}");
    }
    assert!(draw(csv, &[&args[..], &["-z", "b"]].concat()).is_err());
}

#[test]
fn few_points_are_all_alike_and_a_log_axis_says_what_it_drops() {
    let out = draw("a,b\n1,1\n2,3\n5,2\n", &["density"]).unwrap();
    assert!(out.contains("1 point in a cell") && !out.contains("half of"), "{out}");
    let out = draw("a,b\n1,1\n2,3\n5,0\n", &["density", "--log"]).unwrap();
    assert!(out.contains("1 point at or below 0 have no place on a log axis"), "{out}");
}

#[test]
fn many_groups_are_counted_not_listed_and_fit_the_height() {
    let mut csv = String::from("a,b,team\n");
    for i in 0..600 {
        csv.push_str(&format!("{},{},user{}\n", i % 23, i % 17, i % 200));
    }
    let args = ["density", "-x", "a", "-y", "b", "--by", "team", "-w", "64"];
    let out = draw(&csv, &args).unwrap();
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("192 groups not drawn (576 eligible points)"), "{out}");
    assert!(flat.contains("188 more: 564 points"), "{out}");
    for height in ["20", "24", "30", "40", "60"] {
        for colour in ["never", "always"] {
            let out = draw(&csv, &[&args[..], &["--height", height, "--color", colour]].concat()).unwrap();
            assert!(out.lines().count() <= height.parse().unwrap(), "{height}, {}:\n{out}", out.lines().count());
        }
    }
}

#[test]
fn few_groups_use_the_height_they_are_given() {
    let csv = String::from("a,b,team\n") + &(0..600).map(|i| format!("{},{},{}\n", i % 23, i % 17, i % 3)).collect::<String>();
    let args = ["density", "-x", "a", "-y", "b", "--by", "team", "-w", "64", "--height", "40"];
    for colour in ["never", "always"] {
        let out = draw(&csv, &[&args[..], &["--color", colour]].concat()).unwrap();
        assert!((36..=40).contains(&out.lines().count()), "{colour}, {}:\n{out}", out.lines().count());
    }
}
