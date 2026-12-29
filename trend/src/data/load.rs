//! Format sniffing and file or stdin reading.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use super::{build_column, csv, json, json::Json, log, unique_names, Raw, Table};
use crate::error::{Error, Result};

mod parquet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Csv,
    Tsv,
    Json,
    Log,
}

fn by_extension(name: &str) -> Option<Format> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "csv" => Some(Format::Csv),
        "tsv" | "tab" => Some(Format::Tsv),
        "json" | "jsonl" | "ndjson" => Some(Format::Json),
        "log" | "out" => Some(Format::Log),
        _ => None,
    }
}

/// Read a file, or `reader` when `path` is `None` or `-`.
pub fn read(path: Option<&str>, reader: &mut dyn Read) -> Result<Table> {
    let Some(name) = path.filter(|&p| p != "-") else {
        return read_stream(reader, "stdin");
    };
    let mut file = BufReader::new(std::fs::File::open(name).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::new(format!("file not found: {name}"))
            .hint("check the path, or pipe the data in: cat data.csv | trend"),
        _ => Error::new(format!("cannot read {name}: {e}")),
    })?);
    if file.fill_buf().map_err(|e| Error::new(format!("cannot read {name}: {e}")))?.starts_with(b"PAR1") {
        // The decoder can seek directly to row groups without buffering the file.
        return parquet::read(file.into_inner(), name);
    }
    read_stream(&mut file, name)
}

fn read_stream(reader: &mut dyn Read, name: &str) -> Result<Table> {
    // Read the magic even when a pipe supplies fewer than four bytes at a time.
    let mut prefix = Vec::with_capacity(4);
    let read_error = |e| Error::new(format!("cannot read {name}: {e}"));
    reader.take(4).read_to_end(&mut prefix).map_err(read_error)?;
    let mut bytes = Vec::new();
    let mut stream = prefix.as_slice().chain(reader);
    let format_name = if prefix.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(stream).read_to_end(&mut bytes)
            .map_err(|e| Error::new(format!("cannot decompress gzip {name}: {e}")))?;
        if name.to_ascii_lowercase().ends_with(".gz") { &name[..name.len() - 3] } else { name }
    } else {
        stream.read_to_end(&mut bytes).map_err(read_error)?;
        name
    };
    if bytes.starts_with(b"PAR1") {
        return parquet::read(bytes::Bytes::from(bytes), name);
    }
    let mut table = text_bytes(bytes, format_name)?;
    table.source_name = name.to_string();
    Ok(table)
}

fn text_bytes(bytes: Vec<u8>, name: &str) -> Result<Table> {
    let extension = Path::new(name).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let unsupported = [(b"SQLite format 3\0".as_slice(), "SQLite"), (b"PK\x03\x04", "ZIP/Excel"),
        (b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1", "Excel"), (b"ARROW1", "Arrow IPC"),
        (b"PARE", "encrypted Parquet"), (b"BZh", "bzip2"), (b"\xfd7zXZ\0", "XZ")];
    if let Some((_, format)) = unsupported.iter().find(|(magic, _)| bytes.starts_with(magic)) {
        return Err(Error::new(format!("cannot read {name}: {format} is not supported")));
    }
    match extension.as_str() {
        "parquet" | "pq" => return Err(Error::new(format!("cannot read {name}: missing Parquet signature"))),
        "gz" => return Err(Error::new(format!("cannot read {name}: missing gzip signature"))),
        "xlsx" | "xls" | "sqlite" | "db" | "arrow" | "feather" | "zip" => {
            return Err(Error::new(format!("cannot read {name}: .{extension} is not supported")));
        }
        _ => {}
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return parse_str(&decode_utf16(&bytes[2..], true), name);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return parse_str(&decode_utf16(&bytes[2..], false), name);
    }
    if bytes.contains(&0) {
        return Err(Error::new(format!("cannot read {name}: unrecognized binary data")));
    }
    match String::from_utf8(bytes) {
        Ok(text) => parse_str(&text, name),
        Err(e) => {
            let text = String::from_utf8_lossy(e.as_bytes()).into_owned();
            let mut table = parse_str(&text, name)?;
            table
                .notes
                .push("bytes that are not UTF-8 were replaced".to_string());
            Ok(table)
        }
    }
}

/// Decode UTF-16 body bytes after the BOM, appending U+FFFD for a trailing
/// odd byte.
fn decode_utf16(bytes: &[u8], le: bool) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len().div_ceil(2));
    for chunk in bytes.chunks(2) {
        match chunk {
            [a, b] => units.push(if le {
                u16::from_le_bytes([*a, *b])
            } else {
                u16::from_be_bytes([*a, *b])
            }),
            [_] => units.push(0xFFFD),
            _ => {}
        }
    }
    String::from_utf16_lossy(&units)
}

fn is_txt(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
}

fn has_chart_char(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\u{2500}'..='\u{259F}' | '\u{2800}'..='\u{28FF}'))
}

fn is_word_num_pair(cell: &str) -> bool {
    let mut parts = cell.split_whitespace();
    let (Some(k), Some(v), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    log::is_key(k) && crate::num::parse_number(v).is_some()
}

fn is_pair_cell(cell: &str) -> bool {
    is_word_num_pair(cell) || !log::pairs(cell).is_empty()
}

fn clean_pipe_records(records: &mut Vec<csv::Record>) {
    // `psql` aligned output ends with a `(3 rows)` or `(1 row)` footer.
    if let Some(last) = records.last() {
        let trimmed = if last.fields.len() == 1 {
            last.fields[0].trim()
        } else {
            ""
        };
        if let Some(inner) = trimmed.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            let count = inner
                .strip_suffix(" rows")
                .or_else(|| inner.strip_suffix(" row"));
            if count.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
                records.pop();
            }
        }
    }
    // Markdown tables carry outer `|` borders: empty first and last field.
    if records.len() > 1
        && records.iter().all(|r| {
            r.fields.len() >= 3
                && r.fields[0].trim().is_empty()
                && r.fields[r.fields.len() - 1].trim().is_empty()
        })
    {
        for r in records.iter_mut() {
            r.fields.remove(0);
            r.fields.pop();
        }
    }
    // Horizontal rule dividers such as `---+---` or `:---:`.
    let rule = |r: &csv::Record| {
        !r.fields.is_empty()
            && r.fields.iter().all(|f| {
                let t = f.trim();
                t.len() >= 2
                    && t.chars().all(|c| matches!(c, '-' | '+' | ':' | '=' | ' '))
                    && t.contains(['-', '='])
            })
    };
    records.retain(|r| !rule(r));
}

