//! Calendar math, time parsing and time zones.
//!
//! Instants are unix milliseconds in UTC. The calendar is proleptic Gregorian
//! and valid for years 1 to 9999.

use crate::error::{Error, Result};

pub const DAY_MS: i64 = 86_400_000;

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The inverse of [`days_from_civil`].
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 0 is Sunday.
pub fn weekday(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

pub fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub fn month_len(y: i64, m: u32) -> u32 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => 31,
    }
}

/// A length of time rows are counted over. Weeks start on Monday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Per {
    Day,
    Week,
    Month,
    Quarter,
    Year,
    /// Asked for only: never chosen for the reader.
    Decade,
}

impl Per {
    /// From the finest to the coarsest.
    pub const ALL: [Per; 5] = [Per::Day, Per::Week, Per::Month, Per::Quarter, Per::Year];

    pub fn name(self) -> &'static str {
        match self {
            Per::Day => "day",
            Per::Week => "week",
            Per::Month => "month",
            Per::Quarter => "quarter",
            Per::Year => "year",
            Per::Decade => "decade",
        }
    }

    /// The number of the period a wall-clock time is in, counted without gaps.
    pub fn index(self, wall_ms: i64) -> i64 {
        let days = wall_ms.div_euclid(DAY_MS);
        let (y, m, _) = civil_from_days(days);
        match self {
            Per::Day => days,
            // Day 0 was a Thursday.
            Per::Week => (days + 3).div_euclid(7),
            Per::Month => y * 12 + i64::from(m) - 1,
            Per::Quarter => y * 4 + i64::from((m - 1) / 3),
            Per::Year => y,
            Per::Decade => y.div_euclid(10),
        }
    }

    /// The first day of period `index`.
    pub fn start(self, index: i64) -> DateTime {
        let month = |months: i64| {
            DateTime::date(months.div_euclid(12), months.rem_euclid(12) as u32 + 1, 1)
        };
        match self {
            Per::Day => DateTime::from_ms(index * DAY_MS),
            Per::Week => DateTime::from_ms((index * 7 - 3) * DAY_MS),
            Per::Month => month(index),
            Per::Quarter => month(index * 3),
            Per::Year => DateTime::date(index, 1, 1),
            Per::Decade => DateTime::date(index * 10, 1, 1),
        }
    }
}

/// The instant taken for now: `TREND_NOW` (an ISO date or date-time, UTC) when
/// it is set to one, else the system clock.
pub fn now_ms() -> i64 {
    let given = std::env::var("TREND_NOW").ok();
    if let Some(stamp) = given.and_then(|s| parse_time(s.trim(), false)) {
        return stamp.ms;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A broken-down wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub milli: u32,
}

impl DateTime {
    pub fn date(year: i64, month: u32, day: u32) -> Self {
        DateTime {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            milli: 0,
        }
    }

    pub fn from_ms(ms: i64) -> Self {
        let (year, month, day) = civil_from_days(ms.div_euclid(DAY_MS));
        let rest = ms.rem_euclid(DAY_MS) as u32;
        DateTime {
            year,
            month,
            day,
            hour: rest / 3_600_000,
            minute: rest / 60_000 % 60,
            second: rest / 1000 % 60,
            milli: rest % 1000,
        }
    }

    pub fn to_ms(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day) * DAY_MS
            + i64::from(self.hour) * 3_600_000
            + i64::from(self.minute) * 60_000
            + i64::from(self.second) * 1000
            + i64::from(self.milli)
    }

    fn valid(&self) -> bool {
        (1..=9999).contains(&self.year)
            && (1..=12).contains(&self.month)
            && self.day >= 1
            && self.day <= month_len(self.year, self.month)
            && self.hour < 24
            && self.minute < 60
            && self.second < 61
    }
}

/// A parsed time. `naive` means the text named no zone; it is stored as UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub ms: i64,
    pub naive: bool,
    /// Seconds east of UTC, where the text named a zone.
    pub offset: Option<i32>,
}

