//! `trend calendar`: a colour for every day, months side by side and a row per
//! day of the week, so that a year shows its seasons and its weeks at once.

use std::collections::BTreeMap;

use super::bar::{averaged_by_name, value_labels};
use super::heat::three_digits;
use super::forms::{clean, count, label, many, numeric, of_kind, rows_left, Ask, Ramp, Sheet, Units, HUGE};
use super::{unasked, End, Options};
use crate::canvas::Role;
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::num::{derived, full_grouped, tidy};
use crate::scale::{full_date, month_day, month_year};
use crate::time::{civil_from_days, days_from_civil, month_len, weekday, DateTime, Zone, DAY_MS, MONTHS};
use crate::under::{Span, Spot, Under};
use crate::width::str_width;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// The column of weekday names and years, and the space after it.
const GUTTER: usize = 5;
/// Month names, seven weekdays and a blank.
const STRIP: usize = 9;
/// Strips drawn unless `--top` says how many.
const MOST_STRIPS: usize = 6;
const WIDEST: usize = 3;

/// A day since the epoch counted from Monday.
fn monday(day: i64) -> usize {
    (weekday(day) as usize + 6) % 7
}

fn date(day: i64) -> DateTime {
    DateTime::from_ms(day * DAY_MS)
}

/// A month: its number since year 0.
#[derive(Clone, Copy, PartialEq)]
struct Month(i64);

impl Month {
    fn of(day: i64) -> Month {
        let (year, month, _) = civil_from_days(day);
        Month(year * 12 + i64::from(month) - 1)
    }

    fn year(self) -> i64 {
        self.0.div_euclid(12)
    }

    fn number(self) -> u32 {
        self.0.rem_euclid(12) as u32 + 1
    }

    fn first(self) -> i64 {
        days_from_civil(self.year(), self.number(), 1)
    }

    fn days(self) -> i64 {
        i64::from(month_len(self.year(), self.number()))
    }

    /// The columns of weeks it takes.
    fn weeks(self) -> usize {
        (monday(self.first()) + self.days() as usize).div_ceil(7)
    }
}

fn strip_width(months: &[Month], cell: usize) -> usize {
    GUTTER + months.iter().map(|m| m.weeks() * cell).sum::<usize>() + months.len().saturating_sub(1)
}

/// Months to a strip and cells to a day: whole years where a day still is two
/// cells wide, else the fewest strips on which it is, else one cell a day.
fn layout(months: &[Month], width: usize) -> (usize, usize) {
    let mut thin = None;
    for per in [12, 6, 4, 3, 2, 1] {
        let fits = |cell: usize| months.chunks(per).all(|m| strip_width(m, cell) <= width);
        let Some(cell) = (1..=WIDEST).rev().find(|&c| fits(c)) else { continue };
        if cell >= 2 && (months.len().div_ceil(per) <= 4 || thin.is_none()) {
            return (per, cell);
        }
        thin = thin.or(Some((per, cell)));
    }
    thin.unwrap_or((1, 1))
}

/// The column whose values the days have where none is named.
pub(super) fn unnamed(table: &Table, time: Option<usize>, opts: &Options) -> Option<usize> {
    let time = time.or_else(|| of_kind(table, Kind::Time, &[]).first().copied())?;
    unasked_value(table, time, opts).ok().flatten()
}

fn unasked_value(table: &Table, time: usize, opts: &Options) -> Result<Option<usize>> {
    let zone = zone_of(table, time, opts);
    let day = |v: &Value| match v {
        Value::Time { ms, .. } => Some(zone.wall_ms(*ms).div_euclid(DAY_MS)),
        _ => None,
    };
    let shared = unasked::meet(table.columns[time].values.iter().filter_map(day));
    unasked::value(table, &unasked::open(table, &[]), shared, None, "-y", opts)
}

