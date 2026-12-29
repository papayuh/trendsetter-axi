//! `trend map`: values by country, or points by longitude and latitude, on a
//! coarse outline of the world. The outlines are those of Natural Earth (1 to
//! 110 million, public domain) and kept in `earth.bin`; nothing is fetched.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, many, number, numeric, rows_left, Ask, Ramp, Sheet, Units};
use super::{unasked, Combine, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped, tidy};
use crate::theme::Tone;
use crate::width::str_width;

/// Every country: two letters, three letters, its names, its rings of
/// longitude and latitude in hundredths of a degree.
const EARTH: &[u8] = include_bytes!("earth.bin");
/// The whole world, without the ice in the south.
const WORLD: View = View { west: -180.0, east: 180.0, south: -56.0, north: 84.0 };
/// How far a longitude moves to be the same place on a view past 180 degrees.
const TURNS: [f64; 3] = [0.0, 360.0, -360.0];
/// Looks across and down each cell to say whose it is.
const LOOKS: usize = 3;

struct Country {
    codes: [&'static str; 2],
    /// The first one is the one shown.
    names: Vec<&'static str>,
    rings: Vec<Vec<(f64, f64)>>,
}

#[derive(Debug, Clone, Copy)]
struct View {
    west: f64,
    east: f64,
    south: f64,
    north: f64,
}

impl View {
    fn holds(&self, p: (f64, f64)) -> bool {
        p.0 >= self.west && p.0 <= self.east && p.1 >= self.south && p.1 <= self.north
    }
}

fn countries() -> Vec<Country> {
    let mut at = 0;
    let mut take = |n: usize| {
        let part = &EARTH[at..at + n];
        at += n;
        part
    };
    let text = |b: &'static [u8]| std::str::from_utf8(b).unwrap_or("");
    let two = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
    let mut left = u16::from_le_bytes([EARTH[0], EARTH[1]]);
    take(2);
    let mut out = Vec::new();
    while left > 0 {
        left -= 1;
        let codes = [text(take(2)), text(take(3))];
        let long = two(take(2)) as usize;
        let names = text(take(long)).split('|').collect();
        let rings = take(1)[0];
        let rings = (0..rings)
            .map(|_| {
                let n = two(take(2)) as usize;
                (0..n).map(|_| (two(take(2)) as f64 / 100.0, two(take(2)) as f64 / 100.0)).collect()
            })
            .collect();
        out.push(Country { codes, names, rings });
    }
    out
}

/// A name as it is compared: small letters without marks, spaces or `the`.
fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        match c {
            'à'..='å' => out.push('a'),
            'ç' => out.push('c'),
            'è'..='ë' => out.push('e'),
            'ì'..='ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò'..='ö' => out.push('o'),
            'ù'..='ü' => out.push('u'),
            '&' => out.push_str("and"),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out.strip_prefix("the").map_or(out.clone(), str::to_string)
}

/// Twice the area of a ring in square degrees, and the box around it.
fn extent(ring: &[(f64, f64)]) -> (f64, View) {
    let mut area = 0.0;
    let mut v = View { west: f64::INFINITY, east: f64::NEG_INFINITY, south: f64::INFINITY, north: f64::NEG_INFINITY };
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        area += p.0 * q.1 - q.0 * p.1;
        v = View { west: v.west.min(p.0), east: v.east.max(p.0), south: v.south.min(p.1), north: v.north.max(p.1) };
    }
    (area.abs(), v)
}

/// The columns that hold longitude and latitude by their names.
fn coordinates(table: &Table) -> (Option<usize>, Option<usize>) {
    let named = |words: &[&str]| {
        (0..table.columns.len()).find(|&i| {
            let name = table.columns[i].name.to_lowercase();
            table.columns[i].kind == Kind::Number && name.split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w))
        })
    };
    (named(&["lon", "lng", "long", "longitude"]), named(&["lat", "latitude"]))
}

