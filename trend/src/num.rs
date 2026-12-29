//! Number parsing and number formatting.

/// A currency or percent symbol carried by the cells of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Prefix(char),
    Percent,
}

impl Unit {
    pub fn symbol(self) -> String {
        match self {
            Unit::Prefix(c) => c.to_string(),
            Unit::Percent => "%".to_string(),
        }
    }

    /// The unit a `--unit` value stands for, when it is one we can attach to
    /// a number. Other words only appear in the subtitle.
    pub fn from_symbol(s: &str) -> Option<Unit> {
        match s {
            "$" => Some(Unit::Prefix('$')),
            "€" => Some(Unit::Prefix('€')),
            "£" => Some(Unit::Prefix('£')),
            "¥" => Some(Unit::Prefix('¥')),
            "%" => Some(Unit::Percent),
            _ => None,
        }
    }

    pub fn apply(self, number: &str) -> String {
        match self {
            Unit::Percent => format!("{number}%"),
            Unit::Prefix(c) => match number.strip_prefix('-') {
                Some(rest) => format!("-{c}{rest}"),
                None => format!("{c}{number}"),
            },
        }
    }
}

/// Parse `1234`, `-1.5`, `+2`, `1e-3`, `1_000`, `1,234,567.8`, `$3`, `42%`.
pub fn parse_number(s: &str) -> Option<(f64, Option<Unit>)> {
    if let Some(v) = bare_number(s.as_bytes()) {
        return Some((v, None));
    }
    let mut s = s.trim_matches(|c: char| c.is_ascii_whitespace());
    let mut neg = false;
    if let Some(inner) = s.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        neg = true;
        s = inner.trim_matches(|c: char| c.is_ascii_whitespace());
    }
    let mut unit = None;
    if let Some(rest) = s.strip_suffix('%') {
        s = rest.trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '\u{00a0}' || c == '\u{202f}');
        unit = Some(Unit::Percent);
    }
    let mut negative = false;
    let mut signed = false;
    let mut take_sign = |s: &mut &str| {
        if signed {
            return;
        }
        if let Some(rest) = s.strip_prefix('-').or_else(|| s.strip_prefix('−')) {
            negative = true;
            signed = true;
            *s = rest;
        } else if let Some(rest) = s.strip_prefix('+') {
            signed = true;
            *s = rest;
        }
    };
    take_sign(&mut s);
    if let Some(c) = s.chars().next() {
        if matches!(c, '$' | '€' | '£' | '¥') {
            if unit.is_some() {
                return None;
            }
            unit = Some(Unit::Prefix(c));
            s = s[c.len_utf8()..]
                .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '\u{00a0}' || c == '\u{202f}');
            take_sign(&mut s);
        }
    }
    if unit.is_none() {
        let mut cand = s;
        let mut found = false;
        loop {
            match cand.chars().last() {
                Some(c) if matches!(c, '$' | '€' | '£' | '¥') => {
                    unit = Some(Unit::Prefix(c));
                    cand = &cand[..cand.len() - c.len_utf8()];
                    found = true;
                    break;
                }
                Some(c) if c.is_ascii_whitespace() || c == '\u{00a0}' || c == '\u{202f}' => {
                    cand = &cand[..cand.len() - c.len_utf8()];
                }
                _ => break,
            }
        }
        if found {
            s = cand.trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '\u{00a0}' || c == '\u{202f}');
        }
    }
    if neg && signed {
        return None;
    }
    let plain = strip_separators(s)?;
    let v: f64 = plain.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    Some((if neg != negative { -v } else { v }, unit))
}