fn skip_title_rows(records: &mut Vec<csv::Record>) {
    let is_data = |f: &String| {
        crate::num::parse_number(f).is_some() || crate::time::parse_time(f, false).is_some()
    };
    // Title or metadata lines above the header: each holds at most one non-empty
    // field, and the record after them looks like a header over data rows.
    let filled = |r: &csv::Record| r.fields.iter().filter(|f| !f.trim().is_empty()).count();
    let mut skip = 0;
    while skip < records.len().min(10) && filled(&records[skip]) <= 1 {
        skip += 1;
    }
    if skip > 0 && skip < records.len() {
        let candidate = &records[skip];
        let looks_like_header = filled(candidate) >= 2
            && !candidate.fields.iter().all(is_data)
            && records
                .get(skip + 1)
                .is_some_and(|r| r.fields.len() == candidate.fields.len());
        if looks_like_header {
            records.drain(..skip);
        }
    }
}

/// Whether a `.txt` file earns being parsed as a delimited table rather than a
/// log: a header of at least two names, the same number of fields on nearly
/// every row, and cells that are not word-number / key-value pairs.
fn earns_delimited_table(text: &str, delimiter: char) -> bool {
    let (text, _) = csv::strip_comments(text);
    let mut records: Vec<csv::Record> = csv::Records::new(text, delimiter).take(100).collect();
    if delimiter == '|' {
        clean_pipe_records(&mut records);
    }
    skip_title_rows(&mut records);
    if records.len() < 2 {
        return false;
    }
    let header = &records[0];
    let data = &records[1..];
    let width = header.fields.len();
    if width < 2 {
        return false;
    }
    let is_data = |f: &String| {
        crate::num::parse_number(f).is_some() || crate::time::parse_time(f, false).is_some()
    };
    let filled = header.fields.iter().filter(|f| !f.trim().is_empty()).count();
    if filled < 2 || header.fields.iter().all(is_data) {
        return false;
    }
    if header.fields.iter().any(is_data)
        && header.fields.iter().any(|f| !log::pairs(f).is_empty())
    {
        return false;
    }
    if records
        .iter()
        .any(|r| r.fields.iter().any(|f| has_chart_char(f)))
    {
        return false;
    }
    let same = data.iter().filter(|r| r.fields.len() == width).count();
    if same * 5 < data.len() * 4 {
        return false;
    }
    let pair_row = |r: &csv::Record| {
        let n = r.fields.iter().filter(|f| is_pair_cell(f)).count();
        n >= 2 && n * 2 >= r.fields.len()
    };
    let pair_rows = data.iter().filter(|r| pair_row(r)).count();
    pair_rows * 2 < data.len()
}

/// Parse `pytest --durations=0` output into tab-separated `test` and `seconds`
/// rows, summing the phases of each test. `None` unless there are at least two
/// duration lines.
fn pytest_durations(text: &str) -> Option<String> {
    let mut lines = 0;
    let mut order: Vec<String> = Vec::new();
    let mut sums: HashMap<String, f64> = HashMap::new();
    for line in text.lines() {
        let line = line.trim_start();
        let num_end = line
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(line.len());
        if num_end == 0 || !line[num_end..].starts_with('s') {
            continue;
        }
        let Ok(secs) = line[..num_end].parse::<f64>() else { continue };
        let rest = line[num_end + 1..].trim_start();
        let phase = ["call", "setup", "teardown"]
            .into_iter()
            .find(|p| rest.starts_with(p) && rest[p.len()..].starts_with(char::is_whitespace));
        let Some(phase) = phase else { continue };
        let name = rest[phase.len()..].trim();
        if !name.contains("::") {
            continue;
        }
        lines += 1;
        if !sums.contains_key(name) {
            order.push(name.to_string());
        }
        *sums.entry(name.to_string()).or_insert(0.0) += secs;
    }
    if lines < 2 {
        return None;
    }
    let mut out = String::from("test\tseconds\n");
    for name in &order {
        out.push_str(name);
        out.push('\t');
        // Times are written to the hundredth; adding them must not show more.
        out.push_str(&((sums[name] * 1e6).round() / 1e6).to_string());
        out.push('\n');
    }
    Some(out)
}

/// Parse cargo test or TAP output into tab-separated `test`, `run` and
/// `status` rows. `None` unless at least two lines of one kind are there.
fn test_lines(text: &str) -> Option<String> {
    let mut cargo = 0;
    let mut tap = 0;
    let mut rows: Vec<(String, &str)> = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("test ") {
            let Some((name, status)) = rest.split_once(" ... ") else {
                continue;
            };
            let status = if status == "ok" {
                "passed"
            } else if let Some(s) = status.strip_prefix("FAILED") {
                if s.is_empty() || s.starts_with(' ') {
                    "failed"
                } else {
                    continue;
                }
            } else if status == "ignored" || status.starts_with("ignored,") {
                "ignored"
            } else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            cargo += 1;
            rows.push((name.replace('\t', " "), status));
            continue;
        }
        let (ok, rest) = if let Some(r) = line.strip_prefix("not ok ") {
            (false, r)
        } else if let Some(r) = line.strip_prefix("ok ") {
            (true, r)
        } else {
            continue;
        };
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        let after = &rest[digits.len()..];
        if !(after.is_empty() || after.starts_with(' ')) {
            continue;
        }
        let mut name = after.trim_start();
        if let Some(n) = name.strip_prefix("- ") {
            name = n;
        }
        let mut status = if ok { "passed" } else { "failed" };
        for directive in ["# SKIP", "# TODO"] {
            if let Some(at) = name.find(directive) {
                name = name[..at].trim_end();
                status = "skipped";
            }
        }
        if name.is_empty() {
            name = &digits;
        }
        tap += 1;
        rows.push((name.replace('\t', " "), status));
    }
    if !(cargo >= 2 || tap >= 2) {
        return None;
    }
    let mut out = String::from("test\trun\tstatus\n");
    for (name, status) in &rows {
        let run = seen.entry(name).or_insert(0);
        *run += 1;
        out.push_str(name);
        out.push('\t');
        out.push_str(&run.to_string());
        out.push('\t');
        out.push_str(status);
        out.push('\n');
    }
    Some(out)
}

