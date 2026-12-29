//! `trend survival`: the share still without an event as time goes on, by the
//! Kaplan–Meier estimate. `-x` is the time that passed for a row, `-y` how it
//! ended: 1 where the event came, 0 where the row was last seen without it.
//! Such a censored row counts among those at risk until then, and is never a
//! fall of the curve.

use std::collections::HashMap;

use super::forms::{clean, columns_here, count, many, numeric, rows_left, Ask, Sheet, Units, HUGE};
use super::group::GroupLabel;
use super::{default_rows, draw_plot, draw_x_axis, paint_panel, rows, y_gutter, Options};
use crate::canvas::{Pixels, Resolution, Role};
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::num::{derived, format_value, full_grouped, Unit};
use crate::scale::{x_cells, y_linear};
use crate::theme::Tone;
use crate::width::str_width;

/// Groups drawn unless `--top` says otherwise, and at most.
const GROUPS: (usize, usize) = (4, 12);
/// Times told by `--stats` for each curve.
const TIMES: usize = 40;
const AT_RISK: &str = "at risk";

/// What happened at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    time: f64,
    /// Those not yet gone just before it.
    at_risk: usize,
    events: usize,
    censored: usize,
    /// The estimate from this time on.
    survival: f64,
}

/// The Kaplan–Meier estimate of rows of a time and whether the event came.
/// Those of one time are all at risk at it: the fall is worked out before
/// any of them is taken away.
fn kaplan_meier(rows: &[(f64, bool)]) -> Vec<Step> {
    let mut rows = rows.to_vec();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut at_risk, mut survival) = (rows.len(), 1.0);
    rows.chunk_by(|a, b| a.0 == b.0)
        .map(|tied| {
            let events = tied.iter().filter(|r| r.1).count();
            survival *= (at_risk - events) as f64 / at_risk as f64;
            let step = Step { time: tied[0].0, at_risk, events, censored: tied.len() - events, survival };
            at_risk -= tied.len();
            step
        })
        .collect()
}

/// One curve and those it is of.
struct Curve {
    name: String,
    steps: Vec<Step>,
    n: usize,
    events: usize,
}

impl Curve {
    fn of(name: String, rows: &[(f64, bool)]) -> Curve {
        Curve { name, steps: kaplan_meier(rows), n: rows.len(), events: rows.iter().filter(|r| r.1).count() }
    }

    /// The first time at which half or fewer are left.
    fn median(&self) -> Option<f64> {
        // Products of fractions miss a half by their last bits.
        self.steps.iter().find(|s| s.survival <= 0.5 + 1e-9).map(|s| s.time)
    }

    fn last(&self) -> Step {
        self.steps[self.steps.len() - 1]
    }

    /// Those with a time of `t` or later.
    fn at_risk(&self, t: f64) -> usize {
        self.steps.iter().find(|s| s.time >= t).map_or(0, |s| s.at_risk)
    }
}

/// `72%`; whole only where it is all or none.
fn percent(share: f64) -> String {
    let whole = (share * 100.0).round();
    match (whole >= 100.0 && share < 1.0, whole <= 0.0 && share > 0.0) {
        (true, _) => "over 99%".to_string(),
        (_, true) => "under 1%".to_string(),
        _ => format!("{whole:.0}%"),
    }
}

/// What a row says, `None` where one of its two cells is blank.
fn read(table: &Table, (x, y): (usize, usize), row: usize) -> Result<Option<(f64, bool)>> {
    let name = |c: usize| clean(&table.columns[c].name);
    let held = |c: usize| match table.columns[c].values[row] {
        Value::Num(v) => Some(v),
        _ => None,
    };
    let (time, code) = (held(x), held(y));
    if let Some(v) = time.filter(|v| !(0.0..=HUGE).contains(v)) {
        let why = if v < 0.0 { "no time passes backwards" } else { "it is too large to draw" };
        return Err(Error::new(format!("survival: {} holds {}, {why}", name(x), full_grouped(v)))
            .hint("-x is the time from the start of a row to its event, or to when it was last seen")
            .hint("--where leaves rows out"));
    }
    if let Some(v) = code.filter(|v| *v != 0.0 && *v != 1.0) {
        return Err(Error::new(format!("survival: {} holds {}, only 1 and 0 are read", name(y), full_grouped(v)))
            .hint("-y is 1 where the event came, 0 where the row was last seen without it (censored)")
            .hint("--where leaves rows out"));
    }
    Ok(time.zip(code).map(|(t, c)| (t, c == 1.0)))
}

