//! Fine strokes read back: what height each column's piece shows, against the
//! value the column takes, and whether the pieces meet.

mod readback;

use readback::{draw, is_fine, Rng};
use trend::chart::{Options, Style};
use trend::frame::{Frame, Surface};

/// Heights of a cell's pieces in rows below its top: `(left, middle, right)`.
fn piece(ch: char) -> Option<(f64, f64, f64)> {
    let px = |l: f64, m: f64, r: f64| Some((l / 28.0, m / 28.0, r / 28.0));
    match ch {
        '⎺' => px(6.0, 6.0, 6.0),
        '⎻' => px(10.0, 10.0, 10.0),
        '─' => px(16.0, 16.0, 16.0),
        '⎼' => px(19.0, 19.0, 19.0),
        '⎽' => px(23.0, 23.0, 23.0),
        '▁' => px(26.0, 26.0, 26.0),
        '╱' => px(27.0, 16.0, 5.0),
        '╲' => px(5.0, 16.0, 27.0),
        _ => None,
    }
}

/// `(left, shown, right)` of a column of a lone series, in rows from the top of
/// the plot.
fn column(frame: &Frame, c: usize) -> Option<(f64, f64, f64)> {
    let plot = &frame.meta.plots[0];
    let cells: Vec<(f64, char)> = (0..=plot.h)
        .filter_map(|row| {
            let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
            cell.series.map(|_| (row as f64, cell.ch))
        })
        .collect();
    if let [(row, ch)] = cells[..] {
        let (l, m, r) = piece(ch).unwrap_or_else(|| panic!("{ch:?} is not a piece"));
        return Some((row + l, row + m, row + r));
    }
    let arm = |set: &str| cells.iter().find(|c| set.contains(c.1)).map(|c| c.0 + 16.0 / 28.0);
    let (enter, leave) = (arm("╮╯")?, arm("╭╰")?);
    Some((enter, leave, leave))
}

#[test]
fn a_fine_stroke_is_near_its_values_and_in_one_piece() {
    let (mut off, mut coarse, mut loose, mut n) = (0.0, 0.0, 0usize, 0usize);
    let (mut stepped, mut joins) = (0, 0usize);
    for seed in 0..480 {
        let mut rng = Rng::new(seed);
        let options = Options {
            width: rng.between(40, 200),
            height: rng.chance(0.5).then(|| rng.between(12, 50)),
            surface: if seed % 2 == 0 { Surface::Plain } else { Surface::Colour },
            style: Style::Stroke,
            ..Options::default()
        };
        // From nearly level to a jump of a quarter of the plot a point.
        let step = [0.3, 1.0, 4.0, 25.0][seed as usize % 4];
        let points = rng.between(3, 40);
        let (mut v, mut csv) = (50.0, String::from("x,v\n"));
        let mut values = Vec::new();
        for x in 0..points {
            v = f64::clamp(v + (rng.unit() - 0.5) * 2.0 * step, 0.0, 100.0);
            values.push(v);
            csv.push_str(&format!("{x},{v}\n"));
        }
        let frame = draw(&csv, &options);
        let fine = is_fine(&frame);
        stepped += usize::from(!fine);
        let plot = &frame.meta.plots[0];
        let place = |v: f64| plot.y_scale.pos(v) / 8.0 - 1.0 + 16.0 / 28.0;
        // Columns with one point show that point.
        let mut held = vec![Vec::new(); plot.w];
        for (x, v) in values.iter().enumerate() {
            held[((plot.x_scale.pos(x as f64) / 2.0) as usize).min(plot.w - 1)].push(*v);
        }
        let mut before: Option<f64> = None;
        let mut middle: Option<f64> = None;
        let mut tilt = 0.0;
        for (c, held) in held.iter().enumerate() {
            let Some((left, shown, right)) = column(&frame, c) else {
                panic!("nothing in column {c}\n{}", frame.to_plain());
            };
            // No point past the values: not at the ends, not at a peak.
            let slant = (right - left).signum() * f64::from((right - left).abs() > 0.5 && shown != right);
            assert!(slant == 0.0 || (c > 0 && c + 1 < plot.w), "{}", frame.to_plain());
            assert!(slant * tilt >= 0.0, "a point at column {c}\n{}", frame.to_plain());
            tilt = slant;
            if let [v] = held[..] {
                let far = (shown - place(v)).abs();
                // A line on the rows is within half a row. A fine one is within
                // a seventh, or runs through the value on its way up or down.
                let (high, low) = (left.min(right), left.max(right));
                let past = (high - place(v)).max(place(v) - low).max(0.0);
                let miss = if fine && slant != 0.0 { past } else { far };
                let most = if fine { 4.0 / 28.0 } else { 0.5 };
                assert!(miss <= most + 1e-6, "{miss} rows off in column {c}\n{}", frame.to_plain());
                let row = place(v) - 16.0 / 28.0;
                if fine {
                    off += far;
                    coarse += (row - row.round()).abs();
                    n += 1;
                }
            }
            if let Some(before) = before {
                // Pieces no farther than a seventh of a row from a line that
                // climbs over a row a column cannot meet.
                let gap = (left - before).abs();
                let steep = middle.is_some_and(|m: f64| (shown - m).abs() > 1.0);
                joins += usize::from(!steep);
                loose += usize::from(!steep && gap > 0.6);
            }
            before = Some(right);
            middle = Some(shown);
        }
    }
    let (off, coarse) = (off / n as f64, coarse / n as f64);
    println!("mean error {off:.3} rows, to the nearest row {coarse:.3}; {loose} of {joins} joins loose, {n} values, {stepped} on the rows");
    // A line that swings is drawn on the rows, a calm one inside them.
    assert!((50..400).contains(&stepped), "{stepped} of 480 on whole rows");
    assert!(n > 2000, "only {n} values");
    assert!(off < 0.75 * coarse, "{off} rows against {coarse}");
    assert!(loose * 50 < joins, "{loose} of {joins} joins loose");
}

