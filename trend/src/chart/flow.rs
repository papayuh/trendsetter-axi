//! `trend flow`: how amounts split and join from one stage to the next (a
//! Sankey diagram). A bar for each name, as tall as its amount, and a band to
//! every name it goes to. All amounts share one scale.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, many, number, numeric, of_kind, Ask, Sheet, Units};
use super::{unasked, Options};
use crate::canvas::{Canvas, Role};
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{format_value, full_grouped, tidy};
use crate::theme::{Tone, SERIES_HUES};
use crate::width::{str_width, truncate};

/// Names in a stage beyond which the smallest are put together.
const DEFAULT_TOP: usize = 8;
const MOST_STAGES: usize = 5;
const LABEL: usize = 26;

#[derive(Debug, Clone)]
struct Node {
    name: String,
    stage: usize,
    amount: f64,
    /// A flow passing a stage it has no name in.
    through: bool,
    /// First row and how many.
    at: usize,
    tall: usize,
}

#[derive(Debug, Clone, Copy)]
struct Link {
    from: usize,
    to: usize,
    amount: f64,
    /// Its thickness in rows, the same all the way.
    rows: usize,
}

/// Names and links from rows of `source, target` in which a target may be a
/// source of its own: each name's stage is the longest way to it.
fn chained(pairs: &[(String, String, f64)]) -> Result<Vec<(String, usize)>> {
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (a, b, _) in pairs {
        for n in [a, b] {
            if !index.contains_key(n.as_str()) {
                index.insert(n, names.len());
                names.push(n.clone());
            }
        }
    }
    let mut stage = vec![0usize; names.len()];
    for round in 0.. {
        let mut moved = false;
        for (a, b, _) in pairs {
            let (a, b) = (index[a.as_str()], index[b.as_str()]);
            if stage[b] < stage[a] + 1 {
                stage[b] = stage[a] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
        if round > names.len() {
            return Err(Error::new("the flows go in a circle: a name leads back to itself")
                .hint("a flow chart goes one way, from left to right"));
        }
    }
    Ok(names.into_iter().zip(stage).collect())
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a flow chart").hint("one chart per name: --where COL=VALUE"));
    }
    let need = || {
        Error::new("flow needs two columns of names, from and to")
            .hint("trend flow FILE -x FROM -y TO -z AMOUNT, or three stages with -y SECOND,THIRD")
            .hint(columns_here(table))
    };
    // A last column of numbers in -y is the amount.
    let mut named: Vec<usize> = ask.x.into_iter().chain(ask.ys.iter().copied()).collect();
    let mut amount = ask.z;
    if amount.is_none() && named.len() > 2 && table.columns[named[named.len() - 1]].kind == Kind::Number {
        amount = named.pop();
    }
    let stages: Vec<usize> = if named.len() >= 2 {
        named
    } else {
        let more = of_kind(table, Kind::Text, &named);
        let want = if named.is_empty() && amount.is_none() { 3 } else { 3 - named.len() };
        named.into_iter().chain(more.into_iter().take(want)).collect()
    };
    if stages.len() < 2 {
        return Err(need());
    }
    if stages.len() > MOST_STAGES {
        return Err(Error::new(format!("flow draws at most {MOST_STAGES} stages, got {}", stages.len())).hint("name fewer with -y"));
    }
    let open = unasked::open(table, &stages);
    let amount = match amount {
        Some(z) => Some(numeric(table, z, "-z")?),
        None => {
            let label = |row: usize| stages.iter().map(|&c| table.columns[c].label(row)).collect::<Option<Vec<_>>>();
            let shared = unasked::meet((0..table.row_count).filter_map(label));
            unasked::value(table, &open, shared, Some("flow"), "-z", opts)?
        }
    };

    let (mut blank, mut below) = (0, 0);
    let mut rows: Vec<(Vec<String>, f64)> = Vec::new();
    for row in 0..table.row_count {
        let names: Option<Vec<String>> = stages.iter().map(|&c| table.columns[c].label(row).map(|l| clean(&l))).collect();
        let v = amount.map_or(Some(1.0), |c| number(table, c, row));
        match names.zip(v) {
            None => blank += 1,
            Some((_, v)) if v < 0.0 => below += 1,
            Some((_, 0.0)) => {}
            Some(row) => rows.push(row),
        }
    }
    if rows.is_empty() {
        return Err(Error::new("no flows to draw").hint("every row needs its names and an amount above 0"));
    }

    // The links between neighbouring stages, by name.
    type Key = (usize, String, bool);
    let mut held: Vec<(Key, Key, f64)> = Vec::new();
    let mut place: HashMap<(Key, Key), usize> = HashMap::new();
    let mut add = |a: Key, b: Key, v: f64| {
        let next = held.len();
        let i = *place.entry((a.clone(), b.clone())).or_insert(next);
        if i == next {
            held.push((a, b, 0.0));
        }
        held[i].2 += v;
    };
    let mut total = 0.0;
    let again = stages.len() == 2 && {
        let from: std::collections::HashSet<&String> = rows.iter().map(|r| &r.0[0]).collect();
        rows.iter().any(|r| from.contains(&r.0[1]))
    };
    let mut depth = stages.len();
    if again {
        let pairs: Vec<(String, String, f64)> = rows.iter().map(|(n, v)| (n[0].clone(), n[1].clone(), *v)).collect();
        let stage: HashMap<String, usize> = chained(&pairs)?.into_iter().collect();
        depth = stage.values().max().unwrap_or(&1) + 1;
        if depth > MOST_STAGES {
            return Err(Error::new(format!("the flows run through {depth} stages, at most {MOST_STAGES} are drawn"))
                .hint("keep some of the links with --where"));
        }
        for (a, b, v) in &pairs {
            let (from, to) = (stage[a], stage[b]);
            let mut last = (from, a.clone(), false);
            for s in from + 1..to {
                let next = (s, format!("{a} → {b}"), true);
                add(last, next.clone(), *v);
                last = next;
            }
            add(last, (to, b.clone(), false), *v);
        }
    } else {
        // The names each stage keeps; the smallest go together.
        let most = opts.top.unwrap_or(DEFAULT_TOP).max(1);
        let kept: Vec<HashMap<String, bool>> = (0..depth)
            .map(|s| {
                let mut sums: HashMap<&str, f64> = HashMap::new();
                rows.iter().for_each(|(n, v)| *sums.entry(&n[s]).or_insert(0.0) += v);
                let mut all: Vec<(&str, f64)> = sums.into_iter().collect();
                all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
                let keep = if all.len() > most { most.saturating_sub(1).max(1) } else { all.len() };
                all.iter().enumerate().map(|(i, a)| (a.0.to_string(), i < keep)).collect()
            })
            .collect();
        for (names, v) in &rows {
            let key = |s: usize| {
                let others = kept[s].values().filter(|k| !**k).count();
                match kept[s][&names[s]] {
                    true => (s, names[s].clone(), false),
                    false => (s, format!("{} others", count(others)), false),
                }
            };
            for s in 0..depth - 1 {
                add(key(s), key(s + 1), *v);
            }
        }
    }

    let mut nodes: Vec<Node> = Vec::new();
    let mut index: HashMap<Key, usize> = HashMap::new();
    let mut links: Vec<Link> = Vec::new();
    for (a, b, v) in &held {
        let mut of = |key: &Key| {
            *index.entry(key.clone()).or_insert_with(|| {
                nodes.push(Node { name: key.1.clone(), stage: key.0, amount: 0.0, through: key.2, at: 0, tall: 0 });
                nodes.len() - 1
            })
        };
        links.push(Link { from: of(a), to: of(b), amount: tidy(*v), rows: 1 });
    }
    // What comes in and what goes out may differ: a bar is as tall as the
    // larger of the two.
    let sum = |i: usize, out: bool| tidy(links.iter().filter(|l| if out { l.from == i } else { l.to == i }).map(|l| l.amount).sum());
    let ends: Vec<(f64, f64)> = (0..nodes.len()).map(|i| (sum(i, false), sum(i, true))).collect();
    let mut lost = 0;
    for (node, &(came, went)) in nodes.iter_mut().zip(&ends) {
        node.amount = came.max(went);
        if came > 0.0 && went > 0.0 && (came - went).abs() > 1e-9 * came.max(went) {
            lost += 1;
        }
        if came == 0.0 {
            total += went;
        }
    }

    // The order in each stage: by size in the first, then by where most of it
    // comes from, so that few bands cross.
    let other = |n: &Node| !again && n.name.ends_with(" others");
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); depth];
    (0..nodes.len()).for_each(|i| order[nodes[i].stage].push(i));
    for s in 0..depth {
        let above: Vec<usize> = if s > 0 { order[s - 1].clone() } else { Vec::new() };
        let middle = |i: usize| {
            let mut sums = (0.0, 0.0);
            for l in links.iter().filter(|l| l.to == i) {
                let place = above.iter().position(|&a| a == l.from).unwrap_or(0) as f64;
                sums = (sums.0 + place * l.amount, sums.1 + l.amount);
            }
            if sums.1 > 0.0 { sums.0 / sums.1 } else { f64::INFINITY }
        };
        order[s].sort_by(|&a, &b| {
            other(&nodes[a]).cmp(&other(&nodes[b])).then(middle(a).total_cmp(&middle(b))).then(nodes[b].amount.total_cmp(&nodes[a].amount)).then(nodes[a].name.cmp(&nodes[b].name))
        });
    }

    let units = Units::of(table, amount, opts);
    let say = |v: f64| units.sign(&format_value(v));
    let mut notes = Vec::new();
    // Whole flows, those that pass a stage too.
    let mut large: Vec<(String, String, f64)> = Vec::new();
    if again {
        let mut spot: HashMap<(&str, &str), usize> = HashMap::new();
        for (names, v) in &rows {
            let i = *spot.entry((&names[0], &names[1])).or_insert_with(|| {
                large.push((names[0].clone(), names[1].clone(), 0.0));
                large.len() - 1
            });
            large[i].2 = tidy(large[i].2 + v);
        }
    } else {
        large.extend(links.iter().map(|l| (nodes[l.from].name.clone(), nodes[l.to].name.clone(), l.amount)));
    }
    large.sort_by(|a, b| b.2.total_cmp(&a.2));
    if large.len() > 1 {
        let said: Vec<String> = large.iter().take(4).map(|l| format!("{} → {} {}", l.0, l.1, say(l.2))).collect();
        notes.push(format!("largest: {}", said.join(", ")));
    }
    if lost > 0 {
        notes.push(format!("{} in another amount than given on: the bar is the larger", many(lost, "name takes", "names take")));
    }
    if amount.is_none() {
        if let Some(note) = unasked::note(table, &open, "-z") {
            notes.push(note);
        } else if let Some(&c) = of_kind(table, Kind::Number, &stages).first() {
            let name = clean(&table.columns[c].name);
            notes.push(format!("{name} looks like a row number, so rows are counted: -z {name} takes it as the amount"));
        }
    }
    if below > 0 {
        notes.push(format!("{} below 0 left out", many(below, "amount", "amounts")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing name or amount skipped", many(blank, "row", "rows")));
    }
    notes.extend(table.notes.iter().cloned());

    let crowd = order.iter().map(Vec::len).max().unwrap_or(1);
    let subtitle_names: Vec<String> = stages.iter().map(|&c| clean(&table.columns[c].name)).collect();
    let what = amount.map_or("rows".to_string(), |c| clean(&table.columns[c].name));
    let mut subtitle = vec![subtitle_names.join(" → "), format!("{} {} in all", say(tidy(total)), units.word().unwrap_or(&what))];
    if again {
        subtitle[0] = format!("{} stages", depth);
    }
    let height = super::forms::rows_left(opts, &subtitle, &notes, (links.len() + crowd).clamp(16, 28)).max(crowd * 2 - 1);
    // Every band has whole rows, one at least, and keeps them all the way; a
    // row lies between two names.
    let thick = |amount: f64, scale: f64| ((amount * scale).round() as usize).max(1);
    let tall = |i: usize, scale: f64| {
        let side = |out: bool| links.iter().filter(|l| if out { l.from == i } else { l.to == i }).map(|l| thick(l.amount, scale)).sum::<usize>();
        side(true).max(side(false))
    };
    let taken = |scale: f64| order.iter().map(|o| o.iter().map(|&i| tall(i, scale)).sum::<usize>() + o.len() - 1).max().unwrap_or(1);
    let height = height.max(taken(0.0));
    let (mut lo, mut hi) = (0.0, height as f64 / total);
    for _ in 0..40 {
        let middle = (lo + hi) / 2.0;
        if taken(middle) <= height { lo = middle } else { hi = middle }
    }
    let scale = lo;
    let height = height.min(taken(scale) + 2);
    let sizes: Vec<usize> = (0..nodes.len()).map(|i| tall(i, scale)).collect();
    links.iter_mut().for_each(|l| l.rows = thick(l.amount, scale));
    for o in &order {
        let need: usize = o.iter().map(|&i| sizes[i]).sum();
        // What is left is shared among the gaps, but never spreads them wide.
        let gap = if o.len() > 1 { ((height - need) / (o.len() - 1)).clamp(1, 2) } else { 0 };
        let mut at = (height - need - gap * (o.len() - 1)) / 2;
        for &i in o {
            nodes[i].tall = sizes[i];
            nodes[i].at = at;
            at += sizes[i] + gap;
        }
    }
    let raised = links.iter().filter(|l| l.amount * scale < 0.5).count();
    if raised > 0 {
        notes.push(format!("{} too thin for a row {} drawn with one", many(raised, "band", "bands"), if raised == 1 { "is" } else { "are" }));
    }

    let title = opts.title.clone().unwrap_or_else(|| format!("{} by {}", if amount.is_some() { what.clone() } else { "Rows".to_string() }, subtitle_names.join(" and ")));
    let summary = || {
        let Some(l) = large.first() else { return String::new() };
        let share = l.2 / total * 100.0;
        format!("the largest flow is {} to {}: {}, {}% of all", l.0, l.1, units.say(&format_value(l.2)), format_value((share * 10.0).round() / 10.0))
    };

    // Labels stand outside the first and last stage, inside for the others.
    let width = opts.width;
    let text_of = |i: usize| -> (String, String) { (nodes[i].name.clone(), say(nodes[i].amount)) };
    let side = |s: usize| {
        let wide = |&i: &usize| {
            let (name, value) = text_of(i);
            str_width(&name) + 1 + str_width(&value)
        };
        order[s].iter().map(wide).max().unwrap_or(0).min(LABEL).min(width / 4)
    };
    let (left, right) = (side(0), side(depth - 1));
    let x0 = left + 1;
    let x1 = width.saturating_sub(right + 2).max(x0 + depth * 2);
    let column = |s: usize| x0 + s * (x1 - x0) / (depth - 1);
    let mut sheet = Sheet::new(&title, &subtitle, summary, height, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let colour = opts.surface == Surface::Colour;

    // Each name but those of the last stage has a hue of its own.
    let mut hue: Vec<usize> = vec![SERIES_HUES; nodes.len()];
    let coloured = order[..depth - 1].iter().flatten().filter(|&&i| !nodes[i].through);
    coloured.enumerate().for_each(|(k, &i)| hue[i] = k);
    // A flow passing a stage keeps the hue it came with.
    for s in 1..depth {
        for l in links.iter().filter(|l| nodes[l.to].stage == s && nodes[l.to].through) {
            hue[l.to] = hue[l.from];
        }
    }

    // The hue that covers each cell.
    let mut cells: Vec<Option<usize>> = vec![None; width * height];
    let mut paint = |x: usize, from: usize, rows: usize, hue: usize| {
        (from..(from + rows).min(height)).for_each(|y| cells[y * width + x] = Some(hue));
    };
    let mut bands: Vec<(Link, usize, usize)> = Vec::new();
    let mut given = vec![0; nodes.len()];
    let mut taken = vec![0; nodes.len()];
    let spot: HashMap<usize, usize> = order.iter().flat_map(|o| o.iter().enumerate().map(|(k, &i)| (i, k))).collect();
    let mut out = links.clone();
    out.sort_by_key(|l| (nodes[l.from].stage, spot[&l.from], spot[&l.to]));
    let mut start: HashMap<(usize, usize), usize> = HashMap::new();
    for l in &out {
        start.insert((l.from, l.to), nodes[l.from].at + given[l.from]);
        given[l.from] += l.rows;
    }
    out.sort_by_key(|l| (nodes[l.to].stage, spot[&l.to], spot[&l.from]));
    for l in &out {
        bands.push((*l, start[&(l.from, l.to)], nodes[l.to].at + taken[l.to]));
        taken[l.to] += l.rows;
    }
    // The largest last: where two cross, the larger stays whole.
    bands.sort_by(|a, b| a.0.amount.total_cmp(&b.0.amount));
    for (l, y0, y1) in &bands {
        let s = nodes[l.from].stage;
        let (from, to) = (column(s) + 1, column(s + 1));
        let mut before = *y0;
        for x in from..to {
            let t = (x as f64 - from as f64 + 0.5) / (to - from) as f64;
            let ease = t * t * (3.0 - 2.0 * t);
            let y = (*y0 as f64 + (*y1 as f64 - *y0 as f64) * ease).round() as usize;
            // Where it is steep the cells still touch.
            let (first, last) = (y.min(before), y.max(before));
            let reach = (last - first).saturating_sub(1);
            paint(x, if y < before { y } else { y - reach }, l.rows + reach, hue[l.from]);
            before = y;
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|n| n.1.through) {
        paint(column(n.stage), n.at, n.tall, hue[i]);
    }
    let tone = |hue: usize| if hue < SERIES_HUES { Tone::Faint(hue) } else { Tone::Rule };
    let shades = if ask.ascii { ['.', ':', 'o'] } else { ['░', '▒', '▓'] };
    for y in 0..height {
        for x in 0..width {
            let Some(h) = cells[y * width + x] else { continue };
            let (glyph, role) = match colour {
                true => ('█', Role::Paint { fg: tone(h), bg: tone(h) }),
                false => (shades[h % 3], Role::Mark),
            };
            canvas.put(x, top + y, glyph, role, (!colour).then_some(h));
        }
    }

    // The bars, and their names and amounts.
    for (i, n) in nodes.iter().enumerate().filter(|n| !n.1.through) {
        let x = column(n.stage);
        let bar = if n.stage == depth - 1 { Tone::Text } else if hue[i] < SERIES_HUES { Tone::Series(hue[i]) } else { Tone::Quiet };
        let role = if colour { Role::Paint { fg: bar, bg: bar } } else { Role::Mark };
        (n.at..(n.at + n.tall).min(height)).for_each(|y| canvas.put(x, top + y, '█', role, (!colour).then_some(hue[i])));
        let row = top + (n.at + (n.tall - 1) / 2).min(height - 1);
        let (name, value) = text_of(i);
        if n.stage == 0 {
            let room = left.saturating_sub(str_width(&value) + 1);
            let name = truncate(&name, room);
            let at = left - str_width(&value);
            canvas.text(at, row, &value, Role::Subtitle, None);
            canvas.text(at.saturating_sub(str_width(&name) + 1), row, &name, Role::Empty, None);
        } else if n.stage == depth - 1 {
            let name = truncate(&name, right.saturating_sub(str_width(&value) + 1));
            canvas.text(x + 2, row, &name, Role::Empty, None);
            canvas.text(x + 3 + str_width(&name), row, &value, Role::Subtitle, None);
        } else {
            let room = column(n.stage + 1).saturating_sub(x + 3);
            let text = truncate(&format!("{name} {value}"), room);
            over(canvas, x + 1, row, &format!(" {text} "), colour);
        }
    }

    let mut stats = Vec::new();
    if opts.stats {
        for l in large.iter().take(60) {
            stats.push(format!("{} → {}: {}", l.0, l.1, full_grouped(l.2)));
        }
        if large.len() > 60 {
            stats.push(format!("and {} smaller flows", count(large.len() - 60)));
        }
        for n in nodes.iter().filter(|n| !n.through) {
            stats.push(format!("stage {} {}: {}", n.stage + 1, n.name, full_grouped(n.amount)));
        }
    }
    Ok(sheet.done(stats, opts))
}

/// Text on a band: the band stays behind it.
fn over(canvas: &mut Canvas, x: usize, y: usize, text: &str, colour: bool) {
    let mut at = x;
    for ch in text.chars() {
        let wide = crate::width::char_width(ch).max(1);
        if at + wide > canvas.width {
            break;
        }
        let role = match canvas.get(at, y).role {
            Role::Paint { bg, .. } if colour => Role::Paint { fg: Tone::Title, bg },
            _ => Role::Empty,
        };
        canvas.put(at, y, ch, role, None);
        at += wide;
    }
}