/// Strip a `mysql`-style framed table: drop `+---+` rules and trailing lines
/// such as `3 rows in set (0.00 sec)`.
fn framed_table(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().copied().find(|l| !l.trim().is_empty())?;
    let rule = |l: &str| {
        let t = l.trim();
        t.starts_with('+') && t.ends_with('+') && t.contains('-') && t.chars().all(|c| c == '+' || c == '-')
    };
    if !rule(first) {
        return None;
    }
    let second = lines.iter().copied().skip_while(|l| l.trim().is_empty()).nth(1)?;
    let s = second.trim();
    if !(s.starts_with('|') && s.ends_with('|')) {
        return None;
    }
    let mut out = String::new();
    let mut in_table = false;
    for l in &lines {
        if rule(l) {
            in_table = true;
            continue;
        }
        if l.trim().is_empty() {
            continue;
        }
        let t = l.trim();
        if t.starts_with('|') && t.ends_with('|') {
            in_table = true;
            out.push_str(l);
            out.push('\n');
        } else if in_table {
            break;
        }
    }
    Some(out)
}

/// Parse file contents. `name` decides the format when it has a known
/// extension.
pub fn parse_str(text: &str, name: &str) -> Result<Table> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(Error::new(format!("{name} is empty"))
            .hint("give a file with a header row and at least one data row"));
    }
    {
        let ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        let known = matches!(ext.as_deref(), Some("csv") | Some("tsv") | Some("json"));
        if !known {
            if let Some(d) = pytest_durations(text) {
                return from_delimited(&d, name, '\t');
            }
            if let Some(t) = test_lines(text) {
                return from_delimited(&t, name, '\t');
            }
            if let Some(t) = framed_table(text) {
                return from_delimited(&t, name, '|');
            }
        }
    }
    if is_txt(name) {
        if log::sniff(text) {
            return log::parse(text, name);
        }
        if text.trim_start().starts_with(['[', '{']) {
            if let Ok(table) = from_json(text, name) {
                return Ok(table);
            }
        }
        let d = csv::sniff(text);
        if earns_delimited_table(text, d) {
            return from_delimited(text, name, d);
        }
        let (stripped, skipped) = csv::strip_comments(text);
        if whitespace_records(stripped, skipped).is_some() {
            return from_delimited(text, name, ',');
        }
        return log::parse(text, name);
    }
    // A list without a header, given one.
    let mut listed = None;
    let format = by_extension(name).unwrap_or_else(|| {
        listed = keyed_numbers(text);
        if listed.is_some() {
            return Format::Tsv;
        }
        if log::sniff(text) {
            Format::Log
        } else if text.trim_start().starts_with(['[', '{']) {
            Format::Json
        } else if let Some(c) = counted_lines(text) {
            listed = Some(c);
            Format::Tsv
        } else if let Some(h) = human_sizes(text) {
            listed = Some(h);
            Format::Tsv
        } else if csv::sniff(text) == '\t' {
            Format::Tsv
        } else {
            Format::Csv
        }
    });
    match format {
        Format::Json => from_json(text, name),
        Format::Log => log::parse(text, name),
        Format::Tsv => from_delimited(listed.as_deref().unwrap_or(text), name, '\t'),
        // A .csv file may use semicolons.
        Format::Csv => from_delimited(text, name, csv::sniff(text)),
    }
}

/// `uniq -c`, `wc -l` and `du -sk` output: a count, then a name, with no
/// header. Returns the same data as tab-separated text headed `name\tcount`.
fn counted_lines(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    let mut leading = false;
    let mut du_style = true;
    for line in &lines {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        leading |= spaces > 0;
        let after = &line[spaces..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        ends.push(spaces + digits.len());
        let mut rest = &after[digits.len()..];
        if spaces == 0 {
            if !rest.starts_with('\t') {
                du_style = false;
            }
        } else {
            du_style = false;
        }
        if !rest.starts_with([' ', '\t']) {
            return None;
        }
        rest = rest.trim_start_matches(' ');
        if let Some(r) = rest.strip_prefix('\t') {
            rest = r;
        }
        rest = rest.trim_start_matches(' ');
        if rest.is_empty() || rest.contains('\t') || crate::num::parse_number(rest).is_some() {
            return None;
        }
        rows.push((rest.to_string(), digits));
    }
    let aligned = ends.windows(2).all(|w| w[0] == w[1]);
    if !(du_style || (leading && aligned)) {
        return None;
    }
    // A trailing `total` row holding the sum of the others is left out.
    if rows.len() >= 3 && rows[rows.len() - 1].0 == "total" {
        let total: u128 = rows[rows.len() - 1].1.parse().ok()?;
        let sum: u128 = rows[..rows.len() - 1]
            .iter()
            .map(|(_, c)| c.parse::<u128>().ok())
            .collect::<Option<Vec<u128>>>()?
            .into_iter()
            .sum();
        if total == sum {
            rows.pop();
        }
    }
    let mut out = String::from("name\tcount\n");
    for (name, count) in &rows {
        out.push_str(name);
        out.push('\t');
        out.push_str(count);
        out.push('\n');
    }
    Some(out)
}

/// `du -h` output: a human size like `1.2G`, then a name, with no header.
/// Returns the same data as tab-separated text headed `name\tsize (X)`, with
/// X the largest unit letter found and every value converted to that unit.
fn human_sizes(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    let unit = |c: char| "BKMGT".find(c).map(|power| 1024f64.powi(power as i32));
    let mut rows: Vec<(String, f64, char)> = Vec::new();
    for line in &lines {
        let rest = line.trim_start_matches(' ');
        let num: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if num.is_empty() || num.chars().filter(|&c| c == '.').count() > 1 {
            return None;
        }
        let value: f64 = num.parse().ok()?;
        let after = &rest[num.len()..];
        let letter = after.chars().next()?;
        let factor = unit(letter)?;
        let after = &after[letter.len_utf8()..];
        let after = after.trim_start_matches(' ');
        let after = after.strip_prefix('\t')?;
        if after.is_empty() || after.contains('\t') {
            return None;
        }
        rows.push((after.to_string(), value * factor, letter));
    }
    // A trailing `.` or `total` row holding the sum of the others is left out.
    if rows.len() >= 3 && (rows[rows.len() - 1].0 == "." || rows[rows.len() - 1].0 == "total") {
        rows.pop();
    }
    let biggest = rows.iter().map(|r| r.2).max_by_key(|c| "BKMGT".find(*c))?;
    if biggest == 'B' {
        return None;
    }
    let divisor = unit(biggest)?;
    let mut out = format!("name\tsize ({biggest})\n");
    for (name, bytes, _) in &rows {
        out.push_str(name);
        out.push('\t');
        out.push_str(&sig4(bytes / divisor));
        out.push('\n');
    }
    Some(out)
}

/// Formats `v` rounded to 4 significant digits, without a trailing dot.
fn sig4(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let e = v.abs().log10().floor() as i32;
    let prec = (3 - e).max(0) as usize;
    format!("{:.*}", prec, v)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// A short list of `name: number` lines as tab-separated text with the header
/// `name\tvalue`, or `None` when the text is anything else.
fn keyed_numbers(text: &str) -> Option<String> {
    let mut out = String::from("name\tvalue\n");
    let mut seen: HashSet<&str> = HashSet::new();
    let mut rows = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (name, rest) = line.split_once(':')?;
        let name = name.trim();
        if name.is_empty() || name.contains([':', '=', '\t']) || !seen.insert(name) {
            return None;
        }
        let rest = rest.strip_prefix(' ')?;
        let value = rest.trim();
        if value.is_empty() || crate::num::parse_number(value).is_none() {
            return None;
        }
        out.push_str(name);
        out.push('\t');
        out.push_str(value);
        out.push('\n');
        rows += 1;
    }
    (rows >= 2).then_some(out)
}

fn no_rows(name: &str) -> Error {
    Error::new(format!("{name} has no data rows"))
        .hint("give a file with a header row and at least one data row")
}

/// Split a trimmed line on runs of two or more ASCII spaces.
fn split_multi_space(line: &str) -> Vec<String> {
    let s = line.trim();
    let mut fields = Vec::new();
    let mut start = 0;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b' ' {
            let run = i;
            while i < b.len() && b[i] == b' ' {
                i += 1;
            }
            if i - run >= 2 {
                fields.push(s[start..run].to_string());
                start = i;
            }
        } else {
            i += 1;
        }
    }
    fields.push(s[start..].to_string());
    fields
}