/// Dates without a zone are taken as they stand.
fn zone_of(table: &Table, time: usize, opts: &Options) -> Zone {
    let naive = |v: &Value| matches!(v, Value::Time { naive: true, .. });
    match table.columns[time].values.iter().any(naive) {
        true => Zone::Utc,
        false => opts.zone.clone(),
    }
}

/// The instant a day begins in a zone, where a clock may skip midnight.
fn begins(day: i64, zone: &Zone) -> f64 {
    let near = day * DAY_MS;
    let (mut before, mut after) = (near - 2 * DAY_MS, near + 2 * DAY_MS);
    while after - before > 1 {
        let middle = before + (after - before) / 2;
        match zone.wall_ms(middle) < near {
            true => before = middle,
            false => after = middle,
        }
    }
    after as f64
}

/// The days of one calendar, by cell.
#[derive(Debug)]
struct Days {
    time: usize,
    width: usize,
    /// When each day begins and ends, and what the chart shows for it.
    cells: Vec<Option<(f64, f64, String)>>,
}

impl Under for Days {
    fn at(&self, x: usize, y: usize) -> Option<Spot> {
        let (from, to, said) = self.cells.get(y * self.width + x)?.clone()?;
        Some(Spot { spans: vec![Span::Between { column: self.time, from, to, closed: false }], said })
    }

    fn is_run(&self) -> bool {
        true
    }