/// The two leading fields of an `a/b/yyyy` date, used to decide the order.
pub fn slash_fields(s: &str) -> Option<(u32, u32)> {
    let mut c = Cursor::new(s.trim());
    let a = c.digits(1, 2)?;
    c.eat('/').then_some(())?;
    let b = c.digits(1, 2)?;
    c.eat('/').then_some(())?;
    c.year()?;
    Some((a, b))
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a str) -> Self {
        Cursor {
            s: s.as_bytes(),
            i: 0,
        }
    }

    fn done(&self) -> bool {
        self.i >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c as u8) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    /// Between `min` and `max` digits, and not followed by another digit.
    fn digits(&mut self, min: usize, max: usize) -> Option<u32> {
        let start = self.i;
        let mut v = 0u32;
        while self.i - start < max && self.peek().is_some_and(|b| b.is_ascii_digit()) {
            v = v * 10 + u32::from(self.s[self.i] - b'0');
            self.i += 1;
        }
        if self.i - start < min || self.peek().is_some_and(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(v)
    }

    /// A year of four digits, or of two: 00 to 69 are 2000 to 2069.
    fn year(&mut self) -> Option<i64> {
        let start = self.i;
        let v = i64::from(self.digits(2, 4)?);
        match self.i - start {
            4 => Some(v),
            2 => Some(if v < 70 { 2000 + v } else { 1900 + v }),
            _ => None,
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let start = self.i;
        while self.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            self.i += 1;
        }
        &self.s[start..self.i]
    }

    fn spaces(&mut self) -> bool {
        let start = self.i;
        while self.eat(' ') {}
        self.i > start
    }
}

fn month_from_word(w: &[u8]) -> Option<u32> {
    let w = std::str::from_utf8(w).ok()?.to_ascii_lowercase();
    if w.len() < 3 {
        return None;
    }
    MONTH_NAMES
        .iter()
        .position(|name| w == *name || w == name[..3] || (w == "sept" && *name == "september"))
        .map(|i| i as u32 + 1)
}

/// Parse a time. `day_first` reads `a/b/yyyy` as day/month/year.
pub fn parse_time(s: &str, day_first: bool) -> Option<Stamp> {
    let s = s.trim();
    let first = *s.as_bytes().first()?;
    let mut c = Cursor::new(s);
    if matches!(first, b'Q' | b'q') {
        // `Q3 2026`
        c.i += 1;
        let q = c.digits(1, 1)?;
        (c.spaces() || c.eat('-')).then_some(())?;
        let year = i64::from(c.digits(4, 4)?);
        return quarter(year, q).filter(|_| c.done());
    }
    // `Thu, 01 Jan 2026 09:30:00 +0000`, as mail and web servers write it.
    if let Some((day, rest)) = s.split_once(", ") {
        let named = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].contains(&day);
        if named && rest.starts_with(|c: char| c.is_ascii_digit()) {
            return parse_time(rest.strip_suffix(" GMT").map_or(rest.to_string(), |r| format!("{r}Z")).as_str(), true);
        }
    }
    if first.is_ascii_alphabetic() {
        return parse_month_first(&mut c);
    }
    if !first.is_ascii_digit() {
        return None;
    }
    let lead = c.digits(1, 4)?;
    let lead_len = c.i;
    if lead_len == 4 {
        let year = i64::from(lead);
        let spaced = matches!(
            s.as_bytes().get(4..6),
            Some(b"-Q" | b" Q") | Some(b"-q" | b" q")
        );
        if c.eat('Q') || c.eat('q') || (spaced && (c.eat('-') || c.eat(' ')) && (c.eat('Q') || c.eat('q'))) {
            let q = c.digits(1, 1)?;
            return quarter(year, q).filter(|_| c.done());
        }
        // `2026-W14`: the Monday of that ISO week.
        if matches!(s.as_bytes().get(4..6), Some(b"-W") | Some(b"-w"))
            && c.eat('-')
            && (c.eat('W') || c.eat('w'))
        {
            let week = c.digits(1, 2)?;
            // Week 1 holds 4 January.
            let fourth = days_from_civil(year, 1, 4);
            let monday = fourth - i64::from((weekday(fourth) + 6) % 7) + i64::from(week.checked_sub(1)?) * 7;
            let (y, m, d) = civil_from_days(monday);
            return (week <= 53 && c.done()).then(|| naive(DateTime::date(y, m, d))).flatten();
        }
        let sep = if c.eat('-') {
            '-'
        } else if c.eat('/') {
            '/'
        } else {
            return None;
        };
        let month = c.digits(1, 2)?;
        if c.done() {
            return (sep == '-')
                .then(|| naive(DateTime::date(year, month, 1)))
                .flatten();
        }
        c.eat(sep).then_some(())?;
        let day = c.digits(1, 2)?;
        return parse_clock(&mut c, DateTime::date(year, month, day));
    }
    if lead_len > 2 {
        return None;
    }
    // `10.04.2026` is day first, always.
    if c.eat('.') {
        let month = c.digits(1, 2)?;
        c.eat('.').then_some(())?;
        let year = c.year()?;
        return parse_clock(&mut c, DateTime::date(year, month, lead));
    }
    if c.eat('/') {
        if c.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            let month = month_from_word(c.word())?;
            c.eat('/').then_some(())?;
            let year = c.year()?;
            let d = DateTime::date(year, month, lead);
            return if c.eat(':') {
                parse_clock_body(&mut c, d)
            } else {
                parse_clock(&mut c, d)
            };
        }
        let second = c.digits(1, 2)?;
        c.eat('/').then_some(())?;
        let year = c.year()?;
        let (month, day) = if day_first {
            (second, lead)
        } else {
            (lead, second)
        };
        return parse_clock(&mut c, DateTime::date(year, month, day));
    }
    // "1 Nov 2026", "1-Nov-2026", "1-Nov-26"
    let dashed = c.eat('-');
    (dashed || c.spaces()).then_some(())?;
    let month = month_from_word(c.word())?;
    c.eat('.');
    let year = if dashed {
        c.eat('-').then_some(())?;
        c.year()?
    } else {
        c.spaces().then_some(())?;
        c.year()?
    };
    parse_clock(&mut c, DateTime::date(year, month, lead))
}