/// Split a trimmed line into `cols` fields by whitespace, joining any extra
/// trailing tokens into the last field (e.g. `ps` `COMMAND`).
fn split_whitespace_cols(line: &str, cols: usize) -> Option<Vec<String>> {
    let s = line.trim();
    let mut fields = Vec::with_capacity(cols);
    let mut rest = s;
    for _ in 0..cols.saturating_sub(1) {
        rest = rest.trim_start();
        let i = rest.find(char::is_whitespace)?;
        fields.push(rest[..i].to_string());
        rest = &rest[i..];
    }
    let tail = rest.trim();
    if tail.is_empty() {
        return None;
    }
    fields.push(tail.to_string());
    Some(fields)
}

/// Fallback splitter for whitespace-aligned CLI tool output (`kubectl`,
/// `docker stats`, `df`, `ps`) when standard delimiters yield one column.
fn whitespace_records(text: &str, skipped: usize) -> Option<Vec<csv::Record>> {
    let is_data = |f: &str| {
        crate::num::parse_number(f).is_some() || crate::time::parse_time(f, false).is_some()
    };
    let non_empty: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| (i + 1 + skipped, l))
        .collect();
    if non_empty.len() < 2 {
        return None;
    }
    // A header plus two rows can look log-like (`word number` pairs); a strict
    // multi-space table is still one.
    let widths: Vec<usize> = non_empty.iter().map(|&(_, l)| split_multi_space(l).len()).collect();
    if widths.len() == 3 && widths[0] >= 2 && widths.iter().all(|&w| w == widths[0]) {
        let header = split_multi_space(non_empty[0].1);
        if header.iter().all(|f| !is_data(f)) {
            let rows: Vec<csv::Record> = non_empty
                .iter()
                .map(|&(line, l)| csv::Record {
                    fields: split_multi_space(l),
                    line,
                })
                .collect();
            return Some(rows);
        }
    }
    // Log files (`key=value`, `key: value`, `word number` pairs) are not whitespace tables.
    let data_lines = &non_empty[1..];
    let log_like = data_lines
        .iter()
        .filter(|&&(_, l)| {
            let (_, rest) = log::leading_time(l);
            !log::pairs(rest).is_empty() || !log::word_pairs(rest).is_empty()
        })
        .count();
    if log_like * 2 >= data_lines.len() {
        return None;
    }
    let has_data_col = |rows: &[csv::Record], width: usize, allow_time: bool| {
        (0..width).any(|col| {
            let mut any = false;
            rows[1..].iter().all(|r| match r.fields.get(col) {
                Some(s) if !s.trim().is_empty() => {
                    if crate::num::parse_number(s).is_some()
                        || (allow_time && crate::time::parse_time(s, false).is_some())
                    {
                        any = true;
                        true
                    } else {
                        matches!(Raw::from_text(s), Raw::Missing)
                    }
                }
                _ => true,
            }) && any
        })
    };
    // 1. Multi-space columns (2+ spaces).
    let header_multi = split_multi_space(non_empty[0].1);
    if header_multi.len() >= 2
        && header_multi
            .iter()
            .all(|f| !is_data(f) && !has_chart_char(f))
    {
        let rows: Vec<csv::Record> = non_empty
            .iter()
            .map(|&(line, l)| csv::Record {
                fields: split_multi_space(l),
                line,
            })
            .collect();
        let width = header_multi.len();
        let data_rows = &rows[1..];
        let matched = data_rows.iter().filter(|r| r.fields.len() == width).count();
        let no_chart = !data_rows
            .iter()
            .any(|r| r.fields.iter().any(|f| has_chart_char(f)));
        if matched * 5 >= data_rows.len() * 4 && no_chart && has_data_col(&rows, width, true) {
            return Some(rows);
        }
    }
    // 2. Single-space columns with trailing free-text last column.
    let header_ws: Vec<String> = non_empty[0]
        .1
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if header_ws.len() >= 2 && header_ws.iter().all(|f| !is_data(f) && !has_chart_char(f)) {
        let width = header_ws.len();
        let mut rows = Vec::with_capacity(non_empty.len());
        rows.push(csv::Record {
            fields: header_ws,
            line: non_empty[0].0,
        });
        let mut matched = 0usize;
        for &(line, l) in &non_empty[1..] {
            if let Some(fields) = split_whitespace_cols(l, width) {
                matched += 1;
                rows.push(csv::Record { fields, line });
            } else {
                rows.push(csv::Record {
                    fields: l.split_whitespace().map(str::to_string).collect(),
                    line,
                });
            }
        }
        let data_len = non_empty.len() - 1;
        let no_chart = !rows[1..]
            .iter()
            .any(|r| r.fields.iter().any(|f| has_chart_char(f)));
        if matched * 5 >= data_len * 4 && no_chart && has_data_col(&rows, width, false) {
            return Some(rows);
        }
    }
    None
}