/// The value of digits with at most a minus before them and one point among
/// them, as most cells of a file are. `None` for anything else, which
/// [`parse_number`] reads with care. Up to 15 digits and a power of ten up to
/// 10^22 are exact, so that their quotient is the nearest value, as `parse`
/// gives it.
fn bare_number(s: &[u8]) -> Option<f64> {
    let (minus, body) = match s {
        [b'-', rest @ ..] => (true, rest),
        _ => (false, s),
    };
    if body.is_empty() || body.len() > 16 {
        return None;
    }
    let (mut whole, mut digits, mut point) = (0u64, 0, None);
    for &b in body {
        match b {
            b'0'..=b'9' => {
                whole = whole * 10 + u64::from(b - b'0');
                digits += 1;
            }
            b'.' if point.is_none() => point = Some(digits),
            _ => return None,
        }
    }
    if digits == 0 || digits > 15 {
        return None;
    }
    let places = point.map_or(0, |at| digits - at);
    let v = whole as f64 / 10f64.powi(places);
    Some(if minus { -v } else { v })
}

/// Validate an unsigned decimal literal and remove `_` and thousands commas.
fn strip_separators(s: &str) -> Option<std::borrow::Cow<'_, str>> {
    let (mantissa, exponent) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let (int, frac) = match mantissa.find('.') {
        Some(i) => (&mantissa[..i], Some(&mantissa[i + 1..])),
        None => (mantissa, None),
    };
    if int.is_empty() && frac.is_none_or(str::is_empty) {
        return None;
    }
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let has_sep = s.bytes().any(|b| b == b',' || b == b'_' || b >= 0x80);
    if !has_sep {
        if !int.is_empty() && !digits(int) {
            return None;
        }
        if let Some(f) = frac {
            if !f.is_empty() && !digits(f) {
                return None;
            }
        }
        if let Some(e) = exponent {
            let body = e.strip_prefix(['+', '-']).unwrap_or(e);
            if !digits(body) {
                return None;
            }
        }
        return Some(std::borrow::Cow::Borrowed(s));
    }
    let mut out = String::with_capacity(s.len());
    if int.contains([',', '\u{00a0}', '\u{202f}']) {
        let seps: Vec<char> = int.chars().filter(|c| ",\u{00a0}\u{202f}".contains(*c)).collect();
        if !seps.windows(2).all(|w| w[0] == w[1]) {
            return None;
        }
        for (i, group) in int.split([',', '\u{00a0}', '\u{202f}']).enumerate() {
            let ok = if i == 0 {
                (1..=3).contains(&group.len()) && digits(group)
            } else {
                group.len() == 3 && digits(group)
            };
            if !ok {
                return None;
            }
            out.push_str(group);
        }
    } else if !int.is_empty() {
        if !int.split('_').all(digits) {
            return None;
        }
        out.extend(int.chars().filter(|&c| c != '_'));
    }
    if let Some(f) = frac {
        if !f.is_empty() && !f.split('_').all(digits) {
            return None;
        }
        out.push('.');
        out.extend(f.chars().filter(|&c| c != '_'));
    }
    if let Some(e) = exponent {
        let body = e.strip_prefix(['+', '-']).unwrap_or(e);
        if !digits(body) {
            return None;
        }
        out.push('e');
        out.push_str(e);
    }
    Some(std::borrow::Cow::Owned(out))
}

/// Put a comma between each group of three digits in the integer part.
pub fn group_thousands(s: &str) -> String {
    let (sign, body) = match s.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", s),
    };
    let (int, frac) = match body.find('.') {
        Some(i) => body.split_at(i),
        None => (body, ""),
    };
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out.push_str(frac);
    out
}

fn trim_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

const SUFFIXES: [&str; 5] = ["", "k", "M", "B", "T"];

