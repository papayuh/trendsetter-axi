//! `trend waterfall`: how a start and its changes add up to an end. A bar
//! hangs where the one before it stopped; totals stand on zero.

use super::board::{Column, Key, Plan, Span};
use super::candle::tones;
use super::forms::{block, clean, count, many, number, numeric, of_kind, Ask, Units};
use super::{rows, unasked, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::Hits;
use crate::num::{derived, format_value, full_grouped, tidy};
use crate::theme::Tone;

const DEFAULT_TOP: usize = 40;
const LEFT: [char; 9] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];
/// Changes smaller than this part of the level are lost on an axis from zero.
const SMALL: f64 = 0.2;

#[derive(Debug, Clone)]
struct Step {
    name: String,
    from: f64,
    to: f64,
    total: bool,
    /// The rows of the file in it; none in a total that no row gives.
    rows: Vec<usize>,
}

/// Whether the first word of a name says that the row is a sum of those above.
fn says_total(name: &str) -> bool {
    let lower = name.to_lowercase();
    let first = lower.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("");
    ["total", "subtotal", "net", "end", "ending", "closing", "final", "sum", "result"].contains(&first)
}

fn says_start(name: &str) -> bool {
    let lower = name.to_lowercase();
    let first = lower.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("");
    ["start", "starting", "opening", "begin", "beginning", "initial", "previous", "base"].contains(&first)
}

/// `+120`, `−45`
fn signed(text: &str, v: f64) -> String {
    if v > 0.0 { format!("+{text}") } else { text.to_string() }
}

/// The column of names where none is named.
fn names_of(table: &Table, y: Option<usize>) -> Option<usize> {
    let kind = |k| (0..table.columns.len()).find(|&i| Some(i) != y && table.columns[i].kind == k && !table.columns[i].is_empty());
    kind(Kind::Text).or_else(|| kind(Kind::Time))
}

