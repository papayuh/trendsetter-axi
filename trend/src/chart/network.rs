//! `trend network`: names and the links between them. Linked names stand near
//! each other; names that hang together share a colour. Where there are too
//! many links to follow it says so, and shows the names with the most.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, many, number, numeric, of_kind, rows_left, Ask, Sheet, Units};
use super::{paint_panel, unasked, Options};
use crate::canvas::{Pixels, Role};
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{format_value, full_grouped, tidy};
use crate::theme::{Tone, SERIES_HUES};
use crate::width::{str_width, truncate};

const DEFAULT_TOP: usize = 30;
const NAME: usize = 18;
/// Crossings beyond which no eye follows a link.
const TANGLED: usize = 40;

type Spot = (f64, f64);

/// Steps between every two names; those that no path joins stand apart by
/// one more than the longest path.
fn steps(n: usize, links: &[(usize, usize, f64)]) -> Vec<f64> {
    let mut near = vec![Vec::new(); n];
    links.iter().for_each(|l| {
        near[l.0].push(l.1);
        near[l.1].push(l.0);
    });
    let mut d = vec![f64::NAN; n * n];
    for from in 0..n {
        d[from * n + from] = 0.0;
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(at) = queue.pop_front() {
            for &to in &near[at] {
                if d[from * n + to].is_nan() {
                    d[from * n + to] = d[from * n + at] + 1.0;
                    queue.push_back(to);
                }
            }
        }
    }
    let far = d.iter().copied().filter(|v| !v.is_nan()).fold(1.0, f64::max).min(4.0) + 1.0;
    d.iter().map(|v| if v.is_nan() { far } else { *v }).collect()
}

/// Places whose distances are as near to `d` as they come (stress
/// majorisation, Gansner, Koren and North), from a circle in this order.
fn placed(n: usize, d: &[f64], order: &[usize]) -> Vec<Spot> {
    let mut at = vec![(0.0, 0.0); n];
    for (k, &i) in order.iter().enumerate() {
        let turn = k as f64 / n as f64 * std::f64::consts::TAU;
        at[i] = (turn.cos() * n as f64 / 4.0, turn.sin() * n as f64 / 4.0);
    }
    for _ in 0..300 {
        for i in 0..n {
            let (mut x, mut y, mut sum) = (0.0, 0.0, 0.0);
            for j in (0..n).filter(|&j| j != i) {
                let want = d[i * n + j];
                let weight = 1.0 / (want * want);
                let (dx, dy) = (at[i].0 - at[j].0, at[i].1 - at[j].1);
                let long = (dx * dx + dy * dy).sqrt().max(1e-9);
                x += weight * (at[j].0 + want * dx / long);
                y += weight * (at[j].1 + want * dy / long);
                sum += weight;
            }
            if sum > 0.0 {
                at[i] = (x / sum, y / sum);
            }
        }
    }
    at
}

/// How many pairs of links cross, those that share a name aside.
fn crossings(at: &[Spot], links: &[(usize, usize, f64)]) -> usize {
    let side = |a: Spot, b: Spot, c: Spot| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut n = 0;
    for (i, &(a, b, _)) in links.iter().enumerate() {
        for &(c, d, _) in &links[..i] {
            if a == c || a == d || b == c || b == d {
                continue;
            }
            let (a, b, c, d) = (at[a], at[b], at[c], at[d]);
            n += usize::from(side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0);
        }
    }
    n
}

