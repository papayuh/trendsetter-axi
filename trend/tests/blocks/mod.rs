//! Read block charts (bars and histogram columns) back from their plain text.
#![allow(dead_code)]

use trend::width::char_width;

/// xorshift64*: small, seeded, good enough to vary test cases.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn between(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }

    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

/// The plain text the command line draws of `csv`.
pub fn plain_cli(args: &[&str], csv: &str) -> String {
    use trend::cli::{run, Input, Output};
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let input = Input { reader: &mut csv.as_bytes(), is_terminal: false };
    let output = Output { writer: &mut out, is_terminal: false };
    assert_eq!(run(&args, input, output, &mut err), 0, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

/// Each line as one entry per display column; `\0` follows a wide character.
pub fn grid(plain: &str) -> Vec<Vec<char>> {
    plain
        .lines()
        .map(|line| {
            let mut out = Vec::new();
            for c in line.chars() {
                match char_width(c) {
                    0 => {}
                    1 => out.push(c),
                    _ => out.extend([c, '\0']),
                }
            }
            out
        })
        .collect()
}

pub fn at(grid: &[Vec<char>], x: usize, y: usize) -> char {
    grid.get(y).and_then(|r| r.get(x)).copied().unwrap_or(' ')
}

/// The text of the columns `from..to` of a row.
pub fn text(row: &[char], from: usize, to: usize) -> String {
    let to = to.min(row.len());
    row[from.min(to)..to]
        .iter()
        .filter(|&&c| c != '\0')
        .collect()
}

/// `$1,500`, `−2.5k`, `42%`, `1.2e-7`.
pub fn parse_label(label: &str) -> Option<f64> {
    let s: String = label
        .chars()
        .filter(|c| !matches!(c, ',' | '$' | '%'))
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    let (body, exp) = match s.chars().last()? {
        'k' => (&s[..s.len() - 1], "e3"),
        'M' => (&s[..s.len() - 1], "e6"),
        'B' => (&s[..s.len() - 1], "e9"),
        'T' => (&s[..s.len() - 1], "e12"),
        _ => (&s[..], ""),
    };
    format!("{body}{exp}").parse().ok()
}

/// One unit of the last digit a label shows: 0.01M for `4.82M`.
pub fn last_digit(label: &str) -> f64 {
    let body = label.trim_end_matches(['%', 'k', 'M', 'B', 'T']);
    let (mantissa, exponent) = body.split_once('e').unwrap_or((body, "0"));
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    let exponent: i32 = exponent.replace('−', "-").parse().unwrap_or(0);
    let suffix = match label.trim_end_matches('%').chars().last() {
        Some('k') => 3,
        Some('M') => 6,
        Some('B') => 9,
        Some('T') => 12,
        _ => 0,
    };
    10f64.powi(exponent + suffix - decimals as i32)
}

/// A number in a stats line has at most 6 significant digits, or is a whole
/// number, or is one of `exact`: the values of the data and any sums, totals
/// and differences of them, which are given in full.
pub fn check_stats(lines: &[String], exact: &[f64]) {
    assert!(!lines.is_empty());
    for line in lines {
        let numbers = line.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','));
        for number in numbers {
            let number = number.trim_matches(['.', ',']);
            if number.contains('.') {
                let digits: String = number.chars().filter(char::is_ascii_digit).collect();
                let significant = digits.trim_start_matches('0').len();
                let value: f64 = number.replace(',', "").parse().unwrap_or(f64::NAN);
                let given = exact.iter().any(|e| e.abs() == value);
                assert!(significant <= 6 || given, "{number} in {line:?}");
            }
        }
    }
}

/// Eighths of a cell that a left-anchored glyph fills.
fn across(c: char) -> Option<usize> {
    "▏▎▍▌▋▊▉█".chars().position(|g| g == c).map(|i| i + 1)
}

/// Eighths of a cell that a bottom-anchored glyph fills.
fn up(c: char) -> Option<usize> {
    "▁▂▃▄▅▆▇█".chars().position(|g| g == c).map(|i| i + 1)
}

/// A horizontal bar found in one row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// First column and the column after the last.
    pub start: usize,
    pub end: usize,
    pub eighths: usize,
    /// Drawn with half cells, growing left.
    pub leftward: bool,
}

/// The bar that starts at `zero` and grows right.
pub fn rightward(row: &[char], zero: usize) -> Option<Bar> {
    let mut end = zero;
    let mut eighths = 0;
    while let Some(n) = row.get(end).copied().and_then(across) {
        eighths += n;
        end += 1;
        if n < 8 {
            break;
        }
    }
    (end > zero).then_some(Bar {
        start: zero,
        end,
        eighths,
        leftward: false,
    })
}

/// The bar that ends just before `zero` and grows left; `▐` is half a cell.
pub fn leftward(row: &[char], zero: usize) -> Option<Bar> {
    let mut start = zero;
    let mut eighths = 0;
    while start > 0 {
        match row.get(start - 1) {
            Some('█') => eighths += 8,
            Some('▐') => eighths += 4,
            _ => break,
        }
        start -= 1;
        if row[start] == '▐' {
            break;
        }
    }
    (start < zero).then_some(Bar {
        start,
        end: zero,
        eighths,
        leftward: true,
    })
}

/// The height in eighths of the column in `x` whose bottom cell is on row
/// `bottom`: full cells, then the glyph on top of them.
pub fn column_height(grid: &[Vec<char>], x: usize, bottom: usize, rows: usize) -> usize {
    let mut eighths = 0;
    for k in 0..rows {
        let Some(n) = up(at(grid, x, bottom - k)) else {
            break;
        };
        eighths += n;
        if n < 8 {
            break;
        }
    }
    eighths
}

/// No escape bytes, no trailing spaces, no line wider than `width`.
pub fn check_lines(plain: &str, width: usize, context: &str) {
    assert!(!plain.contains('\x1b'), "escape byte\n{context}\n{plain}");
    for line in plain.lines() {
        assert!(
            !line.ends_with(' '),
            "trailing space {line:?}\n{context}\n{plain}"
        );
        let w = trend::width::str_width(line);
        assert!(w <= width, "{w} > {width}: {line:?}\n{context}\n{plain}");
    }
}

/// The lit `(dot column, dot row)` pairs of one braille cell.
pub fn cell_pixels(c: char) -> Vec<(usize, usize)> {
    const DOTS: [(u32, usize, usize); 8] = [
        (0x01, 0, 0),
        (0x02, 0, 1),
        (0x04, 0, 2),
        (0x40, 0, 3),
        (0x08, 1, 0),
        (0x10, 1, 1),
        (0x20, 1, 2),
        (0x80, 1, 3),
    ];
    let code = u32::from(c);
    if !(0x2800..0x2900).contains(&code) {
        return Vec::new();
    }
    DOTS.iter()
        .filter(|d| (code - 0x2800) & d.0 != 0)
        .map(|d| (d.1, d.2))
        .collect()
}
