//! `trend treemap`: parts of a whole as tiles, each as large as its share,
//! the largest first. With `--by` the tiles of one group stand together.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, joined, many, number, numeric, of_kind, Ask, Sheet, Units};
use super::{unasked, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::{short, Hits};
use crate::num::{format_value, full_grouped, tidy};
use crate::theme::{luminance, Theme, Tone, SERIES_HUES};
use crate::width::{str_width, truncate};

const DEFAULT_TOP: usize = 40;
/// A cell is about twice as tall as it is wide.
const ASPECT: f64 = 2.0;
/// The least cells of a tile: smaller ones are put together.
const LEAST: f64 = 24.0;

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Tiles as near to squares as they come (Bruls, Huizing and van Wijk), for
/// `sizes` in falling order that fill `within`.
fn squarify(sizes: &[f64], within: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().sum();
    let mut out = Vec::with_capacity(sizes.len());
    if total <= 0.0 {
        return out;
    }
    let unit = within.w * within.h / total;
    let mut left = within;
    let mut i = 0;
    while i < sizes.len() {
        let side = left.w.min(left.h).max(1e-9);
        let worst = |n: usize| {
            let row = &sizes[i..i + n];
            let area: f64 = row.iter().sum::<f64>() * unit;
            let thick = area / side;
            row.iter().map(|s| {
                let long = s * unit / thick;
                (long / thick).max(thick / long)
            }).fold(0.0, f64::max)
        };
        let mut n = 1;
        while i + n < sizes.len() && worst(n + 1) <= worst(n) {
            n += 1;
        }
        let row = &sizes[i..i + n];
        let area: f64 = row.iter().sum::<f64>() * unit;
        let thick = area / side;
        let mut at = 0.0;
        let across = left.w > left.h;
        for s in row {
            let long = s * unit / thick;
            out.push(match across {
                true => Rect { x: left.x, y: left.y + at, w: thick, h: long },
                false => Rect { x: left.x + at, y: left.y, w: long, h: thick },
            });
            at += long;
        }
        if across {
            left = Rect { x: left.x + thick, w: left.w - thick, ..left };
        } else {
            left = Rect { y: left.y + thick, h: left.h - thick, ..left };
        }
        i += n;
    }
    out
}

/// Whole cells, shared edges staying shared: left, top, right, bottom.
fn snapped(r: Rect) -> (usize, usize, usize, usize) {
    let edge = |v: f64| (v + 1e-6).round().max(0.0) as usize;
    (edge(r.x), edge(r.y / ASPECT), edge(r.x + r.w), edge((r.y + r.h) / ASPECT))
}

/// The text tone that stands off a tile more.
pub(super) fn text_on(theme: Theme, tile: Tone) -> Tone {
    let light = |t: Tone| luminance(theme.tone(t)) + 0.05;
    let off = |t: Tone| {
        let (a, b) = (light(t), light(tile));
        a.max(b) / a.min(b)
    };
    if off(Tone::Title) >= off(Tone::Ground) { Tone::Title } else { Tone::Ground }
}

#[derive(Debug, Clone)]
struct Part {
    name: String,
    amount: f64,
    /// How many small ones it stands for.
    of: usize,
    /// Their names, and the rows in it.
    held: Vec<String>,
    rows: Vec<usize>,
}

/// Put the parts that would be smaller than `least` together at the end.
fn folded(mut parts: Vec<Part>, least: f64, most: usize) -> Vec<Part> {
    parts.sort_by(|a, b| b.amount.total_cmp(&a.amount).then(a.name.cmp(&b.name)));
    let small = parts.iter().position(|p| p.amount < least).unwrap_or(parts.len());
    let keep = if parts.len() > small.min(most) { small.min(most.saturating_sub(1)) } else { parts.len() };
    if parts.len() - keep > 1 {
        let rest = parts.split_off(keep);
        let of = rest.iter().map(|p| p.of).sum();
        let amount = tidy(rest.iter().map(|p| p.amount).sum());
        let held = rest.iter().map(|p| p.name.clone()).collect();
        let rows = rest.into_iter().flat_map(|p| p.rows).collect();
        parts.push(Part { name: format!("{} others", count(of)), amount, of, held, rows });
    }
    parts
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let value = match ask.ys[..] {
        [] => ask.z,
        [y] => Some(y),
        _ => return Err(Error::new("a treemap takes one column of amounts").hint("keep one -y")),
    };
    if let Some(y) = value {
        numeric(table, y, "-y")?;
    }
    let taken: Vec<usize> = [ask.by, value].into_iter().flatten().collect();
    let name = ask.x.or_else(|| of_kind(table, Kind::Text, &taken).first().copied()).or(ask.by);
    let name = name.ok_or_else(|| Error::new("a treemap needs a column of names").hint("trend treemap FILE -x NAME -y AMOUNT").hint(columns_here(table)))?;
    let by = ask.by.filter(|&b| b != name);
    let open = unasked::open(table, &[Some(name), by].into_iter().flatten().collect::<Vec<_>>());
    let value = match value {
        Some(y) => Some(y),
        None => {
            let label = |c: usize, row: usize| table.columns[c].label(row);
            let place = |row: usize| Some((label(name, row)?, by.map_or(Some(String::new()), |b| label(b, row))?));
            let shared = unasked::meet((0..table.row_count).filter_map(place));
            unasked::value(table, &open, shared, Some("a treemap"), "-y", opts)?
        }
    };

    let (mut blank, mut below) = (0, 0);
    let mut groups: Vec<(String, Vec<Part>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut inner: Vec<HashMap<String, usize>> = Vec::new();
    for row in 0..table.row_count {
        let label = |c: usize| table.columns[c].label(row).map(|l| clean(&l));
        let group = by.map_or(Some(String::new()), label);
        let v = value.map_or(Some(1.0), |c| number(table, c, row));
        let (Some(name), Some(group), Some(v)) = (label(name), group, v) else {
            blank += 1;
            continue;
        };
        if v < 0.0 {
            below += 1;
            continue;
        }
        let g = *index.entry(group.clone()).or_insert_with(|| {
            groups.push((group, Vec::new()));
            inner.push(HashMap::new());
            groups.len() - 1
        });
        let next = groups[g].1.len();
        let i = *inner[g].entry(name.clone()).or_insert(next);
        if i == next {
            groups[g].1.push(Part { name, amount: 0.0, of: 1, held: Vec::new(), rows: Vec::new() });
        }
        groups[g].1[i].amount = tidy(groups[g].1[i].amount + v);
        groups[g].1[i].rows.push(row);
    }
    let empty = groups.iter().flat_map(|g| &g.1).filter(|p| p.amount == 0.0).count();
    groups.iter_mut().for_each(|g| g.1.retain(|p| p.amount > 0.0));
    groups.retain(|g| !g.1.is_empty());
    let of = |g: &(String, Vec<Part>)| g.1.iter().map(|p| p.amount).sum::<f64>();
    let inside = |g: &(String, Vec<Part>)| g.1.iter().flat_map(|p| p.rows.iter().copied()).collect::<Vec<usize>>();
    let total: f64 = groups.iter().map(of).sum();
    if groups.is_empty() || total <= 0.0 {
        return Err(Error::new("no amounts above 0 to draw").hint("a treemap shows parts of a whole"));
    }
    groups.sort_by(|a, b| of(b).total_cmp(&of(a)).then(a.0.cmp(&b.0)));
    let every: Vec<(String, Part)> = groups.iter().flat_map(|g| g.1.iter().map(|p| (g.0.clone(), p.clone()))).collect();

    let units = Units::of(table, value, opts);
    let say = |v: f64| units.sign(&format_value(v));
    let percent = |v: f64| {
        let p = v / total * 100.0;
        if p < 0.1 { "<0.1%".to_string() } else { format!("{}%", format_value((p * 10.0).round() / 10.0)) }
    };
    let mut notes = Vec::new();
    if value.is_none() {
        if let Some(note) = unasked::note(table, &open, "-y") {
            notes.push(note);
        } else if let Some(&c) = of_kind(table, Kind::Number, &[name]).iter().find(|c| Some(**c) != by) {
            let name = clean(&table.columns[c].name);
            notes.push(format!("{name} looks like a row number, so rows are counted: -y {name} takes it as the amount"));
        }
    }
    if below > 0 {
        notes.push(format!("{} below 0 left out: a part cannot be less than nothing", many(below, "row", "rows")));
    }
    if empty > 0 {
        notes.push(format!("{} of 0 left out", many(empty, "name", "names")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    notes.extend(table.notes.iter().cloned());
    let what = value.map_or("rows".to_string(), |c| clean(&table.columns[c].name));
    let named = clean(&table.columns[name].name);
    let title = opts.title.clone().unwrap_or_else(|| format!("{} by {named}", if value.is_some() { what.clone() } else { "Rows".to_string() }));
    let subtitle = vec![
        "a tile is as large as its share".to_string(),
        format!("{} {} in all", say(tidy(total)), units.word().unwrap_or(&what)),
    ];
    let width = opts.width;
    let height = super::forms::rows_left(opts, &subtitle, &notes, (width / 4).clamp(12, 26)).max(4);
    let cells = (width * height) as f64;

    // The groups, then in each its parts under a line with its name.
    let most = opts.top.unwrap_or(DEFAULT_TOP);
    let grouped = by.is_some();
    let whole = Rect { x: 0.0, y: 0.0, w: width as f64, h: height as f64 * ASPECT };
    if grouped && groups.len() > SERIES_HUES {
        let rest = groups.split_off(SERIES_HUES - 1);
        let parts = rest.iter().map(|g| Part { name: g.0.clone(), amount: tidy(of(g)), of: 1, held: Vec::new(), rows: inside(g) }).collect();
        groups.push((format!("{} other groups", count(rest.len())), parts));
    }
    let least = LEAST * total / cells;
    let boxes = squarify(&groups.iter().map(of).collect::<Vec<_>>(), whole);
    struct Tile {
        at: (usize, usize, usize, usize),
        part: Part,
        group: usize,
        head: bool,
    }
    let mut tiles: Vec<Tile> = Vec::new();
    let mut together = 0;
    for (g, ((name, parts), within)) in groups.iter().zip(boxes).enumerate() {
        let (x0, y0, x1, y1) = snapped(within);
        let head = grouped && y1 > y0 + 1;
        if head || grouped {
            let amount = of(&groups[g]);
            let bottom = if head { y0 + 1 } else { y1 };
            tiles.push(Tile { at: (x0, y0, x1, bottom), part: Part { name: name.clone(), amount, of: 1, held: Vec::new(), rows: inside(&groups[g]) }, group: g, head: true });
        }
        if grouped && !head {
            continue;
        }
        let y0 = y0 + usize::from(head);
        let within = Rect { x: x0 as f64, y: y0 as f64 * ASPECT, w: x1.saturating_sub(x0) as f64, h: y1.saturating_sub(y0) as f64 * ASPECT };
        let parts = folded(parts.clone(), least, most);
        together += parts.last().filter(|p| p.of > 1).map_or(0, |p| p.of);
        let rects = squarify(&parts.iter().map(|p| p.amount).collect::<Vec<_>>(), within);
        for (part, r) in parts.into_iter().zip(rects) {
            tiles.push(Tile { at: snapped(r), part, group: g, head: false });
        }
    }
    let nameless = tiles.iter().filter(|t| t.at.3 <= t.at.1 || !named_in(&t.part.name, t.at.2.saturating_sub(t.at.0 + 2))).count();
    if nameless > 0 {
        notes.insert(0, format!("{} too small for a name: --stats has them all", many(nameless, "tile is", "tiles are")));
    }
    if together > 0 {
        notes.insert(0, format!("{} too small for a tile stand together as others", many(together, "name", "names")));
    }
    let summary = || {
        let mut all: Vec<&(String, Part)> = every.iter().collect();
        all.sort_by(|a, b| b.1.amount.total_cmp(&a.1.amount));
        let of_all = |v: f64| percent(v);
        if grouped {
            let g = &groups[0];
            return format!("{} holds {} of all, {} is its largest part at {}", g.0, of_all(of(g)), g.1.iter().max_by(|a, b| a.amount.total_cmp(&b.amount)).map_or("", |p| &p.name), of_all(g.1.iter().map(|p| p.amount).fold(0.0, f64::max)));
        }
        let first = all[0];
        let lead = format!("{} is the largest at {}", first.1.name, of_all(first.1.amount));
        // The fewest that hold half.
        let mut sum = 0.0;
        let half = all.iter().take_while(|p| { let more = sum * 2.0 < total; sum += p.1.amount; more }).count();
        match half {
            1 | 2 => lead,
            n if n < all.len() => format!("{lead}, {n} of {} make up half", many(all.len(), "name", "names")),
            _ => lead,
        }
    };

    let mut sheet = Sheet::new(&title, &subtitle, summary, height, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let colour = opts.surface == Surface::Colour;
    let mut tile_at = vec![0; width * height];
    let tone_of = |k: usize| {
        let t = &tiles[k];
        match (grouped, t.head) {
            (true, true) => Tone::Series(t.group),
            (true, false) => Tone::Faint(t.group),
            // One is lit, as among bars.
            _ if k == 0 => Tone::Area,
            _ => Tone::Rest,
        }
    };
    for (k, t) in tiles.iter().enumerate() {
        let (x0, y0, x1, y1) = t.at;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let tone = tone_of(k);
        let role = if colour { Role::Paint { fg: tone, bg: tone } } else { Role::Empty };
        for y in y0..y1 {
            for x in x0..x1 {
                canvas.put(x, top + y, if colour { '█' } else { ' ' }, role, None);
            }
        }
        for y in y0..y1 {
            (x0..x1).for_each(|x| tile_at[y * width + x] = k + 1);
        }
    }
    // What each tile is, on the cells it was left with. The line with the name
    // of a group stands for all of the group.
    let mut hits = Hits::new(width, height).tiled();
    let told: Vec<usize> = tiles
        .iter()
        .map(|t| {
            /// The names of a pooled tile that are said.
            const NAMED: usize = 3;
            let p = &t.part;
            let mut said = if grouped && !t.head { format!("{} · {}", groups[t.group].0, p.name) } else { p.name.clone() };
            if !p.held.is_empty() {
                let more = p.held.len().saturating_sub(NAMED);
                let more = if more > 0 { format!(" and {} more", count(more)) } else { String::new() };
                said += &format!(" ({}{more})", p.held[..p.held.len().min(NAMED)].join(", "));
            }
            // Where rows are counted their number follows by itself.
            if value.is_some() {
                said += &format!(" · {what} {}", units.sign(&full_grouped(tidy(p.amount))));
            }
            hits.add(format!("{said} · {}% of all", short(p.amount / total * 100.0)), p.rows.clone())
        })
        .collect();
    for (at, k) in tile_at.iter().enumerate().filter(|t| *t.1 > 0) {
        hits.put(at % width, at / width, told[k - 1]);
    }
    canvas.lies_under((0, top, width, height), hits.summed_by(value.into_iter().collect()).done());
    // Thin lines part tiles of one tone, in the last row and column of each;
    // where the tone changes that is parting enough.
    let parted = |x: usize, y: usize, x2: usize, y2: usize| {
        if x2 >= width || y2 >= height {
            return false;
        }
        let (a, b) = (tile_at[y * width + x], tile_at[y2 * width + x2]);
        a > 0 && b > 0 && a != b && !tiles[a - 1].head && !tiles[b - 1].head && (!colour || tone_of(a - 1) == tone_of(b - 1))
    };
    let side = |x: usize, y: usize| parted(x, y, x + 1, y);
    let foot = |x: usize, y: usize| parted(x, y, x, y + 1);
    let line = |x: usize, y: usize| side(x, y) || foot(x, y);
    for y in 0..height {
        for x in (0..width).filter(|&x| line(x, y)) {
            let up = y > 0 && line(x, y - 1) && side(x, y - 1);
            let down = y + 1 < height && line(x, y + 1) && (side(x, y) || side(x, y + 1));
            let left = x > 0 && line(x - 1, y) && foot(x - 1, y);
            let right = x + 1 < width && line(x + 1, y) && (foot(x, y) || foot(x + 1, y));
            let glyph = match up || down || left || right {
                false if !side(x, y) => '─',
                _ => joined(up, down, left, right),
            };
            let tone = tone_of(tile_at[y * width + x] - 1);
            let role = if colour { Role::Paint { fg: Tone::Ground, bg: tone } } else { Role::Mark };
            canvas.put(x, top + y, glyph, role, None);
        }
    }
    for (k, t) in tiles.iter().enumerate() {
        let tone = tone_of(k);
        let text = if colour { Role::Paint { fg: text_on(opts.theme, tone), bg: tone } } else { Role::Empty };
        lettered(canvas, t.at, top, &t.part, (&say, &percent), text);
    }

    let mut stats = Vec::new();
    if opts.stats {
        if grouped {
            for g in &groups {
                stats.push(format!("{}: {} ({}) in {}", g.0, full_grouped(tidy(of(g))), percent(of(g)), many(g.1.len(), "name", "names")));
            }
        }
        let mut all = every.clone();
        all.sort_by(|a, b| b.1.amount.total_cmp(&a.1.amount));
        for (group, p) in all.iter().take(60) {
            let group = if grouped { format!("{group} / ") } else { String::new() };
            stats.push(format!("{group}{}: {} ({})", p.name, full_grouped(p.amount), percent(p.amount)));
        }
        if all.len() > 60 {
            stats.push(format!("and {} smaller ones", count(all.len() - 60)));
        }
    }
    Ok(sheet.done(stats, opts))
}

/// Whether `room` cells tell a name: a letter and an ellipsis do not.
fn named_in(name: &str, room: usize) -> bool {
    room >= 3 || (room > 0 && str_width(name) <= room)
}

/// The name, amount and share of a tile, as much of them as has room.
fn lettered(
    canvas: &mut Canvas,
    (x0, y0, x1, y1): (usize, usize, usize, usize),
    top: usize,
    part: &Part,
    (say, percent): (&dyn Fn(f64) -> String, &dyn Fn(f64) -> String),
    role: Role,
) {
    let room = x1.saturating_sub(x0 + 2);
    let rows = y1.saturating_sub(y0);
    if room == 0 || rows == 0 {
        return;
    }
    let (amount, share) = (say(part.amount), percent(part.amount));
    let long = format!("{amount} · {share}");
    let fits = |s: &str| str_width(s) <= room;
    let mut lines: Vec<String> = Vec::new();
    // The foot of a tile holds its line, and text only where there is no other row.
    let free = rows.saturating_sub(1).max(1);
    if free == 1 {
        let both = format!("{}  {share}", part.name);
        lines.push(if fits(&both) { both } else { truncate(&part.name, room) });
    } else {
        lines.push(truncate(&part.name, room));
        match () {
            () if fits(&long) => lines.push(long),
            () if fits(&amount) && fits(&share) && free > 2 => lines.extend([amount, share]),
            () if fits(&share) => lines.push(share),
            () => {}
        }
    }
    for (i, line) in lines.iter().take(free).enumerate() {
        if i > 0 || named_in(&part.name, room) {
            canvas.text(x0 + usize::from(room > 2), top + y0 + i, line, role, None);
        }
    }
}
