//! `trend candle`: open, high, low and close of every day, one candle each.
//! Where there are more days than room, a candle is a week, a month or more.

use super::forms::{block, clean, columns_here, count, ink, many, number, numeric, rows_left, Ask, Sheet, Units};
use super::{default_rows, draw_plot, paint_panel, y_gutter, Options};
use crate::canvas::{Pixels, Role};
use crate::data::{Kind, Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Surface};
use crate::hits::Hits;
use crate::num::{derived, format_value, full_grouped, tidy};
use crate::scale::{full_date, month_day, month_year, y_linear, y_log_tight};
use crate::theme::{Theme, Tone};
use crate::time::{DateTime, Per, Zone, DAY_MS, MONTHS};
use crate::width::str_width;

const LOWER: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const VOLUME_ROWS: usize = 2;

#[derive(Debug, Clone)]
struct Candle {
    /// The wall clock of its first row; the row's number where there is none.
    at: i64,
    name: String,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: Option<f64>,
    /// The wall clock and the name of its last row, and all its rows.
    until: (i64, String),
    rows: Vec<usize>,
}

/// Gold for up and blue for down, as the maps of both signs have it: the two
/// are told apart by every eye.
pub(super) fn tones(theme: Theme) -> (Tone, Tone) {
    match theme {
        Theme::Ember => (Tone::Series(0), Tone::Series(1)),
        Theme::Ink => (Tone::Series(2), Tone::Series(1)),
        Theme::Paper => (Tone::Series(3), Tone::Series(2)),
    }
}

/// The column whose name is or ends with one of `words`.
fn named(table: &Table, words: &[&str]) -> Option<usize> {
    let lower: Vec<String> = table.columns.iter().map(|c| c.name.trim().to_lowercase()).collect();
    let number = |i: &usize| table.columns[*i].kind == Kind::Number;
    let whole = |i: &usize| words.contains(&lower[*i].as_str());
    let part = |i: &usize| lower[*i].split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w)) && !lower[*i].contains("adj");
    (0..lower.len()).filter(number).find(whole).or_else(|| (0..lower.len()).filter(number).find(part))
}

