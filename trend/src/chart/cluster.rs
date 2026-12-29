//! `trend cluster`: which rows are alike. A tree joins the nearest rows first
//! (average linkage over standardised columns); beside it stand the values,
//! coloured by how far each lies from its column's mean.

use super::forms::{clean, columns_here, count, joined, many, number, numeric, of_kind, rows_left, Ask, Ramp, Sheet};
use super::Options;
use crate::canvas::Role;
use crate::data::{numbering, Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped};
use crate::width::{str_width, truncate};

const DEFAULT_TOP: usize = 40;
/// Every pair of rows has a distance: beyond this many, some are taken.
const MOST_ROWS: usize = 1500;
const NAME: usize = 24;
/// The widths of a value's cell: with its number, and as a colour alone.
const CELLS: [usize; 4] = [9, 8, 7, 3];
/// Spreads from the mean at which the colours end.
const ENDS: f64 = 2.5;

/// A join of two branches. Ids below the number of rows are rows, the others
/// the joins before it.
#[derive(Debug, Clone, Copy)]
struct Join {
    a: usize,
    b: usize,
    at: f64,
    size: usize,
}

/// Average linkage (UPGMA) by chains of nearest neighbours.
fn joins(rows: &[Vec<f64>]) -> Vec<Join> {
    let n = rows.len();
    let mut d = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..i {
            let v = rows[i].iter().zip(&rows[j]).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt();
            d[i * n + j] = v;
            d[j * n + i] = v;
        }
    }
    let mut size = vec![1usize; n];
    let mut found: Vec<(f64, usize, usize)> = Vec::with_capacity(n.saturating_sub(1));
    let mut chain: Vec<usize> = Vec::new();
    while found.len() + 1 < n {
        if chain.is_empty() {
            chain.extend((0..n).find(|&i| size[i] > 0));
        }
        let a = chain[chain.len() - 1];
        let before = chain.len().checked_sub(2).map(|i| chain[i]);
        // The one before wins a tie, so that a chain ends.
        let mut near = before;
        for j in (0..n).filter(|&j| j != a && size[j] > 0) {
            if near.is_none_or(|b| d[a * n + j] < d[a * n + b]) {
                near = Some(j);
            }
        }
        let Some(b) = near else { break };
        if Some(b) != before {
            chain.push(b);
            continue;
        }
        chain.truncate(chain.len() - 2);
        found.push((d[a * n + b], a.min(b), a.max(b)));
        let (na, nb) = (size[a] as f64, size[b] as f64);
        let (keep, gone) = (a.min(b), a.max(b));
        for k in (0..n).filter(|&k| k != a && k != b && size[k] > 0) {
            let v = (na * d[a * n + k] + nb * d[b * n + k]) / (na + nb);
            d[keep * n + k] = v;
            d[k * n + keep] = v;
        }
        size[keep] += size[gone];
        size[gone] = 0;
    }
    // In the order of their height, each naming what it joins.
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut up: Vec<usize> = (0..n).collect();
    let mut id: Vec<usize> = (0..n).collect();
    let mut sizes = vec![1usize; n];
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut out = Vec::with_capacity(found.len());
    for (k, (at, a, b)) in found.into_iter().enumerate() {
        let (a, b) = (root(&mut up, a), root(&mut up, b));
        // The larger branch stands first.
        let (a, b) = if (sizes[b], id[a]) > (sizes[a], id[b]) { (b, a) } else { (a, b) };
        sizes[a] += sizes[b];
        up[b] = a;
        out.push(Join { a: id[a], b: id[b], at, size: sizes[a] });
        id[a] = n + k;
    }
    out
}

