//! Networks: links are counted, groups found, and tangles owned up to.

mod forms_help;
use forms_help::*;

#[test]
fn links_are_counted_once_and_added_up() {
    let out = draw("a,b,v\nx,y,2\ny,x,3\ny,z,1\nz,z,9\n", &["network", "-z", "v", "--stats"]).unwrap();
    for line in ["3 names, 2 links", "y: 2 links, 6 in all", "x: 1 link, 5 in all", "x – y: 5", "1 link from a name to itself left out", "0 crossings"] {
        assert!(out.contains(line), "{line}\n{out}");
    }
}

#[test]
fn two_circles_of_friends_are_two_groups() {
    let mut csv = "a,b\n".to_string();
    for side in ["p", "q"] {
        for i in 0..5 {
            for j in 0..i {
                csv += &format!("{side}{i},{side}{j}\n");
            }
        }
    }
    csv += "p0,q0\n";
    let out = draw(&csv, &["network", "--stats", "-w", "100"]).unwrap();
    let group = |name: &str| out.lines().find(|l| l.starts_with(&format!("{name}: "))).unwrap().split("group ").nth(1).unwrap().to_string();
    for i in 0..5 {
        assert_eq!(group(&format!("p{i}")), group("p0"));
        assert_eq!(group(&format!("q{i}")), group("q0"));
        // Every name is written on the plot, once, beside a mark.
        assert_eq!(out.lines().skip(3).take_while(|l| !l.contains(": ")).filter(|l| l.contains(&format!("p{i}"))).count(), 1, "{out}");
    }
    assert_ne!(group("p0"), group("q0"));
    // 20 of 21 links within, each side half of all ends: 20/21 - 1/2.
    assert!(out.contains("modularity 0.452"), "{out}");
}

#[test]
fn a_tangle_is_said_to_be_one() {
    let mut csv = "a,b\n".to_string();
    for i in 0..50 {
        for j in 0..i {
            if (i * 7 + j * 13) % 4 == 0 {
                csv += &format!("n{i},n{j}\n");
            }
        }
    }
    let out = draw(&csv, &["network"]).unwrap();
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("too tangled to follow every link") && flat.contains("the 30 names with the most links, of 50"), "{out}");
}