/// Groups that hold more links than chance would give them: the two whose
/// union raises modularity most are joined until none does (Clauset, Newman
/// and Moore). The group of every name, and the modularity.
fn groups(n: usize, links: &[(usize, usize, f64)]) -> (Vec<usize>, f64) {
    let total: f64 = links.iter().map(|l| l.2).sum();
    if total <= 0.0 {
        return (vec![0; n], 0.0);
    }
    // Shares of all link ends: between groups, and of each group.
    let mut e = vec![0.0; n * n];
    let mut a = vec![0.0; n];
    for &(i, j, w) in links {
        e[i * n + j] += w / total / 2.0;
        e[j * n + i] += w / total / 2.0;
        a[i] += w / total / 2.0;
        a[j] += w / total / 2.0;
    }
    let mut own: Vec<usize> = (0..n).collect();
    let mut quality: f64 = -a.iter().map(|v| v * v).sum::<f64>();
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..n {
            for j in i + 1..n {
                if e[i * n + j] > 0.0 {
                    let gain = 2.0 * (e[i * n + j] - a[i] * a[j]);
                    if best.is_none_or(|b| gain > b.0 + 1e-12) {
                        best = Some((gain, i, j));
                    }
                }
            }
        }
        let Some((gain, i, j)) = best.filter(|b| b.0 > 1e-12) else { break };
        quality += gain;
        for k in 0..n {
            let v = e[j * n + k];
            e[i * n + k] += v;
            e[j * n + k] = 0.0;
        }
        for k in 0..n {
            let v = e[k * n + j];
            e[k * n + i] += v;
            e[k * n + j] = 0.0;
        }
        a[i] += a[j];
        a[j] = 0.0;
        own.iter_mut().filter(|o| **o == j).for_each(|o| *o = i);
    }
    (own, quality)
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a network").hint("one chart per group: --where COL=VALUE"));
    }
    let need = || {
        Error::new("network needs two columns of names, the ends of each link")
            .hint("trend network FILE -x FROM -y TO, and -z COL for how strong")
            .hint(columns_here(table))
    };
    let to = match ask.ys[..] {
        [] => None,
        [y] => Some(y),
        _ => return Err(Error::new("network takes one -y").hint("trend network FILE -x FROM -y TO")),
    };
    let taken: Vec<usize> = [ask.x, to].into_iter().flatten().collect();
    let mut open = of_kind(table, Kind::Text, &taken).into_iter();
    let from = ask.x.or_else(|| open.next()).ok_or_else(need)?;
    let to = to.or_else(|| open.next()).ok_or_else(need)?;
    let values = unasked::open(table, &[from, to]);
    let strength = match ask.z {
        Some(z) => Some(numeric(table, z, "-z")?),
        None => {
            let pair = |row: usize| {
                let (a, b) = (table.columns[from].label(row)?, table.columns[to].label(row)?);
                Some(if a <= b { (a, b) } else { (b, a) })
            };
            let shared = unasked::meet((0..table.row_count).filter_map(pair));
            unasked::value(table, &values, shared, Some("network"), "-z", opts)?
        }
    };

    let (mut blank, mut own, mut below) = (0, 0, 0);
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut links: Vec<(usize, usize, f64)> = Vec::new();
    let mut place: HashMap<(usize, usize), usize> = HashMap::new();
    for row in 0..table.row_count {
        let v = strength.map_or(Some(1.0), |c| number(table, c, row));
        let label = |c: usize| table.columns[c].label(row).map(|l| clean(&l));
        let (Some(a), Some(b), Some(v)) = (label(from), label(to), v) else {
            blank += 1;
            continue;
        };
        if v <= 0.0 {
            below += 1;
            continue;
        }
        let mut of = |name: String| {
            *index.entry(name.clone()).or_insert_with(|| {
                names.push(name);
                names.len() - 1
            })
        };
        let (a, b) = (of(a), of(b));
        if a == b {
            own += 1;
            continue;
        }
        let key = (a.min(b), a.max(b));
        let next = links.len();
        let i = *place.entry(key).or_insert(next);
        if i == next {
            links.push((key.0, key.1, 0.0));
        }
        links[i].2 = tidy(links[i].2 + v);
    }
    if links.is_empty() {
        return Err(Error::new("no links to draw").hint("every row needs two different names, and an amount above 0 where there is one"));
    }

    // The names with the most links, where there are too many for all.
    let all_names = names.len();
    let all_links = links.len();
    let degree = |n: usize, links: &[(usize, usize, f64)]| {
        let mut d = vec![(0usize, 0.0f64); n];
        for l in links {
            for i in [l.0, l.1] {
                d[i] = (d[i].0 + 1, d[i].1 + l.2);
            }
        }
        d
    };
    let everywhere = degree(all_names, &links);
    let mut rank: Vec<usize> = (0..all_names).collect();
    rank.sort_by(|&a, &b| everywhere[b].0.cmp(&everywhere[a].0).then(everywhere[b].1.total_cmp(&everywhere[a].1)).then(names[a].cmp(&names[b])));
    let (first, first_links) = (names[rank[0]].clone(), everywhere[rank[0]].0);
    let next_links = rank.get(1).map_or(0, |&i| everywhere[i].0);
    let most = opts.top.unwrap_or(DEFAULT_TOP).max(2);
    if all_names > most {
        let mut new = vec![usize::MAX; all_names];
        rank[..most].iter().enumerate().for_each(|(k, &i)| new[i] = k);
        names = rank[..most].iter().map(|&i| names[i].clone()).collect();
        links = links.iter().map(|l| (new[l.0], new[l.1], l.2)).filter(|l| l.0 < most && l.1 < most).collect();
    }
    let n = names.len();
    let held = degree(n, &links);

    // From several circles, the layout with the fewest crossings.
    let d = steps(n, &links);
    let mut around: Vec<usize> = (0..n).collect();
    around.sort_by(|&a, &b| d[a].total_cmp(&d[b]).then(a.cmp(&b)));
    let mut walk = Vec::new();
    let mut seen = vec![false; n];
    for start in 0..n {
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            walk.push(i);
            stack.extend((0..n).rev().filter(|&j| d[i * n + j] == 1.0 && !seen[j]));
        }
    }
    let at = [(0..n).collect::<Vec<_>>(), around, walk]
        .iter()
        .map(|order| placed(n, &d, order))
        .min_by_key(|at| crossings(at, &links))
        .unwrap_or_default();
    let crossed = crossings(&at, &links);
    let (group, quality) = groups(n, &links);
    // Colours by size of the group; none where the groups mean little.
    let mut sizes: Vec<(usize, usize)> = Vec::new();
    for &g in &group {
        match sizes.iter_mut().find(|s| s.0 == g) {
            Some(s) => s.1 += 1,
            None => sizes.push((g, 1)),
        }
    }
    sizes.sort_by_key(|s| std::cmp::Reverse(s.1));
    let told = quality >= 0.3 && sizes.len() > 1;
    let hue = |i: usize| match told {
        true => sizes.iter().position(|s| s.0 == group[i]).filter(|_| held[i].0 > 0).unwrap_or(SERIES_HUES).min(SERIES_HUES),
        false => 0,
    };

    let units = Units::of(table, strength, opts);
    let say = |v: f64| units.sign(&format_value(v));
    let mut notes = Vec::new();
    if strength.is_none() {
        notes.extend(unasked::note(table, &values, "-z"));
    }
    if all_names > n {
        notes.push(format!("the {} names with the most links, of {}, and {} of {} links", count(n), count(all_names), count(links.len()), count(all_links)));
    }
    if crossed > TANGLED {
        let z = strength.map_or(String::new(), |z| format!(" -z {}", clean(&table.columns[z].name)));
        notes.push(format!(
            "too tangled to follow every link ({} crossings): fewer names with --top, or trend heat -x {} -y {}{z}",
            count(crossed),
            clean(&table.columns[from].name),
            clean(&table.columns[to].name)
        ));
    }
    if told {
        notes.push("names of one colour are linked more among themselves than chance would have it".to_string());
    }
    if own > 0 {
        notes.push(format!("{} from a name to itself left out", many(own, "link", "links")));
    }
    if below > 0 {
        notes.push(format!("{} of 0 or less left out", many(below, "link", "links")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing name or value skipped", many(blank, "row", "rows")));
    }
    notes.extend(table.notes.iter().cloned());
    let title = opts.title.clone().unwrap_or_else(|| format!("Links from {} to {}", clean(&table.columns[from].name), clean(&table.columns[to].name)));
    let subtitle = vec![
        format!("{}, {}", many(all_names, "name", "names"), many(all_links, "link", "links")),
        "only the links count, not the places".to_string(),
    ];
    let strongest = links.iter().max_by(|a, b| a.2.total_cmp(&b.2)).copied();
    let varied = strongest.is_some_and(|s| links.iter().any(|l| l.2 != s.2));
    let summary = || {
        let mut said = match first_links > next_links {
            true => format!("{first} has the most links, {first_links}"),
            false => format!("{first} has {}, none has more", many(first_links, "link", "links")),
        };
        if let Some((a, b, v)) = strongest.filter(|_| varied) {
            said += &format!(", the strongest is {} and {} at {}", names[a], names[b], units.say(&format_value(v)));
        } else if told {
            said += &format!(", {} groups", sizes.iter().filter(|s| s.1 > 1).count());
        }
        said
    };

    let width = opts.width;
    let usual = (width / 4 + n / 4).clamp(12, 32);
    let h = rows_left(opts, &subtitle, &notes, usual).max(5);
    let w = width;
    let mut sheet = Sheet::new(&title, &subtitle, summary, h, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;

    // Turned so that it is widest across, then stretched to the plot.
    let middle = at.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / n as f64, m.1 + p.1 / n as f64));
    let (xx, yy, xy) = at.iter().fold((0.0, 0.0, 0.0), |s, p| {
        let (x, y) = (p.0 - middle.0, p.1 - middle.1);
        (s.0 + x * x, s.1 + y * y, s.2 + x * y)
    });
    let turn = 0.5 * (2.0 * xy).atan2(xx - yy);
    let at: Vec<Spot> = at
        .iter()
        .map(|p| {
            let (x, y) = (p.0 - middle.0, p.1 - middle.1);
            (x * turn.cos() + y * turn.sin(), y * turn.cos() - x * turn.sin())
        })
        .collect();
    let ends = |of: fn(&Spot) -> f64| at.iter().map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let ((x0, x1), (y0, y1)) = (ends(|p| p.0), ends(|p| p.1));
    let part = |v: f64, lo: f64, hi: f64| if hi - lo > 1e-9 { (v - lo) / (hi - lo) } else { 0.5 };
    // Room for a name at either side.
    let named = names.iter().map(|m| str_width(m)).max().unwrap_or(1).min(NAME).min(width / 5);
    let side = (named / 2 + 2).min(w / 4);
    // The names with the most links take their cell first; no two touch.
    let mut spots = vec![(0usize, 0usize); n];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(held[i].0));
    let mut used: Vec<(usize, usize)> = Vec::new();
    for &i in &order {
        let x = side as f64 + part(at[i].0, x0, x1) * (w - 1 - 2 * side) as f64;
        let y = 1.0 + part(at[i].1, y0, y1) * (h - 3) as f64;
        let free = |c: (usize, usize)| used.iter().all(|u| u.1.abs_diff(c.1) > 1 || u.0.abs_diff(c.0) > 3);
        let mut best = (f64::INFINITY, (x.round() as usize, y.round() as usize));
        for cy in 0..h {
            for cx in 1..w - 1 {
                // A row is as far as two columns.
                let off = (cx as f64 - x).powi(2) + (2.0 * (cy as f64 - y)).powi(2);
                if off < best.0 && free((cx, cy)) {
                    best = (off, (cx, cy));
                }
            }
        }
        spots[i] = best.1;
        used.push(best.1);
    }

    let mut lines = Pixels::new(w, h);
    let dot = |c: (usize, usize)| (c.0 * 2, c.1 * 4 + 1);
    for &(a, b, _) in &links {
        let shared = if group[a] == group[b] && told { hue(a) } else { SERIES_HUES };
        lines.line(dot(spots[a]), dot(spots[b]), shared);
    }
    lines.blit(canvas, 0, top);
    if opts.surface == Surface::Colour {
        paint_panel(canvas, (0, top), w, h, false);
    }
    // Names and marks stand on the panel, not on the card.
    let on_panel = |role: Role, hue: usize| match opts.surface {
        Surface::Colour => Role::Paint { fg: if hue < SERIES_HUES { Tone::Series(hue) } else { Tone::Text }, bg: Tone::Panel },
        Surface::Plain => role,
    };
    // A name beside its mark, where it covers the least.
    let mut covered = vec![0u8; w * h];
    for c in &spots {
        covered[c.1 * w + c.0] = 9;
    }
    for &i in &order {
        let (cx, cy) = spots[i];
        let name = truncate(&names[i], named);
        let long = str_width(&name);
        let mut best: Option<(usize, usize, usize)> = None;
        let over = |r: usize| ((cx + 1).saturating_sub(long / 2).max(1), r);
        let choices = [
            Some((cx + 2, cy)),
            (cx > long + 1).then(|| (cx - long - 1, cy)),
            (cy > 0).then(|| over(cy.saturating_sub(1))),
            Some(over(cy + 1)),
        ];
        for (k, (x, y)) in choices.into_iter().flatten().enumerate() {
            if y >= h || x + long >= w {
                continue;
            }
            let cost: usize = (x.saturating_sub(1)..(x + long + 1).min(w))
                .map(|c| {
                    let lined = ('\u{2801}'..='\u{28ff}').contains(&canvas.get(c, top + y).ch);
                    covered[y * w + c] as usize * 20 + usize::from(lined) * 2
                })
                .sum::<usize>()
                + k;
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, x, y));
            }
        }
        if let Some((_, x, y)) = best {
            canvas.text(x, top + y, &name, on_panel(Role::Label, hue(i)), Some(hue(i)));
            (x..x + long).for_each(|c| covered[y * w + c] = 9);
        }
    }
    for (i, &(cx, cy)) in spots.iter().enumerate() {
        canvas.put(cx, top + cy, '●', on_panel(Role::Mark, hue(i)), Some(hue(i)));
    }

    let mut stats = Vec::new();
    if opts.stats {
        for &i in order.iter().take(40) {
            let sum = if strength.is_some() { format!(", {} in all", full_grouped(tidy(held[i].1))) } else { String::new() };
            let of = if told { format!(", group {}", sizes.iter().position(|s| s.0 == group[i]).unwrap_or(0) + 1) } else { String::new() };
            stats.push(format!("{}: {}{sum}{of}", names[i], many(held[i].0, "link", "links")));
        }
        let mut strong = links.clone();
        strong.sort_by(|a, b| b.2.total_cmp(&a.2));
        for l in strong.iter().take(if varied { 20 } else { 0 }) {
            stats.push(format!("{} – {}: {}", names[l.0], names[l.1], say(l.2)));
        }
        stats.push(format!("{} crossings, modularity {quality:.3}", count(crossed)));
    }
    Ok(sheet.done(stats, opts))
}
