//! Rows of a lone series that have an x but no value: a row of `×` under the
//! plot, where the line alone would not show them all.

use crate::canvas::Canvas;
use crate::num::group_thousands;
use crate::scale::XScale;

/// The sign at a column that holds a row without a value.
pub(super) const SIGN: char = '×';

/// What the note under the chart says of the row, `n` being the rows; of a
/// log, its lines, with what they `say` where they all say it.
pub(super) fn note(n: usize, log: bool, say: Option<&str>) -> String {
    if !log {
        let n = group_thousands(&n.to_string());
        return format!("{SIGN} under the plot: rows with no value ({n})");
    }
    let say = say.map_or(String::new(), |say| format!(" (\"{say}\")"));
    format!("{SIGN} under the plot: {} with no value{say}", counted(n, "line"))
}

fn counted(n: usize, what: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{} {what}{s}", group_thousands(&n.to_string()))
}

/// The plot column of each x in `lost`, each column once; `None` where one lies
/// outside the plot, which then could not show them all.
pub(super) fn columns(lost: &[f64], x: &XScale) -> Option<Vec<usize>> {
    if lost.iter().any(|&at| at < x.min || at > x.max) {
        return None;
    }
    // The column the line is drawn in.
    let column = |at: f64| ((x.pos(at) / 2.0).max(0.0) as usize).min(x.cells - 1);
    let mut columns: Vec<usize> = lost.iter().map(|&at| column(at)).collect();
    columns.sort_unstable();
    columns.dedup();
    Some(columns)
}

/// Whether a run of the rows at `lost` shows nowhere as an open gap in `plot`,
/// the line drawn alone from its column `left` on: every column of the run
/// holds ink. `spans` are the x on each side of every run.
pub(super) fn hidden(
    plot: &Canvas,
    (left, rows): (usize, usize),
    x: &XScale,
    lost: &[f64],
    spans: &[(f64, f64)],
) -> bool {
    let ink = |column: usize| {
        (0..rows).any(|row| {
            let cell = plot.get(left + column, row);
            cell.series.is_some() && cell.ch != ' ' && cell.ch != '\u{2800}'
        })
    };
    spans.iter().any(|&(before, after)| {
        let run: Vec<f64> = lost.iter().copied().filter(|&at| before < at && at < after).collect();
        columns(&run, x).is_some_and(|run| !run.is_empty() && run.into_iter().all(ink))
    })
}

/// Whether a note speaks of the gaps: how many, drawn across or left open.
pub(super) fn counts_gaps(note: &str) -> bool {
    let note = note.strip_suffix(" left open").unwrap_or(note);
    let note = note.strip_suffix(" drawn straight across").unwrap_or(note);
    let count = note.strip_suffix(" gaps").or_else(|| note.strip_suffix(" gap"));
    count.is_some_and(|n| n.chars().all(|c| c.is_ascii_digit() || c == ','))
}

/// What the sentence says of the rows at `lost`, in order, out of `total`; and
/// where half of them or more fall within a tenth of `range`, from when to when.
pub(super) fn clause(
    lost: &[f64],
    (total, what): (usize, &str),
    range: (f64, f64),
    at: &dyn Fn(f64) -> String,
) -> String {
    let n = lost.len();
    let has = if n == 1 { "has" } else { "have" };
    let count = group_thousands(&n.to_string());
    let mut said = format!("{count} of {} {has} no value", counted(total, what));
    let width = (range.1 - range.0) / 10.0;
    // The most of them in one stretch that wide: how many, the first, the last.
    let (mut most, mut start) = ((0, 0.0, 0.0), 0);
    for (end, &last) in lost.iter().enumerate() {
        while last - lost[start] > width {
            start += 1;
        }
        if end + 1 - start > most.0 {
            most = (end + 1 - start, lost[start], last);
        }
    }
    let (held, from, to) = most;
    if held > 1 && held * 2 >= n {
        let which = if held == n {
            "all".to_string()
        } else {
            group_thousands(&held.to_string())
        };
        let span = crate::summary::from_to(&at(from), &at(to));
        said.push_str(&format!(", {which} of them {span}"));
    }
    said
}
