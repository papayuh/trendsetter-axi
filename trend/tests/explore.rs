//! `trend explore`: what it does without a terminal, and in a real one (tmux,
//! where there is one): keys, the rows it reads out, and giving it back.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_trend");

fn dir(name: &str) -> String {
    let dir = format!("{}/explore-{name}", env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut days = String::from("day,region,revenue,cost\n");
    for d in 1..=28 {
        for (region, base) in [("north", 100), ("south", 50)] {
            days.push_str(&format!("2026-02-{d:02},{region},{},{}\n", base + d, base / 2 + d % 5));
        }
    }
    std::fs::write(format!("{dir}/days.csv"), days).unwrap();
    dir
}

fn trend(dir: &str, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN).args(args).current_dir(dir).stdin(Stdio::null()).output().unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code().unwrap_or(-1), text(out.stdout), text(out.stderr))
}

#[test]
fn without_a_terminal_it_draws_the_still_chart_and_says_so() {
    let dir = dir("still");
    let asked = ["line", "days.csv", "-x", "day", "-y", "revenue", "--by", "region"];
    let still = trend(&dir, &asked);
    let mut explore = vec!["explore"];
    explore.extend(asked);
    let (code, out, err) = trend(&dir, &explore);
    assert_eq!((code, &out), (0, &still.1));
    assert!(err.contains("needs a terminal"), "{err}");
    // The kind may come after the file.
    let after = trend(&dir, &["explore", "days.csv", "hist", "-y", "cost"]);
    assert_eq!(after.1, trend(&dir, &["hist", "days.csv", "-y", "cost"]).1);
}

#[test]
fn a_fault_is_told_as_the_plain_command_tells_it() {
    let dir = dir("fault");
    for args in [vec!["nowhere.csv"], vec!["days.csv", "-y", "profit"], vec!["days.csv", "--widht", "3"]] {
        let plain = trend(&dir, &args);
        let mut explore = vec!["explore"];
        explore.extend(&args);
        assert_eq!(trend(&dir, &explore), plain);
        assert_eq!(plain.0, 2);
    }
    assert_eq!(trend(&dir, &["explore", "days.csv", "--follow"]).0, 2);
}

