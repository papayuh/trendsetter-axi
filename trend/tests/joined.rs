//! What two pieces of work mean together, that neither could test alone.
mod forms_help;
use forms_help::draw;

const ORDERS: &str = "size,color,sales\nS,red,1\nM,red,2\nS,blue,3\nS,red,4\nL,blue,5\nM,red,6\n";

/// The read-outs of `--format live`, as they are written.
fn live(args: &[&str]) -> String {
    draw(ORDERS, &[args, &["-w", "60", "--format", "live"]].concat()).unwrap()
}

#[test]
fn a_counted_tile_knows_the_rows_of_the_file() {
    let out = live(&["heat", "-x", "size", "-y", "color"]);
    assert!(out.contains(r#"["red, S","2 rows","red, M","red, L: 0 rows","blue, S","1 row","blue, M: 0 rows","blue, L"]"#), "{out}");
    // No column of the file is what the tiles show, so none is summed up.
    assert!(out.contains(r#""ys":[]"#), "{out}");
    // Two of red S, two of red M, one of blue S and one of blue L.
    let units = "[[0,6,4,8,1,[0,1],2],[0,14,4,8,1,[2,1],2],[0,22,4,8,1,[3],0],[0,6,5,8,1,[4,5],1],[0,14,5,8,1,[6],0],[0,22,5,8,1,[7,5],1]]";
    assert!(out.contains(units), "{out}");
}

#[test]
fn counted_tiles_take_an_order_and_keep_their_rows() {
    let out = live(&["heat", "-x", "size", "-y", "color", "--order", "blue"]);
    let (blue, red) = (out.find("\"blue, S\"").unwrap(), out.find("\"red, S\"").unwrap());
    assert!(blue < red && out.contains(r#"["blue, S","1 row""#), "{out}");
}

#[test]
fn means_with_an_interval_are_never_added_up() {
    let mut csv = "month,shop,sales\n".to_string();
    for m in 1..=6 {
        for (shop, base) in [("east", 100), ("west", 40)] {
            for i in 0..4 {
                csv += &format!("2026-{m:02}-01,{shop},{}\n", base + 10 * m + i);
            }
        }
    }
    for by in [&["--by", "shop"][..], &[]] {
        let args = [&["line", "-x", "month", "-y", "sales", "--ci", "--stats", "-w", "90"][..], by].concat();
        let out = draw(&csv, &args).unwrap();
        assert!(!out.contains("total") && !out.contains("sum="), "{out}");
    }
}