/// Where points lie on both sides of 180 degrees and closer together across it
/// than around the other way: the longitude their stretch begins at. Those
/// west of it are seen 360 degrees further east.
fn over_the_line(points: &[(f64, f64, f64)]) -> Option<f64> {
    let mut lons: Vec<f64> = points.iter().map(|p| p.0).collect();
    lons.sort_by(f64::total_cmp);
    let (first, last) = (*lons.first()?, *lons.last()?);
    // The widest stretch with no point in it, but for the one over the line.
    let gap = lons.windows(2).map(|w| (w[1] - w[0], w[1])).max_by(|a, b| a.0.total_cmp(&b.0))?;
    (gap.0 > first + 360.0 - last).then_some(gap.1)
}

/// The view around `boxes`: the world where they take most of it.
fn around(boxes: &[View]) -> View {
    let mut v = boxes.iter().fold(View { west: 540.0, east: -540.0, south: 90.0, north: -90.0 }, |v, b| View {
        west: v.west.min(b.west),
        east: v.east.max(b.east),
        south: v.south.min(b.south),
        north: v.north.max(b.north),
    });
    if v.east - v.west > 150.0 || v.north - v.south > 100.0 {
        return View { south: v.south.min(WORLD.south), north: v.north.max(WORLD.north), ..WORLD };
    }
    let pad = ((v.east - v.west).max(v.north - v.south) * 0.08).max(2.0);
    v = View { west: v.west - pad, east: v.east + pad, south: v.south - pad, north: v.north + pad };
    v
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a map").hint("one map per group: --where COL=VALUE"));
    }
    if ask.ys.len() > 1 {
        return Err(Error::new("map takes one -y").hint("trend map FILE -x COUNTRY -y VALUE, or -x LON -y LAT"));
    }
    let earth = countries();
    let (lon, lat) = match (ask.x, ask.ys.first()) {
        (Some(x), Some(&y)) if table.columns[x].kind == Kind::Number => (Some(x), Some(y)),
        (Some(_), _) => (None, None),
        _ => coordinates(table),
    };
    if let (Some(lon), Some(lat)) = (lon, lat) {
        numeric(table, lat, "-y")?;
        return points(table, (lon, lat), ask, opts, &earth);
    }
    shares(table, ask, opts, &earth)
}

/// Whose each cell is, `None` for the sea; and the size of the plot.
struct Land {
    w: usize,
    h: usize,
    view: View,
    own: Vec<Option<usize>>,
}

impl Land {
    /// `view` in at most `w` by `most` cells, widened to the shape of these.
    fn new(earth: &[Country], view: View, w: usize, most: usize) -> Land {
        // Degrees shrink towards the poles: true to shape in the middle.
        let middle = if view.east - view.west > 300.0 { 35.0 } else { (view.north + view.south) / 2.0 };
        let squeeze = middle.to_radians().cos().max(0.2);
        let mut view = view;
        let mut across = (view.east - view.west) / w as f64;
        let rows = (view.north - view.south) / (across * 2.0 * squeeze);
        let mut width = w;
        let mut h = rows.ceil().max(1.0) as usize;
        if h > most {
            // Too tall: more is seen on either side, but not past the world.
            across = (view.north - view.south) / (most as f64 * 2.0 * squeeze);
            h = most;
            let span = (across * w as f64).min((view.east - view.west) * 1.4).min(360.0);
            let center = (view.west + view.east) / 2.0;
            // A view over the 180th degree has land on both sides of it.
            let center = match view.west < -180.0 || view.east > 180.0 {
                true => center,
                false => center.clamp(-180.0 + span / 2.0, 180.0 - span / 2.0),
            };
            view = View { west: center - span / 2.0, east: center + span / 2.0, ..view };
            width = ((span / across).floor() as usize).clamp(1, w);
        }
        let down = (view.north - view.south) / h as f64;
        let mut votes: Vec<Vec<(usize, usize)>> = vec![Vec::new(); width * h];
        for (c, country) in earth.iter().enumerate() {
            for row in 0..h * LOOKS {
                let y = view.north - (row as f64 + 0.5) * down / LOOKS as f64;
                let mut cuts: Vec<f64> = Vec::new();
                for ring in &country.rings {
                    for (i, p) in ring.iter().enumerate() {
                        let q = ring[(i + 1) % ring.len()];
                        if (p.1 > y) != (q.1 > y) {
                            cuts.push(p.0 + (y - p.1) / (q.1 - p.1) * (q.0 - p.0));
                        }
                    }
                }
                cuts.sort_by(f64::total_cmp);
                let look = |x: f64| (x - view.west) / (view.east - view.west) * (width * LOOKS) as f64 - 0.5;
                let turns = TURNS.iter().filter(|t| view.west < 180.0 + **t && view.east > -180.0 + **t);
                for (turn, pair) in turns.flat_map(|t| cuts.as_chunks::<2>().0.iter().map(move |pair| (t, pair))) {
                    let from = look(pair[0] + turn).ceil().max(0.0) as usize;
                    let to = look(pair[1] + turn).ceil().clamp(0.0, (width * LOOKS) as f64) as usize;
                    for x in from..to {
                        let cell = &mut votes[row / LOOKS * width + x / LOOKS];
                        match cell.last_mut().filter(|v| v.0 == c) {
                            Some(v) => v.1 += 1,
                            None => cell.push((c, 1)),
                        }
                    }
                }
            }
        }
        // Land where it takes near half of the cell, its largest owner's.
        let own = votes
            .iter()
            .map(|v| {
                let land: usize = v.iter().map(|v| v.1).sum();
                v.iter().max_by_key(|v| v.1).filter(|_| land * 5 >= LOOKS * LOOKS * 2).map(|v| v.0)
            })
            .collect();
        Land { w: width, h, view, own }
    }