#[test]
fn a_line_behind_is_never_drawn_on_the_wrong_side() {
    let (mut both, mut close) = (0, 0);
    for seed in 0..200 {
        let mut rng = Rng::new(seed + 1000);
        let options = Options {
            width: rng.between(50, 160),
            surface: Surface::Colour,
            style: Style::Stroke,
            raw: true,
            ..Options::default()
        };
        let mut csv = String::from("x,a,b\n0,0,100\n");
        let (mut a, mut b) = (50.0, 52.0);
        let points = rng.between(5, 40);
        for x in 1..points {
            a = f64::clamp(a + (rng.unit() - 0.5) * 6.0, 1.0, 99.0);
            b = f64::clamp(a + (rng.unit() - 0.5) * 12.0, 1.0, 99.0);
            csv.push_str(&format!("{x},{a},{b}\n"));
        }
        let _ = b;
        let frame = draw(&csv, &options);
        let plot = &frame.meta.plots[0];
        // The rows of a column that hold one lone piece of each series.
        for (x, line) in csv.lines().skip(2).enumerate() {
            let v: Vec<f64> = line.split(',').map(|v| v.parse().unwrap()).collect();
            let c = ((plot.x_scale.pos((x + 1) as f64) / 2.0) as usize).min(plot.w - 1);
            let shown = |series: usize| {
                let cells: Vec<f64> = (0..=plot.h)
                    .filter_map(|row| {
                        let cell = frame.canvas.get(plot.x + c, plot.y - 1 + row);
                        (cell.series == Some(series)).then_some((row, cell.ch))
                    })
                    .map(|(row, ch)| piece(ch).map_or(f64::NAN, |p| row as f64 + p.1))
                    .collect();
                (cells.len() == 1 && cells[0].is_finite()).then(|| cells[0])
            };
            if let (Some(a), Some(b)) = (shown(0), shown(1)) {
                both += 1;
                close += usize::from((a - b).abs() < 1.0);
                // Lower on the screen is a smaller value.
                assert!((a - b) * (v[1] - v[2]) <= 0.0, "column {c}\n{}", frame.to_plain());
            }
        }
    }
    assert!(both > 300 && close > 100, "{both} seen together, {close} close");
}

