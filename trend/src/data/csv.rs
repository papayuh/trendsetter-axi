//! Delimited text (RFC 4180 quoting).

/// A record and the line it starts on (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub fields: Vec<String>,
    pub line: usize,
}

/// The records of a delimited text, one at a time. Blank lines are skipped.
pub struct Records<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    delimiter: char,
    line: usize,
}

impl<'a> Records<'a> {
    pub fn new(text: &'a str, delimiter: char) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Records {
            chars: text.chars().peekable(),
            delimiter,
            line: 1,
        }
    }
}

impl Iterator for Records<'_> {
    type Item = Record;

    fn next(&mut self) -> Option<Record> {
        let mut fields: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut start = self.line;
        let mut quoted = false;
        let mut was_quoted = false;
        while let Some(c) = self.chars.next() {
            if quoted {
                if c == '"' {
                    if self.chars.peek() == Some(&'"') {
                        self.chars.next();
                        field.push('"');
                    } else {
                        quoted = false;
                    }
                } else {
                    self.line += usize::from(c == '\n');
                    field.push(c);
                }
            } else if c == '"' && !was_quoted && field.trim().is_empty() {
                field.clear();
                quoted = true;
                was_quoted = true;
            } else if c == self.delimiter {
                fields.push(std::mem::take(&mut field));
                was_quoted = false;
            } else if c == '\n' || (c == '\r' && self.chars.peek() != Some(&'\n')) {
                self.line += 1;
                if !(fields.is_empty() && !was_quoted && field.trim().is_empty()) {
                    fields.push(field);
                    return Some(Record {
                        fields,
                        line: start,
                    });
                }
                field.clear();
                start = self.line;
            } else if c != '\r' {
                field.push(c);
            }
        }
        if fields.is_empty() && !was_quoted && field.trim().is_empty() {
            return None;
        }
        fields.push(field);
        Some(Record {
            fields,
            line: start,
        })
    }
}

/// Split off leading `#` comment lines. A leading `#` line is a comment when it
/// starts with `# `, `##`, `#\t`, or is alone `#`, or when it holds no
/// delimiter while a following non-comment line does.
pub fn strip_comments(text: &str) -> (&str, usize) {
    let has_delim = |l: &str| l.contains([',', '\t', ';', '|']);
    let is_comment = |line: &str, after: &str| {
        let t = line.trim();
        if !t.starts_with('#') {
            return false;
        }
        if t == "#" || t.starts_with("# ") || t.starts_with("##") || t.starts_with("#\t") {
            return true;
        }
        !has_delim(line)
            && after
                .lines()
                .map(str::trim_start)
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .is_some_and(has_delim)
    };
    let mut rest = text;
    let mut skipped = 0;
    while let Some(nl) = rest.find('\n') {
        let line = &rest[..nl];
        let after = &rest[nl + 1..];
        if !is_comment(line, after) {
            break;
        }
        rest = after;
        skipped += 1;
    }
    if rest.trim().is_empty() && skipped > 0 && !text.trim().is_empty() {
        return (text, 0);
    }
    (rest, skipped)
}

/// Pick tab, comma or semicolon by how consistently it splits the first lines.
pub fn sniff(text: &str) -> char {
    let (text, _) = strip_comments(text);
    let mut best = (',', 0.0);
    for d in ['\t', ',', ';', '|'] {
        let records: Vec<Record> = Records::new(text, d).take(20).collect();
        // Skip title or metadata lines above the header: a record with at most
        // one non-empty field cannot show how the delimiter splits columns.
        let end = records
            .iter()
            .take_while(|r| r.fields.iter().filter(|f| !f.trim().is_empty()).count() <= 1)
            .count();
        let words = |f: &String| {
            crate::num::parse_number(f).is_none() && crate::time::parse_time(f, false).is_none()
        };
        let titled = end < records.len()
            && records[end].fields.len() >= 2
            && records[end].fields.iter().all(words)
            && records[end..].iter().all(|r| r.fields.len() == records[end].fields.len());
        let skip = if titled { end } else { 0 };
        let records = &records[skip..];
        let Some(header) = records.first() else {
            continue;
        };
        let n = header.fields.len();
        if n < 2 {
            continue;
        }
        let same = records.iter().filter(|r| r.fields.len() == n).count();
        let score = same as f64 / records.len() as f64;
        if score > best.1 {
            best = (d, score);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(text: &str, d: char) -> Vec<Vec<String>> {
        Records::new(text, d).map(|r| r.fields).collect()
    }

    #[test]
    fn quoting() {
        assert_eq!(
            fields(
                "\u{feff}a,b\r\n\"x, y\",\"say \"\"hi\"\"\"\r\n\"two\nlines\",2\r\n",
                ','
            ),
            [
                vec!["a", "b"],
                vec!["x, y", "say \"hi\""],
                vec!["two\nlines", "2"]
            ]
        );
    }

    #[test]
    fn line_numbers_and_blank_lines() {
        let r = Records::new("a,b\n\n\"q\n\",1\n3,4", ',');
        assert_eq!(
            r.map(|r| r.line).collect::<Vec<_>>(),
            [1, 3, 5]
        );
    }

    #[test]
    fn empty_fields() {
        assert_eq!(fields("a,b\n,\n\"\"\n1,", ','), [
            vec!["a", "b"],
            vec!["", ""],
            vec![""],
            vec!["1", ""]
        ]);
    }

    #[test]
    fn sniffing() {
        assert_eq!(sniff("a\tb\n1\t2"), '\t');
        assert_eq!(sniff("a;b\n1,5;2\n2,5;3"), ';');
        assert_eq!(sniff("a,b\n1,2"), ',');
        assert_eq!(sniff("only\n1\n2"), ',');
    }
}
