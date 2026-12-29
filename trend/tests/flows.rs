//! Flow charts: amounts are kept from stage to stage, and drawn to scale.

mod forms_help;
use forms_help::*;

/// Notes wrap: the words in one line.
fn flat(out: &str) -> String {
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const CSV: &str = "from,via,to,n\nA,x,P,40\nA,y,P,20\nB,x,Q,30\nB,y,Q,10\nA,x,Q,20\n";

#[test]
fn amounts_add_up_in_every_stage() {
    let out = draw(CSV, &["flow", "--stats", "-w", "100"]).unwrap();
    for line in [
        "stage 1 A: 80", "stage 1 B: 40", "stage 2 x: 90", "stage 2 y: 30", "stage 3 P: 60", "stage 3 Q: 60",
        "A → x: 60", "x → Q: 50", "from → via → to", "120 n in all",
    ] {
        assert!(out.contains(line), "{line}\n{out}");
    }
}

#[test]
fn a_bar_is_as_tall_as_its_amount() {
    let out = draw("a,b,n\nA,P,60\nB,Q,30\nC,R,15\n", &["flow", "-w", "80"]).unwrap();
    // The first bar of each line belongs to the first stage.
    let mut runs: Vec<usize> = vec![0];
    for l in out.lines().skip(3) {
        if l.contains('█') {
            *runs.last_mut().unwrap() += 1;
        } else if *runs.last().unwrap() > 0 {
            runs.push(0);
        }
    }
    let runs: Vec<usize> = runs.into_iter().filter(|r| *r > 0).collect();
    assert_eq!(runs.len(), 3, "{out}");
    let row = 60.0 / runs[0] as f64;
    assert!((30.0 / row - runs[1] as f64).abs() <= 1.0 && (15.0 / row - runs[2] as f64).abs() <= 1.0, "{runs:?}\n{out}");
}

#[test]
fn links_that_go_on_make_stages_and_circles_are_refused() {
    let out = draw("source,target,v\nCoal,Power,5\nGas,Power,3\nPower,Homes,7\nGas,Homes,2\n", &["flow", "--stats"]).unwrap();
    assert!(out.contains("3 stages") && out.contains("stage 3 Homes: 9") && out.contains("Gas → Homes: 2"), "{out}");
    // 8 come in to Power, 7 go on.
    assert!(flat(&out).contains("1 name takes in another amount"), "{out}");
    let err = draw("a,b,v\nx,y,1\ny,x,1\n", &["flow"]).unwrap_err();
    assert!(err.contains("circle"), "{err}");
}

#[test]
fn small_names_go_together_and_nothing_is_lost() {
    let mut csv = "a,b,n\n".to_string();
    (1..=30).for_each(|i| csv += &format!("name {i},T,{i}\n"));
    let out = draw(&csv, &["flow"]).unwrap();
    assert!(flat(&out).contains("n looks like a row number"), "{out}");
    let out = draw(&csv, &["flow", "-z", "n", "--stats"]).unwrap();
    assert!(out.contains("23 others: 276") && out.contains("T: 465"), "{out}");
}
