//! What agents and people read first: the skill and the top of the README.

use std::io::Write;
use std::process::{Command, Stdio};

const SKILL: &str = include_str!("../../plugin/skills/trend/SKILL.md");
const README: &str = include_str!("../../README.md");

/// The lines of the ```sh blocks that hold a trend command.
fn commands(text: &str) -> Vec<String> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") {
            inside = line == "```sh";
        } else if inside && (line.starts_with("trend ") || line.contains("| trend ")) {
            found.push(line.to_string());
        }
    }
    found
}

/// Run one line of the docs as typed, with this build as `trend`.
#[cfg(unix)]
fn typed(line: &str, dir: &std::path::Path) -> String {
    let bin = env!("CARGO_BIN_EXE_trend");
    let mut child = Command::new("/bin/sh")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "trend() {{ '{bin}' \"$@\"; }}\n{line}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{line}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_skill_never_asks_for_a_copied_chart() {
    let said = SKILL.to_lowercase();
    for stale in ["paste its output", "unchanged in a code block", "paste the output", "paste the chart"] {
        assert!(!said.contains(stale), "{stale}");
    }
    assert!(!commands(SKILL).iter().any(|c| c.contains("--follow")));
}

#[cfg(unix)]
#[test]
fn the_skill_shows_a_chart_and_asks_for_numbers_apart() {
    let dir = std::env::temp_dir().join(format!("trend-docs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("waits.csv"), "clinic,wait\nHull,47\nLeeds,31\nYork,22\n").unwrap();
    let all = commands(SKILL);
    let (numbers, charts): (Vec<_>, Vec<_>) = all.iter().partition(|c| c.contains("--stats"));
    assert_eq!((charts.len(), numbers.len()), (1, 1), "{all:?}");
    for flag in ["--color always", "--title ", "--unit "] {
        assert!(charts[0].contains(flag), "{flag}");
    }
    let chart = typed(charts[0], &dir);
    assert!(chart.contains("\x1b[") && chart.contains("Hull patients wait longest"), "{chart}");
    let numbers = typed(numbers[0], &dir);
    assert!(numbers.contains("47") && !numbers.contains('█'), "{numbers}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn the_readme_installs_and_draws_before_its_first_picture() {
    let at = |what: &str| README.find(what).unwrap_or_else(|| panic!("no {what}"));
    let picture = at("![");
    for first in ["npm install -g trendsetter-cli", "| trend line", "(plugin/skills/trend/SKILL.md)", "(PYTHON.md)"] {
        assert!(at(first) < picture, "{first}");
    }
    let run = commands(README);
    assert!(typed(&run[0], &std::env::temp_dir()).contains("Revenue is growing"));
}

/// "How much of X happens online now?" was answered without a chart, though its
/// whole climb was in the file.
#[test]
fn the_guides_ask_for_the_history_behind_a_number_of_today() {
    let guides = [include_str!("../../plugin/hooks/register.tsx"), include_str!("../../pi/trend.ts"), SKILL];
    for guide in guides {
        assert!(!guide.contains("No chart for a single number") && !guide.contains("none for a single number"));
        assert!(guide.contains("online now?\"") && guide.contains("draw the climb and say where it stands today"));
    }
}