/// A stretch of time a candle can stand for, in ms within a day or by the
/// calendar.
#[derive(Clone, Copy)]
enum Span {
    Within(i64, &'static str),
    Each(Per, &'static str),
}

const SPANS: [Span; 11] = [
    Span::Within(60_000, "minute"),
    Span::Within(300_000, "5 minutes"),
    Span::Within(900_000, "15 minutes"),
    Span::Within(3_600_000, "hour"),
    Span::Within(14_400_000, "4 hours"),
    Span::Each(Per::Day, "day"),
    Span::Each(Per::Week, "week"),
    Span::Each(Per::Month, "month"),
    Span::Each(Per::Quarter, "quarter"),
    Span::Each(Per::Year, "year"),
    Span::Each(Per::Decade, "decade"),
];

impl Span {
    fn key(self, wall: i64) -> i64 {
        match self {
            Span::Within(ms, _) => wall.div_euclid(ms),
            Span::Each(per, _) => per.index(wall),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Span::Within(_, name) | Span::Each(_, name) => name,
        }
    }
}

fn merged(all: &[Candle], span: Span) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    let mut last = None;
    for c in all {
        let key = span.key(c.at);
        match out.last_mut().filter(|_| last == Some(key)) {
            Some(held) => {
                held.high = held.high.max(c.high);
                held.low = held.low.min(c.low);
                held.close = c.close;
                held.volume = held.volume.zip(c.volume).map(|(a, b)| tidy(a + b));
                held.until.clone_from(&c.until);
                held.rows.extend(&c.rows);
            }
            None => out.push(c.clone()),
        }
        last = Some(key);
    }
    out
}

/// Labels under the candles where a year, a month, a day or an hour begins:
/// the finest whose labels keep apart.
fn ticks(all: &[Candle], pitch: usize, timed: bool, limit: usize) -> Vec<(usize, String)> {
    let place = |keep: &dyn Fn(usize) -> Option<String>| -> Option<Vec<(usize, String)>> {
        let found: Vec<(usize, String)> = (0..all.len()).filter_map(|i| Some((i * pitch, keep(i)?))).collect();
        let apart = found.windows(2).all(|w| w[0].0 + str_width(&w[0].1) + 3 <= w[1].0);
        (apart && !found.is_empty()).then_some(found)
    };
    let wall = |i: usize| DateTime::from_ms(all[i].at);
    let mut best: Option<Vec<(usize, String)>> = None;
    if timed {
        let turns = |i: usize, key: &dyn Fn(&DateTime) -> i64| i == 0 || key(&wall(i)) != key(&wall(i - 1));
        let year = |i: usize| turns(i, &|d| d.year);
        let day = |i: usize| turns(i, &|d| d.to_ms().div_euclid(DAY_MS));
        let mut tries: Vec<Box<dyn Fn(usize) -> Option<String>>> = Vec::new();
        for hours in [1i64, 3, 6] {
            tries.push(Box::new(move |i| {
                let d = wall(i);
                let turn = turns(i, &|d| d.to_ms().div_euclid(hours * 3_600_000));
                turn.then(|| if day(i) { month_day(&d) } else { format!("{:02}:00", d.hour) })
            }));
        }
        for days in [1i64, 7, 14] {
            tries.push(Box::new(move |i| turns(i, &|d| (d.to_ms().div_euclid(DAY_MS) + 3).div_euclid(days)).then(|| month_day(&wall(i)))));
        }
        for months in [1i64, 3, 6] {
            tries.push(Box::new(move |i| {
                let d = wall(i);
                let turn = turns(i, &|d| (d.year * 12 + i64::from(d.month) - 1).div_euclid(months));
                turn.then(|| if year(i) { month_year(&d) } else { MONTHS[d.month as usize - 1].to_string() })
            }));
        }
        for years in [1i64, 2, 5, 10, 20, 50] {
            tries.push(Box::new(move |i| turns(i, &|d| d.year.div_euclid(years)).then(|| wall(i).year.to_string())));
        }
        // A start in the middle of a period crowds the label after it: the
        // second try leaves it out.
        for first in [true, false] {
            for t in &tries {
                let found = place(&|i| if first || i > 0 { t(i) } else { None }).filter(|f| f.len() >= 2);
                if best.as_ref().is_none_or(|b| found.as_ref().is_some_and(|f| f.len() > b.len())) {
                    best = found.or(best);
                }
            }
        }
    }
    let best = best.unwrap_or_else(|| {
        let name = |i: usize| if timed { full_date(&wall(i)) } else { all[i].name.clone() };
        (1..=all.len())
            .find_map(|step| place(&|i| (i % step == 0).then(|| name(i))))
            .unwrap_or_default()
    });
    best.into_iter().filter(|(at, text)| at + 1 + str_width(text) <= limit).collect()
}

pub(super) fn draw(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    if ask.by.is_some() {
        return Err(Error::new("--by does not split a candle chart").hint("one chart per name: --where COL=VALUE"));
    }
    let [open, high, low, close] = match ask.ys[..] {
        [] => {
            let find = |words: &[&str]| {
                named(table, words).ok_or_else(|| {
                    Error::new(format!("candle needs open, high, low and close: no column for {}", words[0]))
                        .hint("name them in that order: -y open,high,low,close")
                        .hint(columns_here(table))
                })
            };
            [find(&["open", "o"])?, find(&["high", "h"])?, find(&["low", "l"])?, find(&["close", "last", "c"])?]
        }
        [o, h, l, c] => [o, h, l, c],
        _ => {
            return Err(Error::new(format!("candle takes four columns, got {}", ask.ys.len()))
                .hint("in this order: -y open,high,low,close"))
        }
    };
    for c in [open, high, low, close] {
        numeric(table, c, "-y")?;
    }
    let volume = match ask.z {
        Some(z) => Some(numeric(table, z, "-z")?),
        None => named(table, &["volume", "vol"]),
    };
    let x = ask.x.or_else(|| {
        let kind = |k| (0..table.columns.len()).find(|&i| table.columns[i].kind == k);
        kind(Kind::Time).or_else(|| kind(Kind::Text))
    });
    let timed = x.is_some_and(|x| table.columns[x].kind == Kind::Time);
    let naive = |v: &Value| matches!(v, Value::Time { naive: true, .. });
    let zone = match x.is_some_and(|x| table.columns[x].values.iter().any(naive)) {
        true => Zone::Utc,
        false => opts.zone.clone(),
    };
    let (mut blank, mut wrong) = (0, 0);
    let mut all: Vec<Candle> = Vec::new();
    for row in 0..table.row_count {
        let at = match x.map(|x| &table.columns[x].values[row]) {
            Some(Value::Time { ms, .. }) => Some(zone.wall_ms(*ms)),
            Some(Value::Null) => None,
            _ => Some(row as i64),
        };
        let v = |c| number(table, c, row);
        let (Some(at), Some(o), Some(h), Some(l), Some(c)) = (at, v(open), v(high), v(low), v(close)) else {
            blank += 1;
            continue;
        };
        if h < o.max(c) || l > o.min(c) {
            wrong += 1;
        }
        let name = x.and_then(|x| table.columns[x].label(row)).unwrap_or_else(|| (row + 1).to_string());
        let name = clean(&name);
        all.push(Candle {
            at, name: name.clone(), open: o, high: h, low: l, close: c, volume: volume.and_then(v), until: (at, name), rows: vec![row],
        });
    }
    if all.is_empty() {
        return Err(Error::new("no candles to plot").hint("every row needs a date, an open, a high, a low and a close"));
    }
    if timed {
        all.sort_by_key(|c| c.at);
    }
    // Several rows of one moment would stand over each other.
    if timed && all.windows(2).any(|w| w[0].at == w[1].at) {
        return Err(Error::new("several rows have the same time").hint("for one of several names: --where COL=VALUE"));
    }
    let rows = all.len();
    let given = all.clone();

    let width = opts.width;
    let units = Units::of(table, Some(close), opts);
    let sign = opts.unit.as_deref().and_then(crate::num::Unit::from_symbol).or(table.columns[close].unit);
    let ends = |all: &[Candle]| {
        all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| {
            (a.min(c.low).min(c.open).min(c.close), b.max(c.high).max(c.open).max(c.close))
        })
    };
    let (lo, hi) = ends(&all);
    let log = (opts.log || opts.logy) && lo > 0.0;
    if (opts.log || opts.logy) && lo <= 0.0 {
        return Err(Error::new("a log scale needs prices above 0").hint("drop --log"));
    }
    // What a tick label takes, and the last close beside the plot.
    let last = all[all.len() - 1].clone();
    let last_said = units.sign(&format_value(last.close));
    let scale_at = |rows: usize| {
        let mut y = if log { y_log_tight(lo, hi, rows) } else { y_linear(lo, hi, rows, false) };
        if let Some(unit) = sign {
            y.apply_unit(unit);
        }
        y.with_marks(crate::canvas::Resolution::Eighth)
    };
    let gutter = (3..=24).map(|r| y_gutter(&scale_at(r))).max().unwrap_or(6);
    let cells = width.saturating_sub(gutter + str_width(&last_said) + 1).max(4);