/// "Nov 1, 2026", "November 2026"
fn parse_month_first(c: &mut Cursor<'_>) -> Option<Stamp> {
    let month = month_from_word(c.word())?;
    c.eat('.');
    if c.eat('-') {
        // "Jan-2026", but not "Jan-15".
        let year = c.digits(4, 4)?;
        return (c.done()).then(|| naive(DateTime::date(i64::from(year), month, 1))).flatten();
    }
    c.spaces().then_some(())?;
    let at = c.i;
    if let Some(year) = c.digits(4, 4) {
        if c.done() {
            return naive(DateTime::date(i64::from(year), month, 1));
        }
    }
    c.i = at;
    let day = c.digits(1, 2)?;
    let comma = c.eat(',');
    let space = c.spaces();
    (comma || space).then_some(())?;
    let year = i64::from(c.digits(4, 4)?);
    parse_clock(c, DateTime::date(year, month, day))
}

/// The kind of period a time was written as. A quarter and a week are read as
/// their first day, and are named as the file writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    Date,
    Quarter,
    Week,
}

/// How a text `parse_time` reads was written.
pub fn written(s: &str) -> Written {
    let s = s.trim();
    let bytes = s.as_bytes();
    let year_first = bytes.len() > 4 && bytes[..4].iter().all(u8::is_ascii_digit);
    if bytes.first().is_some_and(|b| matches!(b, b'Q' | b'q'))
        || year_first && s[4..].trim_start_matches(['-', ' ']).starts_with(['Q', 'q'])
    {
        Written::Quarter
    } else if year_first && s[4..].starts_with('-') && matches!(s.as_bytes().get(5), Some(b'W') | Some(b'w')) {
        Written::Week
    } else {
        Written::Date
    }
}

