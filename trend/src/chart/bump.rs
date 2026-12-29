//! `trend bump`: who stands where, and who passed whom. A line per name over
//! the periods, at its rank; the ranks are worked out of the values, or given.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, many, number, numeric, of_kind, Ask, Sheet, Units};
use super::{paint_panel, unasked, Better, End, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::Hits;
use crate::num::{full_grouped, tidy};
use crate::scale::{full_date, month_day, month_year, Grain};
use crate::time::{DateTime, Zone};
use crate::width::{str_width, truncate};

const DEFAULT_TOP: usize = 12;
const NAME: usize = 22;
/// Cells from one period to the next.
const LEAST_GAP: usize = 5;

/// The periods as they are written under the plot, in order.
fn periods(table: &Table, x: usize, opts: &Options) -> (Vec<Option<usize>>, Vec<String>) {
    let column = &table.columns[x];
    let mut keys: Vec<(f64, usize)> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut of = Vec::with_capacity(table.row_count);
    let naive = column.values.iter().any(|v| matches!(v, Value::Time { naive: true, .. }));
    let zone = if naive { Zone::Utc } else { opts.zone.clone() };
    for row in 0..table.row_count {
        let Some(label) = column.label(row) else {
            of.push(None);
            continue;
        };
        let next = keys.len();
        let at = *seen.entry(label.clone()).or_insert(next);
        if at == next {
            // Times and numbers in their order, names in the file's.
            let key = match column.values[row] {
                Value::Num(v) => v,
                Value::Time { ms, .. } => zone.wall_ms(ms) as f64,
                _ => next as f64,
            };
            keys.push((key, next));
            texts.push(clean(&label));
        }
        of.push(Some(at));
    }
    let mut order = keys.clone();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut place = vec![0; keys.len()];
    order.iter().enumerate().for_each(|(i, k)| place[k.1] = i);
    let mut said: Vec<String> = order.iter().map(|k| texts[k.1].clone()).collect();
    if column.kind == Kind::Time {
        let grain = Grain::of(keys.iter().map(|k| k.0 as i64), &Zone::Utc);
        let mut year = None;
        for (text, key) in said.iter_mut().zip(&order) {
            let d = DateTime::from_ms(key.0 as i64);
            let turn = year.replace(d.year) != Some(d.year);
            *text = match grain {
                Grain::Year => d.year.to_string(),
                Grain::Month if turn => month_year(&d),
                Grain::Month => crate::time::MONTHS[d.month as usize - 1].to_string(),
                Grain::Day if turn => full_date(&d),
                Grain::Day => month_day(&d),
                _ => format!("{} {:02}:{:02}", month_day(&d), d.hour, d.minute),
            };
        }
    }
    (of.into_iter().map(|o| o.map(|o| place[o])).collect(), said)
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let need = || Error::new("bump needs names, periods and values").hint("trend bump FILE -x PERIOD --by NAME -y VALUE").hint(columns_here(table));
    let kind = |k: Kind, skip: &[usize]| of_kind(table, k, skip).first().copied();
    let y = match ask.ys[..] {
        [] => ask.z,
        [y] => Some(y),
        _ => return Err(Error::new("bump ranks by one column").hint("keep one -y, and name the lines with --by")),
    };
    let taken: Vec<usize> = [ask.x, ask.by, y].into_iter().flatten().collect();
    let year = || (0..table.columns.len()).find(|&i| !taken.contains(&i) && crate::data::year_name(&table.columns[i].name));
    let x = ask.x.or_else(|| kind(Kind::Time, &taken)).or_else(year).or_else(|| {
        // Two columns of names: the periods come first.
        let texts = of_kind(table, Kind::Text, &taken);
        (texts.len() >= 2 || ask.by.is_some()).then(|| texts.first().copied()).flatten()
    });
    let x = x.or_else(|| kind(Kind::Number, &taken).filter(|_| of_kind(table, Kind::Number, &taken).len() > usize::from(y.is_none())));
    let x = x.ok_or_else(need)?;
    let by = ask.by.or_else(|| kind(Kind::Text, &[x, y.unwrap_or(x)])).ok_or_else(need)?;
    let (period, labels) = periods(table, x, opts);
    let y = match y {
        Some(y) => y,
        None => {
            let mut open = unasked::open(table, &[x, by]);
            if open.is_empty() {
                open.extend(kind(Kind::Number, &[x, by]));
            }
            let place = |(row, p): (usize, &Option<usize>)| Some((*p.as_ref()?, table.columns[by].label(row)?));
            let shared = unasked::meet(period.iter().enumerate().filter_map(place));
            let value = unasked::value(table, &open, shared, None, "-y", opts)?;
            value.ok_or_else(|| if open.is_empty() { need() } else { unasked::refused(table, &open, ("bump", "a name and period"), "-y") })?
        }
    };
    numeric(table, y, "-y")?;

    let y_name = clean(&table.columns[y].name);
    let words: Vec<String> = y_name.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    let ranked = ["rank", "ranking", "position", "place", "standing"].iter().any(|w| words.iter().any(|h| h == w));
    let low_first = ranked && opts.better.is_none() || opts.better == Some(Better::Lower) || opts.lead == Some(End::Lowest);

    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut held: Vec<HashMap<usize, (f64, usize)>> = vec![HashMap::new(); labels.len()];
    // The rows of each name in each period.
    let mut behind: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut blank = 0;
    for (row, period) in period.iter().enumerate() {
        let (Some(p), Some(name), Some(v)) = (*period, table.columns[by].label(row), number(table, y, row)) else {
            blank += 1;
            continue;
        };
        let name = clean(&name);
        let next = names.len();
        let i = *index.entry(name.clone()).or_insert(next);
        if i == next {
            names.push(name);
        }
        let cell = held[p].entry(i).or_insert((0.0, 0));
        *cell = (cell.0 + v, cell.1 + 1);
        behind.entry((i, p)).or_default().push(row);
    }
    if names.is_empty() {
        return Err(Error::new("no values to plot").hint("check that -x, --by and -y name the right columns"));
    }
    let shared = held.iter().flat_map(|h| h.values()).any(|c| c.1 > 1);
    let mean = ranked || super::bar::averaged_by_name(&table.columns[y], opts);
    // The rank of every name in every period; equal values share one.
    let mut ranks: Vec<Vec<Option<usize>>> = vec![vec![None; labels.len()]; names.len()];
    let mut values: Vec<Vec<Option<f64>>> = vec![vec![None; labels.len()]; names.len()];
    let mut tied = 0;
    let mut row_of: Vec<Vec<Option<usize>>> = ranks.clone();
    for (p, cells) in held.iter().enumerate() {
        let mut order: Vec<(f64, usize)> =
            cells.iter().map(|(&i, &(sum, n))| (if mean { sum / n as f64 } else { tidy(sum) }, i)).collect();
        // Among equals the one that stood higher before stays higher.
        let before = |i: usize| (0..p).rev().find_map(|q| row_of[i][q]).unwrap_or(usize::MAX);
        order.sort_by(|a, b| {
            let by_value = if low_first { a.0.total_cmp(&b.0) } else { b.0.total_cmp(&a.0) };
            by_value.then(before(a.1).cmp(&before(b.1))).then(names[a.1].cmp(&names[b.1]))
        });
        let mut rank = 0;
        let places: Vec<(usize, usize, f64)> = order
            .iter()
            .enumerate()
            .map(|(k, &(v, i))| {
                if k == 0 || v != order[k - 1].0 {
                    rank = k + 1;
                } else {
                    tied += 1;
                }
                (i, rank, v)
            })
            .collect();
        for (k, (i, rank, v)) in places.into_iter().enumerate() {
            ranks[i][p] = Some(rank);
            row_of[i][p] = Some(k + 1);
            values[i][p] = Some(v);
        }
    }

    // The names that stand highest at the end, then those that were there.
    let last = labels.len() - 1;
    let mut order: Vec<usize> = (0..names.len()).collect();
    let final_place = |i: usize| row_of[i].iter().enumerate().rev().find_map(|(p, r)| r.map(|r| (last - p, r))).unwrap_or((usize::MAX, 0));
    order.sort_by_key(|&i| final_place(i));
    let deepest = row_of.iter().flatten().flatten().copied().max().unwrap_or(1);
    let room = opts.height.map_or(usize::MAX, |h| h.saturating_sub(9).max(2));
    let shown = opts.top.unwrap_or(DEFAULT_TOP).min(deepest).min(room);
    let drawn: Vec<usize> = order.iter().copied().filter(|&i| row_of[i].iter().flatten().any(|&r| r <= shown)).collect();
    // Two rows to a rank where that stays short.
    let tall = if shown <= DEFAULT_TOP && opts.height.is_none_or(|h| h >= shown * 2 + 9) { 2 } else { 1 };

    let digits = count(shown).len();
    let width = opts.width;
    let name_cells = |limit: usize| drawn.iter().map(|&i| str_width(&names[i])).max().unwrap_or(0).min(limit);
    let named = name_cells((width / 5).clamp(6, NAME));
    // Left the names as they began, right as they end with how far they moved.
    let both = width >= 60;
    let left = digits + 1 + if both { named + 1 } else { 0 };
    let right = 1 + digits + 1 + named + 5;
    let w = width.saturating_sub(left + right).max(4);
    // Lines need cells to change places in: else every second period is
    // drawn, or every third, counted back from the last.
    let every = (1..=last.max(1)).find(|e| (last.div_ceil(*e)) * LEAST_GAP < w).unwrap_or(last.max(1));
    let mut at: Vec<usize> = (0..=last).rev().step_by(every).collect();
    if at.last() != Some(&0) {
        at.push(0);
    }
    at.reverse();

    let mut notes = Vec::new();
    if every > 1 {
        let nth = match every {
            2 => "2nd".to_string(),
            3 => "3rd".to_string(),
            n => format!("{n}th"),
        };
        notes.push(format!("every {nth} of {} periods is drawn, and the first", count(labels.len())));
    }
    if names.len() > shown {
        notes.push(format!("the first {} places of {}; a line that leaves them ends", count(shown), many(names.len(), "name", "names")));
    }
    if drawn.len() > crate::theme::SERIES_HUES && opts.surface == Surface::Colour {
        notes.push(format!("the {} that end highest have a colour of their own", crate::theme::SERIES_HUES));
    }
    if tied > 0 {
        notes.push("equal values stand in the order they had before".to_string());
    }
    if shared {
        notes.push(format!("several rows for a name and period: {}", if mean { "averaged" } else { "added up" }));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    notes.extend(table.notes.iter().cloned());

    let by_name = clean(&table.columns[by].name);
    let title = opts.title.clone().unwrap_or_else(|| match ranked {
        true => format!("{by_name} by {y_name}"),
        false => format!("Rank of {by_name} by {y_name}"),
    });
    let first_place = match (ranked, low_first) {
        (true, true) => "1 is the first place".to_string(),
        (_, true) => format!("1 has the lowest {y_name}"),
        (_, false) => format!("1 has the highest {y_name}"),
    };
    // A bare number says what it counts: week 11.
    let of_x = match table.columns[x].kind {
        Kind::Number if !crate::data::year_name(&table.columns[x].name) => format!("{} ", clean(&table.columns[x].name)),
        _ => String::new(),
    };
    let span = match labels.len() {
        1 => format!("{of_x}{}", labels[0]),
        _ => {
            let ends = periods_ends(table, x, &labels, opts);
            format!("{of_x}{} – {}", ends.0, ends.1)
        }
    };
    let subtitle = vec![first_place, span];
    let moved = |i: usize| -> Option<i64> {
        let mut at = ranks[i].iter().flatten();
        let first = *at.next()?;
        Some(first as i64 - *at.next_back()? as i64)
    };
    let summary = || {
        // Only names there at both ends are said to have risen.
        let whole = |i: &&usize| ranks[**i][0].is_some() && ranks[**i][last].is_some();
        let top = order.first().copied().filter(|&i| ranks[i][last] == Some(1));
        let Some(top) = top else { return String::new() };
        let reign = (0..=last).rev().take_while(|&p| ranks[top][p] == Some(1)).count();
        let mut said = match reign {
            n if n == labels.len() && n > 1 => format!("{} is first throughout", names[top]),
            1 => format!("{} ends first", names[top]),
            n => format!("{} is first since {of_x}{}", names[top], labels[last + 1 - n]),
        };
        let mut movers: Vec<(i64, usize)> = order.iter().filter(whole).filter_map(|&i| Some((moved(i)?, i))).collect();
        movers.sort_by_key(|m| (-m.0, m.1));
        let place = |i: usize| format!("from {} to {}", ranks[i][0].unwrap_or(0), ranks[i][last].unwrap_or(0));
        if let Some(&(_, i)) = movers.first().filter(|m| m.0 > 0) {
            said += &format!(", {} rose most, {}", names[i], place(i));
        }
        if let Some(&(_, i)) = movers.last().filter(|m| m.0 < 0) {
            let more = format!(", {} fell most, {}", names[i], place(i));
            if str_width(&said) + str_width(&more) <= super::HEADLINE {
                said += &more;
            }
        }
        said
    };

    let h = shown * tall;
    let mut sheet = Sheet::new(&title, &subtitle, summary, h + 1, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let steps = at.len() - 1;
    let column = |k: usize| if steps > 0 { ((k * (w - 1)) as f64 / steps as f64).round() as usize } else { w / 2 };
    let row = |place: usize| (place - 1) * tall + (tall - 1) / 2;
    let inside = |i: usize, p: usize| row_of[i][p].filter(|r| *r <= shown);
    // A line runs level, changes its row in one column, and runs on. Lines
    // that change rows past each other do it in columns of their own.
    let mut turns = Vec::new();
    for k in 0..steps {
        let (x0, x1) = (column(k), column(k + 1));
        let mut lanes: Vec<(usize, usize, usize)> = Vec::new();
        for (s, &i) in drawn.iter().enumerate() {
            let (Some(a), Some(b)) = (inside(i, at[k]), inside(i, at[k + 1])) else { continue };
            let (a, b) = (row(a), row(b));
            if a == b {
                (x0..=x1).for_each(|x| canvas.put(left + x, top + a, '─', Role::Mark, Some(s)));
                continue;
            }
            let (low, high) = (a.min(b), a.max(b));
            let free = |x: usize| lanes.iter().all(|l| l.0 != x || l.2 < low || l.1 > high);
            let middle = (x0 + x1).div_ceil(2);
            let mut near: Vec<usize> = (x0 + 1..x1).collect();
            near.sort_by_key(|x| x.abs_diff(middle));
            let turn = near.iter().copied().find(|x| free(*x)).unwrap_or(middle);
            lanes.push((turn, low, high));
            (x0..turn).for_each(|x| canvas.put(left + x, top + a, '─', Role::Mark, Some(s)));
            (turn + 1..=x1).for_each(|x| canvas.put(left + x, top + b, '─', Role::Mark, Some(s)));
            turns.push((turn, a, b, s));
        }
    }
    for &(x, a, b, s) in turns.iter().rev() {
        (a.min(b) + 1..a.max(b)).for_each(|y| canvas.put(left + x, top + y, '│', Role::Mark, Some(s)));
        let (leave, arrive) = if b > a { ('╮', '╰') } else { ('╯', '╭') };
        canvas.put(left + x, top + a, leave, Role::Mark, Some(s));
        canvas.put(left + x, top + b, arrive, Role::Mark, Some(s));
    }
    // Only the dots are read out: a line between two stands for no row.
    let mut hits = Hits::new(w, h);
    let units = Units::of(table, Some(y), opts);
    for (s, &i) in drawn.iter().enumerate() {
        for (k, &p) in at.iter().enumerate() {
            if let Some(place) = inside(i, p) {
                canvas.put(left + column(k), top + row(place), '●', Role::Mark, Some(s));
                let rows = behind.remove(&(i, p)).unwrap_or_default();
                let when = rows.first().and_then(|&r| table.columns[x].label(r)).map_or(labels[p].clone(), |l| clean(&l));
                let others = (0..names.len()).filter(|&j| j != i && ranks[j][p] == ranks[i][p]).count();
                let tie = match others {
                    0 => String::new(),
                    n => format!(", tied with {n} more"),
                };
                let how = match (rows.len(), mean) {
                    (..2, _) => "",
                    (_, true) => "mean ",
                    (_, false) => "total ",
                };
                let value = values[i][p].map_or(String::new(), |v| units.sign(&full_grouped(crate::num::derived(v))));
                let said = format!(
                    "{} · {of_x}{when} · rank {}{tie} · {how}{y_name} {value}",
                    names[i], ranks[i][p].unwrap_or(place)
                );
                let hit = hits.add(said, rows);
                hits.put(column(k), row(place), hit);
            }
        }
    }
    canvas.lies_under((left, top, w, h), hits.summed_by(vec![y]).done());
    if opts.surface == Surface::Colour {
        paint_panel(canvas, (left, top), w, h, false);
    }
    for (s, &i) in drawn.iter().enumerate() {
        if let Some(place) = row_of[i][0].filter(|r| *r <= shown) {
            let y = top + row(place);
            let rank = ranks[i][0].unwrap_or(place).to_string();
            canvas.text(left - 1 - str_width(&rank), y, &rank, Role::TickLabel, None);
            if both {
                let name = truncate(&names[i], named);
                canvas.text(named - str_width(&name), y, &name, Role::Label, Some(s));
            }
        }
        if let Some(place) = row_of[i][last].filter(|r| *r <= shown) {
            let y = top + row(place);
            let rank = ranks[i][last].unwrap_or(place).to_string();
            let at = left + w + 1;
            canvas.text(at + digits - str_width(&rank), y, &rank, Role::TickLabel, None);
            let name = truncate(&names[i], named);
            canvas.text(at + digits + 1, y, &name, Role::Label, Some(s));
            let change = match moved(i).filter(|_| ranks[i][0].is_some() && last > 0) {
                Some(0) => "·".to_string(),
                Some(n) if n > 0 => format!("+{n}"),
                Some(n) => format!("−{}", -n),
                None if last > 0 => "new".to_string(),
                None => String::new(),
            };
            canvas.text(at + digits + 1 + named + 1, y, &change, Role::TickLabel, None);
        }
    }
    // The periods, the last one first, then as many as keep apart.
    let mut free = vec![true; width + 2];
    let axis = top + h;
    for k in std::iter::once(steps).chain([0]).chain(1..steps.max(1)) {
        let text = &labels[at[k]];
        let wide = str_width(text) + 1;
        let at = left + column(k);
        let from = if at + wide > width { continue } else { at };
        if (from.saturating_sub(2)..from + wide + 2).all(|c| free.get(c).copied().unwrap_or(true)) {
            canvas.put(from, axis, '│', Role::XTick, None);
            canvas.text(from + 1, axis, text, Role::XTick, None);
            (from..from + wide).for_each(|c| free[c] = false);
        }
    }

    let mut stats = Vec::new();
    if opts.stats {
        for &i in &drawn {
            let said: Vec<String> = (0..=last)
                .filter_map(|p| Some(format!("{} {}", labels[p], ranks[i][p].map(|r| match ranked {
                    true => format!("{r}"),
                    false => format!("{r} ({})", values[i][p].map_or(String::new(), |v| full_grouped(crate::num::derived(v)))),
                })?)))
                .collect();
            let more = said.len().saturating_sub(12);
            let tail = if more > 0 { format!("… {more} periods between … ") } else { String::new() };
            let kept = if more > 0 { format!("{}, {tail}{}", said[..6].join(", "), said[said.len() - 6..].join(", ")) } else { said.join(", ") };
            stats.push(format!("{}: {kept}", names[i]));
        }
    }
    Ok(sheet.done(stats, opts))
}

/// The first and last period in full.
fn periods_ends(table: &Table, x: usize, labels: &[String], opts: &Options) -> (String, String) {
    let ends = (labels[0].clone(), labels[labels.len() - 1].clone());
    if table.columns[x].kind != Kind::Time {
        return ends;
    }
    let at = |v: &Value| match v {
        Value::Time { ms, naive, .. } => Some(if *naive { *ms } else { opts.zone.wall_ms(*ms) }),
        _ => None,
    };
    let all: Vec<i64> = table.columns[x].values.iter().filter_map(at).collect();
    let (Some(a), Some(b)) = (all.iter().min(), all.iter().max()) else { return ends };
    let grain = Grain::of(all.iter().copied(), &Zone::Utc);
    let say = |ms: i64| {
        let d = DateTime::from_ms(ms);
        match grain {
            Grain::Year => d.year.to_string(),
            Grain::Month => month_year(&d),
            _ => full_date(&d),
        }
    };
    (say(*a), say(*b))
}
