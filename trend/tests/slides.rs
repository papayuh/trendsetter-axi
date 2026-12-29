//! A slide is no change of level: a fall and a climb back are told as such.

mod data {
    /// A level, a fall over 15% of the months and a slow climb back, with a
    /// little noise; monthly from January 2000.
    pub fn slide(seed: u64) -> String {
        let mut state = seed;
        let mut noise = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((state >> 33) % 1000) as f64 / 1000.0 - 0.5
        };
        let mut csv = String::from("month,homes_started\n");
        for i in 0..300 {
            let at = f64::from(i) / 300.0;
            let level = match at {
                a if a < 0.25 => 1600.0 + 1600.0 * a,
                a if a < 0.40 => 2000.0 - 1500.0 * (a - 0.25) / 0.15,
                a => 500.0 + 1200.0 * (a - 0.40) / 0.60,
            };
            let value = (level + 160.0 * noise()).round();
            csv.push_str(&format!("{}-{:02},{value}\n", 2000 + i / 12, i % 12 + 1));
        }
        csv
    }
}

fn run(name: &str, csv: &str, args: &[&str]) -> String {
    let path = format!("{}/slides-{name}.csv", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, csv).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(["line", &path, "--color", "never", "-w", "116"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_slide_is_told_as_a_fall_and_a_rise_and_marked_at_both() {
    for seed in 1..=10 {
        let csv = data::slide(seed);
        let out = run("slide", &csv, &["--auto"]);
        // Under the title and the x range.
        let said = out.lines().skip(2).collect::<Vec<_>>().join(" ");
        assert!(said.starts_with("homes started fell "), "{out}");
        assert!(!out.contains("level drops") && !out.contains("rules:"), "{out}");
        assert!(!out.contains("averages "), "{out}");
        // Each end of the fall is one value of the file, marked with its month.
        let values: Vec<i64> =
            csv.lines().skip(1).map(|l| l.split(',').nth(1).unwrap().parse().unwrap()).collect();
        for (word, v) in [("high", values.iter().max()), ("low", values.iter().min())] {
            let v = v.unwrap().to_string();
            let v = if v.len() > 3 { format!("{},{}", &v[..v.len() - 3], &v[v.len() - 3..]) } else { v };
            assert!(out.contains(&format!("{word} {v}")), "{word} {v}\n{out}");
        }
    }
}

#[test]
fn noise_about_a_level_has_no_story_of_a_fall() {
    for seed in 1..=20u64 {
        let mut state = seed;
        let mut csv = String::from("i,v\n");
        for i in 0..[20, 40, 120, 400][seed as usize % 4] {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            csv.push_str(&format!("{i},{}\n", 100 + (state >> 33) % 50));
        }
        let out = run("noise", &csv, &[]);
        assert!(!out.contains("fell ") && !out.contains("rose "), "{out}");
    }
}
