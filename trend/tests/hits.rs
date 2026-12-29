//! Marks that know their rows: what a hand on a heat map, a box, a candle or a
//! tile reads out, by `--format live`.

use std::io::Write;
use std::process::{Command, Stdio};

use trend::data::json::{parse, Json};

/// One thing under the hand.
#[derive(Debug, Clone)]
struct Unit {
    said: String,
    rows: usize,
    /// Left, top, width and height of each of its boxes.
    boxes: Vec<[usize; 4]>,
    sums: Vec<Vec<f64>>,
}

struct Live {
    units: Vec<Unit>,
    /// How the first area is read: 1 painted whole, 4 read only, 8 exact.
    how: usize,
    /// Left, top, width and height of the first area.
    area: [usize; 4],
    text: Vec<Vec<char>>,
    size: usize,
}

fn run(args: &[&str], format: &str, width: &str, input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args(args)
        .args(["--format", format, "-w", width])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn list(json: &Json) -> &[Json] {
    let Json::Array(all) = json else { panic!("{json:?} is no list") };
    all
}

fn number(json: &Json) -> f64 {
    let Json::Num(n) = json else { panic!("{json:?} is no number") };
    *n
}

fn whole(json: &[Json]) -> Vec<usize> {
    json.iter().map(|n| number(n) as usize).collect()
}

fn field<'a>(json: &'a Json, name: &str) -> &'a [Json] {
    let Json::Object(fields) = json else { panic!("no object") };
    fields.iter().find(|f| f.0 == name).map_or(&[], |f| list(&f.1))
}