fn from_delimited(text: &str, name: &str, delimiter: char) -> Result<Table> {
    let (text, skipped) = csv::strip_comments(text);
    let mut records: Vec<csv::Record> = csv::Records::new(text, delimiter)
        .map(|mut r| {
            r.line += skipped;
            r
        })
        .collect();
    if delimiter == ','
        && records.len() >= 2
        && records[0].fields.len() == 1
        && (!name.to_ascii_lowercase().ends_with(".csv") || !records[0].fields[0].contains(','))
    {
        if let Some(ws) = whitespace_records(text, skipped) {
            records = ws;
        }
    }
    if delimiter == '|' {
        clean_pipe_records(&mut records);
    }
    if records.is_empty() {
        return Err(no_rows(name));
    }
    skip_title_rows(&mut records);
    let is_data = |f: &String| {
        crate::num::parse_number(f).is_some() || crate::time::parse_time(f, false).is_some()
    };
    let mut notes = Vec::new();
    let header;
    if records[0].fields.iter().all(is_data) {
        // `sort` puts a header under the numbers it names. The one row of
        // words in a file of numbers is that header.
        let width = records[0].fields.len();
        let words = |r: &csv::Record| {
            r.fields.len() == width && r.fields.iter().all(|f| !f.trim().is_empty() && !is_data(f))
        };
        let at = records.len() - 1;
        let rest = records[..at].iter().all(|r| !words(r));
        // A bare column of timestamps is its own header: name it `date`.
        if records.len() >= 2
            && records.iter().all(|r| {
                r.fields.len() == 1
                    && crate::num::parse_number(&r.fields[0]).is_none()
                    && crate::time::parse_time(&r.fields[0], false).is_some()
            })
        {
            header = csv::Record {
                fields: vec!["date".to_string()],
                line: 0,
            };
        } else if at > 0 && words(&records[at]) && rest {
            notes.push("column names read from the last line".to_string());
            header = records.remove(at);
        } else if name == "stdin" && records.iter().all(|r| {
            r.fields.len() == width && r.fields.iter().all(|f| {
                crate::num::parse_number(f).is_some() || matches!(Raw::from_text(f), Raw::Missing)
            })
        }) {
            header = csv::Record { fields: (1..=width).map(|i| i.to_string()).collect(), line: 0 };
        } else {
            return Err(Error::new(format!("{name} has no header row"))
                .hint("add a first line that names the columns, such as: date,value"));
        }
    } else {
        header = records.remove(0);
    }
    let names = unique_names(header.fields);
    let width = names.len();
    let mut cells: Vec<Vec<Raw>> = vec![Vec::new(); width];
    let mut lines = Vec::new();
    let mut ragged = 0;
    for record in records {
        ragged += usize::from(record.fields.len() != width);
        lines.push(record.line);
        let mut fields = record.fields.into_iter();
        for column in &mut cells {
            column.push(fields.next().map_or(Raw::Missing, |f| Raw::from_text(&f)));
        }
    }
    if lines.is_empty() {
        return Err(no_rows(name));
    }
    if ragged > 0 {
        notes.push(format!("{ragged} ragged rows"));
    }
    if delimiter != ',' {
        for column in &mut cells {
            decimal_commas(column, delimiter == ';');
        }
    }
    units(&names, &mut cells, &mut notes);
    Ok(finish(names, cells, name, notes, lines))
}

/// Turn cells such as `256Mi`, `450ms` or `5m30s` into numbers. The first
/// column names the rows: `256 MB`, `1 GB` stay as written there.
fn units(names: &[String], cells: &mut [Vec<Raw>], notes: &mut Vec<String>) {
    for (name, column) in names.iter().zip(cells.iter_mut()).skip(1) {
        if let Some(unit) = measures(column) {
            notes.push(format!("{name} in {unit}"));
        } else if let Some(unit) = spans(column) {
            notes.push(format!("{name} in {unit}"));
        }
    }
}

/// Suffixes that measure one thing, each with its size in the first.
const MEASURES: [&[(&str, f64)]; 3] = [
    &[
        ("B", 1.0),
        ("Ki", 1024.0),
        ("KiB", 1024.0),
        ("Mi", 1048576.0),
        ("MiB", 1048576.0),
        ("Gi", 1073741824.0),
        ("GiB", 1073741824.0),
        ("Ti", 1099511627776.0),
        ("TiB", 1099511627776.0),
    ],
    &[("B", 1.0), ("kB", 1e3), ("KB", 1e3), ("MB", 1e6), ("GB", 1e9), ("TB", 1e12)],
    &[("ns", 1.0), ("us", 1e3), ("µs", 1e3), ("μs", 1e3), ("ms", 1e6), ("s", 1e9)],
];

/// A column of sizes (`450Mi`, `3 MB`) or durations (`450ms`, `1.2 s`): two
/// cells or more, every one a plain number with a suffix of one family. They
/// become numbers in the largest unit found, which is returned.
fn measures(column: &mut [Raw]) -> Option<&'static str> {
    let read = |cell: &Raw, family: &'static [(&'static str, f64)]| {
        let Raw::Str(s) = cell else { return None };
        let s = s.trim();
        let end = s.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let word = s[end..].strip_prefix(' ').unwrap_or(&s[end..]);
        let unit = family.iter().find(|(name, _)| *name == word)?;
        // `1990s` is a decade.
        if s.len() == 5 && s.ends_with("0s") && s.starts_with(['1', '2']) && end == 4 {
            return None;
        }
        Some((s[..end].parse::<f64>().ok()?, unit))
    };
    if column.iter().filter(|c| **c != Raw::Missing).count() < 2 {
        return None;
    }
    for family in MEASURES {
        let cells: Option<Vec<_>> = column
            .iter()
            .map(|c| if *c == Raw::Missing { Some(None) } else { read(c, family).map(Some) })
            .collect();
        let Some(cells) = cells else { continue };
        let mut largest = &family[0];
        for (_, unit) in cells.iter().flatten() {
            if unit.1 > largest.1 {
                largest = unit;
            }
        }
        if largest.0 == "B" {
            return None;
        }
        for (cell, value) in column.iter_mut().zip(cells) {
            if let Some((v, unit)) = value {
                *cell = Raw::Num(if unit.1 == largest.1 { v } else { v / (largest.1 / unit.1) });
            }
        }
        return Some(largest.0);
    }
    None
}

/// The seconds in `5m30s`, `1h 2m` or `45s`, and how many parts it has: each
/// digits and a unit, larger units first, a fraction only in the last.
fn span(text: &str) -> Option<(f64, usize)> {
    const UNITS: [(char, f64); 4] = [('d', 86_400.0), ('h', 3_600.0), ('m', 60.0), ('s', 1.0)];
    let (mut rest, mut from, mut total, mut parts) = (text.trim(), 0, 0.0, 0);
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let (number, tail) = rest.split_at(end);
        let unit = tail.chars().next()?;
        let at = from + UNITS[from..].iter().position(|(u, _)| *u == unit)?;
        let after = &tail[unit.len_utf8()..];
        if number.contains('.') && !after.is_empty() {
            return None;
        }
        total += number.parse::<f64>().ok()? * UNITS[at].1;
        parts += 1;
        from = at + 1;
        rest = after.strip_prefix(' ').unwrap_or(after);
    }
    Some((total, parts))
}