#[test]
fn a_gap_shows_and_the_line_in_front_does_not_move() {
    let (mut halves, mut alone) = (0, 0);
    for seed in 0..150 {
        let mut rng = Rng::new(seed + 5000);
        let options = Options {
            width: rng.between(40, 160),
            surface: Surface::Colour,
            raw: true,
            style: Style::Stroke,
            ..Options::default()
        };
        // Both ends of the scale are in both charts.
        let head = "x,a,b\n0,0,9\n1,100,8\n";
        let (mut one, mut two) = (head.to_string(), head.to_string());
        let points = rng.between(6, 30);
        for x in 2..points {
            let a = if rng.chance(0.15) { String::new() } else { (rng.unit() * 100.0).to_string() };
            for csv in [&mut one, &mut two] {
                csv.push_str(&format!("{x},{a},{}\n", rng.unit() * 100.0));
            }
        }
        for csv in [&mut one, &mut two] {
            csv.push_str(&format!("{points},50,50\n"));
        }
        let first = draw(&one, &options);
        let plot = &first.meta.plots[0];
        for row in 0..=plot.h {
            for c in 0..plot.w {
                let cell = first.canvas.get(plot.x + c, plot.y - 1 + row);
                halves += usize::from(cell.series == Some(0) && "╴╶●".contains(cell.ch));
            }
        }
        // The columns between the points around a gap are empty.
        let rows: Vec<Vec<&str>> = one.lines().skip(1).map(|l| l.split(',').collect()).collect();
        let at = |x: usize| ((plot.x_scale.pos(x as f64) / 2.0) as usize).min(plot.w - 1);
        for w in rows.windows(3).filter(|w| w[1][1].is_empty()) {
            let x: usize = w[1][0].parse().unwrap();
            for c in at(x - 1) + 1..at(x + 1) {
                let empty = (0..=plot.h)
                    .all(|row| first.canvas.get(plot.x + c, plot.y - 1 + row).series != Some(0));
                assert!(empty, "column {c}\n{}", first.to_plain());
            }
        }
        let mut both = draw(&two, &options);
        // A noisy series has no value in its end label, so the second chart may
        // leave the plot more or less room. Give it the width that makes the
        // two plots as wide.
        let mut again = options.clone();
        for _ in 0..3 {
            let other = &both.meta.plots[0];
            if (other.w, other.h) == (plot.w, plot.h) {
                break;
            }
            let lines = again.height.unwrap_or_else(|| both.to_plain().lines().count());
            again.width = again.width + plot.w - other.w;
            again.height = Some(lines + plot.h - other.h);
            both = draw(&two, &again);
        }
        let other = &both.meta.plots[0];
        // The line behind may swing, which changes how both are drawn.
        if is_fine(&first) != is_fine(&both) {
            continue;
        }
        // Whatever is behind it, the first series has the same cells, but for
        // those where it takes turns with a level line in the same cell.
        assert_eq!((other.w, other.h), (plot.w, plot.h));
        alone += 1;
        for row in 0..=plot.h {
            for c in 0..plot.w {
                let here = first.canvas.get(plot.x + c, plot.y - 1 + row);
                let there = both.canvas.get(other.x + c, other.y - 1 + row);
                let turns = c % 2 == 1 && "⎺⎻─⎼⎽▁".contains(here.ch) && "⎺⎻─⎼⎽▁".contains(there.ch);
                let same = (here.series == Some(0)) == (there.series == Some(0));
                assert!(same || turns, "{}", both.to_plain());
            }
        }
    }
    assert!(halves > 50, "only {halves} ends at gaps");
    assert!(alone > 75, "only {alone} charts compared");
}

#[test]
fn a_line_that_ends_behind_another_does_not_show_on_its_wrong_side() {
    // Both end in one row, the one behind higher and coming from below.
    let mut met = 0;
    for width in 40..120 {
        let csv = "x,a,b\n0,50,250\n1,188,120\n2,188,120\n3,189,120\n4,189,196\n";
        let options = Options { width, surface: Surface::Colour, ..Options::default() };
        let frame = draw(csv, &options);
        let plot = &frame.meta.plots[0];
        let c = plot.x + plot.w - 1;
        let rows = |series: usize| -> Vec<usize> {
            (0..=plot.h).filter(|&r| frame.canvas.get(c, plot.y - 1 + r).series == Some(series)).collect()
        };
        let (a, b) = (rows(0), rows(1));
        // Where they take turns only one of them is in the last column.
        if a.first().zip(b.first()).is_some_and(|(a, b)| b > a) {
            panic!("width {width}\n{}", frame.to_plain());
        }
        met += usize::from(!a.is_empty() || !b.is_empty());
    }
    assert_eq!(met, 80);
}
