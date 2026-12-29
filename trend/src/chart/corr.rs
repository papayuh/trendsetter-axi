//! `trend corr`: how strongly every two number columns move together. The
//! lower half of the matrix, each value in its cell; the names stand on the
//! diagonal, over their column and beside their row.

use super::forms::{clean, columns_here, count, many, number, numeric, of_kind, Ask, Ramp, Sheet};
use super::Options;
use crate::canvas::Role;
use crate::data::{numbering, Kind, Table};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::under::{Spot, Under};
use crate::width::{str_width, truncate};

/// A cell with room for `−0.41` and air; without the zero; colour alone.
const CELLS: [usize; 4] = [7, 6, 5, 2];
const DEFAULT_TOP: usize = 40;
/// The room a name on the diagonal is given before cells give way.
const NAME: usize = 16;
/// Pairs told by `--stats`.
const PAIRS: usize = 40;

/// Pearson's r of the rows that hold both, and how many they are. `None`
/// where one of the two never changes or fewer than two rows hold both.
fn pearson(pairs: &[(f64, f64)]) -> Option<f64> {
    let n = pairs.len() as f64;
    if pairs.len() < 2 {
        return None;
    }
    // On a scale of one, so that squares stay finite.
    let size = |of: &dyn Fn(&(f64, f64)) -> f64| pairs.iter().map(|p| of(p).abs()).fold(0.0, f64::max);
    let (a, b) = (size(&|p| p.0), size(&|p| p.1));
    if a == 0.0 || b == 0.0 {
        return None;
    }
    let mx = pairs.iter().map(|p| p.0 / a / n).sum::<f64>();
    let my = pairs.iter().map(|p| p.1 / b / n).sum::<f64>();
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for p in pairs {
        let (x, y) = (p.0 / a - mx, p.1 / b - my);
        xx += x * x;
        yy += y * y;
        xy += x * y;
    }
    let same = |of: &dyn Fn(&(f64, f64)) -> f64| pairs.iter().all(|p| of(p) == of(&pairs[0]));
    if same(&|p| p.0) || same(&|p| p.1) || xx <= 0.0 || yy <= 0.0 {
        return None;
    }
    Some((xy / xx.sqrt() / yy.sqrt()).clamp(-1.0, 1.0))
}

/// Ranks from 1, ties sharing their mean rank.
fn ranks(values: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
    let mut out = vec![0.0; values.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i;
        while j + 1 < order.len() && values[order[j + 1]] == values[order[i]] {
            j += 1;
        }
        for &k in &order[i..=j] {
            out[k] = (i + j) as f64 / 2.0 + 1.0;
        }
        i = j + 1;
    }
    out
}