fn live_at(args: &[&str], width: &str, input: &str) -> Live {
    let out = run(args, "live", width, input);
    let json = parse(&out).unwrap();
    assert!(!out.contains("\"note\""), "{out}");
    let words: Vec<String> = field(&json, "words")
        .iter()
        .map(|w| match w {
            Json::Str(w) => w.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    let mut units: Vec<Unit> = field(&json, "units")
        .iter()
        .map(|unit| {
            let unit = list(unit);
            let said = whole(list(&unit[5])).iter().map(|&i| words[i].as_str()).collect::<Vec<_>>().join(" · ");
            Unit {
                said,
                rows: number(&unit[6]) as usize,
                boxes: vec![whole(&unit[1..5]).try_into().unwrap()],
                sums: unit[7..].iter().map(|s| list(s).iter().map(number).collect()).collect(),
            }
        })
        .collect();
    for more in field(&json, "more") {
        let more = whole(list(more));
        units[more[0]].boxes.push(more[1..].try_into().unwrap());
    }
    let area = whole(list(&field(&json, "areas")[0]));
    // The same drawing, cell by cell; every glyph here is one cell wide.
    let runs = parse(&run(args, "runs", width, input)).unwrap();
    let text = field(&runs, "lines")
        .iter()
        .map(|line| {
            list(line)
                .iter()
                .flat_map(|run| {
                    let Json::Object(fields) = run else { panic!("{run:?}") };
                    let of = |name: &str| fields.iter().find(|f| f.0 == name).map(|f| &f.1);
                    // A full block is written as a blank on its own colour.
                    let painted = of("bg").is_some_and(|bg| !field(&json, "ground").contains(bg));
                    match of("t") {
                        Some(Json::Str(t)) => t.chars().map(|c| if painted && c == ' ' { '█' } else { c }).collect::<Vec<_>>(),
                        other => panic!("{other:?}"),
                    }
                })
                .collect()
        })
        .collect();
    Live {
        units,
        how: area.get(4).copied().unwrap_or(0),
        area: area[..4].try_into().unwrap(),
        text,
        size: out.chars().count(),
    }
}

fn live(args: &[&str], input: &str) -> Live {
    live_at(args, "80", input)
}

impl Live {
    /// The one unit whose words hold all of `parts`.
    fn unit(&self, parts: &[&str]) -> &Unit {
        let found: Vec<&Unit> = self.units.iter().filter(|u| parts.iter().all(|p| u.said.contains(p))).collect();
        assert_eq!(found.len(), 1, "{parts:?}: {:#?}", self.said());
        found[0]
    }

    fn said(&self) -> Vec<&str> {
        self.units.iter().map(|u| u.said.as_str()).collect()
    }

    fn rows(&self) -> usize {
        self.units.iter().map(|u| u.rows).sum()
    }

    fn can_pick(&self) -> bool {
        self.how & 4 == 0
    }

    /// What the drawing has in the cells of a unit.
    fn drawn(&self, unit: &Unit) -> String {
        let cells = unit.boxes.iter().flat_map(|&[x, y, w, h]| (y..y + h).flat_map(move |y| (x..x + w).map(move |x| (x, y))));
        cells.map(|(x, y)| self.text[y][x]).collect()
    }

    /// No cell is in two units, and all are in the area.
    fn is_sound(&self) {
        let mut seen = std::collections::HashSet::new();
        let [left, top, width, height] = self.area;
        for unit in &self.units {
            for &[x, y, w, h] in &unit.boxes {
                for cell in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
                    assert!(seen.insert(cell), "{cell:?} is in two units: {}", unit.said);
                    assert!(cell.0 >= left && cell.0 < left + width && cell.1 >= top && cell.1 < top + height);
                }
            }
        }
    }
}

const TILES: &str = "q,team,v\nQ1,a,2\nQ1,a,4\nQ1,a,\nQ2,a,0\nQ1,b,7\n";

#[test]
fn a_tile_says_its_figure_apart_from_its_rows() {
    let heat = ["heat", "-x", "q", "-y", "team", "-z", "v"];
    for (flag, said) in [("--mean", "a, Q1: mean v 3 · 2 rows"), ("--sum", "a, Q1: total v 6 · 2 rows")] {
        let out = live(&[&heat[..], &[flag]].concat(), TILES);
        out.is_sound();
        let tile = out.unit(&["a, Q1"]);
        assert_eq!((tile.said.as_str(), tile.rows), (said, 2));
        // Every value of the two rows, for a range of tiles.
        assert_eq!(tile.sums, [[0., 2., 4.]]);
        // A zero is a figure of one row; a tile without any is neither.
        assert_eq!(out.unit(&["a, Q2"]).said, "a, Q2: v 0 · 1 row");
        assert_eq!(out.unit(&["b, Q2"]).said, "b, Q2: no value");
        assert_eq!(out.rows(), 4);
        assert_eq!(out.how, 1 + 8, "painted whole, exact, and a range may be picked");
        assert!(out.can_pick());
    }
}

#[test]
fn a_tile_beyond_the_scale_keeps_its_number_out() {
    let out = live(&["heat", "-x", "q", "-y", "team", "-z", "v"], "q,team,v\nQ1,a,1\nQ1,a,2e300\nQ2,a,5\n");
    assert_eq!(out.unit(&["a, Q1"]).said, "a, Q1: v 1 · 1 row");
}

#[test]
fn tiles_follow_the_calendar_the_width_and_the_filter() {
    let rows: String = ["Wed", "Mon", "Tue"].iter().enumerate().map(|(i, d)| format!("{d},a,{}\n{d},b,9\n", i + 1)).collect();
    let input = format!("day,team,v\n{rows}");
    let args = ["heat", "-x", "day", "-y", "team", "-z", "v"];
    for width in ["40", "80", "120"] {
        let out = live_at(&args, width, &input);
        out.is_sound();
        let left = |d: &str| out.unit(&["a, ", d]).boxes[0][0];
        assert!(left("Mon") < left("Tue") && left("Tue") < left("Wed"), "{:?}", out.said());
        // The number printed on a tile is the one it reads as.
        for (day, v) in [("Mon", "2"), ("Tue", "3"), ("Wed", "1")] {
            assert_eq!(out.drawn(out.unit(&["a, ", day])).trim_matches('█'), v);
        }
    }
    let kept = live(&[&args[..], &["--where", "team=b"]].concat(), &input);
    assert_eq!((kept.units.len(), kept.rows()), (3, 3));
    // Rows not shown are not read out either.
    let cut = live(&[&args[..], &["--top", "1"]].concat(), &input);
    assert_eq!(cut.units.len(), 3);
}

#[test]
fn a_time_folded_by_hour_reads_the_rows_of_the_file() {
    // 23:30 and 00:30 UTC are Sunday and Monday there, but Sunday 18:30 and
    // 19:30 in Chicago.
    let mut input = String::from("at,ms\n2026-03-01T23:30:00Z,10\n2026-03-02T00:30:00Z,20\n2026-03-02T00:40:00Z,40\n2026-03-02T00:50:00Z,\n");
    // Three weeks, so that a row is a weekday. Daylight time began in between:
    // this is 18:10 in Chicago, beside those of 00:30 and 00:40.
    input.push_str("2026-03-22T23:10:00Z,30\n");
    for (zone, hour, valued, counted) in [("UTC", "Mon, 00:00", 2, 3), ("America/Chicago", "Sun, 18:00", 3, 4)] {
        let mean = live(&["heat", "-x", "at", "-z", "ms", "--mean", "--tz", zone], &input);
        mean.is_sound();
        assert_eq!(mean.unit(&[hour]).said, format!("{hour}: mean ms 30 · {valued} rows"), "{zone}");
        assert_eq!(mean.unit(&[hour]).sums[0].len(), 1 + valued);
        let count = live(&["heat", "-x", "at", "--tz", zone], &input);
        assert_eq!(count.unit(&[hour]).said, format!("{hour} · {counted} rows"), "{zone}");
        assert_eq!(count.rows(), 5);
        assert!(count.said().iter().any(|s| s.ends_with(": 0 rows")), "{:?}", count.said());
        assert!(mean.said().iter().any(|s| s.ends_with(": no rows")), "{:?}", mean.said());
    }
}

#[test]
fn a_large_heat_map_says_why_it_is_still() {
    let rows: String = (0..60 * 110).map(|i| format!("c{:03},r{:02},{i}\n", i % 110, i / 110)).collect();
    let out = run(&["heat", "-x", "c", "-y", "r", "-z", "v"], "live", "160", &format!("c,r,v\n{rows}"));
    assert!(out.chars().count() <= 95_000);
    assert!(out.contains("\"units\":[]") && out.contains("too much lies under"), "{}", &out[..300]);
    let small = live(&["heat", "-x", "c", "-y", "r", "-z", "v"], &format!("c,r,v\n{}", &rows[..5000]));
    assert!(small.size <= 95_000 && small.rows() > 0);
}

/// `a` holds 1 to 11 and 40, `b` three values.
fn spread() -> String {
    let a: String = (1..=11).chain([40]).rev().map(|v| format!("a,{v}\n")).collect();
    format!("team,v\n{a}b,20\nb,\nb,20\nb,30\n")
}

#[test]
fn a_box_says_its_quartiles_and_each_mark_its_own_rows() {
    let out = live(&["box", "-x", "team", "-y", "v"], &spread());
    out.is_sound();
    // numpy: percentiles 25, 50 and 75 of these are 3.75, 6.5 and 9.25.
    let body = out.unit(&["a · v median"]);
    assert_eq!(body.said, "a · v median 6.5 · middle half 3.75 to 9.25 · whiskers 1 to 11 · 12 rows");
    assert_eq!(out.unit(&["beyond"]).said, "a · v 40 beyond the whiskers · 1 row");
    // A few values are marks alone: no quartile is made up for them.
    assert_eq!(out.unit(&["b · v 20"]).said, "b · v 20 · 2 rows");
    assert_eq!(out.unit(&["b · v 30"]).said, "b · v 30 · 1 row");
    assert_eq!(out.units.len(), 4, "{:?}", out.said());
    // The value beyond is one of the twelve: a range would count it twice.
    assert!(!out.can_pick());
    assert!(!out.drawn(out.unit(&["beyond"])).contains(' '));
}

#[test]
fn the_dots_of_a_swarm_say_all_values_in_their_place() {
    // 300 values on one place, more than there are dots for.
    let rows: String = (0..300).map(|_| "a,5\n".to_string()).chain((0..90).map(|i| format!("{},{}\n", ["a", "b"][i % 2], i % 10))).collect();
    // Braille dots for several values each, and then a whole dot for each one.
    for (tall, rows, fives) in [("24", rows.as_str(), 300), ("40", "a,5\na,4\na,5\nb,5\nb,1\nb,9\na,0\n", 2)] {
        let out = live(&["swarm", "-x", "team", "-y", "v", "--height", tall], &format!("team,v\n{rows}"));
        out.is_sound();
        assert_eq!(out.rows(), rows.lines().count());
        assert_eq!(out.unit(&["a · v 5"]).rows, fives);
        assert_eq!(out.unit(&["a · v 4"]).rows, if fives == 2 { 1 } else { 9 });
        assert_eq!(out.unit(&["b · v 5"]).rows, if fives == 2 { 1 } else { 9 });
        assert!(out.can_pick());
        for unit in &out.units {
            assert!(!out.drawn(unit).contains(' '), "only dots are read: {}", unit.said);
        }
    }
}

#[test]
fn a_ridge_tells_its_hill_from_the_values() {
    let rows: String = (0..40).map(|i| format!("a,{}\n", if i < 20 { i % 5 } else { 60 + i % 5 })).collect();
    let out = live(&["ridge", "-x", "team", "-y", "v"], &format!("team,v\n{rows}b,30\nb,40\n"));
    out.is_sound();
    let hill: Vec<&Unit> = out.units.iter().filter(|u| u.said.starts_with("a · v ")).collect();
    assert!(hill.iter().all(|u| u.said.contains("smoothed hill")), "{:?}", out.said());
    assert_eq!(hill.iter().map(|u| u.rows).sum::<usize>(), 40);
    assert!(hill.iter().any(|u| u.said.ends_with("smoothed hill, 0 rows here")), "{:?}", out.said());
    // Too few for a hill: the values themselves.
    assert_eq!(out.unit(&["b · v 30"]).said, "b · v 30 · 1 row");
}

#[test]
fn a_cumulative_share_counts_a_tie_once_and_whole() {
    let out = live(&["ecdf", "-y", "v"], "v\n1\n2\n2\n2\n9\n10\n10\n10\n");
    out.is_sound();
    // 4 of 8 are at most 2, all three of the tie among them.
    let flat: Vec<_> = out.units.iter().filter(|u| u.said == "4 of 8 at or below 2 (50%), none more before 9").collect();
    assert!(flat.len() > 10, "{:?}", out.said());
    assert!(out.units.iter().any(|u| u.said == "4 of 8 at or below 2 (50%)"), "{:?}", out.said());
    assert!(out.units.iter().any(|u| u.said == "1 of 8 at or below 1 (12.5%), none more before 2"));
    assert!(out.units.iter().any(|u| u.said == "8 of 8 at or below 10 (100%)"));
    assert!(!out.said().iter().any(|s| s.starts_with("2 of 8") || s.starts_with("3 of 8") || s.starts_with("7 of 8")));
    // Shares hold one another: nothing to add up.
    assert!(out.rows() == 0 && !out.can_pick());
}

#[test]
fn lines_in_one_cell_are_both_named() {
    let out = live(&["ecdf", "-y", "v", "--by", "team"], "team,v\na,1\na,5\na,9\nb,1\nb,5\nb,9\nb,9\n");
    let both = out.units.iter().find(|u| u.said == "2 lines here: b 4 of 4 ≤ 9 · a 3 of 3 ≤ 9");
    assert!(both.is_some(), "{:?}", out.said());
    let one = out.units.iter().find(|u| u.said == "a: 1 of 3 at or below 1 (33.33%), none more before 5");
    assert!(one.is_some(), "{:?}", out.said());
}

#[test]
fn a_blank_name_reads_as_its_caption() {
    let input = "team,side,v\na,l,1\na,r,2\n,l,3\n,r,4\na,,5\n";
    for kind in ["box", "swarm"] {
        let out = live(&[kind, "-x", "team", "-y", "v"], input);
        assert_eq!(out.rows(), 5, "{kind}: {:?}", out.said());
        assert_eq!(out.units.iter().filter(|u| u.said.starts_with("a ·")).count(), 3);
        assert!(out.units.iter().all(|u| !u.said.starts_with(" ·")), "{:?}", out.said());
    }
    // A row without a side is in no half of a violin, so it is read under none.
    let out = live(&["violin", "-x", "team", "-y", "v", "--by", "side"], input);
    assert_eq!(out.rows(), 4, "{:?}", out.said());
}

#[test]
fn columns_side_by_side_share_their_rows() {
    let out = live(&["box", "-y", "p,q"], "p,q\n1,2\n3,4\n5,\n");
    assert_eq!(out.unit(&["p 1"]).said, "p 1 · 1 row");
    assert_eq!(out.unit(&["q 4"]).said, "q 4 · 1 row");
    assert!(!out.can_pick(), "a row has a mark in each");
}

const DAYS: &str = "day,open,high,low,close,volume\n\
2026-03-03,11,15,10,14,300\n2026-03-02,10,12,9,11,100\n2026-03-04,14,14,8,9,\n";

#[test]
fn a_candle_says_its_prices_on_body_wick_and_volume() {
    let out = live(&["candle"], DAYS);
    out.is_sound();
    // The rows are sorted by day: the first of the file is the second candle.
    let second = out.unit(&["Mar 3"]);
    assert_eq!(second.said, "Mar 3 · O 11 H 15 L 10 C 14 · vol 300 · 1 row");
    assert_eq!(second.sums, [[0., 14.], [0., 300.]]);
    assert_eq!(out.unit(&["Mar 4"]).said, "Mar 4 · O 14 H 14 L 8 C 9 · no vol · 1 row");
    // Its volume stands apart from its body, under the plot.
    assert!(second.boxes.len() > 1);
    let rows = |u: &Unit| u.boxes.iter().map(|b| b[1] + b[3]).max().unwrap();
    assert!(rows(second) > rows(out.unit(&["Mar 4"])), "no volume, no mark");
    for unit in &out.units {
        assert!(!out.drawn(unit).contains(' '), "{}", unit.said);
    }
    assert!(out.can_pick());
}

/// 120 days, day `i` with open i, high i + 2, low i − 1 and close i + 1.
fn quarter(volume: impl Fn(i64) -> String) -> String {
    let rows: String = (0..120i64)
        .map(|i| {
            let d = trend::time::DateTime::from_ms((20_515 + i) * 86_400_000);
            format!("{}-{:02}-{:02},{},{},{},{},{}\n", d.year, d.month, d.day, i + 10, i + 12, i + 9, i + 11, volume(i))
        })
        .collect();
    format!("day,open,high,low,close,volume\n{rows}")
}

#[test]
fn a_merged_candle_says_its_span_and_all_its_rows() {
    // 2026-03-03 is a Tuesday: the first week has six days, the second seven.
    let out = live_at(&["candle"], "60", &quarter(|i| if i == 8 { String::new() } else { "10".to_string() }));
    out.is_sound();
    let first = out.unit(&["Mar 3 to Mar 8"]);
    assert_eq!(first.said, "Mar 3 to Mar 8 · O 10 H 17 L 9 C 16 · vol 60 · 6 rows");
    let second = out.unit(&["Mar 9 to Mar 15"]);
    assert_eq!(second.said, "Mar 9 to Mar 15 · O 16 H 24 L 15 C 23 · vol missing on some rows · 7 rows");
    assert_eq!(out.rows(), 120);
}

#[test]
fn candles_that_are_cut_off_are_not_read() {
    // Names, not times: nothing is merged, and the first ones have no room.
    let rows: String = (0..90).map(|i| format!("n{i},{},{},{},{}\n", i + 10, i + 12, i + 9, i + 11)).collect();
    let out = live_at(&["candle", "-x", "name"], "60", &format!("name,open,high,low,close\n{rows}"));
    assert!(out.units.len() < 90 && out.rows() == out.units.len());
    assert_eq!(out.unit(&["n89 ·"]).said, "n89 · O 99 H 101 L 98 C 100 · 1 row");
    assert!(!out.said().iter().any(|s| s.starts_with("n0 ·")));
}

const FLOW: &str = "item,amount\nStart,100\nSales,60\nReturns,-15\nSales,20\nSubtotal,165\nTax,-45\n";

#[test]
fn a_step_says_its_change_and_a_total_whose_it_is() {
    let out = live(&["waterfall", "-y", "amount"], FLOW);
    out.is_sound();
    let said = [
        "Start · 100 · the level at the start · 1 row",
        // Two rows of one name are one step, where the first of them stands.
        "Sales · +80 · from 100 to 180 · 2 rows",
        "Returns · −15 · from 180 to 165 · 1 row",
        "Subtotal · 165 · a total in the file, the sum of the steps above · 1 row",
        "Tax · −45 · from 165 to 120 · 1 row",
        "Total · 120 · worked out from the steps, not a row",
    ];
    assert_eq!(out.said(), said);
    // Six rows, each once, and none for the total that no row gives.
    assert_eq!(out.rows(), 6);
    for unit in &out.units {
        assert!(!out.drawn(unit).contains(' '), "{}", unit.said);
    }
}

#[test]
fn a_total_that_does_not_add_up_is_read_as_the_change_it_is_drawn_as() {
    let out = live(&["waterfall"], "item,amount\na,10\nb,5\nNet,3\n");
    assert_eq!(out.unit(&["Net"]).said, "Net · +3 · from 15 to 18 · 1 row");
    assert_eq!(out.unit(&["Total"]).said, "Total · 18 · worked out from the steps, not a row");
    // Changes alone add up: a range says what they come to.
    assert_eq!(out.unit(&["a ·"]).sums, [[0., 10.]]);
}

#[test]
fn small_steps_put_together_hold_their_rows() {
    let out = live(&["waterfall", "-y", "amount", "--top", "2"], "item,amount\na,50\nb,1\nc,-40\nb,1\nd,3\n");
    assert_eq!(out.unit(&["2 smaller ones"]).said, "2 smaller ones · +5 · from 10 to 15 · 3 rows");
    assert_eq!(out.rows(), 5);
}

#[test]
fn a_tile_says_its_path_its_share_and_its_rows() {
    let out = live(&["treemap", "-x", "item", "-y", "v", "--by", "shop"], "shop,item,v\nn,tea,30\ns,tea,20\nn,nut,10\ns,tea,20\ns,oil,0\ns,jam,\n");
    out.is_sound();
    // One name under two shops is two tiles.
    assert_eq!(out.unit(&["n · tea"]).said, "n · tea · v 30 · 37.5% of all · 1 row");
    assert_eq!(out.unit(&["s · tea"]).said, "s · tea · v 40 · 50% of all · 2 rows");
    // The line over a shop is all that is drawn of it.
    assert_eq!(out.unit(&["n · v"]).said, "n · v 40 · 50% of all · 2 rows");
    assert!(!out.said().iter().any(|s| s.contains("oil") || s.contains("jam")), "{:?}", out.said());
    assert!(!out.can_pick(), "a row lies in a tile and in its shop");
}

#[test]
fn tiles_put_together_hold_only_what_they_stand_for() {
    let mut input = String::from("item,v\nbig,900\nmid,90\n");
    for i in 0..6 {
        input.push_str(&format!("s{i},{}\ns{i},1\n", if i < 5 { 1 } else { 0 }));
    }
    let out = live(&["treemap", "-x", "item", "-y", "v"], &input);
    out.is_sound();
    let pooled = out.unit(&["6 others"]);
    assert_eq!(pooled.said, "6 others (s0, s1, s2 and 3 more) · v 11 · 1.099% of all · 12 rows");
    assert_eq!((out.units.len(), out.rows()), (3, 14));
    assert!(out.can_pick());
    // Nothing named: rows are counted, and said once.
    let out = live(&["treemap", "-x", "item"], "item\na\na\na\nb\n");
    assert_eq!(out.unit(&["a ·"]).said, "a · 75% of all · 3 rows");
}

#[test]
fn a_rank_says_its_tie_and_a_line_between_says_nothing() {
    let input = "week,team,points\n1,a,5\n1,b,5\n1,c,2\n2,a,3\n2,a,4\n2,b,1\n2,c,9\n";
    let out = live(&["bump", "-x", "week", "--by", "team", "-y", "points"], input);
    out.is_sound();
    assert_eq!(out.unit(&["a · week 1"]).said, "a · week 1 · rank 1, tied with 1 more · points 5 · 1 row");
    assert_eq!(out.unit(&["b · week 1"]).said, "b · week 1 · rank 1, tied with 1 more · points 5 · 1 row");
    assert_eq!(out.unit(&["c · week 1"]).said, "c · week 1 · rank 3 · points 2 · 1 row");
    assert_eq!(out.unit(&["a · week 2"]).said, "a · week 2 · rank 2 · total points 7 · 2 rows");
    assert_eq!((out.units.len(), out.rows()), (6, 7));
    for unit in &out.units {
        assert_eq!(out.drawn(unit), "●", "{}", unit.said);
    }
    assert!(out.can_pick());
}