impl Written {
    /// The name of the quarter or ISO week a wall time is in, and its year;
    /// `None` for a date.
    pub fn period(self, wall_ms: i64) -> Option<(String, i64)> {
        match self {
            Written::Date => None,
            Written::Quarter => {
                let d = DateTime::from_ms(wall_ms);
                Some((format!("Q{}", (d.month - 1) / 3 + 1), d.year))
            }
            Written::Week => {
                // A week belongs to the year of its Thursday.
                let days = wall_ms.div_euclid(86_400_000);
                let thursday = days - i64::from((weekday(days) + 6) % 7) + 3;
                let (year, _, _) = civil_from_days(thursday);
                let week = (thursday - days_from_civil(year, 1, 1)) / 7 + 1;
                Some((format!("W{week:02}"), year))
            }
        }
    }
}

fn quarter(year: i64, q: u32) -> Option<Stamp> {
    (1..=4)
        .contains(&q)
        .then(|| naive(DateTime::date(year, q * 3 - 2, 1)))
        .flatten()
}

fn naive(d: DateTime) -> Option<Stamp> {
    d.valid().then(|| Stamp {
        ms: d.to_ms(),
        naive: true,
        offset: None,
    })
}

/// The optional ` hh:mm[:ss[.fff]][zone]` tail.
fn parse_clock(c: &mut Cursor<'_>, d: DateTime) -> Option<Stamp> {
    if c.done() {
        return naive(d);
    }
    if !c.eat('T') && !c.eat('t') && !c.spaces() {
        return None;
    }
    parse_clock_body(c, d)
}

fn parse_clock_body(c: &mut Cursor<'_>, mut d: DateTime) -> Option<Stamp> {
    d.hour = c.digits(1, 2)?;
    c.eat(':').then_some(())?;
    d.minute = c.digits(2, 2)?;
    if c.eat(':') {
        d.second = c.digits(2, 2)?;
        if c.eat('.') {
            let start = c.i;
            let mut ms = 0;
            while c.peek().is_some_and(|b| b.is_ascii_digit()) {
                if c.i - start < 3 {
                    ms = ms * 10 + u32::from(c.s[c.i] - b'0');
                }
                c.i += 1;
            }
            let n = c.i - start;
            if n == 0 {
                return None;
            }
            d.milli = ms * 10u32.pow(3 - n.min(3) as u32);
        }
    }
    if !d.valid() {
        return None;
    }
    if c.done() {
        return naive(d);
    }
    c.spaces();
    let offset = if c.eat('Z') || c.eat('z') {
        0
    } else if c.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
        if matches!(c.word(), b"UTC" | b"utc" | b"GMT" | b"gmt") && c.done() {
            0
        } else {
            return None;
        }
    } else {
        let sign: i64 = if c.eat('+') {
            1
        } else if c.eat('-') {
            -1
        } else {
            return None;
        };
        let start = c.i;
        let v = c.digits(1, 4)?;
        let (h, m) = match c.i - start {
            1 => (v, if c.eat(':') { c.digits(2, 2)? } else { 0 }),
            4 => (v / 100, v % 100),
            2 => {
                let m = if c.eat(':') { c.digits(2, 2)? } else { 0 };
                (v, m)
            }
            _ => return None,
        };
        if h > 23 || m > 59 {
            return None;
        }
        sign * i64::from(h * 3600 + m * 60)
    };
    c.done().then(|| Stamp {
        ms: d.to_ms() - offset * 1000,
        naive: false,
        offset: Some(offset as i32),
    })
}

/// When a DST rule takes effect within a year.
#[derive(Debug, Clone, Copy)]
enum RuleDay {
    /// `Jn`: day 1..365, never counting Feb 29.
    Julian(u32),
    /// `n`: day 0..365, counting Feb 29.
    Ordinal(u32),
    /// `Mm.w.d`
    Month(u32, u32, u32),
}

impl RuleDay {
    fn days(self, year: i64) -> i64 {
        let jan1 = days_from_civil(year, 1, 1);
        match self {
            RuleDay::Julian(n) => jan1 + i64::from(n) - 1 + i64::from(is_leap(year) && n > 59),
            RuleDay::Ordinal(n) => jan1 + i64::from(n),
            RuleDay::Month(m, w, d) => {
                let first = days_from_civil(year, m, 1);
                let mut day = 1 + (d + 7 - weekday(first)) % 7 + (w - 1) * 7;
                if day > month_len(year, m) {
                    day -= 7;
                }
                first + i64::from(day) - 1
            }
        }
    }
}