fn spearman(pairs: &[(f64, f64)]) -> Option<f64> {
    let a = ranks(&pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    let b = ranks(&pairs.iter().map(|p| p.1).collect::<Vec<_>>());
    pearson(&a.into_iter().zip(b).collect::<Vec<_>>())
}

/// `0.83`, `−0.41`; `1` and `−1` only for exactly that.
fn written(r: f64, short: bool) -> String {
    let mut held = (r * 100.0).round() / 100.0;
    if held.abs() == 1.0 {
        match 1.0 - r.abs() < 1e-9 {
            true => return if r > 0.0 { "1".to_string() } else { "−1".to_string() },
            false => held = 0.99 * r.signum(),
        }
    }
    let digits = format!("{:.2}", held.abs());
    let digits = if short { digits[1..].to_string() } else { digits };
    if held < 0.0 { format!("−{digits}") } else { digits }
}

/// The pair under a cell. It stands for no rows of its own: every row is in it.
#[derive(Debug)]
struct Pairs {
    /// Cells to a pair.
    cell: usize,
    said: Vec<String>,
}

impl Under for Pairs {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let j = x / self.cell;
        let said = (j < y).then(|| self.said.get(y * (y - 1) / 2 + j).cloned())??;
        Some(Spot { spans: Vec::new(), said })
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if let Some((flag, _)) = [("-x", ask.x), ("-z", ask.z), ("--by", ask.by)].into_iter().find(|f| f.1.is_some()) {
        return Err(Error::new(format!("{flag} does not work with corr"))
            .hint("every column of numbers is taken; pick some with -y a,b,c"));
    }
    let given = !ask.ys.is_empty();
    let mut notes = Vec::new();
    let columns: Vec<usize> = if given {
        ask.ys.iter().map(|&y| numeric(table, y, "-y")).collect::<Result<_>>()?
    } else {
        let mut all = of_kind(table, Kind::Number, &[]);
        all.sort_unstable();
        let (kept, ids): (Vec<usize>, Vec<usize>) =
            all.into_iter().partition(|&c| numbering(&table.columns[c]).is_none());
        let kept = if kept.len() < 2 { [kept, ids.clone()].concat() } else {
            if !ids.is_empty() {
                let names: Vec<String> = ids.iter().map(|&c| clean(&table.columns[c].name)).collect();
                notes.push(format!("left out as numbering: {}", names.join(", ")));
            }
            kept
        };
        kept
    };
    // A column that never changes goes with nothing.
    let (columns, still): (Vec<usize>, Vec<usize>) = columns.into_iter().partition(|&c| {
        let mut held = (0..table.row_count).filter_map(|r| number(table, c, r));
        let first = held.next();
        held.any(|v| Some(v) != first)
    });
    if columns.len() < 2 {
        let mut e = Error::new(format!(
            "corr needs two columns of numbers that vary, found {}",
            columns.len()
        ));
        if let Some(&c) = still.first() {
            e = e.hint(format!("{} holds one value throughout", clean(&table.columns[c].name)));
        }
        return Err(e.hint(columns_here(table)));
    }
    if !still.is_empty() {
        let names: Vec<String> = still.iter().map(|&c| clean(&table.columns[c].name)).collect();
        notes.push(format!("left out, one value throughout: {}", names.join(", ")));
    }

    let width = opts.width;
    let total = columns.len();
    let names: Vec<String> = columns.iter().map(|&c| clean(&table.columns[c].name)).collect();
    // The widest cells with which every name has room on the diagonal.
    let fits = |n: usize, cell: usize| {
        names[..n].iter().enumerate().all(|(i, name)| i * cell + str_width(name).min(NAME) <= width)
    };
    let most = opts.top.unwrap_or(DEFAULT_TOP).clamp(2, total.max(2)).min(total);
    let height = opts.height.map_or(usize::MAX, |h| h.saturating_sub(8).max(2));
    let mut shown = most.min(height);
    let cell = loop {
        if let Some(&cell) = CELLS.iter().find(|&&c| fits(shown, c)) {
            break cell;
        }
        shown -= 1;
    };
    if shown < total {
        notes.push(format!("the first {shown} of {total} columns; pick others with -y"));
    }

    // Every pair, the ones not shown included: the sentence speaks of all.
    let held: Vec<Vec<Option<f64>>> =
        columns.iter().map(|&c| (0..table.row_count).map(|r| number(table, c, r)).collect()).collect();
    let both = |i: usize, j: usize| -> Vec<(f64, f64)> {
        held[i].iter().zip(&held[j]).filter_map(|(a, b)| a.zip(*b)).collect()
    };
    let mut pairs: Vec<(usize, usize, Option<f64>, usize)> = Vec::new();
    for i in 1..total {
        for j in 0..i {
            let rows = both(i, j);
            pairs.push((i, j, pearson(&rows), rows.len()));
        }
    }
    let few = pairs.iter().map(|p| p.3).min().unwrap_or(0);
    let lots = pairs.iter().map(|p| p.3).max().unwrap_or(0);
    let mut ranked: Vec<_> = pairs.iter().filter_map(|p| Some((p.0, p.1, p.2?, p.3))).collect();
    ranked.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()).then((a.0, a.1).cmp(&(b.0, b.1))));

    if few < lots {
        notes.push(format!("a pair uses the rows that hold both: {} to {}", count(few), many(lots, "row", "rows")));
    }
    if few < 10 {
        notes.push("so few rows give strong values by chance".to_string());
    }
    if pairs.iter().any(|p| p.2.is_none()) {
        notes.push("? where the shared rows do not vary".to_string());
    }
    if cell == 2 {
        notes.push("a wider chart, or fewer columns with -y, also prints the values".to_string());
    }
    notes.extend(table.notes.iter().cloned());
    let title = opts.title.clone().unwrap_or_else(|| "How the columns move together".to_string());
    let subtitle = vec![format!(
        "correlation (Pearson's r) of {} · {}",
        many(total, "column", "columns"),
        many(table.row_count, "row", "rows")
    )];
    let summary = || {
        let Some(&(i, j, r, _)) = ranked.first() else { return String::new() };
        let of = |i: usize, j: usize, r: f64| format!("{} and {} at {}", names[j], names[i], written(r, false));
        let lead = format!("strongest: {}", of(i, j, r));
        // The strongest the other way, where there is one to speak of.
        match ranked.iter().find(|p| p.2 * r < 0.0 && p.2.abs() >= 0.3) {
            Some(&(i, j, o, _)) => format!("{lead}, the other way {}", of(i, j, o)),
            None => lead,
        }
    };

    let ramp = Ramp::between(-1.0, 1.0, ask.ascii);
    let mut sheet = Sheet::new(&title, &subtitle, summary, shown + 2, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    for (i, name) in names[..shown].iter().enumerate() {
        for j in 0..i {
            let at = (j * cell, top + i);
            let r = pairs[i * (i - 1) / 2 + j].2;
            let Some(r) = r else {
                canvas.text(at.0 + cell / 2, at.1, "?", Role::Subtitle, None);
                continue;
            };
            let text = if cell == 2 { String::new() } else { written(r, cell == 5) };
            // The middle colour is what rounds to nothing.
            let step = if r.abs() < 0.005 { 0 } else { ramp.step(r) };
            let bare = opts.surface == Surface::Plain;
            if bare && cell > 2 {
                canvas.text(at.0 + cell - 1 - str_width(&text), at.1, &text, Role::Label, None);
            } else {
                ramp.fill(canvas, at, cell, step, &text);
            }
        }
        let x = i * cell + usize::from(i > 0 && i * cell + 1 + str_width(name) <= width);
        canvas.text(x, top + i, &truncate(name, width - x), Role::Empty, None);
    }
    let said = pairs
        .iter()
        .filter(|p| p.0 < shown)
        .map(|&(i, j, r, n)| {
            let r = r.map_or("they do not vary together".to_string(), |r| format!("r {}", written(r, false)));
            format!("{} and {} · {r} · {} with both", names[j], names[i], many(n, "row", "rows"))
        })
        .collect();
    canvas.lies_under((0, top, shown * cell, shown), Pairs { cell, said });
    if opts.surface == Surface::Colour || cell == 2 {
        let end = ramp.key(canvas, (0, top + shown + 1), width.min(26), &|v| written(v, false));
        let said = "one falls as the other rises, to both rise together";
        if end + 3 + str_width(said) <= width {
            canvas.text(end + 3, top + shown + 1, said, Role::TickLabel, None);
        }
    }
    let stats = if opts.stats {
        let mut lines: Vec<String> = ranked
            .iter()
            .take(PAIRS)
            .map(|&(i, j, r, n)| {
                let rho = spearman(&both(i, j)).map_or("none".to_string(), |v| format!("{v:.4}"));
                format!("{} ~ {}: pearson={r:.4} spearman={rho} n={n}", names[j], names[i])
            })
            .collect();
        if ranked.len() > PAIRS {
            lines.push(format!("and {} weaker pairs", count(ranked.len() - PAIRS)));
        }
        lines
    } else {
        Vec::new()
    };
    Ok(sheet.done(stats, opts))
}