    fn cell(&self, p: (f64, f64)) -> Option<usize> {
        let p = TURNS.iter().map(|turn| (p.0 + turn, p.1)).find(|p| self.view.holds(*p))?;
        let v = self.view;
        let x = (p.0 - v.west) / (v.east - v.west) * self.w as f64;
        let y = (v.north - p.1) / (v.north - v.south) * self.h as f64;
        Some((y as usize).min(self.h - 1) * self.w + (x as usize).min(self.w - 1))
    }
}

/// The land that holds no value.
const BARE: Tone = Tone::Rule;

fn shares(table: &Table, ask: &Ask, opts: &Options, earth: &[Country]) -> Result<Frame> {
    let mut find: HashMap<String, usize> = HashMap::new();
    for (i, c) in earth.iter().enumerate() {
        for name in c.names.iter().chain(&c.codes[1..]) {
            find.entry(plain(name)).or_insert(i);
        }
    }
    let short: HashMap<&str, usize> = earth.iter().enumerate().map(|(i, c)| (c.codes[0], i)).collect();
    let country = |text: &str| {
        let text = text.trim();
        short.get(text).or_else(|| find.get(&plain(text))).or_else(|| short.get(text.to_uppercase().as_str())).copied()
    };
    // Without -x the column in which most names are countries.
    let known = |c: usize| (0..table.row_count).filter_map(|r| table.columns[c].label(r)).filter(|l| country(l).is_some()).count();
    let names = match ask.x {
        Some(x) => Some(x),
        None => (0..table.columns.len())
            .filter(|&c| table.columns[c].kind == Kind::Text)
            .map(|c| (known(c), c))
            .filter(|k| k.0 > 0)
            .max_by_key(|k| (k.0, std::cmp::Reverse(k.1)))
            .map(|k| k.1),
    };
    let names = names.ok_or_else(|| {
        Error::new("map needs a column of countries, or longitude and latitude")
            .hint("trend map FILE -x COUNTRY -y VALUE (names or codes: France, FR, FRA), or -x LON -y LAT")
            .hint(columns_here(table))
    })?;
    let mut counted = None;
    let value = match (ask.ys.first(), ask.z) {
        (Some(&y), _) | (None, Some(y)) => Some(numeric(table, y, "-y")?),
        _ => {
            let mut open = super::forms::of_kind(table, Kind::Number, &[names]);
            open.retain(|&c| !crate::data::year_name(&table.columns[c].name));
            let values: Vec<usize> = open.iter().copied().filter(|&c| crate::data::numbering(&table.columns[c]).is_none()).collect();
            // A column that may be a numbering, where there is no other.
            let open = if values.is_empty() { open.into_iter().take(1).collect() } else { values };
            let place = |row: usize| country(&table.columns[names].label(row)?);
            let shared = unasked::meet((0..table.row_count).filter_map(place));
            let value = unasked::value(table, &open, shared, None, "-y", opts)?;
            counted = unasked::note(table, &open, "-y").filter(|_| value.is_none());
            value
        }
    };
    let mut sums: Vec<(f64, usize)> = vec![(0.0, 0); earth.len()];
    let mut lost: Vec<String> = Vec::new();
    let mut blank = 0;
    for row in 0..table.row_count {
        let v = value.map_or(Some(1.0), |c| number(table, c, row));
        let (Some(name), Some(v)) = (table.columns[names].label(row), v) else {
            blank += 1;
            continue;
        };
        match country(&name) {
            Some(i) => sums[i] = (sums[i].0 + v, sums[i].1 + 1),
            None if !lost.contains(&name) => lost.push(name),
            None => {}
        }
    }
    let mean = value.is_some_and(|c| super::bar::averaged_by_name(&table.columns[c], opts));
    let twice = sums.iter().any(|s| s.1 > 1);
    let held: Vec<Option<f64>> = sums
        .iter()
        .map(|&(sum, n)| (n > 0).then(|| if mean { derived(sum / n as f64) } else { tidy(sum) }))
        .collect();
    let mut order: Vec<(usize, f64)> = held.iter().enumerate().filter_map(|(i, v)| Some((i, (*v)?))).collect();
    if order.is_empty() {
        let seen: Vec<String> = lost.iter().take(3).map(|n| clean(n)).collect();
        return Err(Error::new(format!("no country found in {}", clean(&table.columns[names].name)))
            .hint(format!("it holds {}", if seen.is_empty() { "nothing".to_string() } else { seen.join(", ") }))
            .hint("names or codes: France, FR, FRA; or points with -x LON -y LAT"));
    }
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(earth[a.0].names[0].cmp(earth[b.0].names[0])));

    let units = Units::of(table, value, opts);
    let say = |v: f64| units.sign(&format_value(v));
    let what = value.map_or("rows".to_string(), |c| clean(&table.columns[c].name));
    let mut notes = Vec::new();
    if order.len() > 3 {
        let top: Vec<String> = order.iter().take(6).map(|o| format!("{} {}", earth[o.0].names[0], say(o.1))).collect();
        notes.push(format!("highest: {}", top.join(", ")));
    }
    if !lost.is_empty() {
        let some: Vec<String> = lost.iter().take(5).map(|n| clean(n)).collect();
        let more = if lost.len() > 5 { format!(" and {} more", count(lost.len() - 5)) } else { String::new() };
        notes.push(format!("not on this coarse map: {}{more}", some.join(", ")));
    }
    notes.extend(counted);
    if twice && value.is_some() {
        notes.push(format!("several rows for a country: {}", if mean { "averaged" } else { "added up" }));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }

    // Around the main parts of the countries that hold a value.
    let boxes: Vec<View> = order
        .iter()
        .flat_map(|o| {
            let parts: Vec<(f64, View)> = earth[o.0].rings.iter().map(|r| {
                let (area, v) = extent(r);
                (area * ((v.south + v.north) / 2.0).to_radians().cos(), v)
            }).collect();
            let largest = parts.iter().map(|p| p.0).fold(0.0, f64::max);
            parts.into_iter().filter(move |p| p.0 >= largest * 0.2).map(|p| p.1)
        })
        .collect();
    let view = around(&boxes);
    let subtitle = vec![
        format!("{} with a value", many(order.len(), "country", "countries")),
        units.word().map_or(if mean && twice { format!("mean {what}") } else { what.clone() }, |u| format!("{what} ({u})")),
    ];
    let most = rows_left(opts, &subtitle, &notes, opts.width.div_ceil(3).clamp(14, 34)).saturating_sub(2).max(4);
    let mut land = Land::new(earth, view, opts.width, most);
    // A country too small to own a cell takes the one its middle lies in, if
    // the owner has others.
    let mut cells = vec![0usize; earth.len()];
    land.own.iter().flatten().for_each(|&c| cells[c] += 1);
    let mut unseen: Vec<&str> = Vec::new();
    for &(c, _) in order.iter().filter(|o| cells[o.0] == 0).collect::<Vec<_>>() {
        let ring = earth[c].rings.iter().max_by(|a, b| extent(a).0.total_cmp(&extent(b).0));
        let v = ring.map(|r| extent(r).1);
        let spot = v.and_then(|v| land.cell(((v.west + v.east) / 2.0, (v.south + v.north) / 2.0)));
        match spot.filter(|&s| land.own[s].is_none_or(|o| cells[o] > 1)) {
            Some(s) => {
                if let Some(o) = land.own[s] {
                    cells[o] -= 1;
                }
                land.own[s] = Some(c);
                cells[c] = 1;
            }
            None => unseen.push(earth[c].names[0]),
        }
    }
    if !unseen.is_empty() {
        let more = if unseen.len() > 5 { format!(" and {} more", unseen.len() - 5) } else { String::new() };
        notes.push(format!("too small for a cell: {}{more}", unseen[..unseen.len().min(5)].join(", ")));
    }
    notes.extend(table.notes.iter().cloned());

    let title = opts.title.clone().unwrap_or_else(|| format!("{} by country", if value.is_some() { what.clone() } else { "Rows".to_string() }));
    let total: f64 = order.iter().map(|o| o.1).sum();
    let summary = || {
        let of = |o: &(usize, f64)| format!("{} at {}", earth[o.0].names[0], units.say(&format_value(o.1)));
        let last = order.len() - 1;
        match last {
            0 => format!("only {}", of(&order[0])),
            _ if (value.is_none() || opts.combine == Combine::Sum) && total > 0.0 && order[last].1 >= 0.0 => {
                let share = order[0].1 / total * 100.0;
                format!("highest is {}, {}% of all, then {}", of(&order[0]), format_value((share * 10.0).round() / 10.0), of(&order[1]))
            }
            _ => format!("highest is {}, lowest {}", of(&order[0]), of(&order[last])),
        }
    };
    let values: Vec<f64> = order.iter().map(|o| o.1).collect();
    let ramp = Ramp::over(&values, ask.ascii);
    let mut sheet = Sheet::new(&title, &subtitle, summary, land.h + 2, notes, opts);
    let (canvas, top) = (&mut sheet.canvas, sheet.top);
    let left = 0;
    let colour = opts.surface == Surface::Colour;
    for (i, own) in land.own.iter().enumerate() {
        let at = (left + i % land.w, top + i / land.w);
        match own.map(|c| held[c]) {
            None => {}
            Some(None) if colour => canvas.put(at.0, at.1, '█', Role::Paint { fg: BARE, bg: BARE }, None),
            Some(None) => canvas.put(at.0, at.1, '-', Role::Mark, None),
            Some(Some(v)) if colour => {
                let tone = ramp.tone(ramp.step(v));
                canvas.put(at.0, at.1, '█', Role::Paint { fg: tone, bg: tone }, None);
            }
            Some(Some(v)) => canvas.put(at.0, at.1, ramp.shade(ramp.step(v)), Role::Mark, Some(0)),
        }
    }
    let end = match values.iter().all(|v| *v == values[0]) {
        true => {
            ramp.fill(canvas, (left, top + land.h + 1), 1, ramp.step(values[0]), "");
            canvas.text(left + 2, top + land.h + 1, &say(values[0]), Role::TickLabel, None);
            left + 2 + str_width(&say(values[0]))
        }
        false => ramp.key(canvas, (left, top + land.h + 1), opts.width.min(40), &say),
    };
    if end + 12 <= opts.width {
        match colour {
            true => canvas.put(end + 2, top + land.h + 1, '█', Role::Paint { fg: BARE, bg: BARE }, None),
            false => canvas.put(end + 2, top + land.h + 1, '-', Role::Mark, None),
        }
        canvas.text(end + 4, top + land.h + 1, "no value", Role::TickLabel, None);
    }
    let mut stats = Vec::new();
    if opts.stats {
        for o in &order {
            stats.push(format!("{} ({}): {}", earth[o.0].names[0], earth[o.0].codes[1], full_grouped(o.1)));
        }
        if !mean {
            stats.push(format!("in all {}", full_grouped(tidy(total))));
        }
    }
    Ok(sheet.done(stats, opts))
}