/// The POSIX TZ string in a TZif footer, for instants after the last
/// transition.
#[derive(Debug, Clone, Copy)]
struct PosixRule {
    std: i32,
    dst: Option<(i32, RuleDay, i64, RuleDay, i64)>,
}

impl PosixRule {
    fn parse(s: &str) -> Option<PosixRule> {
        let mut c = Cursor::new(s);
        let name = |c: &mut Cursor<'_>| -> bool {
            if c.eat('<') {
                while c.peek().is_some_and(|b| b != b'>') {
                    c.i += 1;
                }
                c.eat('>')
            } else {
                !c.word().is_empty()
            }
        };
        let clock = |c: &mut Cursor<'_>| -> Option<i64> {
            let sign = if c.eat('-') {
                -1
            } else {
                c.eat('+');
                1
            };
            let mut secs = i64::from(c.digits(1, 3)?) * 3600;
            if c.eat(':') {
                secs += i64::from(c.digits(2, 2)?) * 60;
                if c.eat(':') {
                    secs += i64::from(c.digits(2, 2)?);
                }
            }
            Some(sign * secs)
        };
        let day = |c: &mut Cursor<'_>| -> Option<(RuleDay, i64)> {
            let rule = if c.eat('J') {
                RuleDay::Julian(c.digits(1, 3)?)
            } else if c.eat('M') {
                let m = c.digits(1, 2)?;
                c.eat('.').then_some(())?;
                let w = c.digits(1, 1)?;
                c.eat('.').then_some(())?;
                let d = c.digits(1, 1)?;
                ((1..=12).contains(&m) && (1..=5).contains(&w) && d < 7).then_some(())?;
                RuleDay::Month(m, w, d)
            } else {
                RuleDay::Ordinal(c.digits(1, 3)?)
            };
            let at = if c.eat('/') { clock(c)? } else { 7200 };
            Some((rule, at))
        };
        name(&mut c).then_some(())?;
        // POSIX offsets count westward.
        let std = -clock(&mut c)? as i32;
        if c.done() {
            return Some(PosixRule { std, dst: None });
        }
        name(&mut c).then_some(())?;
        let dst_off = if c.peek() == Some(b',') || c.done() {
            std + 3600
        } else {
            -clock(&mut c)? as i32
        };
        if !c.eat(',') {
            return None;
        }
        let (start, start_at) = day(&mut c)?;
        c.eat(',').then_some(())?;
        let (end, end_at) = day(&mut c)?;
        Some(PosixRule {
            std,
            dst: Some((dst_off, start, start_at, end, end_at)),
        })
    }

    fn offset_at(&self, utc_secs: i64) -> i32 {
        let Some((dst, start, start_at, end, end_at)) = self.dst else {
            return self.std;
        };
        let year = civil_from_days((utc_secs + i64::from(self.std)).div_euclid(86_400)).0;
        let begin = start.days(year) * 86_400 + start_at - i64::from(self.std);
        let finish = end.days(year) * 86_400 + end_at - i64::from(dst);
        let in_dst = if begin < finish {
            utc_secs >= begin && utc_secs < finish
        } else {
            utc_secs >= begin || utc_secs < finish
        };
        if in_dst {
            dst
        } else {
            self.std
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tzif {
    transitions: Vec<i64>,
    /// Offset after each transition.
    offsets: Vec<i32>,
    initial: i32,
    rule: Option<PosixRule>,
}

impl Tzif {
    pub fn parse(bytes: &[u8]) -> Option<Tzif> {
        let header = |at: usize| -> Option<(u8, [usize; 6])> {
            let h = bytes.get(at..at + 44)?;
            (&h[..4] == b"TZif").then_some(())?;
            let mut counts = [0usize; 6];
            for (i, n) in counts.iter_mut().enumerate() {
                let p = 20 + i * 4;
                *n = u32::from_be_bytes([h[p], h[p + 1], h[p + 2], h[p + 3]]) as usize;
                (*n < 100_000).then_some(())?;
            }
            Some((h[4], counts))
        };
        let size = |c: &[usize; 6], tsize: usize| {
            let [isut, isstd, leap, time, types, chars] = *c;
            time * tsize + time + types * 6 + chars + leap * (tsize + 4) + isstd + isut
        };
        let (version, v1) = header(0)?;
        let (mut at, counts, tsize) = if version >= b'2' {
            let second = 44 + size(&v1, 4);
            let (_, c) = header(second)?;
            (second + 44, c, 8)
        } else {
            (44, v1, 4)
        };
        let end = at + size(&counts, tsize);
        let [_, _, _, ntime, ntype, _] = counts;
        (ntype > 0 && end <= bytes.len()).then_some(())?;
        let mut transitions = Vec::with_capacity(ntime);
        for _ in 0..ntime {
            let b = &bytes[at..at + tsize];
            let t = if tsize == 8 {
                i64::from_be_bytes(b.try_into().ok()?)
            } else {
                i64::from(i32::from_be_bytes(b.try_into().ok()?))
            };
            transitions.push(t);
            at += tsize;
        }
        let indices = &bytes[at..at + ntime];
        at += ntime;
        let types: Vec<i32> = (0..ntype)
            .map(|i| {
                let p = at + i * 6;
                i32::from_be_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]])
            })
            .collect();
        let offsets = indices
            .iter()
            .map(|&i| types.get(usize::from(i)).copied())
            .collect::<Option<Vec<_>>>()?;
        let rule = (version >= b'2')
            .then(|| {
                let tail = std::str::from_utf8(bytes.get(end..)?).ok()?;
                PosixRule::parse(tail.trim_matches('\n'))
            })
            .flatten();
        Some(Tzif {
            transitions,
            offsets,
            initial: types[0],
            rule,
        })
    }

    fn offset_at(&self, utc_secs: i64) -> i32 {
        let i = self.transitions.partition_point(|&t| t <= utc_secs);
        if i == self.transitions.len() {
            if let Some(rule) = &self.rule {
                return rule.offset_at(utc_secs);
            }
        }
        if i == 0 {
            self.initial
        } else {
            self.offsets[i - 1]
        }
    }
}

