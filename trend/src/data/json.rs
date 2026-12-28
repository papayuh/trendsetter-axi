//! A small, complete JSON parser. Object keys keep their order.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonError {
    pub message: &'static str,
    pub line: usize,
    pub column: usize,
}

const MAX_DEPTH: usize = 128;

struct Parser<'a> {
    text: &'a str,
    i: usize,
}

type PResult<T> = Result<T, &'static str>;

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.i).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.space();
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn word(&mut self, w: &str, v: Json) -> PResult<Json> {
        if self.text[self.i..].starts_with(w) {
            self.i += w.len();
            Ok(v)
        } else {
            Err("unexpected character")
        }
    }

    fn value(&mut self, depth: usize) -> PResult<Json> {
        if depth > MAX_DEPTH {
            return Err("nested too deeply");
        }
        self.space();
        match self.peek() {
            None => Err("unexpected end of input"),
            Some(b'{') => {
                self.i += 1;
                let mut members = Vec::new();
                if self.eat(b'}') {
                    return Ok(Json::Object(members));
                }
                loop {
                    self.space();
                    if self.peek() != Some(b'"') {
                        return Err("expected a quoted key");
                    }
                    let key = self.string()?;
                    if !self.eat(b':') {
                        return Err("expected ':'");
                    }
                    members.push((key, self.value(depth + 1)?));
                    if self.eat(b'}') {
                        return Ok(Json::Object(members));
                    }
                    if !self.eat(b',') {
                        return Err("expected ',' or '}'");
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                if self.eat(b']') {
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if self.eat(b']') {
                        return Ok(Json::Array(items));
                    }
                    if !self.eat(b',') {
                        return Err("expected ',' or ']'");
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            // Not JSON, but common in exported data. They read as missing.
            Some(b'N') => self.word("NaN", Json::Null),
            Some(b'I') => self.word("Infinity", Json::Null),
            Some(b'-') if self.text[self.i..].starts_with("-Infinity") => {
                self.word("-Infinity", Json::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err("unexpected character"),
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> PResult<Json> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let leading_zero = self.peek() == Some(b'0');
        let n = self.digits();
        if n == 0 || (leading_zero && n > 1) {
            return Err("bad number");
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if self.digits() == 0 {
                return Err("bad number");
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err("bad number");
            }
        }
        let v: f64 = self.text[start..self.i].parse().map_err(|_| "bad number")?;
        Ok(if v.is_finite() {
            Json::Num(v)
        } else {
            Json::Null
        })
    }

    fn hex4(&mut self) -> PResult<u32> {
        let h = self.text.get(self.i..self.i + 4).ok_or("bad \\u escape")?;
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("bad \\u escape");
        }
        self.i += 4;
        u32::from_str_radix(h, 16).map_err(|_| "bad \\u escape")
    }

    fn string(&mut self) -> PResult<String> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let rest = &self.text[self.i..];
            let stop = rest
                .find(|c: char| c == '"' || c == '\\' || c < ' ')
                .ok_or("unterminated string")?;
            out.push_str(&rest[..stop]);
            self.i += stop;
            match self.peek() {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let e = self.peek().ok_or("unterminated string")?;
                    self.i += 1;
                    out.push(match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u)
                                && self.text[self.i..].starts_with("\\u")
                            {
                                let save = self.i;
                                self.i += 2;
                                let low = self.hex4()?;
                                if (0xDC00..0xE000).contains(&low) {
                                    u = 0x10000 + ((u - 0xD800) << 10) + (low - 0xDC00);
                                } else {
                                    self.i = save;
                                }
                            }
                            // A lone surrogate becomes U+FFFD.
                            char::from_u32(u).unwrap_or('\u{fffd}')
                        }
                        _ => return Err("bad escape"),
                    });
                }
                _ => return Err("control character in a string"),
            }
        }
    }
}

/// Parse one JSON document; nothing may follow it.
pub fn parse(text: &str) -> Result<Json, JsonError> {
    let mut p = Parser { text, i: 0 };
    let result = p.value(0).and_then(|v| {
        p.space();
        if p.i < text.len() {
            Err("extra text after the value")
        } else {
            Ok(v)
        }
    });
    result.map_err(|message| {
        let before = &text.as_bytes()[..p.i.min(text.len())];
        let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
        let column = 1 + before.iter().rev().take_while(|&&b| b != b'\n').count();
        JsonError {
            message,
            line,
            column,
        }
    })
}

/// `s` as a JSON string literal, quotes included.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || c == '\u{7f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_everything() {
        let v = parse(r#" {"a":[1,-2.5e2,true,false,null],"b":"x\n\"\u00e9\ud83d\ude80"} "#);
        assert_eq!(
            v,
            Ok(Json::Object(vec![
                (
                    "a".into(),
                    Json::Array(vec![
                        Json::Num(1.0),
                        Json::Num(-250.0),
                        Json::Bool(true),
                        Json::Bool(false),
                        Json::Null
                    ])
                ),
                ("b".into(), Json::Str("x\n\"é🚀".into())),
            ]))
        );
        assert_eq!(parse("1e999"), Ok(Json::Null));
        assert_eq!(parse("-Infinity"), Ok(Json::Null));
        assert_eq!(parse(r#""\ud800""#), Ok(Json::Str("\u{fffd}".into())));
    }

    #[test]
    fn rejects() {
        for s in [
            "", "{", "[1,]", "{\"a\":}", "01", "1.", "\"\u{1}\"", "\"\\x\"", "[1] 2", "{a:1}",
            "tru",
        ] {
            assert!(parse(s).is_err(), "{s:?}");
        }
        let deep = "[".repeat(100_000);
        assert!(parse(&deep).is_err());
        assert_eq!(parse("[\n1,\n x]").unwrap_err().line, 3);
    }

    #[test]
    fn escape_round_trips() {
        let s = "a\"b\\c\n\t\u{1}é東🚀";
        assert_eq!(parse(&escape(s)), Ok(Json::Str(s.into())));
    }
}