/// A column of spans of time, one with two parts or more (`5m` beside `2h`
/// may be metres). They become numbers in the unit that suits the largest.
fn spans(column: &mut [Raw]) -> Option<&'static str> {
    let cells: Vec<Option<(f64, usize)>> = column
        .iter()
        .map(|c| match c {
            Raw::Missing => Some(None),
            Raw::Str(s) => span(s).map(Some),
            Raw::Num(_) => None,
        })
        .collect::<Option<_>>()?;
    let seen: Vec<(f64, usize)> = cells.iter().flatten().copied().collect();
    if seen.len() < 2 || seen.iter().all(|s| s.1 < 2) {
        return None;
    }
    let largest = seen.iter().fold(0.0, |m: f64, s| m.max(s.0));
    let (unit, size) = [("d", 86_400.0), ("h", 3_600.0), ("min", 60.0)]
        .into_iter()
        .find(|(_, size)| largest >= 2.0 * size)
        .unwrap_or(("s", 1.0));
    for (cell, value) in column.iter_mut().zip(cells) {
        if let Some((seconds, _)) = value {
            *cell = Raw::Num((seconds / size * 1e4).round() / 1e4);
        }
    }
    Some(unit)
}

/// `3,5` as people write it where `;` or a tab separates the fields. A column
/// is rewritten only when every number in it can be read that way. Beside a
/// tab `1,234` may still group thousands, so there one value must rule that
/// out: other than three digits after the comma, or `.` before it.
fn decimal_commas(column: &mut [Raw], semicolon: bool) {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    // The value with a `.` for its comma, and whether it can be nothing else.
    let read = |s: &str| -> Option<(String, bool)> {
        let start = s.find(|c: char| c.is_ascii_digit())?;
        let end = s.rfind(|c: char| c.is_ascii_digit())? + 1;
        let (number, fraction) = match s[start..end].split_once(',') {
            Some((n, f)) => (n, Some(f)),
            None => (&s[start..end], None),
        };
        let sep = number
            .chars()
            .find(|c| matches!(c, '.' | ' ' | '\u{00a0}' | '\u{202f}'));
        let parts: Vec<&str> = match sep {
            Some(c) => number.split(c).collect(),
            None => vec![number],
        };
        let first = *parts.first()?;
        let rest = &parts[1..];
        let grouped = rest.is_empty()
            || ((1..=3).contains(&first.len()) && rest.iter().all(|g| g.len() == 3));
        if !digits(first) || !rest.iter().all(|g| digits(g)) || !grouped {
            return None;
        }
        if !fraction.is_none_or(digits) {
            return None;
        }
        let sure = fraction.is_some_and(|f| f.len() != 3 || !rest.is_empty() || first == "0");
        let mut out = format!("{}{first}{}", &s[..start], rest.concat());
        if let Some(f) = fraction {
            out.push('.');
            out.push_str(f);
        }
        out.push_str(&s[end..]);
        crate::num::parse_number(&out).map(|_| (out, sure))
    };
    let (mut any, mut sure) = (false, false);
    let mut written = Vec::with_capacity(column.len());
    for cell in column.iter() {
        let Raw::Str(s) = cell else {
            written.push(None);
            continue;
        };
        let Some((out, certain)) = read(s) else {
            return;
        };
        any |= s.contains(',');
        sure |= certain;
        written.push(Some(out));
    }
    if any && (semicolon || sure) {
        for (cell, out) in column.iter_mut().zip(written) {
            if let Some(out) = out {
                *cell = Raw::from_text(&out);
            }
        }
    }
}

fn finish(
    names: Vec<String>,
    cells: Vec<Vec<Raw>>,
    source: &str,
    mut notes: Vec<String>,
    lines: Vec<usize>,
) -> Table {
    let row_count = cells.first().map_or(0, Vec::len);
    let columns = names
        .into_iter()
        .zip(cells)
        .map(|(n, c)| build_column(&n, c, &mut notes))
        .collect();
    let mut table = Table {
        columns,
        row_count,
        source_name: source.to_string(),
        notes,
        lines,
        log_x: None,
        log_line: None,
        log_blank: None,
    };
    super::sort_by_periods(&mut table);
    table
}

fn is_records(items: &[Json]) -> bool {
    !items.is_empty() && items.iter().all(|i| matches!(i, Json::Object(_)))
}

fn from_rows_array(items: Vec<Json>, name: &str, shape: impl Fn() -> Error) -> Result<Table> {
    if !items.iter().all(|i| matches!(i, Json::Array(_))) {
        return Err(shape());
    }
    let mut rows = items.into_iter().map(|i| match i {
        Json::Array(row) => row,
        _ => unreachable!(),
    });
    let header = rows.next().unwrap_or_default();
    if header.is_empty() || !header.iter().all(|v| matches!(v, Json::Str(_))) {
        return Err(shape());
    }
    let header_names: Vec<String> = header
        .into_iter()
        .map(|v| match v {
            Json::Str(s) => s,
            _ => unreachable!(),
        })
        .collect();
    let is_data = |f: &String| {
        crate::num::parse_number(f).is_some() || crate::time::parse_time(f, false).is_some()
    };
    if header_names.iter().all(is_data) {
        return Err(shape());
    }
    let names = unique_names(header_names);
    let width = names.len();
    let mut cells: Vec<Vec<Raw>> = vec![Vec::new(); width];
    let mut row_count = 0usize;
    let mut ragged = 0usize;
    for row in rows {
        ragged += usize::from(row.len() != width);
        row_count += 1;
        let mut vals = row.into_iter();
        for column in &mut cells {
            column.push(vals.next().map_or(Raw::Missing, raw));
        }
    }
    if row_count == 0 {
        return Err(no_rows(name));
    }
    let mut notes = Vec::new();
    if ragged > 0 {
        notes.push(format!("{ragged} ragged rows"));
    }
    Ok(finish(names, cells, name, notes, Vec::new()))
}

