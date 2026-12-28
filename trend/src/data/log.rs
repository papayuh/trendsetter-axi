//! Text logs: one record per line, an optional leading time, then `key=value`
//! and `key: value` pairs, or `word number` pairs.

use std::collections::HashMap;

use super::{build_column, unique_names, Column, Kind, Raw, Table, Value};
use crate::error::{Error, Result};
use crate::num::parse_number;
use crate::time::parse_time;

fn iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && (b[4] == b'-' || b[4] == b'/')
        && b[4] == b[7]
        && b[..10]
            .iter()
            .enumerate()
            .all(|(i, c)| match i {
                4 | 7 => *c == b'-' || *c == b'/',
                _ => c.is_ascii_digit(),
            })
}

/// The time text, with a `,` before the fraction (Python logging) made a `.`.
fn time_text(s: &str) -> Option<String> {
    let s = s.trim_end_matches([',', ':', ';', '|']);
    let s = s.replacen(',', ".", 1);
    (iso_date(&s) && parse_time(&s, false).is_some()).then_some(s)
}

/// Parse an RFC 3164 syslog leading timestamp `Mon DD HH:MM:SS[.fff]` using the
/// current year from `now_ms()`.
fn syslog_time(line: &str) -> Option<(String, &str)> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let (mon_raw, rest) = line.split_once(char::is_whitespace)?;
    if mon_raw.len() != 3 || !mon_raw.is_ascii() {
        return None;
    }
    let month = MONTHS
        .iter()
        .position(|&m| m.eq_ignore_ascii_case(mon_raw))?
        + 1;
    let rest = rest.trim_start_matches([' ', '\t']);
    let (day_raw, rest) = rest.split_once(char::is_whitespace)?;
    if !(1..=2).contains(&day_raw.len()) || !day_raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let day: u32 = day_raw.parse().ok()?;
    let rest = rest.trim_start_matches([' ', '\t']);
    let (clock_raw, tail) = match rest.find(char::is_whitespace) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let clock = clock_raw.trim_end_matches([',', ':', ';', '|']);
    let b = clock.as_bytes();
    if b.len() < 8 || b[2] != b':' || b[5] != b':' {
        return None;
    }
    let year = crate::time::DateTime::from_ms(crate::time::now_ms()).year;
    let text = format!("{year:04}-{month:02}-{day:02} {clock}");
    parse_time(&text, false)?;
    Some((text, tail))
}

/// A leading time, and the line after it.
pub(super) fn leading_time(line: &str) -> (Option<String>, &str) {
    let line = line.trim_start();
    if let Some(inner) = line.strip_prefix('[') {
        if let Some((head, rest)) = inner.split_once(']') {
            if let Some(t) = time_text(head.trim()) {
                return (Some(t), rest);
            }
        }
        return (None, line);
    }
    if !iso_date(line) {
        if let Some((t, rest)) = syslog_time(line) {
            return (Some(t), rest);
        }
        return (None, line);
    }
    // The ends of the first three words: date, clock, zone.
    let mut ends = Vec::new();
    let mut inside = true;
    for (i, c) in line.char_indices() {
        if c.is_whitespace() {
            if inside {
                ends.push(i);
            }
            inside = false;
        } else {
            inside = true;
        }
        if ends.len() == 3 {
            break;
        }
    }
    if ends.len() < 3 && inside {
        ends.push(line.len());
    }
    // The longest that reads as a time.
    for &end in ends.iter().rev() {
        if let Some(t) = time_text(&line[..end]) {
            return (Some(t), &line[end..]);
        }
    }
    (None, line)
}

fn key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/')
}

pub(super) fn is_key(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.bytes().all(key_byte)
}