    let mut each = None;
    if all.len() * 2 > cells + 1 && timed {
        for span in SPANS {
            let fewer = merged(&all, span);
            if fewer.len() < all.len() && fewer.len() * 2 <= cells + 1 {
                each = Some(span);
                all = fewer;
                break;
            }
        }
    }
    let most = cells.div_ceil(2);
    let cut = all.len().saturating_sub(most);
    let all = &all[cut..];
    let n = all.len();
    // Odd bodies have a wick in their middle.
    let pitch = [4, 2].into_iter().find(|p| n * p <= cells + 1).unwrap_or(2);
    let body = pitch - 1;

    let mut notes = Vec::new();
    if each.is_some() {
        notes.push("a candle has the first open, the highest high, the lowest low and the last close of its rows".to_string());
    }
    if cut > 0 {
        notes.push(format!("the last {} of {}", count(n), many(n + cut, "candle", "candles")));
    }
    if wrong > 0 {
        notes.push(format!("{} have an open or close outside of high and low, drawn as given", many(wrong, "row", "rows")));
    }
    if blank > 0 {
        notes.push(format!("{} with a missing value skipped", many(blank, "row", "rows")));
    }
    notes.extend(table.notes.iter().cloned());
    let date = |at: i64| DateTime::from_ms(at);
    let within = timed && given.iter().any(|c| c.at.rem_euclid(DAY_MS) != 0);
    let same_year = date(given[0].at).year == date(last.at).year;
    let on = |c: &Candle| {
        if !timed {
            return c.name.clone();
        }
        let d = date(c.at);
        let day = if same_year { month_day(&d) } else { full_date(&d) };
        if within { format!("{day} {:02}:{:02}", d.hour, d.minute) } else { day }
    };
    let title = opts.title.clone().unwrap_or_else(|| "Open, high, low and close".to_string());
    let mut subtitle = vec![match each {
        Some(span) => format!("each candle is a {}", span.name()),
        None => format!("open, high, low and close of {}", many(rows, "row", "rows")),
    }];
    if let Some(Span::Within(_, name)) = each.filter(|s| s.name().starts_with(|c: char| c.is_ascii_digit())) {
        subtitle[0] = format!("each candle is {name}");
    }
    if timed {
        let (a, b) = (date(given[0].at), date(last.at));
        subtitle.push(if a.year == b.year { format!("{} – {}", month_day(&a), full_date(&b)) } else { format!("{} – {}", full_date(&a), full_date(&b)) });
    }
    subtitle.extend(units.word().map(str::to_string));
    if log {
        subtitle.push("log scale".to_string());
    }
    let top_of = |a: &Candle, b: &Candle| b.high.total_cmp(&a.high).is_gt();
    let highest = given.iter().fold(&given[0], |m, c| if top_of(m, c) { c } else { m });
    let lowest = given.iter().fold(&given[0], |m, c| if c.low < m.low { c } else { m });
    let summary = || {
        let first = given[0].open;
        let say = |v: f64| units.say(&format_value(v));
        let moved = if given.len() > 1 && first > 0.0 {
            let change = derived((last.close - first) / first * 100.0);
            let way = if change < 0.0 { "down" } else { "up" };
            format!(", {way} {}% from the first open", format_value((change.abs() * 10.0).round() / 10.0))
        } else {
            String::new()
        };
        format!("closed at {}{moved}, with a high of {} on {}", say(last.close), say(highest.high), on(highest))
    };