/// Into how many groups the tree parts most clearly: where the next join is
/// the longest step. Two to eight; none for fewer than four rows.
fn parted(joins: &[Join]) -> Option<usize> {
    let n = joins.len() + 1;
    if n < 4 {
        return None;
    }
    let step = |k: usize| joins[n - k].at - joins[n - k - 1].at;
    let best = (2..=8.min(n - 2)).max_by(|&a, &b| step(a).total_cmp(&step(b)).then(b.cmp(&a)))?;
    (step(best) > 0.0).then_some(best)
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if let Some((flag, _)) = [("-z", ask.z), ("--by", ask.by)].into_iter().find(|f| f.1.is_some()) {
        return Err(Error::new(format!("{flag} does not work with cluster"))
            .hint("-x names the rows, -y a,b,c the columns that say how alike they are"));
    }
    let names = ask.x.or_else(|| of_kind(table, Kind::Text, &ask.ys).first().copied());
    let mut notes = Vec::new();
    let columns: Vec<usize> = if ask.ys.is_empty() {
        let mut all = of_kind(table, Kind::Number, &names.into_iter().collect::<Vec<_>>());
        all.sort_unstable();
        all.retain(|&c| numbering(&table.columns[c]).is_none());
        all
    } else {
        ask.ys.iter().map(|&y| numeric(table, y, "-y")).collect::<Result<_>>()?
    };
    if columns.is_empty() {
        return Err(Error::new("cluster needs columns of numbers").hint("trend cluster FILE -x NAME -y a,b,c").hint(columns_here(table)));
    }
    let mut rows: Vec<(String, Vec<f64>)> = Vec::new();
    let mut blank = 0;
    for row in 0..table.row_count {
        let values: Option<Vec<f64>> = columns.iter().map(|&c| number(table, c, row)).collect();
        let Some(values) = values else {
            blank += 1;
            continue;
        };
        let name = names.map_or(Some(format!("row {}", row + 1)), |c| table.columns[c].label(row));
        rows.push((clean(&name.unwrap_or_else(|| "no name".to_string())), values));
    }
    if rows.len() < 2 {
        return Err(Error::new(format!("cluster needs two rows with every value, found {}", rows.len())).hint(columns_here(table)));
    }
    let given = rows.len();
    if given > MOST_ROWS {
        let mut i = 0;
        let mut kept = 0;
        rows.retain(|_| {
            let keep = i * MOST_ROWS / given >= kept && kept < MOST_ROWS;
            i += 1;
            kept += usize::from(keep);
            keep
        });
        notes.push(format!("{} of {} rows, evenly spaced: every pair is compared", count(rows.len()), count(given)));
    }
    // Every column on a scale of its own: mean 0, spread 1.
    let n = rows.len();
    let scales: Vec<(f64, f64)> = (0..columns.len())
        .map(|c| {
            let mean = rows.iter().map(|r| r.1[c] / n as f64).sum::<f64>();
            let most = rows.iter().map(|r| (r.1[c] - mean).abs()).fold(0.0, f64::max);
            let square = |v: f64| if most > 0.0 { (v / most).powi(2) } else { 0.0 };
            (mean, most * (rows.iter().map(|r| square(r.1[c] - mean)).sum::<f64>() / n as f64).sqrt())
        })
        .collect();
    let standard = |c: usize, v: f64| {
        let (mean, spread) = scales[c];
        if spread > 1e-12 * mean.abs() { (v - mean) / spread } else { 0.0 }
    };
    let flat: Vec<String> = (0..columns.len())
        .filter(|&c| rows.iter().all(|r| r.1[c] == rows[0].1[c]))
        .map(|c| clean(&table.columns[columns[c]].name))
        .collect();
    if flat.len() == columns.len() {
        return Err(Error::new("nothing to tell the rows apart: every column holds one value throughout").hint(columns_here(table)));
    }
    let placed: Vec<Vec<f64>> = rows.iter().map(|r| r.1.iter().enumerate().map(|(c, v)| standard(c, *v)).collect()).collect();
    let tree = joins(&placed);
    let groups = parted(&tree);

    // Rows below a node, in the order they stand.
    let below = |node: usize| -> Vec<usize> {
        let (mut stack, mut out) = (vec![node], Vec::new());
        while let Some(i) = stack.pop() {
            match i.checked_sub(n) {
                None => out.push(i),
                Some(j) => stack.extend([tree[j].b, tree[j].a]),
            }
        }
        out
    };
    // The branches left when the last `k - 1` joins are undone.
    let branches = |k: usize| -> Vec<usize> {
        let first = 2 * n - 1 - (k - 1);
        let (mut stack, mut out) = (vec![2 * n - 2], Vec::new());
        while let Some(i) = stack.pop() {
            if i >= first && i >= n {
                stack.extend([tree[i - n].b, tree[i - n].a]);
            } else {
                out.push(i);
            }
        }
        out
    };
    if !flat.is_empty() {
        notes.push(format!("one value throughout, tells nothing: {}", flat.join(", ")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value left out", many(blank, "row", "rows")));
    }
    let most = opts.top.unwrap_or(DEFAULT_TOP).clamp(2, n.max(2));
    let most = most.min(rows_left(opts, &[String::new()], &[String::new()], usize::MAX).saturating_sub(4).max(2)).min(n);
    let leaves = branches(most);
    if most < n {
        notes.push(format!("the tree is cut at {}: \"+3\" stands for 3 more rows like that one, the numbers are means", many(most, "branch", "branches")));
    }

    let width = opts.width;
    let what = names.map_or("rows".to_string(), |c| clean(&table.columns[c].name));
    let title = opts.title.clone().unwrap_or_else(|| format!("Which {what} are alike"));
    let subtitle = vec![
        format!("{} by {}", many(n, "row", "rows"), many(columns.len(), "column", "columns")),
        "the further left two join, the less alike".to_string(),
    ];
    let members: Vec<Vec<usize>> = groups.map_or(Vec::new(), |k| branches(k).into_iter().map(below).collect());
    // What sets a group apart: the column in which it lies furthest off.
    let marked = |g: &[usize]| {
        let mean = |c: usize| g.iter().map(|&r| placed[r][c]).sum::<f64>() / g.len() as f64;
        let c = (0..columns.len()).max_by(|&a, &b| mean(a).abs().total_cmp(&mean(b).abs())).unwrap_or(0);
        (c, mean(c))
    };
    let summary = || {
        let near = tree.first().filter(|j| j.a < n && j.b < n).map(|j| format!("{} and {} are most alike", rows[j.a].0, rows[j.b].0));
        if members.is_empty() {
            return near.unwrap_or_default();
        }
        if let (2, Some(alone)) = (members.len(), members.iter().find(|m| m.len() == 1)) {
            let rest = near.map_or(String::new(), |n| format!(", {n}"));
            return format!("{} stands apart from the other {}{rest}", rows[alone[0]].0, count(n - 1));
        }
        let mut sizes: Vec<usize> = members.iter().map(Vec::len).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        let sizes: Vec<String> = sizes.iter().map(|s| count(*s)).collect();
        let last = sizes.len() - 1;
        format!("{} groups, of {} and {} rows{}", members.len(), sizes[..last].join(", "), sizes[last], near.map_or(String::new(), |n| format!(", {n}")))
    };

    let labels: Vec<(String, String)> = leaves
        .iter()
        .map(|&l| {
            let held = below(l);
            (rows[held[0]].0.clone(), if held.len() > 1 { format!(" +{}", count(held.len() - 1)) } else { String::new() })
        })
        .collect();
    let named = labels.iter().map(|l| str_width(&l.0) + str_width(&l.1)).max().unwrap_or(1).min(NAME).min(width / 4);
    let least_tree = (width / 5).max(8);
    let room = width.saturating_sub(least_tree + 1 + named + 1);
    let cell = CELLS.into_iter().find(|c| c * columns.len() <= room).unwrap_or(3);
    let shown = columns.len().min(room / cell);
    if shown < columns.len() {
        notes.push(format!("the tree is of all columns, the values of the first {shown} are shown"));
    }
    notes.extend(table.notes.iter().cloned());
    let beside = shown * cell;
    let wide = (width - beside - named - 2).min(width / 2).max(4);

    let mut sheet = Sheet::new(&title, &subtitle, summary, most + 3, notes, opts);
    let top = sheet.top + 1;
    let canvas = &mut sheet.canvas;
    let colour = opts.surface == Surface::Colour;
    let far = tree.last().map_or(1.0, |j| j.at).max(1e-300);
    // Which lines leave each cell: up, down, left, right; and their group.
    let mut lines = vec![([false; 4], None::<usize>); wide * most];
    let group_of = |node: usize| -> Option<usize> {
        let one = below(node);
        members.iter().position(|m| m.len() >= one.len() && m.contains(&one[0])).filter(|_| one.len() <= n)
    };
    let mut spot: std::collections::HashMap<usize, (usize, usize)> = std::collections::HashMap::new();
    leaves.iter().enumerate().for_each(|(r, &l)| {
        spot.insert(l, (wide - 1, r));
    });
    for (j, join) in tree.iter().enumerate() {
        let (Some(&a), Some(&b)) = (spot.get(&join.a), spot.get(&join.b)) else { continue };
        let ideal = ((1.0 - join.at / far) * (wide - 1) as f64).round() as usize;
        // A cell before both, as long as there is one.
        let x = ideal.min(a.0.min(b.0).saturating_sub(1));
        let hue = group_of(n + j);
        for (from, row) in [a, b] {
            let own = hue.or(group_of(if (from, row) == a { join.a } else { join.b }));
            for c in x..=from {
                let cell = &mut lines[row * wide + c];
                cell.0[2] |= c > x;
                cell.0[3] |= c < from || from == wide - 1;
                cell.1 = if c == x { hue } else { own };
            }
        }
        let (first, last) = (a.1.min(b.1), a.1.max(b.1));
        for r in first..=last {
            let cell = &mut lines[r * wide + x];
            cell.0[0] |= r > first;
            cell.0[1] |= r < last;
            cell.1 = hue;
        }
        spot.insert(n + j, (x, (first + last) / 2));
    }
    for (i, (l, hue)) in lines.iter().enumerate().filter(|l| l.1 .0.iter().any(|b| *b)) {
        let role = if hue.is_some() { Role::Mark } else { Role::Subtitle };
        canvas.put(i % wide, top + i / wide, joined(l[0], l[1], l[2], l[3]), role, *hue);
    }

    let ramp = Ramp::between(-ENDS, ENDS, ask.ascii);
    let start = wide + 1 + named + 1;
    let value = |row: usize, c: usize| rows[row].1[c];
    for (c, &column) in columns[..shown].iter().enumerate() {
        let name = truncate(&clean(&table.columns[column].name), cell - 1);
        canvas.text(start + c * cell + (cell - str_width(&name)) / 2, top - 1, &name, Role::TickLabel, None);
    }
    for (r, (&leaf, (name, more))) in leaves.iter().zip(&labels).enumerate() {
        let held = below(leaf);
        let y = top + r;
        let name = truncate(name, named.saturating_sub(str_width(more)).max(1));
        canvas.text(wide + 1, y, &name, Role::Label, group_of(leaf));
        canvas.text(wide + 1 + str_width(&name), y, more, Role::Subtitle, None);
        for c in 0..shown {
            let mean = held.iter().map(|&i| value(i, c) / held.len() as f64).sum::<f64>();
            let off = standard(c, mean);
            let text = if cell > 3 { short(mean, cell - 1) } else { String::new() };
            let at = (start + c * cell, y);
            match colour {
                true => ramp.fill(canvas, at, cell, if off.abs() < 0.05 { 0 } else { ramp.step(off) }, &text),
                false if cell > 3 => canvas.text(at.0 + cell - 1 - str_width(&text), y, &text, Role::Label, None),
                false => {
                    let sign = match off {
                        v if v >= 1.5 => "++",
                        v if v >= 0.5 => "+",
                        v if v <= -1.5 => "--",
                        v if v <= -0.5 => "-",
                        _ => "·",
                    };
                    canvas.text(at.0, y, sign, Role::Label, None);
                }
            }
        }
    }
    // Under the tree how far apart, under the values what the colours say.
    let row = top + most;
    let far_said = format_value(derived((far * 100.0).round() / 100.0));
    canvas.text(0, row, &far_said, Role::TickLabel, None);
    canvas.text(wide - 1, row, "0", Role::TickLabel, None);
    if wide > str_width(&far_said) + 12 {
        canvas.text(str_width(&far_said) + 1 + (wide - str_width(&far_said) - 11) / 2, row, "distance", Role::TickLabel, None);
    }
    if colour {
        let from = start.min(width.saturating_sub(34));
        ramp.key(canvas, (from, row + 1), 30, &|v| format!("{}{}", if v > 0.0 { "+" } else { "−" }, v.abs()));
        let said = "colours: spreads from the column's mean";
        let said = if str_width(said) < from { said } else { "spreads" };
        canvas.text(from.saturating_sub(str_width(said) + 2), row + 1, said, Role::TickLabel, None);
    } else if cell == 3 {
        canvas.text(0, row + 1, "+ over, - under the column's mean by half a spread, ++ and -- by 1.5", Role::TickLabel, None);
    }

    let mut stats = Vec::new();
    if opts.stats {
        for (i, g) in members.iter().enumerate() {
            let (c, off) = marked(g);
            let said: Vec<&str> = g.iter().take(12).map(|&r| rows[r].0.as_str()).collect();
            let more = if g.len() > 12 { format!(" and {} more", count(g.len() - 12)) } else { String::new() };
            stats.push(format!("group {}: {}, {} {} by {:.2} spreads: {}{more}", i + 1, many(g.len(), "row", "rows"), clean(&table.columns[columns[c]].name), if off > 0.0 { "over the mean" } else { "under the mean" }, off.abs(), said.join(", ")));
        }
        for j in tree.iter().rev().take(20) {
            let first = |id: usize| rows[below(id)[0]].0.clone();
            let of = |id: usize| if id < n { String::new() } else { format!(" +{}", tree[id - n].size - 1) };
            stats.push(format!("joined at {}: {}{} and {}{}", full_grouped(derived(j.at)), first(j.a), of(j.a), first(j.b), of(j.b)));
        }
        if tree.len() > 20 {
            stats.push(format!("and {} nearer joins", count(tree.len() - 20)));
        }
    }
    Ok(sheet.done(stats, opts))
}

/// A number in at most `room` cells.
fn short(v: f64, room: usize) -> String {
    for digits in (1..=4).rev() {
        let held: f64 = format!("{v:.*e}", digits - 1).parse().unwrap_or(v);
        let text = format_value(held);
        if str_width(&text) <= room {
            return text;
        }
    }
    String::new()
}
