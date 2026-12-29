//! `--ci`: the 95% t interval of each mean. A whisker over the end of a bar, a
//! faint band behind a line. What is said of two is only whether they overlap.

use super::bar::{name_of, value_labels};
use super::group::GroupLabel;
use crate::canvas::{Canvas, Role};
use crate::data::{Column, Table, Value};
use crate::error::{Error, Result};
use crate::frame::Surface;
use crate::num::{full_grouped, group_thousands, tidy};
use crate::theme::Tone;
use std::collections::HashMap;

/// Fewer rows than this have no interval drawn.
const LEAST: usize = 3;
/// More points than this are not all listed in the stats.
const LISTED: usize = 60;

/// A mean and how far its interval reaches to either side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub mean: f64,
    pub half: f64,
    pub rows: usize,
}

impl Interval {
    pub fn low(&self) -> f64 {
        self.mean - self.half
    }

    pub fn high(&self) -> f64 {
        self.mean + self.half
    }

    fn of(values: &[f64]) -> Option<Interval> {
        if values.len() < LEAST {
            return None;
        }
        let n = values.len() as f64;
        let mean = values.iter().map(|v| v / n).sum::<f64>();
        let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        let half = t_quantile(n - 1.0) * (squares / (n - 1.0) / n).sqrt();
        half.is_finite().then_some(Interval { mean, half, rows: values.len() })
    }
}

/// The band of one series: its intervals by x, rising.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    pub series: String,
    pub points: Vec<(f64, Interval)>,
}

fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 6] = [
        76.18009172947146, -86.50532032941677, 24.01409824083091,
        -1.231739572450155, 0.1208650973866179e-2, -0.5395239384953e-5,
    ];
    let t = x + 5.5;
    let sum = C.iter().enumerate().fold(1.000000000190015, |s, (i, c)| s + c / (x + 1.0 + i as f64));
    (x + 0.5) * t.ln() - t + (2.5066282746310005 * sum / x).ln()
}

/// The regularized incomplete beta function, by its continued fraction.
fn beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - beta(b, a, 1.0 - x);
    }
    let some = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let (mut c, mut d) = (1.0, 1.0 / some(1.0 - (a + b) * x / (a + 1.0)));
    let mut fraction = d;
    for m in 1..1000 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        let before = fraction;
        for step in [even, odd] {
            d = 1.0 / some(1.0 + step * d);
            c = some(1.0 + step / c);
            fraction *= d * c;
        }
        if (fraction / before - 1.0).abs() < 1e-15 {
            break;
        }
    }
    let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln();
    front.exp() * fraction / a
}