    let volumes = all.iter().any(|c| c.volume.is_some()) && opts.height.is_none_or(|h| h >= 20);
    let under = if volumes { VOLUME_ROWS + 1 } else { 0 };
    let room = rows_left(opts, &subtitle, &notes, default_rows(width) + under + 3).saturating_sub(under + 3).max(3);
    let y = scale_at(room);
    let left = y_gutter(&y);
    let w = ((n - 1) * pitch + body).max(1);
    let h = y.rows();
    let mut sheet = Sheet::new(&title, &subtitle, summary, h + under + 3, notes, opts);
    let top = sheet.top;
    let canvas = &mut sheet.canvas;
    let colour = opts.surface == Surface::Colour;
    draw_plot(canvas, &y, &Pixels::new(w, h), left, top);
    if colour {
        paint_panel(canvas, (left, top), w, h, false);
    }
    let (up, down) = tones(opts.theme);
    let fill = |rose: bool| match (colour, ask.ascii, rose) {
        (true, ..) | (_, false, true) => '█',
        (_, false, false) => '░',
        (_, true, true) => '#',
        (_, true, false) => 'o',
    };
    // What each candle on the screen is, on its body, its wick and its volume.
    let mut hits = Hits::new(w, h + under);
    let told: Vec<usize> = all
        .iter()
        .map(|c| {
            let price = |v: f64| units.sign(&full_grouped(v));
            let (from, to) = (on(c), on(&Candle { at: c.until.0, name: c.until.1.clone(), ..c.clone() }));
            let when = if c.rows.len() > 1 && from != to { format!("{from} to {to}") } else { from };
            let traded = match (c.volume, volume) {
                (Some(v), _) => format!(" · vol {}", full_grouped(v)),
                (None, Some(_)) if c.rows.len() > 1 => " · vol missing on some rows".to_string(),
                (None, Some(_)) => " · no vol".to_string(),
                _ => String::new(),
            };
            let said = format!(
                "{when} · O {} H {} L {} C {}{traded}",
                price(c.open), price(c.high), price(c.low), price(c.close)
            );
            hits.add(said, c.rows.clone())
        })
        .collect();
    for (i, c) in all.iter().enumerate() {
        let rose = c.close >= c.open;
        let tone = if rose { up } else { down };
        let role = ink(opts, tone, true);
        let series = Some(if let Tone::Series(s) = tone { s } else { 0 });
        let x = left + i * pitch;
        let middle = x + body / 2;
        // Eighths of a row from the top of the plot.
        let at = |v: f64| y.pos(v).round().clamp(0.0, (h * 8) as f64) as usize;
        let (wick, shut) = ((at(c.high), at(c.low)), (at(c.open.max(c.close)), at(c.open.min(c.close))));
        let mut shown = false;
        for row in 0..h {
            let (from, to) = (row * 8, row * 8 + 8);
            // Half rows for the wick: as fine as its glyphs are.
            let half = |a: usize, b: usize| wick.0 < b && wick.1 > a;
            let glyph = match (half(from, from + 4), half(from + 4, to)) {
                (true, true) => Some('│'),
                (true, false) => Some('╵'),
                (false, true) => Some('╷'),
                _ => None,
            };
            let covered = shut.1.min(to).saturating_sub(shut.0.max(from));
            if covered >= 2 {
                // Whole cells are paint, for ink leaves a line under each. Under
                // its top a body fills the lower eighths of a cell; its end
                // is drawn to the nearer row. Where a wick goes on from
                // there, the cell is all body or all wick: no gap is between.
                let goes_on = wick.0 < from && shut.0 >= from || wick.1 > to && shut.1 <= to;
                let alone = shut.0 >= from && shut.1 <= to;
                let (ch, on) = match () {
                    () if !colour => {
                        let near = covered >= 4 || alone;
                        (near.then(|| fill(rose)), false)
                    }
                    () if covered == 8 || goes_on && covered >= 4 => (Some('█'), false),
                    () if goes_on => (None, false),
                    () if shut.1 >= to => (Some(LOWER[covered]), shut.1 > to),
                    () => ((covered >= 4).then_some('█'), false),
                };
                match ch {
                    Some(ch) => {
                        shown = true;
                        for k in 0..body {
                            let solid = if colour && ch == '█' { Role::Paint { fg: tone, bg: tone } } else { role };
                            canvas.put(x + k, top + row, ch, solid, series);
                            hits.put(x + k - left, row, told[i]);
                            // The line Terminal leaves under a block is closed.
                            if on {
                                canvas.underline(x + k, top + row);
                            }
                        }
                    }
                    None => {
                        if let Some(ch) = glyph {
                            canvas.put(middle, top + row, ch, role, series);
                            hits.put(middle - left, row, told[i]);
                        }
                    }
                }
            } else if let Some(ch) = glyph {
                canvas.put(middle, top + row, ch, role, series);
                hits.put(middle - left, row, told[i]);
            }
        }
        // A body too short for a block is a bar at its place.
        if !shown {
            let row = ((shut.0 + shut.1) / 2 / 8).min(h - 1);
            for k in 0..body {
                canvas.put(x + k, top + row, '━', role, series);
                hits.put(x + k - left, row, told[i]);
            }
            if wick.1 > wick.0 + 1 {
                canvas.put(middle, top + row, '┿', role, series);
            }
        }
    }
    let role = ink(opts, if last.close >= all[n - 1].open { up } else { down }, false);
    let row = top + (y.pos(last.close) / 8.0 - 1e-9).floor().clamp(0.0, (h - 1) as f64) as usize;
    canvas.text(left + w + 1, row, &last_said, if colour { role } else { Role::Label }, Some(0));

