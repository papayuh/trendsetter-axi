//! Longitudes counted east from 0 to 360, and views over the 180th degree.
mod forms_help;
use forms_help::draw;

#[test]
fn a_place_is_one_cell_however_it_is_written() {
    let out = draw("lon,lat\n181,-20\n-179,-20\n", &["map"]).unwrap();
    assert!(out.contains("2 points\n") && !out.contains("left out"), "{out}");
    // Both in one cell: one dot on the map and one in the key.
    assert_eq!(out.matches('●').count(), 2, "{out}");
}

#[test]
fn points_on_both_sides_are_framed_together() {
    let csv = "lon,lat\n170,66\n174,64\n179,67\n182,66\n186,66\n189,65\n";
    let out = draw(csv, &["map", "-w", "80"]).unwrap();
    let rows: Vec<Vec<char>> = out.lines().skip(3).take_while(|l| !l.contains("a point")).map(|l| l.chars().collect()).collect();
    let land = |from: usize, to: usize| rows.iter().flat_map(|r| r.iter().enumerate()).filter(|(i, c)| **c == '·' && (from..to).contains(i)).count();
    // Close enough to tell all six apart, with Siberia drawn on both sides.
    assert_eq!(rows.iter().flatten().filter(|c| **c == '●').count(), 6, "{out}");
    assert!(land(0, 30) > 20 && land(50, 80) > 5, "{out}");
}

#[test]
fn beyond_the_globe_is_still_refused() {
    let out = draw("lon,lat\n400,10\n-200,10\n10,50\n12,50\n", &["map"]).unwrap();
    assert!(out.contains("2 points\n") && out.contains("2 rows off the globe left out"), "{out}");
}

#[test]
fn most_is_said_of_more_than_half() {
    // Two in France, one in Germany, five in the Atlantic.
    let csv = "lon,lat\n2.3,48.8\n4.8,45.7\n13.4,52.5\n-30,40\n-31,41\n-32,42\n-33,43\n-34,44\n";
    let out = draw(csv, &["map", "-w", "100"]).unwrap();
    assert!(out.contains("France holds the most of any country, 2 of 8; most lie at sea"), "{out}");
    let out = draw("lon,lat\n2.3,48.8\n4.8,45.7\n13.4,52.5\n", &["map", "-w", "100"]).unwrap();
    assert!(out.contains("most lie in France, 2 of 3 (67%), then Germany with 1"), "{out}");
    let out = draw("lon,lat\n2.3,48.8\n13.4,52.5\n", &["map", "-w", "100"]).unwrap();
    assert!(out.contains("France and Germany hold the most of any country, 1 of 2 each"), "{out}");
}