fn from_json(text: &str, name: &str) -> Result<Table> {
    let bad = |e: json::JsonError| {
        Error::new(format!(
            "{name} is not valid JSON: {} at line {}, column {}",
            e.message, e.line, e.column
        ))
        .hint("accepted: an array of records, an object of equal-length arrays, or JSON lines")
    };
    let shape = || {
        Error::new(format!("{name} holds no table"))
            .hint("accepted: an array of records, an object of equal-length arrays, or JSON lines")
    };
    match json::parse(text) {
        Ok(Json::Array(items)) => {
            if items.is_empty() {
                Err(no_rows(name))
            } else if is_records(&items) {
                Ok(from_records(&items, name)?)
            } else if items.len() >= 2
                && items.iter().all(|i| matches!(i, Json::Num(_) | Json::Null))
                && items.iter().filter(|i| matches!(i, Json::Num(_))).count() >= 2
            {
                // A bare array of numbers: one column named `value`.
                let cells = vec![items.into_iter().map(raw).collect::<Vec<_>>()];
                Ok(finish(vec!["value".to_string()], cells, name, Vec::new(), Vec::new()))
            } else {
                from_rows_array(items, name, shape)
            }
        }
        Ok(Json::Object(members)) => from_object(members, name, shape),
        Ok(_) => Err(shape()),
        Err(whole) => {
            // JSON lines: one object per line.
            let mut items = Vec::new();
            for (n, line) in text.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                match json::parse(line) {
                    Ok(v @ Json::Object(_)) => items.push(v),
                    // If even the first line is not a record, this was never
                    // JSON lines: report the whole-document error.
                    _ if items.is_empty() => return Err(bad(whole)),
                    Ok(_) => {
                        return Err(Error::new(format!(
                            "{name} line {} is not a JSON object",
                            n + 1
                        ))
                        .hint("JSON lines needs one object per line"))
                    }
                    Err(mut e) => {
                        e.line = n + 1;
                        return Err(bad(e));
                    }
                }
            }
            Ok(from_records(&items, name)?)
        }
    }
}

fn find_nested_records(members: &[(String, Json)], depth: usize) -> Option<&[Json]> {
    if depth == 0 {
        return None;
    }
    for (_, value) in members {
        if let Json::Array(items) = value {
            if is_records(items) {
                return Some(items);
            }
        }
    }
    for (_, value) in members {
        if let Json::Object(inner) = value {
            if let Some(items) = find_nested_records(inner, depth - 1) {
                return Some(items);
            }
        }
    }
    None
}

fn from_object(
    members: Vec<(String, Json)>,
    name: &str,
    shape: impl Fn() -> Error,
) -> Result<Table> {
    if let Some(items) = find_nested_records(&members, 4) {
        return from_records(items, name);
    }
    if members.iter().any(|(_, v)| matches!(v, Json::Array(_))) {
        let mut names = Vec::new();
        let mut cells = Vec::new();
        let arrays = members.iter().filter(|(_, v)| matches!(v, Json::Array(_))).count();
        for (key, value) in members {
            let Json::Array(items) = value else {
                // Non-array members are metadata when there are several columns.
                if arrays >= 2 {
                    continue;
                }
                return Err(shape());
            };
            names.push(key);
            cells.push(items.into_iter().map(raw).collect::<Vec<_>>());
        }
        let n = cells[0].len();
        if cells.iter().any(|c| c.len() != n) {
            return Err(Error::new(format!("{name}: the arrays differ in length"))
                .hint("give every column the same number of values; use null for a gap"));
        }
        if n == 0 {
            return Err(no_rows(name));
        }
        return Ok(finish(
            unique_names(names),
            cells,
            name,
            Vec::new(),
            Vec::new(),
        ));
    }
    if members.is_empty() {
        return Err(no_rows(name));
    }
    // An object of plain numbers: one row per member.
    if members.len() >= 2 && members.iter().all(|(_, v)| matches!(v, Json::Num(_))) {
        let keys = members
            .iter()
            .map(|(k, _)| Raw::Str(k.clone()))
            .collect();
        let values = members
            .into_iter()
            .map(|(_, v)| match v {
                Json::Num(n) => Raw::Num(n),
                _ => unreachable!(),
            })
            .collect();
        return Ok(finish(
            vec!["name".to_string(), "value".to_string()],
            vec![keys, values],
            name,
            Vec::new(),
            Vec::new(),
        ));
    }
    // A single record: JSON lines with one line.
    from_records(&[Json::Object(members)], name)
}

fn raw(v: Json) -> Raw {
    match v {
        Json::Num(n) => Raw::Num(n),
        Json::Str(s) => Raw::from_text(&s),
        Json::Bool(b) => Raw::Str(b.to_string()),
        Json::Null | Json::Array(_) | Json::Object(_) => Raw::Missing,
    }
}

type Fields<'a> = Vec<(String, &'a Json)>;

/// The fields of a record, one level of objects flattened as `key.sub`.
fn fields<'a>(members: &'a [(String, Json)], but: Option<&str>) -> Fields<'a> {
    let mut out = Vec::new();
    for (key, value) in members {
        if Some(key.as_str()) == but {
            continue;
        }
        match value {
            Json::Object(inner) => {
                for (sub, v) in inner {
                    if !matches!(v, Json::Object(_) | Json::Array(_)) {
                        out.push((format!("{key}.{sub}"), v));
                    }
                }
            }
            Json::Array(_) => {}
            _ => out.push((key.clone(), value)),
        }
    }
    out
}

/// The one key under which the records hold records of their own: in half of
/// them or more, and never anything else.
fn nested(items: &[Json]) -> Option<&str> {
    let mut held: Vec<(&str, usize, bool)> = Vec::new();
    for item in items {
        let Json::Object(members) = item else {
            continue;
        };
        for (key, value) in members {
            let (with, other) = match value {
                Json::Array(inner) => (is_records(inner), !inner.is_empty() && !is_records(inner)),
                Json::Null => (false, false),
                _ => (false, true),
            };
            match held.iter_mut().find(|h| h.0 == key) {
                Some(h) => {
                    h.1 += usize::from(with);
                    h.2 |= other;
                }
                None => held.push((key, usize::from(with), other)),
            }
        }
    }
    let mut found = held
        .iter()
        .filter(|h| !h.2 && h.1 > 0 && h.1 * 2 >= items.len());
    let one = found.next()?;
    found.next().is_none().then_some(one.0)
}