#[test]
fn a_file_called_explore_is_still_drawn() {
    let dir = dir("named");
    std::fs::copy(format!("{dir}/days.csv"), format!("{dir}/explore")).unwrap();
    let (code, out, err) = trend(&dir, &["explore"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!out.is_empty());
}

#[test]
fn where_takes_bounds_and_several_values_of_one_column() {
    let dir = dir("bounds");
    let rows = |wheres: &[&str]| {
        let mut args = vec!["scatter", "days.csv", "-x", "cost", "-y", "revenue"];
        wheres.iter().for_each(|w| args.extend(["--where", w]));
        let (code, out, err) = trend(&dir, &args);
        assert_eq!(code, 0, "{err}");
        let (count, _) = out.split_once(" of 56 rows").expect("a note of the rows left");
        count.rsplit(' ').next().unwrap().parse::<usize>().unwrap()
    };
    assert_eq!(rows(&["revenue>=101", "revenue<=110"]), 10);
    assert_eq!(rows(&["revenue>101", "revenue<110"]), 8);
    // A day given means all of it, at both ends.
    assert_eq!(rows(&["day>=2026-02-03", "day<=2026-02-04"]), 4);
    assert_eq!(rows(&["day>2026-02-03", "day<2026-02-05"]), 2);
    assert_eq!(rows(&["region=north", "region=south", "day=2026-02-03"]), 2);
    let (code, _, err) = trend(&dir, &["bar", "days.csv", "--where", "region>=north"]);
    assert!(code == 2 && err.contains("is text"), "{err}");
    let (code, _, err) = trend(&dir, &["bar", "days.csv", "--where", "revenue>900"]);
    assert!(code == 2 && err.contains("runs from 51 to 128"), "{err}");
}

/// A shell in a terminal of its own.
struct Tmux {
    socket: String,
    dir: String,
}

impl Tmux {
    /// `None` where there is no tmux: these tests then have nothing to run in.
    fn start(name: &str) -> Option<Tmux> {
        let dir = dir(name);
        let tmux = Tmux { socket: format!("trend-{}-{name}", std::process::id()), dir };
        let made = Command::new("tmux").arg("-V").output();
        if made.is_err() {
            eprintln!("no tmux: not run");
            return None;
        }
        tmux.run(&["new-session", "-d", "-s", "v", "-x", "100", "-y", "34", "-c", &tmux.dir, "env PS1='$ ' TREND_TEST_PANIC=1 sh"]);
        tmux.wait("$");
        Some(tmux)
    }

    fn run(&self, args: &[&str]) -> String {
        let mut all = vec!["-L", &self.socket, "-f", "/dev/null"];
        all.extend(args);
        let out = Command::new("tmux").args(all).env("TERM", "xterm-256color").output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn screen(&self) -> String {
        self.run(&["capture-pane", "-p", "-t", "v"])
    }

    fn wait(&self, text: &str) -> String {
        self.until(text, |s| s.contains(text))
    }

    fn until(&self, what: &str, done: impl Fn(&str) -> bool) -> String {
        let start = Instant::now();
        loop {
            let screen = self.screen();
            if done(&screen) {
                return screen;
            }
            assert!(start.elapsed() < Duration::from_secs(15), "no {what} on\n{screen}");
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    fn keys(&self, keys: &[&str]) {
        let mut args = vec!["send-keys", "-t", "v"];
        args.extend(keys);
        self.run(&args);
    }

    fn line(&self, text: &str) {
        self.run(&["send-keys", "-t", "v", "-l", text]);
        self.keys(&["Enter"]);
    }

    /// Start exploring, from an empty screen.
    fn explore(&self, args: &str) {
        self.line(&format!("clear; {BIN} explore {args}; echo code=$?"));
        self.wait("q leave");
    }

    /// The shell has the terminal as it was: it echoes, and shows a cursor.
    fn is_back(&self, code: &str) {
        self.wait(code);
        self.line("stty -a | grep -c ' -echo ' ; echo \"seen:$((40+2))\"");
        let screen = self.wait("seen:42");
        assert!(screen.contains("echo \"seen:"), "typing is not shown:\n{screen}");
        let flags = self.run(&["display", "-p", "-t", "v", "#{cursor_flag}#{alternate_on}#{mouse_any_flag}"]);
        assert_eq!(flags.trim(), "100", "cursor, other screen, mouse");
    }
}

impl Drop for Tmux {
    fn drop(&mut self) {
        self.run(&["kill-server"]);
    }
}

const LINE: &str = "line days.csv -x day -y revenue --by region";

#[test]
fn bare_file_opens_on_columns_and_pairs_a_category_with_a_number() {
    let Some(t) = Tmux::start("columns") else { return };
    t.line(&format!("clear; {BIN} days.csv; echo code=$?"));
    t.wait("Choose a column to see its distribution");
    t.keys(&["Down", "Down", "Enter"]);
    t.wait("trend hist days.csv -y revenue");
    t.keys(&["Tab", "Up", "Enter"]);
    t.wait("trend box days.csv -x region -y revenue");
    t.keys(&["u"]);
    t.wait("trend hist days.csv -y revenue");
    t.keys(&["u"]);
    t.wait("Column");
    t.keys(&["q"]);
    t.is_back("code=0");
}

#[test]
fn keys_read_out_pick_zoom_undo_and_leave() {
    let Some(t) = Tmux::start("keys") else { return };
    t.explore(LINE);
    // The first day, and its two rows.
    t.keys(&["Home"]);
    t.wait("day 2026-02-01 · north 101 · south 51");
    // All of it: the numbers are those of numpy.
    t.keys(&["Space", "End", "Space"]);
    t.wait("picked 56 rows · revenue mean 89.5, median 89.5, sd 26.51, 51 to 128");
    // A smaller range, kept: the command says it exactly.
    t.keys(&["Escape"]);
    t.wait("trend line days.csv");
    t.keys(&["Home", "Space", "L", "L", "Space"]);
    let picked = t.wait("picked ");
    let rows = picked.split("picked ").nth(1).unwrap().split(' ').next().unwrap().to_string();
    t.keys(&["Enter"]);
    let zoomed = t.wait("--where 'day>=2026-02-01' --where 'day<=");
    assert!(zoomed.contains(&format!("{rows} of 56 rows")), "{zoomed}");
    t.keys(&["u"]);
    t.until("the first chart", |s| !s.contains("--where") && s.contains("trend line days.csv"));
    // Another kind, by its name.
    t.keys(&["k"]);
    t.wait("kind of chart");
    t.keys(&["s", "c", "a", "Enter"]);
    // Dates are no x of a scatter: what had to go is said.
    t.wait("left out -x");
    t.keys(&["Escape"]);
    t.wait("trend scatter days.csv");
    t.keys(&["r"]);
    t.wait("trend line days.csv");
    t.keys(&["q"]);
    // The last chart is left on the screen, and the command that draws it.
    let left = t.wait("code=0");
    assert!(left.contains("revenue by region") && left.contains("trend line days.csv -x day"), "{left}");
    t.is_back("code=0");
}

#[test]
fn picked_rows_are_written_and_a_file_is_never_lost() {
    let Some(t) = Tmux::start("write") else { return };
    t.explore("bar days.csv -x region -y revenue");
    t.keys(&["Up", "Up", "Up", "Up", "Up", "Up", "Up", "Space", "Space"]);
    t.wait("picked 28 rows");
    t.keys(&["w"]);
    t.wait("days-picked.csv");
    t.keys(&["Enter"]);
    t.wait("wrote 28 rows to days-picked.csv");
    let written = std::fs::read_to_string(format!("{}/days-picked.csv", t.dir)).unwrap();
    let source = std::fs::read_to_string(format!("{}/days.csv", t.dir)).unwrap();
    let north: String = source.lines().filter(|l| !l.contains("south")).map(|l| format!("{l}\n")).collect();
    assert_eq!(written, north);
    // The second time it asks, and no is no.
    std::fs::write(format!("{}/days-picked.csv", t.dir), "mine").unwrap();
    t.keys(&["w", "Enter"]);
    t.wait("Write over it?");
    t.keys(&["n"]);
    t.wait("was left as it is");
    assert_eq!(std::fs::read_to_string(format!("{}/days-picked.csv", t.dir)).unwrap(), "mine");
    // Not even a yes writes over the data itself.
    t.keys(&["w", "C-u"]);
    t.run(&["send-keys", "-t", "v", "-l", "days.csv"]);
    t.keys(&["Enter"]);
    t.wait("Write over it?");
    t.keys(&["y"]);
    t.wait("is the file on the screen");
    assert_eq!(std::fs::read_to_string(format!("{}/days.csv", t.dir)).unwrap(), source);
    t.keys(&["C-c"]);
    t.is_back("code=130");
}

#[test]
fn a_filter_an_error_and_a_new_size() {
    let Some(t) = Tmux::start("filter") else { return };
    t.explore("scatter days.csv -x cost -y revenue");
    t.keys(&["f"]);
    t.wait("keep only rows by");
    t.run(&["send-keys", "-t", "v", "-l", "rev"]);
    t.keys(&["Enter"]);
    t.wait("keep rows where revenue");
    t.run(&["send-keys", "-t", "v", "-l", ">120"]);
    t.keys(&["Enter"]);
    t.wait("--where 'revenue>120'");
    // A filter that leaves nothing is told, and the chart stays.
    t.keys(&["f"]);
    t.wait("take away revenue>120");
    t.run(&["send-keys", "-t", "v", "-l", "cost"]);
    t.keys(&["Enter"]);
    t.wait("keep rows where cost");
    t.run(&["send-keys", "-t", "v", "-l", ">999"]);
    t.keys(&["Enter"]);
    let told = t.wait("no row where cost > 999");
    assert!(told.contains("revenue against cost"), "{told}");
    t.run(&["resize-window", "-t", "v", "-x", "70", "-y", "24"]);
    t.until("a chart of the new size", |s| {
        s.contains("revenue against cost") && s.contains("q leave") && s.lines().count() <= 24
    });
    t.run(&["resize-window", "-t", "v", "-x", "30", "-y", "8"]);
    t.wait("this needs 40 columns");
    t.run(&["resize-window", "-t", "v", "-x", "100", "-y", "34"]);
    t.wait("revenue against cost");
    t.keys(&["q"]);
    t.is_back("code=0");
}

#[test]
fn the_terminal_comes_back_after_a_signal_and_a_fault() {
    let Some(t) = Tmux::start("ends") else { return };
    // A title of its own: the other tests' programs are left alone.
    t.explore(&format!("{LINE} --title to-be-ended"));
    Command::new("pkill").args(["-TERM", "-f", &format!("{BIN} explore .*to-be-ended")]).status().unwrap();
    t.is_back("code=143");
    if cfg!(debug_assertions) {
        t.explore(LINE);
        t.keys(&["C-p"]);
        t.wait("a test fault");
        t.is_back("code=101");
    }
}

#[test]
fn a_pipe_is_explored_with_keys_from_the_terminal() {
    let Some(t) = Tmux::start("pipe") else { return };
    t.line(&format!("clear; cat days.csv | {BIN} explore hist -y revenue; echo code=$?"));
    t.wait("q leave");
    t.keys(&["Home"]);
    t.wait("values");
    t.keys(&["q"]);
    t.is_back("code=0");
}

#[test]
fn tiles_are_picked_whole_and_their_rows_written_once() {
    let Some(t) = Tmux::start("tiles") else { return };
    std::fs::write(format!("{}/t.csv", t.dir), "q,team,v\nQ1,a,2\nQ2,a,5\nQ1,a,4\nQ1,a,\nQ1,b,7\n").unwrap();
    t.explore("heat t.csv -x q -y team -z v --mean --where 'v<7'");
    t.keys(&["Home"]);
    t.wait("a, Q1: mean v 3 · 2 rows");
    // Part of one tile, then on to the next: every row once.
    t.keys(&["Space", "Right", "Right"]);
    t.wait("picked 2 rows · v mean 3, median 3");
    t.keys(&["End", "Space"]);
    t.wait("picked 3 rows · v mean 3.667, median 4");
    // No condition says these rows: they are not zoomed to, and stay picked.
    t.keys(&["Enter"]);
    t.wait("no condition says exactly these rows");
    t.keys(&["w"]);
    t.wait("write the picked rows to");
    t.keys(&["Enter"]);
    t.wait("wrote 3 rows");
    assert_eq!(std::fs::read_to_string(format!("{}/t-picked.csv", t.dir)).unwrap(), "q,team,v\nQ1,a,2\nQ2,a,5\nQ1,a,4\n");
    t.keys(&["+"]);
    t.wait("this chart does not zoom");
}