/// The zone that zoned times are shown in.
#[derive(Debug, Clone)]
pub enum Zone {
    Utc,
    /// Seconds east of UTC.
    Fixed(i32),
    Tz(Tzif),
}

impl Zone {
    /// `utc`, `local`, `+HH:MM` or `Area/City`.
    pub fn load(name: &str) -> Result<Zone> {
        let original = name;
        let unknown = || {
            Error::new(format!("unknown time zone '{original}'"))
                .hint("use utc, local, an offset such as --tz -06:00, or a name such as --tz America/Chicago")
        };
        let name = name.trim();
        let lower = name.to_ascii_lowercase();
        if lower == "utc" || lower == "z" {
            return Ok(Zone::Utc);
        }
        if name.starts_with(['+', '-']) {
            let sign: i64 = if name.starts_with('+') { 1 } else { -1 };
            let rest = &name[1..];
            let digits = rest.as_bytes();
            let (h, m) = if digits.len() == 4 && digits.iter().all(u8::is_ascii_digit) {
                let v = (digits[0] - b'0') as u32 * 1000
                    + (digits[1] - b'0') as u32 * 100
                    + (digits[2] - b'0') as u32 * 10
                    + (digits[3] - b'0') as u32;
                (v / 100, v % 100)
            } else {
                let nh = digits.iter().take_while(|&&b| b.is_ascii_digit()).count();
                if !(1..=2).contains(&nh) {
                    return Err(unknown());
                }
                let h = match digits.get(1).filter(|&&b| b.is_ascii_digit()) {
                    Some(&b) => u32::from(digits[0] - b'0') * 10 + u32::from(b - b'0'),
                    None => u32::from(digits[0] - b'0'),
                };
                let rest = &digits[nh..];
                let m = if rest.is_empty() {
                    0
                } else if rest[0] == b':' {
                    if rest.len() != 3 || !rest[1].is_ascii_digit() || !rest[2].is_ascii_digit() {
                        return Err(unknown());
                    }
                    (rest[1] - b'0') as u32 * 10 + (rest[2] - b'0') as u32
                } else {
                    return Err(unknown());
                };
                (h, m)
            };
            if h > 23 || m > 59 {
                return Err(unknown());
            }
            return Ok(Zone::Fixed((sign * i64::from(h * 3600 + m * 60)) as i32));
        }
        let path = if lower == "local" {
            "/etc/localtime".to_string()
        } else {
            let safe = !name.is_empty()
                && !name.starts_with('/')
                && !name.split('/').any(|p| p == ".." || p.is_empty());
            if !safe {
                return Err(unknown());
            }
            format!("/usr/share/zoneinfo/{name}")
        };
        let bytes = std::fs::read(path).map_err(|_| unknown())?;
        Tzif::parse(&bytes).map(Zone::Tz).ok_or_else(unknown)
    }