/// The curves in the order they are drawn: the largest groups, as the file
/// has them.
fn curves(table: &Table, held: &[(usize, (f64, bool))], by: Option<usize>, opts: &Options, notes: &mut Vec<String>) -> Vec<Curve> {
    let Some(by) = by else {
        return vec![Curve::of(String::new(), &held.iter().map(|h| h.1).collect::<Vec<_>>())];
    };
    let column = &table.columns[by];
    let mut ids = HashMap::new();
    let mut groups: Vec<(String, Vec<(f64, bool)>)> = Vec::new();
    for (row, one) in held {
        let id = *ids.entry(GroupLabel::of(column, *row)).or_insert_with_key(|label| {
            groups.push((clean(&label.clone().caption(column)), Vec::new()));
            groups.len() - 1
        });
        groups[id].1.push(*one);
    }
    let most = opts.top.unwrap_or(GROUPS.0).clamp(1, GROUPS.1);
    if groups.len() > most {
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(groups[i].1.len()));
        order.truncate(most);
        let total = groups.len();
        let mut i = 0;
        groups.retain(|_| {
            i += 1;
            order.contains(&(i - 1))
        });
        let rows = held.len() - groups.iter().map(|g| g.1.len()).sum::<usize>();
        let more = if most < GROUPS.1 { "; --top draws more" } else { "" };
        notes.push(format!("{} not drawn ({}){more}", many(total - most, "smaller group", "smaller groups"), many(rows, "row", "rows")));
    }
    groups.into_iter().map(|(name, rows)| Curve::of(name, &rows)).collect()
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let usage = "trend survival FILE -x TIME -y EVENT: the time that passed, and 1 for the event or 0 for censored";
    if ask.z.is_some() {
        return Err(Error::new("-z does not work with survival").hint(usage));
    }
    let (Some(x), [y]) = (ask.x, &ask.ys[..]) else {
        return Err(Error::new("survival needs one -x and one -y").hint(usage).hint(columns_here(table)));
    };
    let asked = |c: usize, flag: &str| numeric(table, c, flag).map_err(|e| e.hint(usage));
    let (x, y) = (asked(x, "-x")?, asked(*y, "-y")?);
    if ask.by.is_none() && opts.top.is_some() {
        return Err(Error::new("--top needs --by with survival").hint("drop --top"));
    }

    let mut held: Vec<(usize, (f64, bool))> = Vec::new();
    for row in 0..table.row_count {
        held.extend(read(table, (x, y), row)?.map(|one| (row, one)));
    }
    let blank = table.row_count - held.len();
    if held.is_empty() {
        return Err(Error::new("no survival: no row holds both a time and a 1 or 0").hint(usage));
    }
    let mut notes = vec!["+ marks censored rows: last seen still without the event, so not counted as one".to_string()];
    if blank > 0 {
        notes.push(format!("{} without a time or a code left out", many(blank, "row", "rows")));
    }
    let curves = curves(table, &held, ask.by, opts, &mut notes);
    notes.extend(table.notes.iter().cloned());
    let grouped = ask.by.is_some();

    let units = Units::of(table, Some(x), opts);
    let time = |v: f64| units.say(&format_value(v));
    let name = |c: usize| clean(&table.columns[c].name);
    let title = opts.title.clone().unwrap_or_else(|| match ask.by {
        Some(by) => format!("Still without {} by {}", name(y), name(by)),
        None => format!("Still without {}", name(y)),
    });
    // `days (days)` says nothing twice.
    let unit = units.word().filter(|u| !u.eq_ignore_ascii_case(&name(x))).map_or(String::new(), |u| format!(" ({u})"));
    let mut subtitle = vec![format!("share without {} yet, Kaplan–Meier estimate ↑", name(y)), format!("{}{unit} →", name(x))];
    let counts = |c: &Curve| format!("n {} · {} · {} censored", count(c.n), many(c.events, "event", "events"), count(c.n - c.events));
    if grouped {
        subtitle.push(format!("by {}, on shared axes", name(ask.by.unwrap_or_default())));
    } else {
        subtitle.push(counts(&curves[0]));
    }
    let summary = || {
        let end = |c: &Curve| format!("{} at {}", percent(c.last().survival), time(c.last().time));
        if let [one] = &curves[..] {
            return match (one.events, one.median()) {
                (0, _) => format!("no events: the estimate stays at 100% to {}", time(one.last().time)),
                (_, Some(t)) => format!("the estimate falls to half by {}, and is {} when the last row ends", time(t), end(one)),
                (_, None) => format!("the estimate stays over half: {} when the last row ends", end(one)),
            };
        }
        let said: Vec<String> = curves
            .iter()
            .map(|c| match c.median() {
                Some(t) => format!("{} by {}", c.name, time(t)),
                None => format!("{} not by {}", c.name, time(c.last().time)),
            })
            .collect();
        format!("the estimate falls to half: {}", said.join(", "))
    };

    // Each curve: its name, the plot, those at risk. Below all, the x axis.
    let width = opts.width;
    let n = curves.len();
    let extra = usize::from(grouped) + 1;
    let usual = if grouped { (default_rows(width) / 2 + 2).max(7) } else { default_rows(width) };
    let room = rows_left(opts, &subtitle, &notes, n * (usual + extra) + 1);
    let rows = (room.saturating_sub(1) / n).saturating_sub(extra);
    if rows < 4 {
        return Err(Error::new(format!("{} of survival do not fit in --height {}", many(n, "curve", "curves"), opts.height.unwrap_or(0)))
            .hint("a greater --height, or --top 1"));
    }
    let mut up = y_linear(0.0, 100.0, rows, true).with_marks(Resolution::Braille);
    up.apply_unit(Unit::Percent);
    let left = y_gutter(&up).max(AT_RISK.len() + 1);
    let end = curves.iter().map(|c| c.last().time).fold(0.0, f64::max);
    let across = x_cells(0.0, end, width.saturating_sub(left + 1).max(4));
    let flags = across.flags(width - left);
    let (w, h) = (across.cells(), up.rows());
    let step = h + extra;
    let names = match grouped {
        true => rows::panel_labels(&curves.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), width, opts, &mut notes),
        false => Vec::new(),
    };

    let mut sheet = Sheet::new(&title, &subtitle, summary, n * step + 1, notes, opts);
    let colour = opts.surface == Surface::Colour;
    let start = sheet.top;
    let canvas = &mut sheet.canvas;
    for (i, curve) in curves.iter().enumerate() {
        let mut top = start + i * step;
        if grouped {
            canvas.text(0, top, &names[i], Role::Title, None);
            let (from, said) = (str_width(&names[i]) + 2, counts(curve));
            if from + str_width(&said) <= width {
                canvas.text(from, top, &said, Role::Subtitle, None);
            }
            top += 1;
        }
        let mut line = Pixels::new(w, h);
        let dot = |share: f64| up.dot(share * 100.0);
        let mut from = (0, dot(1.0));
        let mut censors = Vec::new();
        for s in &curve.steps {
            let px = across.dot(s.time);
            line.line(from, (px, from.1), 0);
            line.line((px, from.1), (px, dot(s.survival)), 0);
            from = (px, dot(s.survival));
            if s.censored > 0 {
                censors.push((from.0 / 2, from.1 / Resolution::Braille.rows()));
            }
        }
        line.thicken();
        draw_plot(canvas, &up, &line, left, top);
        if colour {
            paint_panel(canvas, (left, top), w, h, false);
        }
        let role = if colour { Role::Paint { fg: Tone::Title, bg: Tone::Panel } } else { Role::Label };
        for (cx, cy) in censors {
            canvas.put(left + cx, top + cy, '+', role, None);
        }
        canvas.text(0, top + h, AT_RISK, Role::TickLabel, None);
        for t in &flags {
            canvas.text(left + t.cell + 1, top + h, &count(curve.at_risk(t.value)), Role::TickLabel, None);
        }
    }
    draw_x_axis(canvas, &flags, left, start + n * step);

    let mut stats = Vec::new();
    if opts.stats {
        for c in &curves {
            let lead = if grouped { format!("{}: ", c.name) } else { String::new() };
            let median = c.median().map_or("not reached".to_string(), full_grouped);
            stats.push(format!("{lead}n={} events={} censored={} median={median}", c.n, c.events, c.n - c.events));
            // The falls first: a time that only censors changes nothing.
            let falls = c.steps.iter().filter(|s| s.events > 0).count();
            let shown: Vec<&Step> = match c.steps.len() > TIMES {
                true => c.steps.iter().filter(|s| s.events > 0).take(TIMES).collect(),
                false => c.steps.iter().collect(),
            };
            for s in &shown {
                stats.push(format!(
                    "{lead}at {}: at_risk={} events={} censored={} survival={}",
                    full_grouped(s.time), s.at_risk, s.events, s.censored, full_grouped(derived(s.survival))
                ));
            }
            if shown.len() < c.steps.len() {
                let mut rest = vec![format!("{} with censored rows only", many(c.steps.len() - falls, "time", "times"))];
                if falls > shown.len() {
                    rest.push(format!("{} with events", many(falls - shown.len(), "later time", "later times")));
                }
                stats.push(format!("{lead}not listed: {}", rest.join(", ")));
            }
        }
    }
    Ok(sheet.done(stats, opts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(time: f64, at_risk: usize, events: usize, censored: usize, survival: f64) -> Step {
        Step { time, at_risk, events, censored, survival }
    }

    #[test]
    fn those_of_one_time_are_all_at_risk_at_it() {
        let rows = [(2.0, false), (2.0, true), (5.0, true), (9.0, false)];
        assert_eq!(kaplan_meier(&rows), [step(2.0, 4, 1, 1, 0.75), step(5.0, 2, 1, 0, 0.375), step(9.0, 1, 0, 1, 0.375)]);
    }

    #[test]
    fn censored_rows_alone_never_lower_the_curve() {
        assert!(kaplan_meier(&[(1.0, false), (3.0, false), (3.0, false)]).iter().all(|s| s.survival == 1.0));
    }

    #[test]
    fn an_event_at_the_start_counts() {
        assert_eq!(kaplan_meier(&[(0.0, true), (4.0, false)])[0], step(0.0, 2, 1, 0, 0.5));
    }
}