/// How many standard errors a 95% interval reaches with `df` degrees of freedom.
fn t_quantile(df: f64) -> f64 {
    let outside = |t: f64| beta(df / 2.0, 0.5, df / (df + t * t));
    let (mut low, mut high) = (0.0, 1000.0);
    for _ in 0..80 {
        let middle = (low + high) / 2.0;
        if outside(middle) > 0.05 { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Num(v) if v.abs() <= 1e300 => Some(*v),
        _ => None,
    }
}

fn none_wide_enough(what: &str) -> Error {
    Error::new(format!("--ci needs {LEAST} or more rows for each {what}, and none has them"))
        .hint("drop --ci")
}

/// What is said of how the intervals lie: whether they overlap, no more.
fn overlap(all: &[(String, Interval)]) -> Option<String> {
    // How far apart two are; under zero they overlap.
    let apart = |a: &Interval, b: &Interval| (a.low() - b.high()).max(b.low() - a.high());
    let pairs: Vec<(usize, usize)> =
        (0..all.len()).flat_map(|i| (i + 1..all.len()).map(move |j| (i, j))).collect();
    let clear: Vec<(usize, usize)> =
        pairs.iter().copied().filter(|&(i, j)| apart(&all[i].1, &all[j].1) > 0.0).collect();
    let far = clear.iter().copied().max_by(|a, b| {
        apart(&all[a.0].1, &all[a.1].1).total_cmp(&apart(&all[b.0].1, &all[b.1].1))
    });
    match (pairs.len(), far) {
        (0, _) => None,
        (1, None) => Some("the two overlap".to_string()),
        (1, Some(_)) => Some("the two do not overlap".to_string()),
        (_, None) => Some(format!("all {} overlap", all.len())),
        (n, _) if clear.len() == n => Some("no two overlap".to_string()),
        (_, Some((i, j))) => {
            let (high, low) = if all[i].1.mean >= all[j].1.mean { (i, j) } else { (j, i) };
            let (high, low) = (&all[high].0, &all[low].0);
            // One pair is clear, or it is the farthest apart of several.
            Some(match clear.len() {
                1 => format!("those of {high} and {low} do not overlap, others do"),
                k => format!("{k} of {} pairs do not overlap, {high} and {low} the farthest apart", pairs.len()),
            })
        }
    }
}

fn stat(name: &str, i: &Interval) -> String {
    let exact = |v: f64| full_grouped(format!("{v:.5e}").parse().unwrap_or(v));
    format!(
        "{name}: mean={} ci95={} to {} n={}",
        exact(i.mean), exact(i.low()), exact(i.high()), group_thousands(&i.rows.to_string())
    )
}

/// The interval of each name's mean, and what to note and list of them.
pub fn of_names(table: &Table, name: usize, value: usize) -> Result<(HashMap<String, Interval>, String, Vec<String>)> {
    let mut held: Vec<(String, Vec<f64>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for row in 0..table.row_count {
        let Some(v) = number(&table.columns[value].values[row]) else { continue };
        let name = name_of(&table.columns[name], row);
        let i = *at.entry(name.clone()).or_insert_with(|| {
            held.push((name, Vec::new()));
            held.len() - 1
        });
        held[i].1.push(v);
    }
    let all: Vec<(String, Interval)> =
        held.iter().filter_map(|(name, v)| Some((name.clone(), Interval::of(v)?))).collect();
    if all.is_empty() {
        return Err(none_wide_enough("name"));
    }
    let few: Vec<&str> =
        held.iter().filter(|h| Interval::of(&h.1).is_none()).map(|h| h.0.as_str()).collect();
    let mut note = "├─┤ is the 95% interval of the mean".to_string();
    if let Some(said) = overlap(&all) {
        note.push_str(&format!(": {said}"));
    }
    match few[..] {
        [] => {}
        [one] => note.push_str(&format!("; {one} has under {LEAST} rows and none")),
        _ => note.push_str(&format!("; {} names have under {LEAST} rows and none", few.len())),
    }
    let stats = all.iter().map(|(name, i)| stat(name, i)).collect();
    Ok((all.into_iter().collect(), note, stats))
}

/// Make one row of the rows a series has at each x, its value their mean, and
/// return the band of each series with what to note and list.
pub fn of_lines(table: &mut Table, x: usize, ys: &[usize], by: Option<usize>) -> Result<(Vec<Band>, Vec<String>, Vec<String>)> {
    let place = |column: &Column, row: usize| match column.values[row] {
        Value::Num(v) => Some(v + 0.0),
        Value::Time { ms, .. } => Some(ms as f64),
        _ => None,
    };
    let called = |row: usize| by.map(|by| GroupLabel::of(&table.columns[by], row));
    let mut runs: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut at: HashMap<(u64, Option<GroupLabel>), usize> = HashMap::new();
    for row in 0..table.row_count {
        let Some(v) = place(&table.columns[x], row) else { continue };
        let i = *at.entry((v.to_bits(), called(row))).or_insert_with(|| {
            runs.push((v, Vec::new()));
            runs.len() - 1
        });
        runs[i].1.push(row);
    }
    if runs.is_empty() {
        return Err(Error::new("--ci on a line needs numbers or times on x")
            .hint("for names: trend bar -x NAME -y COL --mean --ci"));
    }
    // Rising within a series, the series in the order of the file.
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bands: Vec<Band> = Vec::new();
    let mut means: Vec<Vec<Value>> = Vec::new();
    let (mut few, mut least, mut most) = (0, usize::MAX, 0);
    for &y in ys {
        let mut column = Vec::with_capacity(runs.len());
        for (v, rows) in &runs {
            let held: Vec<f64> = rows.iter().filter_map(|&r| number(&table.columns[y].values[r])).collect();
            if held.is_empty() {
                column.push(Value::Null);
                continue;
            }
            (least, most) = (least.min(held.len()), most.max(held.len()));
            column.push(Value::Num(tidy(held.iter().map(|v| v / held.len() as f64).sum())));
            let Some(interval) = Interval::of(&held) else {
                few += 1;
                continue;
            };
            let series = match by {
                Some(by) => GroupLabel::of(&table.columns[by], rows[0]).caption(&table.columns[by]),
                None => table.columns[y].name.clone(),
            };
            let i = bands.iter().position(|b| b.series == series).unwrap_or_else(|| {
                bands.push(Band { series, points: Vec::new() });
                bands.len() - 1
            });
            bands[i].points.push((*v, interval));
        }
        means.push(column);
    }
    let each = table.columns[x].name.replace(char::is_control, " ");
    if bands.is_empty() {
        return Err(none_wide_enough(&each));
    }
    let said_x = |v: f64| {
        let row = runs.iter().find(|r| r.0 == v).map_or(0, |r| r.1[0]);
        table.columns[x].label(row).unwrap_or_default()
    };
    let count = match least == most {
        true => most.to_string(),
        false => format!("{least} to {most}"),
    };
    let mut notes = vec![format!("mean of {count} rows at each {each}, shaded: its 95% interval")];
    // The last x at which every band stands.
    let shared = bands[0].points.iter().rev().map(|p| p.0).find(|v| {
        bands.iter().all(|b| b.points.iter().any(|p| p.0 == *v))
    });
    if let Some(v) = shared {
        let there: Vec<(String, Interval)> = bands
            .iter()
            .filter_map(|b| Some((b.series.clone(), b.points.iter().find(|p| p.0 == v)?.1)))
            .collect();
        notes.extend(overlap(&there).map(|said| format!("intervals at {each} {}: {said}", said_x(v))));
    }
    if few > 0 {
        let s = if few == 1 { "mean of" } else { "means of" };
        notes.push(format!("{few} {s} under {LEAST} rows without an interval"));
    }
    let total: usize = bands.iter().map(|b| b.points.len()).sum();
    let stats = bands
        .iter()
        .flat_map(|b| {
            let from = if total > LISTED { b.points.len() - 1 } else { 0 };
            b.points[from..].iter().map(|(v, i)| stat(&format!("{} at {}", b.series, said_x(*v)), i))
        })
        .collect();

    let first: Vec<usize> = runs.iter().map(|r| r.1[0]).collect();
    if table.lines.len() == table.row_count {
        table.lines = first.iter().map(|&row| table.lines[row]).collect();
    }
    for column in &mut table.columns {
        column.values = first.iter().map(|&row| column.values[row].clone()).collect();
    }
    for (&y, means) in ys.iter().zip(means) {
        table.columns[y].values = means;
    }
    table.row_count = first.len();
    Ok((bands, notes, stats))
}

/// `2.73` with ` ± 0.49`: to the decimals of the value, or to as many as it
/// takes not to read as nothing.
pub(super) fn beside(label: &str, half: f64, ascii: bool) -> String {
    let sign = if ascii { "+-" } else { "±" };
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let (decimals, end) = match label.rfind('.') {
        Some(at) => (digits(&label[at + 1..]), at + 1 + digits(&label[at + 1..])),
        None => (0, label.rfind(|c: char| c.is_ascii_digit()).map_or(label.len(), |at| at + 1)),
    };
    // `1.2M` and `3.1e8` are not on the scale of the half.
    if label[end..].starts_with(['k', 'M', 'B', 'T', 'e']) {
        return format!("{label} {sign} {}", value_labels(&[half], None).pop().unwrap_or_default());
    }
    let written = (decimals..decimals + 8)
        .map(|d| format!("{half:.d$}"))
        .find(|s| half == 0.0 || s.bytes().any(|b| (b'1'..=b'9').contains(&b)));
    format!("{label} {sign} {}", group_thousands(&written.unwrap_or_else(|| format!("{half:.1e}"))))
}

/// A whisker over the cells `from` to `to` of a row: dark on a bar, light past
/// its end. The cell `mean` keeps its dot; without colour to show where a bar
/// ends under the whisker, it has a cross.
pub(super) fn whisker(canvas: &mut Canvas, row: usize, (from, to): (usize, usize), mean: usize, surface: Surface) {
    for at in from..=to {
        if canvas.get(at, row).ch == '●' {
            continue;
        }
        let ch = match at {
            _ if at == mean && surface == Surface::Plain => '┼',
            _ if from == to => '│',
            _ if at == from => '├',
            _ if at == to => '┤',
            _ => '─',
        };
        let cell = canvas.get(at, row);
        let under = match cell.role {
            _ if cell.ch != '█' => None,
            Role::Paint { fg, .. } => Some(fg),
            _ => Some(Tone::Series(cell.series.unwrap_or(0))),
        };
        let role = match (surface, under) {
            (Surface::Plain, _) => Role::MarkLine,
            (Surface::Colour, Some(bar)) => Role::Paint { fg: Tone::Ground, bg: bar },
            (Surface::Colour, None) => Role::Paint { fg: Tone::Text, bg: Tone::Ground },
        };
        canvas.put(at, row, ch, role, None);
    }
}

/// Every other dot of the band, in the cells that no line has. `across` is the
/// dot column of an x, `height` where a y stands in rows from the top.
pub(super) fn shade(
    canvas: &mut Canvas,
    band: &Band,
    hue: Tone,
    across: impl Fn(f64) -> f64,
    height: impl Fn(f64) -> f64,
    (left, top, cells, rows): (usize, usize, usize, usize),
) {
    const BITS: [[u32; 4]; 2] = [[0x1, 0x2, 0x4, 0x40], [0x8, 0x10, 0x20, 0x80]];
    let last = rows * 4 - 1;
    let mut lit: HashMap<(usize, usize), u32> = HashMap::new();
    let mut column = |at: usize, low: f64, high: f64| {
        // A low end with no place on a log axis is below it.
        let place = |v: f64| {
            let row = height(v) * 4.0;
            if row.is_nan() { last } else { row.clamp(0.0, last as f64) as usize }
        };
        for dot in (place(high)..=place(low)).filter(|dot| (dot + at).is_multiple_of(2)) {
            *lit.entry((at / 2, dot / 4)).or_default() |= BITS[at % 2][dot % 4];
        }
    };
    let dot = |x: f64| (across(x).max(0.0) as usize).min(2 * cells - 1);
    let ends: Vec<(usize, f64, f64)> = band.points.iter().map(|(x, i)| (dot(*x), i.low(), i.high())).collect();
    if let [(at, low, high)] = ends[..] {
        column(at, low, high);
    }
    for pair in ends.windows(2) {
        let ((a, low_a, high_a), (b, low_b, high_b)) = (pair[0], pair[1]);
        for at in a..=b {
            let part = (at - a) as f64 / (b - a).max(1) as f64;
            column(at, low_a + part * (low_b - low_a), high_a + part * (high_b - high_a));
        }
    }
    for ((column, row), bits) in lit {
        let (x, y) = (left + column, top + row);
        let Some(ch) = char::from_u32(0x2800 + bits) else { continue };
        let cell = canvas.get(x, y);
        let free = cell.series.is_none() && matches!(cell.ch, ' ' | '─' | '▁' | '·');
        match cell.role {
            Role::Paint { bg, .. } if free => canvas.put(x, y, ch, Role::Paint { fg: hue, bg }, None),
            Role::Empty | Role::Rule | Role::ZeroRule => canvas.put(x, y, ch, Role::MarkLine, None),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_quantiles_are_those_of_the_tables() {
        for (df, t) in [(2.0, 4.302653), (9.0, 2.262157), (18.0, 2.100922), (86.0, 1.987934), (1e5, 1.959988)] {
            assert!((t_quantile(df) - t).abs() < 1e-5, "{df}: {}", t_quantile(df));
        }
    }

    #[test]
    fn a_half_has_the_decimals_of_its_mean() {
        assert_eq!(beside("2.73", 0.4914, false), "2.73 ± 0.49");
        assert_eq!(beside("$2.73", 0.0004, false), "$2.73 ± 0.0004");
        assert_eq!(beside("3,058", 1234.4, false), "3,058 ± 1,234");
        assert_eq!(beside("1.23M", 45_600.0, false), "1.23M ± 45.6k");
        assert_eq!(beside("12%", 0.0, false), "12% ± 0");
        assert_eq!(beside("2.73", 0.4914, true), "2.73 +- 0.49");
    }

    #[test]
    fn only_overlap_is_said() {
        let i = |mean: f64, half: f64| Interval { mean, half, rows: 5 };
        let all = |v: &[(&str, Interval)]| overlap(&v.iter().map(|(n, i)| (n.to_string(), *i)).collect::<Vec<_>>());
        assert_eq!(all(&[("a", i(1.0, 1.0))]), None);
        assert_eq!(all(&[("a", i(1.0, 1.0)), ("b", i(2.0, 0.5))]).unwrap(), "the two overlap");
        assert_eq!(all(&[("a", i(1.0, 0.1)), ("b", i(2.0, 0.1)), ("c", i(3.0, 0.1))]).unwrap(), "no two overlap");
        let some = all(&[("a", i(1.0, 0.6)), ("b", i(2.0, 0.6)), ("c", i(3.0, 0.6))]).unwrap();
        assert_eq!(some, "those of c and a do not overlap, others do");
    }
}