fn from_records(items: &[Json], source: &str) -> Result<Table> {
    let inner = nested(items);
    // Each record, with one row per record it holds: its own fields repeated
    // beside theirs.
    let parents: Vec<Fields> = items
        .iter()
        .filter_map(|item| match item {
            Json::Object(members) => Some(fields(members, inner)),
            _ => None,
        })
        .collect();
    let taken: HashSet<&str> = parents.iter().flatten().map(|f| f.0.as_str()).collect();
    let mut rows: Vec<Fields> = Vec::new();
    for (item, parent) in items.iter().zip(&parents) {
        let Json::Object(members) = item else {
            continue;
        };
        let children = members.iter().find_map(|(key, value)| match value {
            Json::Array(held) if Some(key.as_str()) == inner && !held.is_empty() => Some(held),
            _ => None,
        });
        let Some(children) = children else {
            rows.push(parent.clone());
            continue;
        };
        for child in children {
            let Json::Object(members) = child else {
                continue;
            };
            let mut row = parent.clone();
            for (name, value) in fields(members, None) {
                let name = match inner {
                    Some(key) if taken.contains(name.as_str()) => format!("{key}.{name}"),
                    _ => name,
                };
                row.push((name, value));
            }
            rows.push(row);
        }
    }
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut cells: Vec<Vec<Raw>> = Vec::new();
    for (row, held) in rows.iter().enumerate() {
        for (key, value) in held {
            let i = *index.entry(key.as_str()).or_insert_with(|| {
                names.push(key.clone());
                cells.push(Vec::new());
                names.len() - 1
            });
            let column: &mut Vec<Raw> = &mut cells[i];
            column.resize(row + 1, Raw::Missing);
            column[row] = match value {
                Json::Num(n) => Raw::Num(*n),
                Json::Str(s) => Raw::from_text(s),
                Json::Bool(b) => Raw::Str(b.to_string()),
                _ => Raw::Missing,
            };
        }
    }
    for column in &mut cells {
        column.resize(rows.len(), Raw::Missing);
    }
    let mut notes: Vec<String> = inner
        .map(|key| format!("one row per entry of {key}"))
        .into_iter()
        .collect();
    let names = unique_names(names);
    units(&names, &mut cells, &mut notes);
    let mut table = finish(names, cells, source, notes, Vec::new());
    table.row_count = rows.len();
    if table.columns.is_empty() {
        return Err(Error::new(format!("{source} holds no table"))
            .hint("accepted: an array of records, an object of equal-length arrays, or JSON lines"));
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    #[test]
    fn binary_formats_and_gzip_are_detected_by_content() {
        let parquet = include_bytes!("../../tests/data/flat.parquet");
        let table = super::read(None, &mut parquet.as_slice()).unwrap();
        assert_eq!(table.row_count, 3);
        assert_eq!(table.columns[0].kind, crate::data::Kind::Time);
        assert_eq!(table.columns[0].label(0).as_deref(), Some("2026-01-01"));
        assert_eq!(table.columns[1].label(1).as_deref(), Some("JFK"));
        assert_eq!(table.columns[2].values[1], crate::data::Value::Num(-4.0));
        assert_eq!(table.columns[2].values[2], crate::data::Value::Null);
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut zip, b"day\tvalue\n2026-01-01\t4\n2026-01-02\t9\n").unwrap();
        let zip = zip.finish().unwrap();
        assert_eq!(super::read(None, &mut zip.as_slice()).unwrap().row_count, 2);
        assert!(super::read(None, &mut &zip[..zip.len() - 1]).is_err());
        assert!(super::read(None, &mut b"PAR1broken".as_slice()).is_err());
        assert!(super::read(None, &mut b"SQLite format 3\0".as_slice()).is_err());
    }

    use super::super::{Kind, Value};
    use super::*;

    fn names(t: &Table) -> Vec<&str> {
        t.columns.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn delimited() {
        let t = parse_str("a,b\n1,2\n3\n4,5,6\n", "x.csv").unwrap();
        assert_eq!(t.row_count, 3);
        assert_eq!(t.notes, ["2 ragged rows"]);
        assert_eq!(t.columns[1].values[1], Value::Null);
        assert_eq!(t.lines, [2, 3, 4]);
        assert_eq!(
            names(&parse_str("a\tb\n1\t2", "stdin").unwrap()),
            ["a", "b"]
        );
        assert_eq!(names(&parse_str("a;b\n1;2", "x.csv").unwrap()), ["a", "b"]);
    }

    #[test]
    fn a_header_sorted_to_the_end() {
        let t = parse_str("2026-01-01,1\n2026-01-02,2\nday,errors\n", "x.csv").unwrap();
        assert_eq!(names(&t), ["day", "errors"]);
        assert_eq!((t.row_count, t.columns[0].kind, t.columns[1].kind), (2, Kind::Time, Kind::Number));
        assert_eq!(t.notes, ["column names read from the last line"]);
        assert_eq!(t.lines, [1, 2]);
    }

    #[test]
    fn json_shapes() {
        for text in [
            r#"[{"d":"2026-01-01","v":1},{"d":"2026-01-02","v":2}]"#,
            r#"{"meta":1,"data":[{"d":"2026-01-01","v":1},{"d":"2026-01-02","v":2}]}"#,
            r#"{"d":["2026-01-01","2026-01-02"],"v":[1,2]}"#,
            "{\"d\":\"2026-01-01\",\"v\":1}\n{\"d\":\"2026-01-02\",\"v\":2}\n",
        ] {
            let t = parse_str(text, "stdin").unwrap();
            assert_eq!(names(&t), ["d", "v"], "{text}");
            assert_eq!(t.row_count, 2);
            assert_eq!(t.columns[0].kind, Kind::Time);
            assert_eq!(t.columns[1].values[1], Value::Num(2.0));
        }
    }

    #[test]
    fn nesting_and_sparse_keys() {
        let t = parse_str(r#"[{"a":{"b":1,"c":{"d":2}},"e":[1]},{"f":3}]"#, "x.json").unwrap();
        assert_eq!(names(&t), ["a.b", "f"]);
        assert_eq!(t.columns[0].values[1], Value::Null);
        assert_eq!(t.columns[1].values[0], Value::Null);
    }

    #[test]
    fn errors() {
        for (text, name, want) in [
            ("", "x.csv", "x.csv is empty"),
            ("a,b\n", "x.csv", "x.csv has no data rows"),
            ("1,2\n3,4\n", "x.csv", "x.csv has no header row"),
            ("1,2\n3,oops\n", "x.csv", "x.csv has no header row"),
            ("1,2\na,b\n3,4\n", "x.csv", "x.csv has no header row"),
            ("[]", "x.json", "x.json has no data rows"),
            ("[7]", "x.json", "x.json holds no table"),
            ("[1,true]", "x.json", "x.json holds no table"),
            (
                "{\"a\":[1],\"b\":[1,2]}",
                "x.json",
                "x.json: the arrays differ in length",
            ),
            ("{\"a\":1}\nnope", "x.json", "x.json is not valid JSON"),
        ] {
            let e = parse_str(text, name).unwrap_err();
            assert!(e.message.starts_with(want), "{text:?}: {}", e.message);
            assert!(!e.hints.is_empty());
        }
    }
}