    fn is_tiled(&self) -> bool {
        true
    }
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let time = match ask.x {
        Some(x) if table.columns[x].kind == Kind::Time => x,
        Some(x) => {
            return Err(Error::new(format!("-x {}: a calendar needs a column of dates", clean(&table.columns[x].name)))
                .hint(super::forms::columns_here(table)))
        }
        None => *of_kind(table, Kind::Time, &[]).first().ok_or_else(|| {
            Error::new("a calendar needs a column of dates").hint(super::forms::columns_here(table))
        })?,
    };
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a calendar").hint("one calendar per group: --where COL=VALUE"));
    }
    if ask.ys.len() + usize::from(ask.z.is_some()) > 1 {
        return Err(Error::new("a calendar shows one column of values").hint("keep one -y"));
    }
    let named = ask.ys.first().copied().or(ask.z);
    let value = match named {
        Some(y) => Some(numeric(table, y, "-y")?),
        None => unasked_value(table, time, opts)?,
    };

    let zone = zone_of(table, time, opts);
    // Sum and rows of each day.
    let mut held: BTreeMap<i64, (f64, usize)> = BTreeMap::new();
    let (mut undated, mut blank, mut huge) = (0, 0, 0);
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    for row in 0..table.row_count {
        let Value::Time { ms, .. } = table.columns[time].values[row] else {
            undated += 1;
            continue;
        };
        let day = zone.wall_ms(ms).div_euclid(DAY_MS);
        (first, last) = (first.min(day), last.max(day));
        let v = match value.map(|c| &table.columns[c].values[row]) {
            None => 1.0,
            Some(Value::Num(v)) if v.abs() <= HUGE => *v,
            Some(Value::Num(_)) => {
                huge += 1;
                continue;
            }
            Some(_) => {
                blank += 1;
                continue;
            }
        };
        let day = held.entry(day).or_insert((0.0, 0));
        *day = (day.0 + v, day.1 + 1);
    }
    if held.is_empty() {
        return Err(Error::new("no values to plot").hint("check that -x names the dates and -y the values"));
    }
    let shared = held.values().any(|d| d.1 > 1);
    let mean = value.is_some_and(|c| averaged_by_name(&table.columns[c], opts));
    let mut days: BTreeMap<i64, f64> = held
        .iter()
        .map(|(&day, &(sum, n))| (day, if mean && n > 1 { derived(sum / n as f64) } else { tidy(sum) }))
        .collect();
    // Where rows are counted, a day without one is a day with none.
    if value.is_none() {
        for day in first..=last {
            days.entry(day).or_insert(0.0);
        }
    }

    // More than a year: a strip starts with January, so that months align.
    let (from, to) = (Month::of(first), Month::of(last));
    let long = to.0 - from.0 >= 12;
    let (from, to) = match long {
        true => (Month(from.year() * 12), Month(to.year() * 12 + 11)),
        false => (from, to),
    };
    let width = opts.width;
    // Beyond what is drawn, only the last years are laid out.
    let most = opts.top.unwrap_or(MOST_STRIPS).max(1);
    let from = Month(from.0.max(to.0 + 1 - 12 * most as i64));
    let all: Vec<Month> = (from.0..=to.0).map(Month).collect();
    let (per, cell) = layout(&all, width);

    let units = Units::of(table, value, opts);
    let name = value.map_or("rows".to_string(), |c| clean(&table.columns[c].name));
    let title = opts.title.clone().unwrap_or_else(|| match value {
        Some(_) => format!("{name} by day"),
        None => "Rows by day".to_string(),
    });
    let span = {
        let (a, b) = (date(first), date(last));
        match (a.year == b.year, first == last) {
            (_, true) => full_date(&a),
            (true, _) => format!("{} – {}", month_day(&a), full_date(&b)),
            _ => format!("{} – {}", full_date(&a), full_date(&b)),
        }
    };
    let what = match (value.is_some(), shared, mean) {
        (false, _, _) => format!("{} on each day", units.word().unwrap_or("rows")),
        (true, true, true) => format!("average {name} of each day's rows"),
        (true, true, false) => format!("total {name} of each day"),
        (true, false, _) => format!("{name} on each day"),
    };
    let word = units.word().filter(|w| value.is_some() && !what.contains(*w));
    let mut subtitle = vec![what];
    subtitle.extend(word.map(str::to_string));
    subtitle.push(span);

    let mut notes = Vec::new();
    let length = (last - first + 1) as usize;
    if value.is_none() {
        notes.extend(unasked::note(table, &unasked::open(table, &[]), "-y"));
    }
    let without = length - days.len();
    if without > 0 {
        notes.push(format!("{} of {} have no value", count(without), many(length, "day", "days")));
    }
    if undated > 0 {
        notes.push(format!("{} with no date skipped", many(undated, "row", "rows")));
    }
    if blank > 0 {
        notes.push(format!("{} with no {name} skipped", many(blank, "row", "rows")));
    }
    if huge > 0 {
        notes.push(format!("{} beyond 1e300 not shown", many(huge, "value", "values")));
    }
    notes.extend(table.notes.iter().cloned());

    let strips: Vec<&[Month]> = all.chunks(per).collect();
    let room = rows_left(opts, &subtitle, &notes, usize::MAX - STRIP).saturating_sub(2) / STRIP;
    let shown = strips.len().min(if opts.top.is_some() { usize::MAX } else { MOST_STRIPS }).min(room.max(1));
    // A strip of empty months at either end is not drawn.
    let strips: Vec<&[Month]> = strips
        .into_iter()
        .filter(|s| s[0].first() <= last && s[s.len() - 1].first() + s[s.len() - 1].days() > first)
        .collect();
    let strips = &strips[strips.len().saturating_sub(shown)..];
    let start = strips[0][0].first().max(first);
    if start > first {
        notes.insert(0, format!("shown from {}; the numbers above speak of all {}", full_date(&date(start)), many(length, "day", "days")));
    }

    let values: Vec<f64> = days.range(start..).map(|d| *d.1).collect();
    let ramp = Ramp::over(&values, ask.ascii);

    let weekday_mean = |days: &mut dyn Iterator<Item = (i64, f64)>| -> [Option<f64>; 7] {
        let mut sums = [(0.0, 0usize); 7];
        for (day, v) in days {
            let sum = &mut sums[monday(day)];
            *sum = (sum.0 + v, sum.1 + 1);
        }
        sums.map(|(sum, n)| (n > 0).then(|| derived(sum / n as f64)))
    };
    let overall = weekday_mean(&mut days.iter().map(|(d, v)| (*d, *v)));

    let summary = || {
        let low = opts.leading() == End::Lowest;
        let pick = |a: f64, b: f64| if low { a.min(b) } else { a.max(b) };
        let end = days.values().copied().reduce(pick).unwrap_or_default();
        let mut at = days.iter().filter(|d| *d.1 == end).map(|d| *d.0);
        let on = date(at.next().unwrap_or(first));
        let more = at.count();
        if more + 1 == days.len() && more > 0 {
            return format!("every day is {}", units.say(&label(end)));
        }
        let on = if date(first).year == date(last).year { month_day(&on) } else { full_date(&on) };
        let also = match more {
            0 => String::new(),
            1 => " and one more day".to_string(),
            n => format!(" and {n} more days"),
        };
        let lead = format!("the {} is {} on {on}{also}", if low { "lowest" } else { "highest" }, units.say(&label(end)));
        // A day of the week is typical once there are a few of each.
        let ends = overall.iter().flatten().copied().reduce(f64::max).zip(overall.iter().flatten().copied().reduce(f64::min));
        match ends.filter(|(a, b)| a > b && length >= 28 && overall.iter().all(Option::is_some)) {
            Some((most, least)) => {
                let day = |v: f64| {
                    let i = overall.iter().position(|m| *m == Some(v)).unwrap_or(0);
                    ["Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays", "Sundays"][i]
                };
                format!("{lead}, {} average {} and {} {}", day(most), units.sign(&label(three_digits(most))), day(least), units.sign(&label(three_digits(least))))
            }
            None => lead,
        }
    };

    let mut sheet = Sheet::new(&title, &subtitle, summary, strips.len() * STRIP + 1, notes.clone(), opts);
    let widest = strips.iter().map(|m| strip_width(m, cell)).max().unwrap_or(0);
    // The mean of each day of the week, where there is room beside the days.
    let side: Vec<[Option<f64>; 7]> = strips
        .iter()
        .map(|m| {
            let end = m[m.len() - 1];
            let range = days.range(m[0].first().max(start)..end.first() + end.days());
            weekday_mean(&mut range.map(|(d, v)| (*d, *v)))
        })
        .collect();
    let means: Vec<f64> = side.iter().flatten().flatten().map(|v| three_digits(*v)).collect();
    let mut texts = value_labels(&means, None).into_iter();
    let texts: Vec<Vec<Option<String>>> =
        side.iter().map(|s| s.iter().map(|v| v.and_then(|_| texts.next())).collect()).collect();
    let head = "average";
    let side_cells = texts.iter().flatten().flatten().map(|t| str_width(t)).max().unwrap_or(0).max(head.len());
    let beside = widest + 2 + side_cells <= width && length >= 14;

    let empty = if ask.ascii || opts.surface == crate::frame::Surface::Plain { '-' } else { '·' };
    let canvas = &mut sheet.canvas;
    let mut said_year = None;
    let mut under = Days { time, width: widest, cells: vec![None; widest * strips.len() * STRIP] };
    for (s, months) in strips.iter().enumerate() {
        let top = sheet.top + s * STRIP;
        let year = months[0].year();
        if said_year != Some(year) {
            canvas.text(0, top, &year.to_string(), Role::Subtitle, None);
        }
        for (k, name) in WEEKDAYS.iter().enumerate() {
            canvas.text(0, top + 1 + k, name, Role::TickLabel, None);
        }
        let mut x = GUTTER;
        for (i, month) in months.iter().enumerate() {
            let cells = month.weeks() * cell;
            let short = MONTHS[month.number() as usize - 1];
            let full = month_year(&date(month.first()));
            let turns = i > 0 && month.number() == 1 && str_width(&full) <= cells;
            canvas.text(x, top, if turns { &full } else { short }, Role::XTick, None);
            said_year = (i == 0 || turns).then(|| month.year()).or(said_year);
            let from = monday(month.first());
            for d in 0..month.days() {
                let day = month.first() + d;
                let at = from + d as usize;
                let place = (x + at / 7 * cell, top + 1 + at % 7);
                if (first..=last).contains(&day) {
                    let said = match (days.get(&day), held.get(&day)) {
                        // One row says its own value.
                        (Some(_), Some((_, 1))) | (_, None) => String::new(),
                        (Some(&v), _) if value.is_some() => format!("{} {}", if mean { "average" } else { "total" }, units.say(&full_grouped(v))),
                        _ => String::new(),
                    };
                    let it = (begins(day, &zone), begins(day + 1, &zone), format!("{}{}{said}", WEEKDAYS[at % 7], if said.is_empty() { "" } else { ", " }));
                    let row = (place.1 - sheet.top) * widest + place.0;
                    under.cells[row..row + cell].fill(Some(it));
                }
                match days.get(&day) {
                    Some(&v) => ramp.fill(canvas, place, cell, ramp.step(v), ""),
                    None if (first..=last).contains(&day) => {
                        canvas.put(place.0 + (cell - 1) / 2, place.1, empty, Role::Subtitle, None);
                    }
                    None => {}
                }
            }
            x += cells + 1;
        }
        if beside {
            let right = widest + 2 + side_cells;
            canvas.text(right - head.len(), top, head, Role::Subtitle, None);
            for (k, text) in texts[s].iter().enumerate() {
                let Some(text) = text else { continue };
                canvas.text(right - str_width(text), top + 1 + k, text, Role::Subtitle, None);
            }
        }
    }
    canvas.lies_under((0, sheet.top, widest, strips.len() * STRIP), under);
    let row = sheet.top + strips.len() * STRIP;
    let room = width.saturating_sub(GUTTER).min(48);
    let end = ramp.key(canvas, (GUTTER, row), room, &|v| units.sign(&label(v)));
    let said = format!("{empty} no value");
    if days.range(start..).count() < (last - start + 1) as usize && end + 3 + str_width(&said) <= width {
        canvas.text(end + 3, row, &said, Role::TickLabel, None);
    }

    let mut stats = Vec::new();
    if opts.stats {
        let most = days.iter().fold((first, f64::NEG_INFINITY), |m, (&d, &v)| if v > m.1 { (d, v) } else { m });
        let least = days.iter().fold((first, f64::INFINITY), |m, (&d, &v)| if v < m.1 { (d, v) } else { m });
        let total: f64 = days.values().sum();
        stats.push(format!(
            "{name}: days={} min={} ({}) max={} ({}) mean={}{}",
            days.len(),
            full_grouped(least.1),
            full_date(&date(least.0)),
            full_grouped(most.1),
            full_date(&date(most.0)),
            full_grouped(derived(total / days.len() as f64)),
            if mean { String::new() } else { format!(" total={}", full_grouped(tidy(total))) },
        ));
        let named: Vec<String> = overall
            .iter()
            .zip(WEEKDAYS)
            .filter_map(|(v, d)| Some(format!("{d} {}", full_grouped((*v)?))))
            .collect();
        stats.push(format!("mean by weekday: {}", named.join(", ")));
        let mut months: BTreeMap<i64, (f64, usize)> = BTreeMap::new();
        for (&day, &v) in &days {
            let sum = months.entry(Month::of(day).0).or_insert((0.0, 0));
            *sum = (sum.0 + v, sum.1 + 1);
        }
        let kind = if mean { "mean" } else { "total" };
        let named: Vec<String> = months
            .iter()
            .map(|(&m, &(sum, n))| {
                let v = if mean { derived(sum / n as f64) } else { tidy(sum) };
                format!("{} {}", month_year(&date(Month(m).first())), full_grouped(v))
            })
            .collect();
        stats.push(format!("{kind} by month: {}", named.join(", ")));
    }
    Ok(sheet.done(stats, opts))
}