    pub fn offset_secs_at(&self, utc_ms: i64) -> i32 {
        match self {
            Zone::Utc => 0,
            Zone::Fixed(s) => *s,
            Zone::Tz(t) => t.offset_at(utc_ms.div_euclid(1000)),
        }
    }

    /// The wall clock of an instant, in milliseconds as if it were UTC.
    pub fn wall_ms(&self, utc_ms: i64) -> i64 {
        utc_ms + i64::from(self.offset_secs_at(utc_ms)) * 1000
    }

    /// All distinct instants showing this wall time, ascending: 0 if skipped,
    /// 1 normally, 2 on a fall-back fold.
    pub fn utcs_of_wall(&self, wall_ms: i64) -> Vec<i64> {
        let before = i64::from(self.offset_secs_at(wall_ms - DAY_MS)) * 1000;
        let after = i64::from(self.offset_secs_at(wall_ms + DAY_MS)) * 1000;
        let mut v: Vec<i64> = [before, after]
            .into_iter()
            .map(|o| wall_ms - o)
            .filter(|&u| self.wall_ms(u) == wall_ms)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The first instant showing this wall time. `Err` holds the instant just
    /// past the jump when the wall time was skipped.
    pub fn utc_of_wall(&self, wall_ms: i64) -> std::result::Result<i64, i64> {
        let before = i64::from(self.offset_secs_at(wall_ms - DAY_MS)) * 1000;
        let after = i64::from(self.offset_secs_at(wall_ms + DAY_MS)) * 1000;
        [before, after]
            .into_iter()
            .map(|o| wall_ms - o)
            .filter(|&u| self.wall_ms(u) == wall_ms)
            .min()
            .ok_or(wall_ms - before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_day_round_trips() {
        let mut days = days_from_civil(1900, 1, 1);
        let mut wd = weekday(days);
        for y in 1900..=2100 {
            for m in 1..=12 {
                for d in 1..=month_len(y, m) {
                    assert_eq!(days_from_civil(y, m, d), days);
                    assert_eq!(civil_from_days(days), (y, m, d));
                    assert_eq!(weekday(days), wd);
                    days += 1;
                    wd = (wd + 1) % 7;
                }
            }
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(weekday(0), 4);
        assert!(is_leap(2000) && !is_leap(1900) && is_leap(2024));
    }

    fn ms(y: i64, m: u32, d: u32, h: u32, min: u32) -> i64 {
        let mut t = DateTime::date(y, m, d);
        t.hour = h;
        t.minute = min;
        t.to_ms()
    }

    #[test]
    fn parses_the_formats() {
        let day = ms(2026, 11, 1, 0, 0);
        for s in [
            "2026-11-01",
            "2026/11/01",
            "11/01/2026",
            "2026-11",
            "Nov 1, 2026",
            "1 Nov 2026",
            "Nov 2026",
            "November 1, 2026",
            "1 November 2026",
            "November 2026",
        ] {
            assert_eq!(
                parse_time(s, false),
                Some(Stamp {
                    ms: day,
                    naive: true,
                    offset: None
                }),
                "{s}"
            );
        }
        assert_eq!(
            parse_time("13/02/2026", true).map(|s| s.ms),
            Some(ms(2026, 2, 13, 0, 0))
        );
        assert_eq!(
            parse_time("2026-Q4", false).map(|s| s.ms),
            Some(ms(2026, 10, 1, 0, 0))
        );
        assert_eq!(
            parse_time("2026Q1", false).map(|s| s.ms),
            Some(ms(2026, 1, 1, 0, 0))
        );
        let ten = ms(2026, 11, 1, 10, 0);
        for s in [
            "2026-11-01T10:00",
            "2026-11-01 10:00",
            "2026-11-01T10:00:00",
        ] {
            assert_eq!(
                parse_time(s, false),
                Some(Stamp {
                    ms: ten,
                    naive: true,
                    offset: None
                }),
                "{s}"
            );
        }
        assert_eq!(
            parse_time("2026-11-01T10:00:00.5", false).map(|s| s.ms),
            Some(ten + 500)
        );
        for (s, offset) in [
            ("2026-11-01T10:00Z", 0),
            ("2026-11-01T04:00-06:00", -6 * 3600),
            ("2026-11-01T15:30+0530", 5 * 3600 + 30 * 60),
            ("2026-11-01 11:00:00.000+01", 3600),
        ] {
            assert_eq!(
                parse_time(s, false),
                Some(Stamp {
                    ms: ten,
                    naive: false,
                    offset: Some(offset)
                }),
                "{s}"
            );
        }
    }

    #[test]
    fn rejects_non_times() {
        for s in [
            "",
            "2026",
            "12",
            "2026-13-01",
            "2026-02-30",
            "13/13/2026",
            "2026-11-01T25:00",
            "2026-11-01x",
            "Foo 2026",
            "2026-Q5",
            "1.5",
            "-2026-01-01",
        ] {
            assert_eq!(parse_time(s, false), None, "{s:?}");
        }
    }

    #[test]
    fn chicago_offsets() {
        let Ok(z) = Zone::load("America/Chicago") else {
            eprintln!("skipping: no zone file");
            return;
        };
        assert_eq!(z.offset_secs_at(ms(2026, 1, 15, 12, 0)), -21_600);
        assert_eq!(z.offset_secs_at(ms(2026, 7, 15, 12, 0)), -18_000);
        // Past any transition table, the footer rule applies.
        assert_eq!(z.offset_secs_at(ms(2090, 1, 15, 12, 0)), -21_600);
        assert_eq!(z.offset_secs_at(ms(2090, 7, 15, 12, 0)), -18_000);
        // 02:30 did not exist on 2026-03-08.
        assert!(z.utc_of_wall(ms(2026, 3, 8, 2, 30)).is_err());
        // 01:30 happened twice on 2026-11-01; the first one is CDT.
        assert_eq!(
            z.utc_of_wall(ms(2026, 11, 1, 1, 30)),
            Ok(ms(2026, 11, 1, 6, 30))
        );
    }

    #[test]
    fn posix_rule() {
        let r = PosixRule::parse("CST6CDT,M3.2.0,M11.1.0").unwrap();
        assert_eq!(r.offset_at(ms(2026, 1, 1, 0, 0) / 1000), -21_600);
        assert_eq!(r.offset_at(ms(2026, 7, 1, 0, 0) / 1000), -18_000);
        let s = PosixRule::parse("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
        assert_eq!(s.offset_at(ms(2026, 1, 1, 0, 0) / 1000), 39_600);
        assert_eq!(s.offset_at(ms(2026, 7, 1, 0, 0) / 1000), 36_000);
    }

    #[test]
    fn fixed_zones() {
        for (name, secs) in [("+05:30", 19_800), ("-06:00", -21_600), ("+0100", 3600)] {
            assert_eq!(Zone::load(name).unwrap().offset_secs_at(0), secs);
        }
        assert!(Zone::load("Mars/Olympus").is_err());
        assert!(Zone::load("../etc/passwd").is_err());
        assert!(Zone::load("+99:00").is_err());
    }
}
