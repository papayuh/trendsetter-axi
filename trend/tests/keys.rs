//! The key of a scatter: names in their own order, and a look for each of 16.
mod forms_help;
use forms_help::draw;
use std::collections::HashSet;

/// `groups` classes, the larger numbers with the most points, each on its own
/// spot, and in the file the odd ones first.
fn classes(groups: usize) -> String {
    let mut csv = "a,b,class\n".to_string();
    for g in (1..groups).step_by(2).chain((0..groups).step_by(2)) {
        for i in 0..4 + g {
            csv += &format!("{},{},{g}\n", g * 10 + i % 3, (g * 7) % 50 + i % 2);
        }
    }
    csv
}

const SCATTER: &[&str] = &["scatter", "-x", "a", "-y", "b", "--by", "class", "-w", "90"];

fn key(out: &str) -> String {
    out.lines().find(|l| l.contains("o 0  ")).unwrap_or_else(|| panic!("{out}")).trim().to_string()
}

/// A colour and a mark.
type Look = (String, char);

/// The colour and the mark of each key entry, and of each dot of the plot.
fn looks(csv: &str) -> (Vec<Look>, HashSet<Look>) {
    let out = draw(csv, &[SCATTER, &["--color", "always"]].concat()).unwrap();
    let (mut key, mut dots) = (Vec::new(), HashSet::new());
    for line in out.lines() {
        // A note names both marks too.
        let in_key = line.contains("▪ ") && !line.contains("groups");
        // Each span is `38;5;N;48;5;Nm` and its text.
        for span in line.split("\u{1b}[").filter(|s| s.starts_with("38;5;")) {
            let (style, text) = span.split_once('m').unwrap();
            let colour = style.split(';').nth(2).unwrap().to_string();
            for (at, c) in text.char_indices() {
                let named = text[at + c.len_utf8()..].starts_with(' ');
                match c {
                    '▪' | '○' if in_key && named => key.push((colour.clone(), c)),
                    '•' | '●' | '◦' | '○' if !in_key => {
                        dots.insert((colour.clone(), if matches!(c, '◦' | '○') { '○' } else { '▪' }));
                    }
                    _ => {}
                }
            }
        }
    }
    (key, dots)
}

#[test]
fn numbered_classes_are_listed_in_order() {
    let out = draw(&classes(10), SCATTER).unwrap();
    assert_eq!(key(&out), "ox+*#@%&=$".chars().enumerate().map(|(g, mark)| format!("{mark} {g}")).collect::<Vec<_>>().join("  "));
}

#[test]
fn sixteen_groups_have_a_look_each_and_the_plot_has_them_all() {
    for groups in [9, 10, 16] {
        let (key, dots) = looks(&classes(groups));
        assert_eq!(key.len(), groups, "{key:?}");
        assert_eq!(key.iter().collect::<HashSet<_>>().len(), groups, "{key:?}");
        assert!(key.iter().all(|k| dots.contains(k)), "{key:?}\n{dots:?}");
    }
}

#[test]
fn past_sixteen_the_grey_ones_are_counted() {
    let out = draw(&classes(20), &[SCATTER, &["--color", "always"]].concat()).unwrap();
    assert!(out.contains("4 more") && out.contains("the last 4 groups share one grey"), "{out}");
}

#[test]
fn plain_text_keeps_its_marks() {
    let out = draw(&classes(12), SCATTER).unwrap();
    assert!(!out.contains('○') && !out.contains('◦'), "{out}");
}