    let mut row = top + h;
    if volumes {
        let high = all.iter().filter_map(|c| c.volume).fold(0.0, f64::max);
        for (i, c) in all.iter().enumerate() {
            let Some(v) = c.volume.filter(|v| *v > 0.0 && high > 0.0) else { continue };
            let eighths = ((v / high * (VOLUME_ROWS * 8) as f64).round() as usize).max(1);
            for k in 0..VOLUME_ROWS {
                let part = eighths.saturating_sub(k * 8).min(8);
                for b in 0..body {
                    if part > 0 {
                        canvas.put(left + i * pitch + b, row + VOLUME_ROWS - k, LOWER[part], block(opts, Tone::Rest, part), Some(0));
                        hits.put(i * pitch + b, h + VOLUME_ROWS - k, told[i]);
                        if k > 0 && colour {
                            canvas.underline(left + i * pitch + b, row + VOLUME_ROWS - k);
                        }
                    }
                }
            }
        }
        // Its scale is said: the tallest bar is this many.
        let said = format!("volume, up to {}", format_value(high));
        canvas.text(left, row, &said, Role::TickLabel, None);
        row += VOLUME_ROWS + 1;
    }
    let summed = [close].into_iter().chain(volume).collect();
    canvas.lies_under((left, top, w, h + under), hits.summed_by(summed).done());
    for (at, text) in ticks(all, pitch, timed, width - left) {
        canvas.put(left + at + body / 2, row, '│', Role::XTick, None);
        canvas.text(left + at + body / 2 + 1, row, &text, Role::XTick, None);
    }
    let key = [(up, "closed at or above its open", true), (down, "below", false)];
    let mut at = left;
    for (tone, text, rose) in key {
        let role = if colour { Role::Paint { fg: tone, bg: Tone::Ground } } else { Role::Mark };
        canvas.put(at, row + 2, if colour { '█' } else { fill(rose) }, role, Some(0));
        canvas.text(at + 2, row + 2, text, Role::TickLabel, None);
        at += 5 + str_width(text);
    }

    let mut stats = Vec::new();
    if opts.stats {
        stats.push(format!(
            "rows={} first open={} last close={} high={} ({}) low={} ({})",
            count(rows),
            full_grouped(given[0].open),
            full_grouped(last.close),
            full_grouped(highest.high),
            on(highest),
            full_grouped(lowest.low),
            on(lowest),
        ));
        let rose = given.iter().filter(|c| c.close >= c.open).count();
        stats.push(format!("closed at or above the open: {} of {}", count(rose), count(rows)));
        for c in all.iter().skip(n.saturating_sub(10)) {
            let volume = c.volume.map_or(String::new(), |v| format!(" volume={}", full_grouped(v)));
            stats.push(format!(
                "{}: open={} high={} low={} close={}{volume}",
                on(c), full_grouped(c.open), full_grouped(c.high), full_grouped(c.low), full_grouped(c.close)
            ));
        }
    }
    Ok(sheet.done(stats, opts))
}