/// The column of changes where none is named: rows cannot be counted here.
fn unasked_changes(table: &Table, x: Option<usize>, opts: &Options) -> Result<Option<usize>> {
    let name = x.or_else(|| names_of(table, None));
    let mut open = unasked::open(table, &name.into_iter().collect::<Vec<_>>());
    if open.is_empty() {
        // Changes of 1, 2 and 3 look like a numbering; an id is never one.
        let all = of_kind(table, Kind::Number, &name.into_iter().collect::<Vec<_>>());
        open = all.into_iter().filter(|&c| crate::data::id_name(&table.columns[c].name).is_none()).take(1).collect();
    }
    let label = |row: usize| table.columns[name?].label(row).filter(|l| !says_total(l));
    let shared = unasked::meet((0..table.row_count).filter_map(label));
    match unasked::value(table, &open, shared, Some("a waterfall"), "-y", opts)? {
        None if !open.is_empty() => Err(unasked::refused(table, &open, ("waterfall", "a name"), "-y")),
        value => Ok(value),
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a waterfall").hint("one chart per name: --where COL=VALUE"));
    }
    let y = match ask.ys[..] {
        [] => match ask.z {
            Some(z) => Some(z),
            None => unasked_changes(table, ask.x, opts)?,
        },
        [y] => Some(y),
        _ => return Err(Error::new("a waterfall takes one column of changes").hint("keep one -y")),
    };
    let y = y.ok_or_else(|| Error::new("a waterfall needs a column of changes").hint(super::forms::columns_here(table)))?;
    numeric(table, y, "-y")?;
    let x = ask.x.or_else(|| names_of(table, Some(y)));

    let mut blank = 0;
    let mut given: Vec<(String, f64, Vec<usize>)> = Vec::new();
    let mut place: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for row in 0..table.row_count {
        let Some(v) = number(table, y, row) else {
            blank += 1;
            continue;
        };
        let name = x.map_or(Some(format!("row {}", row + 1)), |x| table.columns[x].label(row));
        let name = clean(&name.unwrap_or_else(|| "no name".to_string()));
        // Rows of one name are one change; a sum of those above stays a row.
        match place.get(&name).filter(|_| !says_total(&name)) {
            Some(&i) => {
                given[i].1 = tidy(given[i].1 + v);
                given[i].2.push(row);
            }
            None => {
                place.insert(name.clone(), given.len());
                given.push((name, v, vec![row]));
            }
        }
    }
    if given.is_empty() {
        return Err(Error::new("no values to plot").hint("check that -y names the column of changes"));
    }
    let mut notes = Vec::new();
    let added = given.iter().filter(|g| g.2.len() > 1).count();
    if added > 0 {
        notes.push(format!("{} had several rows: added up", many(added, "name", "names")));
    }

    let mut at = 0.0;
    let mut steps: Vec<Step> = Vec::new();
    for (i, (name, v, rows)) in given.iter().enumerate() {
        let total = i > 0 && says_total(name);
        let near = (at - v).abs() <= 1e-6 * at.abs().max(v.abs()).max(1e-300);
        if total && near {
            steps.push(Step { name: name.clone(), from: 0.0, to: at, total: true, rows: rows.clone() });
            continue;
        }
        if total {
            notes.push(format!(
                "{name} ({}) is not the sum of the rows above it ({}), so it is taken as a change",
                format_value(*v),
                format_value(at)
            ));
        }
        let to = tidy(at + v);
        steps.push(Step { name: name.clone(), from: at, to, total: i == 0 && says_start(name), rows: rows.clone() });
        at = to;
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }

    // Beyond what is drawn the smallest changes become one, before the end.
    let most = opts.top.unwrap_or(DEFAULT_TOP).max(2);
    let changes = steps.iter().filter(|s| !s.total).count();
    if changes > most {
        let mut sizes: Vec<(f64, usize)> =
            steps.iter().enumerate().filter(|s| !s.1.total).map(|(i, s)| ((s.to - s.from).abs(), i)).collect();
        sizes.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let kept: std::collections::HashSet<usize> = sizes[..most].iter().map(|s| s.1).collect();
        let folded = changes - most;
        let rest: f64 = sizes[most..].iter().map(|s| steps[s.1].to - steps[s.1].from).sum();
        let pooled: Vec<usize> = sizes[most..].iter().flat_map(|s| steps[s.1].rows.iter().copied()).collect();
        // Sums in between would no longer hold.
        let start = steps[0].total.then(|| steps[0].clone());
        let base = start.as_ref().map_or(0.0, |s| s.to);
        let picked: Vec<Step> = steps.iter().enumerate().filter(|(i, _)| kept.contains(i)).map(|s| s.1.clone()).collect();
        let mut now = base;
        steps = start.into_iter().collect();
        for s in picked {
            let to = tidy(now + s.to - s.from);
            steps.push(Step { from: now, to, ..s });
            now = to;
        }
        steps.push(Step { name: format!("{} smaller ones", count(folded)), from: now, to: at, total: false, rows: pooled });
        notes.push(format!("the {} largest changes, in the order given; the rest, {}, are one row", count(most), format_value(tidy(rest))));
    }
    if !steps.last().is_some_and(|s| s.total) || steps.len() == 1 {
        steps.push(Step { name: "Total".to_string(), from: 0.0, to: at, total: true, rows: Vec::new() });
    }
    notes.extend(table.notes.iter().cloned());

    let units = Units::of(table, Some(y), opts);
    let sign = opts.unit.as_deref().and_then(crate::num::Unit::from_symbol).or(table.columns[y].unit);
    let name = clean(&table.columns[y].name);
    let title = opts.title.clone().unwrap_or_else(|| match x {
        Some(x) => format!("{name} by {}", clean(&table.columns[x].name)),
        None => name.clone(),
    });
    let mut subtitle = vec!["each bar starts where the one before it ends".to_string()];
    subtitle.extend(units.word().map(str::to_string));

    // From zero, but where that would flatten every change.
    let levels: Vec<f64> = steps.iter().flat_map(|s| [s.from, s.to]).skip(1).collect();
    let moved: Vec<f64> = steps.iter().filter(|s| !s.total).skip(usize::from(!steps[0].total)).flat_map(|s| [s.from, s.to]).collect();
    let (lo, hi) = moved.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    let close = steps[0].total && !moved.is_empty() && lo > 0.0 && hi > lo && (hi - lo) < SMALL * hi;
    let span = if close {
        notes.insert(0, "the axis does not start at 0: totals are cut off at its start".to_string());
        Span { lo: lo - (hi - lo) * 0.6, hi: hi + (hi - lo) * 0.05, log: false }
    } else {
        let lo = levels.iter().copied().fold(0.0, f64::min);
        let hi = levels.iter().copied().fold(0.0, f64::max);
        if lo == hi { Span { lo: 0.0, hi: 1.0, log: false } } else { Span { lo, hi, log: false } }
    };

    let real: Vec<&Step> = steps.iter().filter(|s| !s.total).collect();
    let change = |s: &Step| tidy(s.to - s.from);
    let summary = || {
        let say = |v: f64| units.say(&format_value(v));
        let mut said = match steps[0].total {
            true => format!("from {} to {}", say(steps[0].to), say(at)),
            false => format!("{} in all", say(at)),
        };
        let up = real.iter().filter(|s| change(s) > 0.0).max_by(|a, b| change(a).total_cmp(&change(b)));
        let down = real.iter().filter(|s| change(s) < 0.0).min_by(|a, b| change(a).total_cmp(&change(b)));
        let text = |s: &Step| signed(&units.sign(&format_value(change(s))), change(s));
        if let Some(s) = up {
            said += &format!(", {} added most ({})", s.name, text(s));
        }
        if let Some(s) = down {
            said += &format!(", {} took most ({})", s.name, text(s));
        }
        said
    };
    let changes: Vec<f64> = steps.iter().map(|s| if s.total { 0.0 } else { change(s) }).collect();
    let ends: Vec<f64> = steps.iter().map(|s| s.to).collect();
    let (texts, sums) = (super::bar::value_labels(&changes, sign), super::bar::value_labels(&ends, sign));
    let texts = steps.iter().zip(&changes).zip(texts).map(|((s, &v), t)| if s.total { String::new() } else { signed(&t, v) });
    let (up, down) = tones(opts.theme);
    let colour = opts.surface == Surface::Colour;
    let glyphs = match (colour, ask.ascii) {
        (true, _) => ['█'; 3],
        (_, false) => ['█', '░', '▓'],
        (_, true) => ['#', 'o', '='],
    };
    let mut key = Vec::new();
    for (glyph, tone, text, any) in [
        (glyphs[0], up, "adds", real.iter().any(|s| change(s) > 0.0)),
        (glyphs[1], down, "takes away", real.iter().any(|s| change(s) < 0.0)),
        (glyphs[2], Tone::Summary, "total", true),
    ] {
        if any {
            key.push(Key { glyph, tone, text: text.to_string() });
        }
    }
    let summary = opts.summary_lines(summary);
    let plan = Plan {
        title,
        subtitle: vec![opts.live_subtitle(&subtitle.join(" · "))],
        summary,
        notes,
        names: steps.iter().map(|s| s.name.clone()).collect(),
        columns: vec![
            Column { head: "change".to_string(), cells: texts.collect(), role: Role::Empty, rank: 2, series: Vec::new() },
            Column { head: "so far".to_string(), cells: sums, role: Role::Subtitle, rank: 1, series: Vec::new() },
        ],
        key,
        span,
        unit: sign,
        ticks: None,
        fit: None,
        width: opts.width,
        wrap: true,
    };
    let mut board = plan.lay_out(opts);
    let cells = board.reach.scale.cells;
    // Eighths of a cell from the panel's left edge.
    let eighth = |v: f64| (board.reach.scale.pos(v) * 4.0).round().clamp(0.0, (cells * 8) as f64) as usize;
    let mut marks = Vec::new();
    for (s, &row) in steps.iter().zip(&board.rows) {
        let (a, b) = (eighth(s.from.min(s.to)), eighth(s.from.max(s.to)));
        let (kind, tone) = match () {
            () if s.total => (2, Tone::Summary),
            () if s.to >= s.from => (0, up),
            () => (1, down),
        };
        for cell in 0..cells {
            let (from, to) = (cell * 8, cell * 8 + 8);
            let covered = b.min(to).saturating_sub(a.max(from));
            // Bars begin at a half cell, as finely as ink can, and end at an
            // eighth; without colour both are whole cells.
            let near = covered >= 4;
            let glyph = match () {
                () if covered == 0 => continue,
                () if !colour => near.then_some(glyphs[kind]),
                () if covered == 8 => Some('█'),
                () if a <= from => Some(LEFT[covered]),
                () if covered >= 6 => Some('█'),
                () if b >= to => (covered >= 2).then_some('▐'),
                () => Some(LEFT[covered.max(1)]),
            };
            marks.push((cell, row, glyph, tone));
        }
        // A change too small for any cell is a thin line at its place.
        let any = marks.iter().any(|m| m.1 == row && m.2.is_some());
        if !any {
            marks.push(((a / 8).min(cells - 1), row, Some('│'), tone));
        }
    }
    // A step says its change and where it leads from and to; a total says
    // whether a row of the file gives it.
    let top = board.rows.first().copied().unwrap_or(0);
    let mut hits = Hits::new(cells, board.rows.last().map_or(1, |last| last + 1 - top));
    let figure = |v: f64| units.sign(&full_grouped(v)).replace('-', "−");
    let mut told = std::collections::HashMap::new();
    for (i, (s, &row)) in steps.iter().zip(&board.rows).enumerate() {
        let said = match s.total {
            true if i == 0 => format!("{} · {} · the level at the start", s.name, figure(s.to)),
            true if s.rows.is_empty() => format!("{} · {} · worked out from the steps, not a row", s.name, figure(s.to)),
            true => format!("{} · {} · a total in the file, the sum of the steps above", s.name, figure(s.to)),
            false => format!("{} · {} · from {} to {}", s.name, signed(&figure(change(s)), change(s)), figure(s.from), figure(s.to)),
        };
        told.insert(row, hits.add(said, s.rows.clone()));
    }
    // Changes add up. A level among them does not.
    let only_changes = steps.iter().all(|s| !s.total || s.rows.is_empty());
    for (cell, row, glyph, tone) in marks {
        if let Some(&hit) = told.get(&row).filter(|_| glyph.is_some()) {
            hits.put(cell, row - top, hit);
        }
        match glyph {
            Some('█') if colour => board.canvas.put(board.x + cell, row, '█', block(opts, tone, 8), None),
            Some(ch) => board.put(cell, row, ch, tone),
            None => {}
        }
    }

    let rows = board.rows.last().map_or(1, |last| last + 1 - top);
    let summed = if only_changes { vec![y] } else { Vec::new() };
    board.canvas.lies_under((board.x, top, cells, rows), hits.summed_by(summed).done());
    let mut stats = Vec::new();
    if opts.stats {
        for s in &steps {
            stats.push(match s.total {
                true => format!("{}: {}", s.name, full_grouped(s.to)),
                false => format!("{}: {} to {}", s.name, signed(&full_grouped(change(s)), change(s)), full_grouped(s.to)),
            });
        }
        let ups: f64 = real.iter().map(|s| change(s).max(0.0)).sum();
        let downs: f64 = real.iter().map(|s| change(s).min(0.0)).sum();
        stats.push(format!("added in all {}, taken in all {}", full_grouped(derived(ups)), full_grouped(derived(downs))));
    }
    let notes = board.notes.clone();
    Ok(rows::frame(board.canvas, notes, stats, opts))
}