/// A data value for a label: 3 to 4 significant digits below a thousand, whole
/// below a million, 4 significant digits with a suffix from there.
pub fn format_value(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".to_string();
    }
    let a = v.abs();
    if !(1e-4..1e15).contains(&a) {
        return format_sci(v, 2);
    }
    let exp = a.log10().floor() as i32;
    if a < 1000.0 {
        let sig = if exp >= 1 { 4 } else { 3 };
        let decimals = (sig - 1 - exp).max(0) as usize;
        let s = fixed(v, decimals);
        return group_thousands(trim_zeros(&s));
    }
    // Below a million every whole digit is written: a label that says 21,310
    // for 21,309 is a wrong number. From a million on, 4 significant digits.
    let scale = 10f64.powi(exp - 3);
    let rounded = if a < 1_000_000.0 {
        v.round()
    } else {
        (v / scale).round() * scale
    };
    let r = rounded.abs();
    if r < 1e6 {
        return group_thousands(&format!("{rounded:.0}"));
    }
    let j = (((r.log10().floor() as i32) / 3) as usize).min(4);
    let in_unit = rounded / 10f64.powi(3 * j as i32);
    let digits = in_unit.abs().log10().floor() as i32;
    let decimals = (3 - digits).max(0) as usize;
    let s = format!("{in_unit:.decimals$}");
    format!("{}{}", group_thousands(trim_zeros(&s)), SUFFIXES[j])
}

/// `v` with this many decimals, a half always rounded away from zero: a label
/// and a sentence then say the same number.
pub fn fixed(v: f64, decimals: usize) -> String {
    format!("{:.decimals$}", v * (1.0 + 1e-13))
}

/// A number in a sentence or a column: whole ones in full, others with the
/// digits [`format_value`] gives.
pub fn short(v: f64) -> String {
    match v.fract() == 0.0 || v.abs() >= 1e6 {
        true => full_grouped(v.round()),
        false => format_value(v),
    }
}

/// `v` without the dust of binary sums: 10 significant digits, and never fewer
/// than the digits of its integer part, up to the 15 an `f64` holds.
pub fn tidy(v: f64) -> f64 {
    significant(v, 10)
}

/// A mean, a percent, a share or anything else divided or estimated: 6
/// significant digits, and never fewer than the digits of its integer part.
pub fn derived(v: f64) -> f64 {
    significant(v, 6)
}

fn significant(v: f64, least: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let digits = (v.abs().log10().floor() as i32 + 1).clamp(least, 15) as usize;
    format!("{v:.*e}", digits - 1).parse().unwrap_or(v)
}

/// A value in full, as `--stats` quotes one taken from the data: the shortest
/// text that reads back as the same number. Only the very large and the very
/// small take an exponent.
pub fn full(v: f64) -> String {
    // Never "-0".
    let v = v + 0.0;
    if v != 0.0 && !(1e-9..1e21).contains(&v.abs()) {
        format!("{v:e}")
    } else {
        v.to_string()
    }
}

/// [`full`], with commas between the thousands.
pub fn full_grouped(v: f64) -> String {
    let text = full(v);
    if text.contains('e') {
        text
    } else {
        group_thousands(&text)
    }
}

fn format_sci(v: f64, max_decimals: usize) -> String {
    let s = format!("{v:.max_decimals$e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    format!("{}e{e}", trim_zeros(m))
}

/// Exact decimal text of `units * 10^exp`.
fn decimal_text(units: i64, exp: i32, decimals: usize) -> String {
    let negative = units < 0;
    let mut digits = units.unsigned_abs().to_string();
    let mut frac = String::new();
    if exp >= 0 {
        if units != 0 {
            digits.extend(std::iter::repeat_n('0', exp as usize));
        }
    } else {
        let places = (-exp) as usize;
        if digits.len() <= places {
            digits = "0".repeat(places - digits.len() + 1) + &digits;
        }
        frac = digits.split_off(digits.len() - places);
    }
    frac.truncate(decimals);
    while frac.len() < decimals {
        frac.push('0');
    }
    let mut s = String::new();
    if negative {
        s.push('-');
    }
    s.push_str(&digits);
    if decimals > 0 {
        s.push('.');
        s.push_str(&frac);
    }
    s
}

/// Mantissa labels and their shared power of ten, for ticks too small or too
/// large to write plainly (largest below 1e-3, or 1e15 and up).
pub fn shared_power(units: &[i64], exp: i32) -> Option<(Vec<String>, i32)> {
    let max_units = units.iter().map(|u| u.unsigned_abs()).max()?;
    if max_units == 0 {
        return None;
    }
    let power = max_units.to_string().len() as i32 - 1 + exp;
    if (-3..15).contains(&power) {
        return None;
    }
    let shifted = exp - power;
    let decimals = (-shifted - common_zeros(units)).max(0) as usize;
    let labels = units
        .iter()
        .map(|&u| {
            if u == 0 {
                "0".to_string()
            } else {
                decimal_text(u, shifted, decimals)
            }
        })
        .collect();
    Some((labels, power))
}

/// `×10⁻⁹`
pub fn power_text(power: i32) -> String {
    let digits: String = power
        .to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            d => ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹']
                [d.to_digit(10).unwrap_or(0) as usize],
        })
        .collect();
    format!("×10{digits}")
}