/// A value starting at `from`, and where it ends.
fn value_at(s: &str, from: usize) -> (&str, usize) {
    let b = s.as_bytes();
    if let Some(&quote @ (b'"' | b'\'')) = b.get(from) {
        // Skip escaped characters so `\"` does not end the value.
        let mut i = from + 1;
        while i < b.len() {
            match b[i] {
                b'\\' if i + 1 < b.len() => i += 2,
                c if c == quote => return (&s[from + 1..i], i + 1),
                _ => i += 1,
            }
        }
    }
    let mut depth = 0i32;
    let mut end = from;
    while end < b.len() {
        match b[end] {
            c if c.is_ascii_whitespace() => break,
            b';' => break,
            // A comma between digits groups thousands; any other ends a value.
            b',' if !(end > from
                && b[end - 1].is_ascii_digit()
                && b.get(end + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                break
            }
            b'(' | b'[' | b'{' => depth += 1,
            // A bracket that closes one around the pair.
            b')' | b']' | b'}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
        end += 1;
    }
    (&s[from..end], end)
}

/// The `key=value` and `key: value` pairs of a line.
pub(super) fn pairs(line: &str) -> Vec<(&str, &str)> {
    let b = line.as_bytes();
    let skip_spaces = |mut i: usize| {
        while b.get(i).is_some_and(|c| matches!(c, b' ' | b'\t')) {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !key_byte(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && key_byte(b[i]) {
            i += 1;
        }
        let key = line[start..i].trim_start_matches('-');
        let before = start.checked_sub(1).map(|j| b[j]);
        let bounded = before.is_none_or(|c| {
            c.is_ascii_whitespace() || b",;{([|\"'".contains(&c)
        });
        if !bounded || !is_key(key) {
            continue;
        }
        let quoted = matches!(before, Some(b'"' | b'\'')) && b.get(i) == before.as_ref();
        let after = i + usize::from(quoted);
        let sep = skip_spaces(after);
        let from = match b.get(sep) {
            // `key=value`, or with a space on both sides.
            Some(b'=') => {
                let spaced = sep > after;
                let from = skip_spaces(sep + 1);
                if (from > sep + 1) != spaced {
                    continue;
                }
                from
            }
            // Unquoted, `key:value` is too often a host or a path.
            Some(b':') if sep == after => {
                let from = skip_spaces(sep + 1);
                if from == sep + 1 && !quoted {
                    continue;
                }
                from
            }
            _ => continue,
        };
        if matches!(b.get(from), None | Some(b'=' | b':')) {
            continue;
        }
        let (value, end) = value_at(line, from);
        // `INFO: loss: 1` or `{"a": {"b": 1}}`: the pair is further on.
        if value.ends_with(':') || (from < end && matches!(b[from], b'{' | b'[')) {
            continue;
        }
        if !value.is_empty() {
            out.push((key, value));
        }
        i = end.max(i);
    }
    out
}

/// The most bare words of a line that name what happened, and the most
/// different names a log has of them.
const EVENT_WORDS: usize = 3;
const EVENTS: usize = 20;

/// The words of a line that belong to none of its pairs: `START` of
/// `bay=2 START prog=basic`. `None` where there are none, or so many that the
/// line is prose.
fn bare_words(line: &str, pairs: &[(&str, &str)]) -> Option<String> {
    let at = |s: &str| s.as_ptr() as usize - line.as_ptr() as usize;
    let mut rest = String::new();
    let mut from = 0;
    for &(key, value) in pairs {
        rest.push_str(line.get(from..at(key)).unwrap_or(""));
        rest.push(' ');
        from = at(value) + value.len();
    }
    rest.push_str(line.get(from..).unwrap_or(""));
    let words: Vec<&str> = rest
        .split_whitespace()
        // `INFO:` labels what follows.
        .filter(|w| !w.ends_with(':'))
        .map(|w| w.trim_matches(|c: char| "[](){}<>:,;|\"'-".contains(c)))
        .filter(|w| {
            w.starts_with(|c: char| c.is_alphabetic())
                && w.chars().all(|c| c.is_alphabetic() || c == '_' || c == '-')
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Leave out the words every row has (a program's name), where each row then
/// still has one; a row left with more than a few is prose.
fn event_words(events: &mut [Raw]) {
    let words = |e: &Raw| match e {
        Raw::Str(s) => s.split(' ').map(str::to_string).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let mut rows = events.iter().filter(|e| **e != Raw::Missing).map(words);
    let mut common = rows.next().unwrap_or_default();
    for row in rows {
        common.retain(|w| row.contains(w));
    }
    let every = events
        .iter()
        .filter(|e| **e != Raw::Missing)
        .all(|e| words(e).iter().any(|w| !common.contains(w)));
    for event in events.iter_mut() {
        let mut held = words(event);
        if every {
            held.retain(|w| !common.contains(w));
        }
        *event = match (1..=EVENT_WORDS).contains(&held.len()) {
            true => Raw::Str(held.join(" ")),
            false => Raw::Missing,
        };
    }
}

/// `epoch 3 step 1200`: two or more words each followed by a number.
pub(super) fn word_pairs(line: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut key = None;
    for token in line.split_whitespace() {
        // Punctuation ends a clause: a token ending in `,` or `;` is no key.
        let bare = token.trim_end_matches([',', ';']);
        match key {
            Some(k) if parse_number(bare).is_some() => {
                out.push((k, bare));
                key = None;
            }
            _ => {
                key = if token.ends_with([',', ';']) {
                    None
                } else {
                    is_key(bare).then_some(bare)
                }
            }
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// Parse an Apache/Nginx Common or Combined Log Format access line:
/// `<ip> <ident> <user> [<clf-time>] "<method> <path>[ <proto>]" <status> <bytes>...`
fn clf_line(line: &str) -> Option<(&str, &str, &str, &str, &str, &str)> {
    let s = line.trim();
    let (ip, rest) = s.split_once(char::is_whitespace)?;
    if ip.is_empty() || ip.starts_with(['[', '"']) {
        return None;
    }
    let rest = rest.trim_start();
    let (_ident, rest) = rest.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let (_user, rest) = rest.split_once(char::is_whitespace)?;
    let rest = rest.trim_start().strip_prefix('[')?;
    let (time, rest) = rest.split_once(']')?;
    let time = time.trim();
    parse_time(time, false)?;
    let rest = rest.trim_start().strip_prefix('"')?;
    let (req, rest) = rest.split_once('"')?;
    let mut parts = req.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    if !method.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut tail = rest.split_whitespace();
    let status = tail.next()?;
    let bytes = tail.next()?;
    if status.len() != 3 || !status.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if bytes != "-" && !bytes.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((time, ip, method, path, status, bytes))
}

fn is_clf(text: &str) -> bool {
    let mut matched = 0usize;
    let mut total = 0usize;
    for line in text.lines().filter(|l| !l.trim().is_empty()).take(20) {
        total += 1;
        matched += usize::from(clf_line(line).is_some());
    }
    total > 0 && matched * 2 >= total
}

fn parse_clf(text: &str, name: &str) -> Result<Table> {
    let mut times = Vec::new();
    let mut ips = Vec::new();
    let mut methods = Vec::new();
    let mut paths = Vec::new();
    let mut statuses = Vec::new();
    let mut bytes_col = Vec::new();
    let mut lines = Vec::new();
    let mut skipped = 0usize;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((time, ip, method, path, status, bytes)) = clf_line(line) else {
            skipped += 1;
            continue;
        };
        times.push(Raw::Str(time.to_string()));
        ips.push(Raw::from_text(ip));
        methods.push(Raw::from_text(method));
        paths.push(Raw::from_text(path));
        statuses.push(Raw::from_text(status));
        bytes_col.push(Raw::from_text(bytes));
        lines.push(n + 1);
    }
    let mut notes = Vec::new();
    if skipped > 0 {
        notes.push(match skipped {
            1 => "1 line of the log holds no value and is no row".to_string(),
            _ => format!("{skipped} lines of the log hold no value and are no rows"),
        });
    }
    let row_count = lines.len();
    let keys = ["time", "ip", "method", "path", "status", "bytes"];
    let raw_cols = [times, ips, methods, paths, statuses, bytes_col];
    let columns = keys
        .into_iter()
        .zip(raw_cols)
        .map(|(k, v)| build_column(k, v, &mut notes))
        .collect();
    Ok(Table {
        columns,
        row_count,
        source_name: name.to_string(),
        notes,
        lines,
        log_x: Some(0),
        log_line: None,
        log_blank: None,
    })
}

/// Whether text of no known format reads as a log.
pub(super) fn sniff(text: &str) -> bool {
    let text = text.trim_start();
    if text.starts_with('{') {
        return false;
    }
    if is_clf(text) {
        return true;
    }
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(first) = lines.clone().next() else {
        return false;
    };
    if first.starts_with('[') {
        // `[2026-…]` is a log line; any other bracket is JSON.
        return leading_time(first).0.is_some();
    }
    let numeric = |line: &str| {
        let (_, rest) = leading_time(line);
        pairs(rest).iter().any(|p| parse_number(p.1).is_some())
    };
    let fields = [',', '\t', ';']
        .iter()
        .any(|&d| first.split(d).count() > 1);
    let one_word = first.split_whitespace().count() == 1;
    if (fields || one_word) && !numeric(first) {
        return false;
    }
    let (mut with, mut all) = (0, 0);
    for line in lines.by_ref().take(20) {
        all += 1;
        with += usize::from(numeric(line));
    }
    with * 2 >= all
}

/// Keys that count a run.
const COUNTERS: [&str; 11] = [
    "step", "epoch", "iter", "iteration", "batch", "tick", "t", "time", "ts", "timestamp",
    "elapsed",
];

/// The first column from `from` on that counts the run and never goes back,
/// when there are other numbers to draw against it.
fn counter(columns: &[Column], from: usize) -> Option<usize> {
    let rising = |column: &Column| {
        let values: Vec<f64> = column
            .values
            .iter()
            .filter_map(|v| match *v {
                Value::Num(n) => Some(n),
                Value::Time { ms, .. } => Some(ms as f64),
                _ => None,
            })
            .collect();
        column.kind != Kind::Text && !values.is_empty() && values.windows(2).all(|w| w[0] <= w[1])
    };
    (from..columns.len()).find(|&i| {
        let name = columns[i].name.to_lowercase();
        let others = (from..columns.len()).any(|j| j != i && columns[j].kind == Kind::Number);
        COUNTERS.contains(&name.as_str()) && rising(&columns[i]) && others
    })
}

/// A line's words with its digits left out, to tell lines that say the same.
fn masked(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_digit() {
            out.push(if c.is_control() { ' ' } else { c });
            continue;
        }
        while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            chars.next();
        }
        // `18.0` is one number.
        let mut ahead = chars.clone();
        if ahead.next() == Some('.') && ahead.peek().is_some_and(char::is_ascii_digit) {
            chars.next();
            continue;
        }
        out.push('…');
    }
    out
}

/// The longest text of lines without a value that is quoted.
const QUOTED: usize = 48;

pub fn parse(text: &str, name: &str) -> Result<Table> {
    if is_clf(text) {
        return parse_clf(text, name);
    }
    let mut keys: Vec<String> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut cells: Vec<Vec<Raw>> = Vec::new();
    let mut times: Vec<Raw> = Vec::new();
    let mut lines = Vec::new();
    let (mut skipped, mut timed) = (0usize, false);
    let mut pair_lines = 0usize;
    let mut numeric_pair_lines = 0usize;
    let mut word_pair_lines = 0usize;
    let mut read: Vec<_> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(n, line)| {
            let (time, rest) = leading_time(line);
            let found = pairs(rest);
            let event = bare_words(rest, &found);
            let fallback = if found.is_empty() {
                let wp = word_pairs(rest);
                if !wp.is_empty() {
                    word_pair_lines += 1;
                }
                wp
            } else {
                pair_lines += 1;
                if found.iter().any(|(_, v)| parse_number(v).is_some()) {
                    numeric_pair_lines += 1;
                }
                Vec::new()
            };
            (n, time, rest, found, fallback, event)
        })
        .collect();
    // Use word-number pairs when they are the bulk of the log (not a stray
    // prose summary line at the end of a `key=value` log such as `ping`).
    let allow_word_pairs = word_pair_lines > pair_lines
        || (word_pair_lines > 0 && numeric_pair_lines == 0 && word_pair_lines >= pair_lines);
    if allow_word_pairs {
        for (_, _, _, found, fallback, event) in &mut read {
            if found.is_empty() && !fallback.is_empty() {
                *found = std::mem::take(fallback);
                // Words followed by numbers are keys themselves.
                *event = None;
            }
        }
    }
    // Where most lines with values hold a time, a line with a time and none is
    // a row without a value.
    let valued = read.iter().filter(|l| !l.3.is_empty());
    let with_time = valued.clone().filter(|l| l.1.is_some()).count();
    let rows_without = with_time * 2 > valued.count();
    let mut blank: Vec<String> = Vec::new();
    let mut events: Vec<Raw> = Vec::new();
    for (n, time, rest, found, _, event) in read {
        if found.is_empty() {
            if !(rows_without && time.is_some()) {
                skipped += 1;
                continue;
            }
            blank.push(masked(rest));
        }
        let row = lines.len();
        for (mut key, value) in found {
            // Beside the line's own time, `time=18.0 ms` is named for its unit.
            let after = rest.get(value.as_ptr() as usize - rest.as_ptr() as usize + value.len()..);
            let unit = after.and_then(|a| a.split_whitespace().next());
            if time.is_some() && key == "time" && unit == Some("ms") && parse_number(value).is_some() {
                key = "time_ms";
            }
            let i = *index.entry(key).or_insert_with(|| {
                keys.push(key.to_string());
                cells.push(Vec::new());
                keys.len() - 1
            });
            // The first of a key repeated on a line.
            if cells[i].len() <= row {
                cells[i].resize(row, Raw::Missing);
                // A quoted value holds escaped quotes and backslashes.
                let start = value.as_ptr() as usize - rest.as_ptr() as usize;
                let quoted = matches!(rest.as_bytes().get(start.wrapping_sub(1)), Some(b'"' | b'\''));
                let stored = if quoted && value.contains('\\') {
                    let mut out = String::with_capacity(value.len());
                    let mut it = value.chars();
                    while let Some(c) = it.next() {
                        if c == '\\' {
                            match it.next() {
                                Some(n @ ('"' | '\'' | '\\')) => out.push(n),
                                Some(n) => {
                                    out.push('\\');
                                    out.push(n);
                                }
                                None => out.push('\\'),
                            }
                        } else {
                            out.push(c);
                        }
                    }
                    Raw::Str(out)
                } else {
                    Raw::from_text(value)
                };
                cells[i].push(stored);
            }
        }
        timed |= time.is_some();
        times.push(time.map_or(Raw::Missing, Raw::Str));
        events.push(event.map_or(Raw::Missing, Raw::Str));
        lines.push(n + 1);
    }
    if lines.is_empty() {
        return Err(Error::new(format!("no values found in {name}")).hint(
            "a log line needs pairs like loss=0.53 or \"loss: 0.53\"; for a table pass CSV, TSV or JSON",
        ));
    }
    let row_count = lines.len();
    // Quoted only where no other row lacks a value.
    let present: usize = cells.iter().map(|c| c.iter().filter(|v| **v != Raw::Missing).count()).sum();
    let whole = present == (row_count - blank.len()) * cells.len();
    let log_blank = blank
        .first()
        .filter(|first| whole && !first.is_empty() && blank.iter().all(|b| b == *first))
        .map(|first| match first.char_indices().nth(QUOTED) {
            Some((cut, _)) => format!("{}…", &first[..cut]),
            None => first.clone(),
        });
    let mut notes = Vec::new();
    if skipped > 0 {
        notes.push(match skipped {
            1 => "1 line of the log holds no value and is no row".to_string(),
            _ => format!("{skipped} lines of the log hold no value and are no rows"),
        });
    }
    // Bare words are a column where most rows have some and they repeat.
    event_words(&mut events);
    let named: Vec<&Raw> = events.iter().filter(|e| **e != Raw::Missing).collect();
    let mut kinds: Vec<String> = named.iter().map(|e| format!("{e:?}")).collect();
    kinds.sort_unstable();
    kinds.dedup();
    // One word on every row says something only in capitals (`START`); `ms`
    // after a number does not.
    let capitals = |e: &&Raw| matches!(e, Raw::Str(s) if !s.chars().any(char::is_lowercase));
    let says = kinds.len() > 1 || named.iter().all(capitals);
    if !keys.is_empty() && named.len() * 2 >= row_count && kinds.len() <= EVENTS && says {
        keys.push("event".to_string());
        cells.push(events);
    }
    // The time column goes first and takes the name `time`.
    if timed {
        keys.insert(0, "time".to_string());
        cells.insert(0, times);
    }
    let mut columns: Vec<Column> = unique_names(keys)
        .into_iter()
        .zip(cells)
        .map(|(key, mut values)| {
            values.resize(row_count, Raw::Missing);
            build_column(&key, values, &mut notes)
        })
        .collect();
    // With no time anywhere, the line number is the x to plot against.
    let numbered = !columns.iter().any(|c| c.kind == Kind::Time);
    if numbered {
        let mut name = "line".to_string();
        while columns.iter().any(|c| c.name == name) {
            name.push('_');
        }
        columns.insert(
            0,
            Column {
                name,
                kind: Kind::Number,
                values: lines.iter().map(|&n| Value::Num(n as f64)).collect(),
                unit: None,
            },
        );
    }
    // Ahead of that the x is a column that counts the run, after the reader's
    // own first one.
    let log_x = counter(&columns, usize::from(timed || numbered))
        .or_else(|| columns.iter().position(|c| c.kind == Kind::Time))
        .unwrap_or(0);
    Ok(Table {
        columns,
        row_count,
        source_name: name.to_string(),
        notes,
        lines,
        log_x: Some(log_x),
        log_line: numbered.then_some(0),
        log_blank,
    })
}
