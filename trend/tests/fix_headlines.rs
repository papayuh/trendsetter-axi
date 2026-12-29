//! Headlines someone would say aloud, true by calculation, or none.

use std::process::Command;

fn draw(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/headline-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trend")).args([args[0], &path, "--color", "never"]).args(&args[1..]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The rows between the title's own and the plot.
fn head(out: &str) -> String {
    out.split("\n\n").next().unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_name_with_a_semicolon_is_not_cut() {
    let csv = "who,owed\n\"Pinecrest Realty (3,200 is 55 days late; disputed)\",6400\nOak,900\nElm,700\nAsh,300\n";
    let said = head(&draw("cut", csv, &["bar", "-w", "120"]));
    assert!(said.contains("disputed) is highest at 6,400"), "{said}");
}

#[test]
fn numbers_that_stand_for_no_one_thing_get_no_sentence() {
    let mut csv = String::from("day,hour,n\n");
    for (i, day) in ["Mon", "Tue", "Wed"].iter().enumerate() {
        for hour in 0..8 {
            csv.push_str(&format!("{day},{hour},{}\n", (i + hour) % 2));
        }
    }
    let out = draw("ties", &csv, &["heat", "-x", "day", "-y", "hour", "-z", "n"]);
    assert!(!head(&out).contains("cells") && !head(&out).contains("highest"), "{out}");
}
