//! Maps: countries by any of their names, and points where they lie.

mod forms_help;
use forms_help::*;

/// The rows of the map, each as its characters.
fn land(out: &str) -> Vec<Vec<char>> {
    out.lines().skip(4).take_while(|l| !l.contains("no value") && !l.contains("a point")).map(|l| l.chars().collect()).collect()
}

#[test]
fn names_and_codes_find_their_country() {
    let csv = "land,v\nFrance,1\nDE,2\nusa,4\nGBR,8\nCôte d'Ivoire,16\nThe Netherlands,32\nCzech Republic,64\nAtlantis,5\nSouth Korea,3\n";
    let out = draw(csv, &["map", "--stats"]).unwrap();
    for line in ["France (FRA): 1", "Germany (DEU): 2", "(USA): 4", "(GBR): 8", "(CIV): 16", "Netherlands (NLD): 32", "(CZE): 64", "South Korea (KOR): 3"] {
        assert!(out.contains(line), "{line}\n{out}");
    }
    assert!(out.contains("not on this coarse map: Atlantis"), "{out}");
    assert!(draw("a,b\nfoo,1\nbar,2\n", &["map"]).unwrap_err().contains("longitude and latitude"));
}

#[test]
fn a_country_lies_where_it_should() {
    // Australia alone on a map of the world: to the right and below.
    let out = draw("land,v\nAustralia,3\nCanada,0.1\nRussia,0.1\n", &["map", "-w", "100"]).unwrap();
    let rows = land(&out);
    let spots: Vec<(f64, f64)> = rows
        .iter()
        .enumerate()
        .flat_map(|(y, r)| r.iter().enumerate().filter(|c| *c.1 == '█').map(move |c| (c.0 as f64, y as f64)))
        .collect();
    let n = spots.len() as f64;
    let (x, y) = (spots.iter().map(|s| s.0).sum::<f64>() / n, spots.iter().map(|s| s.1).sum::<f64>() / n);
    // Its middle is 134 east, 25 south, on a map from 180 west and 84 north to 56 south.
    assert!((x / 100.0 * 360.0 - 180.0 - 134.0).abs() < 6.0, "{x}\n{out}");
    let rows = 140.0 / (3.6 * 2.0 * 35f64.to_radians().cos());
    assert!((84.0 - (y + 0.5) / rows.ceil() * 140.0 + 25.0).abs() < 6.0, "{y}\n{out}");
}

#[test]
fn points_are_counted_by_country() {
    let out = draw("lat,lon\n48.8,2.3\n45.7,4.8\n52.5,13.4\n-33,151\n95,10\n", &["map", "--stats"]).unwrap();
    for line in ["in France (FRA): 2 points", "in Germany (DEU): 1 point", "in Australia (AUS): 1 point", "1 row off the globe left out"] {
        assert!(out.contains(line), "{line}\n{out}");
    }
}