fn points(table: &Table, (lon, lat): (usize, usize), ask: &Ask, opts: &Options, earth: &[Country]) -> Result<Frame> {
    let weight = ask.z.map(|z| numeric(table, z, "-z")).transpose()?;
    let (mut blank, mut off) = (0, 0);
    let mut held: Vec<(f64, f64, f64)> = Vec::new();
    for row in 0..table.row_count {
        let v = weight.map_or(Some(1.0), |c| number(table, c, row));
        match (number(table, lon, row), number(table, lat, row), v) {
            (Some(x), Some(y), Some(_)) if !(-180.0..=360.0).contains(&x) || y.abs() > 90.0 => off += 1,
            // East counted from 0 to 360: past 180 it is west.
            (Some(x), Some(y), Some(v)) => held.push((if x > 180.0 { x - 360.0 } else { x }, y, v)),
            _ => blank += 1,
        }
    }
    if held.is_empty() {
        return Err(Error::new("no points on the map")
            .hint(format!("-x {} is longitude, -180 to 180 or 0 to 360, -y {} latitude, -90 to 90", clean(&table.columns[lon].name), clean(&table.columns[lat].name))));
    }
    let start = over_the_line(&held).unwrap_or(-180.0);
    let east = |x: f64| if x < start { x + 360.0 } else { x };
    let boxes: Vec<View> =
        held.iter().map(|p| View { west: east(p.0), east: east(p.0), south: p.1, north: p.1 }).collect();
    let view = around(&boxes);
    let units = Units::of(table, weight, opts);
    let say = |v: f64| units.sign(&format_value(v));
    let mut notes = Vec::new();
    if off > 0 {
        notes.push(format!("{} off the globe left out (longitude -180 to 360, latitude to 90)", many(off, "row", "rows")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    let what = weight.map(|c| clean(&table.columns[c].name));
    let mean = weight.is_some_and(|c| super::bar::averaged_by_name(&table.columns[c], opts));
    let mut subtitle = vec![many(held.len(), "point", "points")];
    if let Some(what) = &what {
        subtitle.push(format!("{}{what} of the points in a cell{}", if mean { "mean " } else { "" }, units.word().map_or(String::new(), |u| format!(" ({u})"))));
    }
    let most = rows_left(opts, &subtitle, &notes, opts.width.div_ceil(3).clamp(14, 34)).saturating_sub(2).max(4);
    let land = Land::new(earth, view, opts.width, most);
    let mut cells: HashMap<usize, (f64, usize)> = HashMap::new();
    for p in &held {
        if let Some(c) = land.cell((p.0, p.1)) {
            let cell = cells.entry(c).or_insert((0.0, 0));
            *cell = (cell.0 + p.2, cell.1 + 1);
        }
    }
    let mut cells: Vec<(usize, f64, usize)> =
        cells.into_iter().map(|(c, (sum, n))| (c, if mean { derived(sum / n as f64) } else { tidy(sum) }, n)).collect();
    cells.sort_unstable_by_key(|c| c.0);
    // Which country each point lies in, for the sentence.
    let mut inside: HashMap<usize, usize> = HashMap::new();
    let mut spots: HashMap<(u64, u64), Option<usize>> = HashMap::new();
    let around_rings: Vec<Vec<View>> = earth.iter().map(|c| c.rings.iter().map(|r| extent(r).1).collect()).collect();
    for p in &held {
        let own = *spots.entry((p.0.to_bits(), p.1.to_bits())).or_insert_with(|| {
            earth.iter().zip(&around_rings).position(|(c, boxes)| {
                c.rings.iter().zip(boxes).filter(|r| r.1.holds((p.0, p.1))).fold(false, |odd, (ring, _)| {
                    let cuts = ring.iter().enumerate().filter(|(i, a)| {
                        let b = ring[(i + 1) % ring.len()];
                        (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
                    });
                    odd ^ (cuts.count() % 2 == 1)
                })
            })
        });
        if let Some(c) = own {
            *inside.entry(c).or_insert(0) += 1;
        }
    }
    let mut inside: Vec<(usize, usize)> = inside.into_iter().collect();
    inside.sort_by(|a, b| b.1.cmp(&a.1).then(earth[a.0].names[0].cmp(earth[b.0].names[0])));
    notes.extend(table.notes.iter().cloned());

    let title = opts.title.clone().unwrap_or_else(|| what.clone().unwrap_or_else(|| "Where the points lie".to_string()));
    let summary = || {
        let all = held.len();
        let name = |i: usize| earth[inside[i].0].names[0];
        let Some(&(_, n)) = inside.first() else {
            return String::new();
        };
        let percent = n as f64 / all as f64 * 100.0;
        let at_sea = all - inside.iter().map(|i| i.1).sum::<usize>();
        let next = inside.get(1).map_or(String::new(), |o| format!(", then {} with {}", name(1), count(o.1)));
        let (n_said, all_said) = (count(n), count(all));
        if n * 2 > all {
            return format!("most lie in {}, {n_said} of {all_said} ({percent:.0}%){next}", name(0));
        }
        let sea = at_sea * 2 > all;
        let after = if sea { "; most lie at sea".to_string() } else { next };
        match inside.iter().filter(|i| i.1 == n).count() {
            1 => format!("{} holds the most of any country, {n_said} of {all_said}{after}", name(0)),
            tied => {
                let who = if tied == 2 { format!("{} and {}", name(0), name(1)) } else { format!("{} countries", count(tied)) };
                let after = if sea { after } else { String::new() };
                format!("{who} hold the most of any country, {n_said} of {all_said} each{after}")
            }
        }
    };
    let values: Vec<f64> = cells.iter().map(|c| c.1).collect();
    let ramp = Ramp::over(&values, ask.ascii);
    let same = values.iter().all(|v| *v == values[0]);
    let mut sheet = Sheet::new(&title, &subtitle, summary, land.h + 2, notes, opts);
    let (canvas, top) = (&mut sheet.canvas, sheet.top);
    let left = 0;
    let colour = opts.surface == Surface::Colour;
    for (i, own) in land.own.iter().enumerate().filter(|o| o.1.is_some()) {
        let at = (left + i % land.w, top + i / land.w);
        let _ = own;
        match colour {
            true => canvas.put(at.0, at.1, '█', Role::Paint { fg: BARE, bg: BARE }, None),
            false => canvas.put(at.0, at.1, '·', Role::Mark, None),
        }
    }
    for &(c, v, _) in &cells {
        let at = (left + c % land.w, top + c / land.w);
        let step = ramp.step(v);
        match colour {
            true => {
                let bg = if land.own[c].is_some() { BARE } else { Tone::Ground };
                let fg = if same { Tone::Series(0) } else { ramp.tone(if ramp.both { step } else { step.max(3) }) };
                canvas.put(at.0, at.1, '●', Role::Paint { fg, bg }, None);
            }
            false if same || ask.ascii => canvas.put(at.0, at.1, if same { '●' } else { ramp.shade(step.max(5)) }, Role::Mark, Some(0)),
            false => canvas.put(at.0, at.1, ramp.shade(step.max(2)), Role::Mark, Some(0)),
        }
    }
    let row = top + land.h + 1;
    if same {
        canvas.put(left, row, '●', if colour { Role::Paint { fg: Tone::Series(0), bg: Tone::Ground } } else { Role::Mark }, Some(0));
        canvas.text(left + 2, row, &if what.is_none() && values[0] == 1.0 { "a point".to_string() } else { say(values[0]) }, Role::TickLabel, None);
    } else {
        let end = ramp.key(canvas, (left, row), opts.width.min(40), &say);
        let said = if what.is_none() { "points in a cell" } else { "in a cell" };
        if end + 1 + str_width(said) <= opts.width {
            canvas.text(end + 1, row, said, Role::TickLabel, None);
        }
    }
    let mut stats = Vec::new();
    if opts.stats {
        for &(c, n) in inside.iter().take(60) {
            stats.push(format!("in {} ({}): {}", earth[c].names[0], earth[c].codes[1], many(n, "point", "points")));
        }
        if inside.len() > 60 {
            stats.push(format!("and {} more", many(inside.len() - 60, "country", "countries")));
        }
        let at_sea = held.len() - inside.iter().map(|i| i.1).sum::<usize>();
        stats.push(format!("outside these coarse outlines: {}", count(at_sea)));
    }
    Ok(sheet.done(stats, opts))
}