/// Trailing zeros that every non-zero value has.
fn common_zeros(units: &[i64]) -> i32 {
    units
        .iter()
        .filter(|&&u| u != 0)
        .map(|&u| {
            let mut u = u.unsigned_abs();
            let mut z = 0;
            while u % 10 == 0 {
                u /= 10;
                z += 1;
            }
            z
        })
        .min()
        .unwrap_or(0)
}

/// Labels for the ticks `units[i] * 10^exp`, spaced `step_units * 10^exp`
/// apart. All share one precision and each is exact.
pub fn format_ticks(units: &[i64], step_units: i64, exp: i32) -> Vec<String> {
    let max_units = units.iter().map(|u| u.unsigned_abs()).max().unwrap_or(0);
    let common_zeros = common_zeros(units);
    let pow = 10f64.powi(exp);
    let step = step_units as f64 * pow;
    let max = max_units as f64 * pow;
    let max_digits = max_units.max(1).to_string().len() as i32;
    units
        .iter()
        .map(|&u| {
            if u == 0 {
                return "0".to_string();
            }
            if (max < 1e-3 * (1.0 - 1e-9) && step < 1e-4 * (1.0 - 1e-9)) || max >= 1e15 {
                let decimals = (max_digits - 1 - common_zeros).max(0) as usize;
                let text = format!("{}e{exp}", u);
                let v: f64 = text.parse().unwrap_or(0.0);
                let s = format!("{v:.decimals$e}");
                return s;
            }
            if step >= 1000.0 * (1.0 - 1e-9) {
                let magnitude = max.log10().floor() as i32;
                let j = ((magnitude / 3).max(0) as usize).min(4);
                let shifted = exp - 3 * j as i32;
                let decimals = (-shifted - common_zeros).max(0) as usize;
                let s = group_thousands(&decimal_text(u, shifted, decimals));
                return format!("{s}{}", SUFFIXES[j]);
            }
            let decimals = (-exp - common_zeros).max(0) as usize;
            group_thousands(&decimal_text(u, exp, decimals))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Option<f64> {
        parse_number(s).map(|p| p.0)
    }

    #[test]
    fn parses() {
        assert_eq!(n("1234"), Some(1234.0));
        assert_eq!(n("-1.5"), Some(-1.5));
        assert_eq!(n("+2"), Some(2.0));
        assert_eq!(n("1e-3"), Some(0.001));
        assert_eq!(n("1_000"), Some(1000.0));
        assert_eq!(n("1,234,567.8"), Some(1234567.8));
        assert_eq!(n(".5"), Some(0.5));
        assert_eq!(
            parse_number("$1,200"),
            Some((1200.0, Some(Unit::Prefix('$'))))
        );
        assert_eq!(
            parse_number("-$3.5"),
            Some((-3.5, Some(Unit::Prefix('$'))))
        );
        assert_eq!(parse_number("€-3"), Some((-3.0, Some(Unit::Prefix('€')))));
        assert_eq!(parse_number("42%"), Some((42.0, Some(Unit::Percent))));
    }

    #[test]
    fn rejects() {
        for s in [
            "", "-", "abc", "1,23", "12,34.5", "1,2345", "1__0", "_1", "1_", "inf", "nan", "1e999",
            "1.2.3", "$5%", "--1", "0x10", "1e", ".",
        ] {
            assert_eq!(n(s), None, "{s:?}");
        }
    }

    /// The short way for bare digits gives the bits the long way gives.
    #[test]
    fn bare_digits_are_read_exactly() {
        let mut seed = 11u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 20) % n
        };
        for _ in 0..200_000 {
            let len = 1 + next(17) as usize;
            let mut text: String = (0..len).map(|_| char::from(b'0' + next(10) as u8)).collect();
            if next(3) > 0 {
                text.insert(next(len as u64 + 1) as usize, '.');
            }
            if next(4) == 0 {
                text.insert(0, '-');
            }
            let want: f64 = text.parse().unwrap();
            let (got, unit) = parse_number(&text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((got.to_bits(), unit), (want.to_bits(), None), "{text}");
        }
        assert_eq!(parse_number("-0").unwrap().0.to_bits(), (-0.0f64).to_bits());
        for s in [".", "-.", "-", "", "1..2", "1.2.3", "--1"] {
            assert!(bare_number(s.as_bytes()).is_none(), "{s}");
        }
    }

    #[test]
    fn values() {
        assert_eq!(format_value(95.0), "95");
        assert_eq!(format_value(139.07), "139.1");
        assert_eq!(format_value(3.19), "3.19");
        assert_eq!(format_value(0.042), "0.042");
        assert_eq!(format_value(1234.6), "1,235");
        assert_eq!(format_value(12_500_000.0), "12.5M");
        assert_eq!(format_value(999_999.0), "999,999");
        assert_eq!(format_value(21_309.0), "21,309");
        assert_eq!(format_value(999_999.6), "1M");
        assert_eq!(format_value(-2.5e9), "-2.5B");
        assert_eq!(format_value(1.2e-7), "1.2e-7");
        assert_eq!(format_value(3e15), "3e15");
        assert_eq!(format_value(0.0), "0");
    }

    #[test]
    fn ticks() {
        assert_eq!(format_ticks(&[0, 2, 4], 2, 3), ["0", "2k", "4k"]);
        assert_eq!(format_ticks(&[25, 50, 75], 25, 2), ["2.5k", "5.0k", "7.5k"]);
        assert_eq!(format_ticks(&[10, 15], 5, 5), ["1.0M", "1.5M"]);
        assert_eq!(format_ticks(&[75, 100], 25, 0), ["75", "100"]);
        assert_eq!(format_ticks(&[-25, 0, 25], 25, -2), ["-0.25", "0", "0.25"]);
        assert_eq!(format_ticks(&[1000, 1500], 500, 0), ["1,000", "1,500"]);
        assert_eq!(format_ticks(&[1, 2], 1, -7), ["1e-7", "2e-7"]);
    }

    #[test]
    fn powers() {
        let (labels, p) = shared_power(&[350, 325, 300, 0], -11).unwrap();
        assert_eq!((labels, p), (vec!["3.50".into(), "3.25".into(), "3.00".into(), "0".into()], -9));
        assert_eq!(power_text(-9), "×10⁻⁹");
        assert_eq!(power_text(15), "×10¹⁵");
        let (labels, p) = shared_power(&[2, -4], 15).unwrap();
        assert_eq!((labels, p), (vec!["2".into(), "-4".into()], 15));
        assert!(shared_power(&[1, 2], -3).is_none());
        assert!(shared_power(&[1, 2], 14).is_none());
        assert!(shared_power(&[0], -20).is_none());
    }

    #[test]
    fn units() {
        assert_eq!(Unit::Prefix('$').apply("-3"), "-$3");
        assert_eq!(Unit::Percent.apply("42"), "42%");
    }
}
