//! The summary sentence: every wording, then its claims checked on random data.

mod readback;

use readback::Rng;
use trend::summary::*;

fn value(v: f64) -> String {
    format!("{v:?}")
}

fn x(v: f64) -> String {
    format!("@{v}")
}

const FMT: Fmt = Fmt {
    year: false,
    value: &value,
    x: &x,
};

fn points(ys: &[f64]) -> Vec<(f64, f64)> {
    ys.iter().enumerate().map(|(i, &y)| (i as f64, y)).collect()
}

fn one(name: &str, ys: &[f64]) -> String {
    let p = points(ys);
    line(&[SeriesFacts { name, points: &p }], &FMT)
}

fn many(all: &[(&str, &[f64])]) -> String {
    let owned: Vec<_> = all.iter().map(|(n, ys)| (*n, points(ys))).collect();
    let series: Vec<SeriesFacts> = owned
        .iter()
        .map(|(name, p)| SeriesFacts { name, points: p })
        .collect();
    line(&series, &FMT)
}

#[test]
fn line_one_series() {
    for (ys, want) in [
        (&[50.0, 106.0][..], "v rose 112% from 50.0 to 106.0"),
        (&[100.0, 77.0], "v fell 23% from 100.0 to 77.0"),
        (&[100.0, 104.5], "v rose 4.5% from 100.0 to 104.5"),
        (&[10000.0, 10001.0], "v rose less than 0.1% from 10000.0 to 10001.0"),
        (&[100.0, 109.96], "v rose 10% from 100.0 to 109.96"),
        (&[5.0, 71.0], "v rose 14.2× from 5.0 to 71.0"),
        (&[5.0, 0.0], "v fell 100% from 5.0 to 0.0"),
        (&[0.0, 3.0], "v rose from 0.0 to 3.0"),
        (&[-4.0, 3.0], "v rose from −4.0 to 3.0"),
        (&[-4.0, -8.0], "v fell from −4.0 to −8.0"),
        // Went nowhere: low, high, and an end that is neither.
        (&[5.0, 9.0, 5.0], "v ranged from 5.0 to 9.0"),
        (&[5.0, 1.0, 5.0], "v ranged from 1.0 to 5.0"),
        // Went somewhere: a move of half the range or more.
        (&[0.0, 10.0, 5.0], "v rose from 0.0 to 5.0; it peaked at 10.0 at @1"),
        (&[5.0, 5.0, 40.0, 5.0, 6.0], "v rose from 5.0 to 40.0 at @2, then fell to 6.0"),
        (&[5.0, 5.0, 5.0, 9.0, 5.0], "v rose from 5.0 to 9.0 at @3, then fell to 5.0"),
        (
            &[10.0, 40.0, 10.0, 10.0, 10.0, 10.0, 0.0, 12.0, 10.0, 10.0, 10.0, 9.0],
            "v ranged from 0.0 to 40.0, with no clear trend",
        ),
        (&[4.0, 1.0, 9.0, 2.0, 8.0, 3.0, 7.0, 1.5], "v ranged from 1.0 to 9.0, with no clear trend"),
        (&[10.0, 30.0, 9.0, 20.0], "v peaked at 30.0 at @1, with a low of 9.0 at @2"),
        // Both extremes beside the ends: both said.
        (&[10.0, 21.0, 2.0, 20.0], "v rose 100% from 10.0 to 20.0; it peaked at 21.0 at @1, with a low of 2.0 at @2"),
        (&[10.0, 30.0, 0.0, 20.0], "v peaked at 30.0 at @1, with a low of 0.0 at @2"),
        (&[3.0, 3.0, 3.0], "v is flat at 3.0"),
        (&[3.0], "v: one value, 3.0 at @0"),
        (&[], ""),
    ] {
        assert_eq!(one("v", ys), want, "{ys:?}");
    }
    assert_eq!(one("", &[50.0, 106.0]), "rose 112% from 50.0 to 106.0");
    assert_eq!(one("", &[3.0, 3.0]), "flat at 3.0");
    assert_eq!(one("", &[3.0]), "one value, 3.0 at @0");
    assert_eq!(one("", &[2.0, 2.5, 2.0]), "ranged from 2.0 to 2.5");
    assert_eq!(line(&[], &FMT), "");
}

#[test]
fn line_several_series() {
    for (series, want) in [
        (
            &[("a", &[12.0, 10.0][..]), ("b", &[1.0, 15.0])][..],
            "a fell from 12.0 to 10.0 while b rose from 1.0 to 15.0",
        ),
        (&[("a", &[4.0]), ("b", &[4.0])], "a and b both end at 4.0"),
        (&[("a", &[4.0]), ("b", &[0.0])], "a ends 4.0 above b: 4.0 against 0.0"),
        (&[("a", &[-4.0]), ("b", &[-2.0])], "b ends 2.0 above a: −2.0 against −4.0"),
        (
            &[("a", &[30.0]), ("b", &[2.0])],
            "a ends 28.0 above b: 30.0 against 2.0",
        ),
        (
            &[("a", &[2.0]), ("b", &[9.0]), ("c", &[1.0]), ("d", &[9.0])],
            "b ends highest at 9.0, c lowest at 1.0",
        ),
        (
            &[("a", &[2.0]), ("b", &[2.0]), ("c", &[2.0])],
            "all 3 series end at 2.0",
        ),
        (&[("a", &[]), ("b", &[7.0, 8.0])], "b rose 14% from 7.0 to 8.0"),
        // A series that never changes is not ranked against ones that do.
        (&[("a", &[10.0]), ("b", &[1.0, 15.0])], "b rose 15.0× from 1.0 to 15.0"),
        (
            &[("a", &[99.0, 99.0]), ("b", &[1.0, 9.0]), ("c", &[2.0, 3.0])],
            "b ends 6.0 above c: 9.0 against 3.0; b rose most, from 1.0 to 9.0",
        ),
    ] {
        assert_eq!(many(series), want);
    }
}

#[test]
fn split_and_versus() {
    let p = points(&[10.0, 10.0, 15.0, 15.0]);
    let s = SeriesFacts { name: "v", points: &p };
    assert_eq!(
        split(&s, 2.0, "the deploy", &FMT),
        "averaged 10.0 before @2 (the deploy) and 15.0 from then on: 50% higher"
    );
    assert_eq!(split(&s, 0.0, "d", &FMT), "no values before d");
    assert_eq!(split(&s, 9.0, "d", &FMT), "no values after d");
    let p = points(&[20.0, 15.0]);
    let s = SeriesFacts { name: "v", points: &p };
    assert_eq!(
        split(&s, 1.0, "d", &FMT),
        "averaged 20.0 before @1 (d) and 15.0 from then on: 25% lower"
    );
    // Means that differ only in their last binary digit.
    let p = points(&[0.1, 0.2, 0.15]);
    let s = SeriesFacts { name: "v", points: &p };
    assert_eq!(
        split(&s, 2.0, "d", &FMT),
        "averaged 0.15000000000000002 before @2 (d) and 0.15 from then on"
    );
    let p = points(&[-1.0, 3.0]);
    let s = SeriesFacts { name: "v", points: &p };
    assert_eq!(
        split(&s, 1.0, "d", &FMT),
        "averaged −1.0 before @1 (d) and 3.0 from then on: higher"
    );

    let (old, new, big) = (points(&[10.0, 30.0]), points(&[15.0]), points(&[400.0]));
    let old = SeriesFacts { name: "old", points: &old };
    let new = SeriesFacts { name: "new", points: &new };
    let big = SeriesFacts { name: "big", points: &big };
    assert_eq!(
        versus(&new, &old, &FMT),
        "new is 25% lower than old on average: 15.0 against 20.0"
    );
    assert_eq!(
        versus(&old, &new, &FMT),
        "old is 33% higher than new on average: 20.0 against 15.0"
    );
    assert_eq!(versus(&new, &new, &FMT), "new is equal to new on average, 15.0");
    assert_eq!(
        versus(&big, &old, &FMT),
        "big is 20.0× as high as old on average: 400.0 against 20.0"
    );
    let none = SeriesFacts { name: "n", points: &[] };
    assert_eq!(versus(&none, &old, &FMT), "");
    assert_eq!(split(&none, 1.0, "d", &FMT), "");
}

/// A rate that is in percent itself changes in points, not in percent of it.
#[test]
fn percents_change_in_points() {
    let percent = |v: f64| format!("{v}%");
    let fmt = Fmt { value: &percent, x: &x, year: false };
    let of = |name: &str, ys: &[f64], fmt: &Fmt| {
        let p = points(ys);
        line(&[SeriesFacts { name, points: &p }], fmt)
    };
    assert_eq!(of("rate", &[4.34, 6.31], &fmt), "rate rose 1.97 points from 4.34% to 6.31%");
    assert_eq!(of("rate", &[5.0, 4.0], &fmt), "rate fell 1 point from 5% to 4%");
    // By the name alone, between 0 and 100.
    for name in ["cpu_pct", "Disk Percent", "error_rate"] {
        assert_eq!(of(name, &[10.0, 15.0], &FMT), format!("{name} rose 5 points from 10.0 to 15.0"));
    }
    assert_eq!(of("error_rate", &[100.0, 150.0], &FMT), "error_rate rose 50% from 100.0 to 150.0");
    assert_eq!(of("rate", &[10.0, 15.0], &FMT), "rate rose 50% from 10.0 to 15.0");
    let p = points(&[10.0, 10.0, 15.0, 15.0]);
    let s = SeriesFacts { name: "hit_pct", points: &p };
    assert_eq!(
        split(&s, 2.0, "d", &FMT),
        "averaged 10.0 before @2 (d) and 15.0 from then on: 5 points higher"
    );
}

#[test]
fn bar_wordings() {
    let b = |rows: &[(&str, f64)]| bars(rows, &FMT);
    assert_eq!(b(&[]), "");
    assert_eq!(b(&[("a", 2.0)]), "a: 2.0");
    assert_eq!(b(&[("a", 1.0), ("b", 3.0)]), "b is largest at 3.0, 75% of the total");
    assert_eq!(b(&[("a", 0.0), ("b", 3.0)]), "b is largest at 3.0");
    assert_eq!(
        b(&[("a", 3.0), ("b", 3.0), ("c", 4.0), ("d", 4.0)]),
        "c and d tie for largest at 4.0, each 29% of the total"
    );
    assert_eq!(b(&[("a", 2.0), ("b", 2.0)]), "every bar is 2.0");
    assert_eq!(b(&[("a", -2.0), ("b", 5.0)]), "largest b at 5.0, smallest a at -2.0");
}

#[test]
fn histogram_scatter_heat() {
    let h = |v: &[f64]| histogram(v, &FMT);
    assert_eq!(h(&[]), "");
    assert_eq!(h(&[4.0]), "one value, 4.0");
    assert_eq!(h(&[4.0, 1.0, 2.0]), "3 values from 1.0 to 4.0");
    assert_eq!(
        h(&[5.0, 3.0, 1.0, 2.0, 4.0]),
        "at least half of the values lie between 2.0 and 4.0"
    );
    let many: Vec<f64> = (0..1001).map(f64::from).collect();
    assert_eq!(
        h(&many),
        "half of the values lie between 250.0 and 750.0"
    );

    let s = |p: &[(f64, f64)]| scatter("w", "h", p, &FMT);
    assert_eq!(s(&[]), "");
    assert_eq!(s(&[(1.0, 2.0)]), "1 point");
    assert_eq!(s(&[(1.0, 2.0), (2.0, 3.0)]), "2 points");
    assert_eq!(s(&[(1.0, 2.0), (1.0, 3.0), (1.0, 4.0)]), "3 points");
    assert_eq!(s(&[(1.0, 0.1), (2.0, 0.1), (3.0, 0.1)]), "3 points");
    assert_eq!(s(&points(&[1.0, 2.0, 3.0])), "h rises as w rises (r = 1.00)");
    assert_eq!(s(&points(&[3.0, 2.0, 1.0])), "h falls as w rises (r = −1.00)");
    assert_eq!(
        s(&points(&[1.0, 2.0, 2.0, 1.0])),
        "no linear relation between w and h (r = 0.00)"
    );

    let c = |cells: &[(&str, &str, f64)]| heat(cells, &FMT);
    assert_eq!(c(&[]), "");
    assert_eq!(c(&[("m", "9", 1.0)]), "m, 9 is 1.0");
    assert_eq!(c(&[("m", "9", 1.0), ("t", "9", 1.0)]), "every cell is 1.0");
    assert_eq!(
        c(&[("m", "9", 1.0), ("t", "9", 7.0), ("w", "10", -1.0)]),
        "t, 9 is highest at 7.0; w, 10 is lowest at -1.0"
    );
    // A lowest value several cells hold is not placed; zeros are counted.
    assert_eq!(
        c(&[("m", "9", 0.0), ("t", "9", 7.0), ("w", "10", 0.0)]),
        "t, 9 is highest at 7.0; 2 of 3 cells are 0"
    );
    assert_eq!(
        c(&[("m", "9", 2.0), ("t", "9", 7.0), ("w", "10", 2.0)]),
        "t, 9 is highest at 7.0"
    );
}

/// Few distinct values, both signs, zeros, and wide magnitudes.
fn values(rng: &mut Rng, n: usize) -> Vec<f64> {
    let magnitude = 10f64.powi(rng.below(13) as i32 - 4);
    let style = rng.below(4);
    (0..n)
        .map(|_| match style {
            0 => magnitude * rng.below(4) as f64,
            1 => magnitude * (0.01 + rng.unit() * 40.0),
            2 => magnitude * (rng.unit() - 0.5),
            _ => magnitude * (100.0 + rng.unit()),
        })
        .collect()
}

fn number(s: &str) -> f64 {
    s.trim().replace('−', "-").parse().unwrap_or_else(|_| panic!("not a number: {s:?}"))
}

/// A percent or ratio claim against `base` and `other`.
fn check_change(claim: &str, base: f64, other: f64) {
    assert!(base > 0.0 && other >= 0.0, "{claim}: {base} {other}");
    let p = (other - base).abs() / base * 100.0;
    if let Some(times) = claim.strip_suffix('×') {
        assert!(p.round() >= 1000.0, "{claim}: {p}");
        let t = number(&times.replace(',', ""));
        assert!((t - other / base).abs() <= 0.05 + other / base * 1e-9, "{claim}");
    } else if claim == "less than 0.1%" {
        assert!(p < 0.05 + 1e-9 && other != base, "{claim}: {p}");
    } else {
        let text = claim.strip_suffix('%').expect(claim);
        let slack = if text.contains('.') { 0.05 } else { 0.5 };
        assert!((number(text) - p).abs() <= slack + p * 1e-9, "{claim}: {p}");
        assert_eq!(text.contains('.'), number(text) < 10.0, "{claim}");
    }
}

/// The sentence without " (down from X)", once X is found to be the value
/// before the low.
fn without_value_before(ys: &[f64], text: String) -> String {
    let Some((head, tail)) = text.split_once(" (down from ") else {
        return text;
    };
    let (before, tail) = tail.split_once(')').expect(&text);
    let low = (0..ys.len()).min_by(|&a, &b| ys[a].total_cmp(&ys[b])).unwrap();
    assert_eq!(number(before), ys[low - 1], "{text}");
    format!("{head}{tail}")
}

#[test]
fn line_claims_hold() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let n = rng.between(2, 12);
        let ys = values(&mut rng, n);
        let text = without_value_before(&ys, one("v", &ys));
        let (first, last) = (ys[0], ys[n - 1]);
        let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let rest = text.strip_prefix("v ").expect(&text);
        if let Some(v) = rest.strip_prefix("is flat at ") {
            assert!(min == max && number(v) == first, "{text}");
            continue;
        }
        assert!(min < max, "{text}");
        assert!(!text.contains("began"), "{text}");
        if rest.contains(", then ") || rest.starts_with("ranged from ") || rest.starts_with("at ") {
            check_range(&ys, &text, rest);
            continue;
        }
        let went = (last - first).abs() >= (max - min) * 0.5;
        let moved = rest.starts_with("rose ") || rest.starts_with("fell ");
        assert_eq!(moved, went, "{text}");
        if went {
            check_move(&ys, &text, rest);
        } else {
            check_range(&ys, &text, rest);
        }
    }
}

fn check_move(ys: &[f64], text: &str, rest: &str) {
    let (first, last) = (ys[0], ys[ys.len() - 1]);
    let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (head, extreme) = match rest.split_once("; ") {
        Some((h, e)) => (h, Some(e)),
        None => (rest, None),
    };
    let (verb, rest) = head.split_once(' ').unwrap();
    assert_eq!(verb, if last > first { "rose" } else { "fell" }, "{text}");
    assert!(first != last);
    let (how, rest) = rest.split_once("from ").unwrap();
    let (a, b) = rest.split_once(" to ").unwrap();
    assert_eq!((number(a), number(b)), (first, last), "{text}");
    if how.is_empty() {
        assert!(!(first > 0.0 && last >= 0.0), "{text}");
    } else {
        check_change(how.trim(), first, last);
    }
    // Each extreme that lies beyond both ends, the high first.
    let want = match (max > first && max > last, min < first && min < last) {
        (true, true) => format!("it peaked at {}, with a low of {}", end(ys, max), end(ys, min)),
        (true, false) => format!("it peaked at {}", end(ys, max)),
        (false, true) => format!("its low was {}", end(ys, min)),
        (false, false) => String::new(),
    };
    let got = extreme.map(|e| e.replace('−', "-"));
    assert_eq!(got, (!want.is_empty()).then_some(want), "{text}");
}

fn held(ys: &[f64], v: f64) -> usize {
    ys.iter().filter(|&&y| y == v).count()
}

/// A highest or lowest value with its place: the first, where several hold it.
fn end(ys: &[f64], v: f64) -> String {
    let at = ys.iter().position(|&y| y == v).unwrap();
    match held(ys, v) {
        1 => format!("{v:?} at @{at}"),
        k => format!("{v:?} ({k} times), first at @{at}"),
    }
}

/// Where it went nowhere: the whole range with its places, and the end.
fn check_range(ys: &[f64], text: &str, rest: &str) {
    let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let at = |v: f64| ys.iter().position(|&y| y == v).unwrap();
    // "from ... to" only where that is the order they came in.
    let tied = held(ys, min) > 1 || held(ys, max) > 1;
    let want = if at(min) <= at(max) && !tied {
        format!("ranged from {min:?} at @{} to {max:?} at @{}", at(min), at(max))
    } else {
        format!("peaked at {}, with a low of {}", end(ys, max), end(ys, min))
    };
    let rest = rest.replace('−', "-");
    // The bare range, where a time of either end would say nothing.
    if let Some(range) = rest.strip_prefix("ranged from ").filter(|r| !r.contains('@')) {
        let (low, high) = range.trim_end_matches(", with no clear trend").split_once(" to ").unwrap();
        assert_eq!((number(low), number(high)), (min, max), "{text}");
        return;
    }
    if let Some((often, other)) = rest.strip_prefix("is ").and_then(|r| r.strip_suffix(" in the rest")).and_then(|r| r.split_once(" values and ")) {
        let (v, count) = often.split_once(" in ").unwrap();
        assert_eq!(count, format!("{} of {}", held(ys, number(v)), ys.len()), "{text}");
        assert!(ys.iter().all(|&y| y == number(v) || y == number(other)), "{text}");
        return;
    }
    // Out to one far value and back.
    if let Some((there, back)) = rest.split_once(", then ") {
        let (ends, x) = there.split_once(" at @").unwrap();
        let (a, b) = ends.split_once("from ").unwrap().1.split_once(" to ").unwrap();
        let turn = ys[x.parse::<usize>().unwrap()];
        assert_eq!((number(a), number(b)), (ys[0], turn), "{text}");
        assert_eq!(number(back.split_once(" to ").unwrap().1), ys[ys.len() - 1], "{text}");
        assert!(turn == if there.starts_with("rose") { max } else { min }, "{text}");
        return;
    }
    assert_eq!(rest, want, "{text}");
}

/// What should follow `; peak `: the highest value of the series compared, at
/// its earliest, unless its series' end is said and is that value.
fn peak_of(all: &[Vec<f64>], kept: &[usize]) -> Option<String> {
    let mut points: Vec<(f64, usize, usize)> = kept
        .iter()
        .flat_map(|&i| all[i].iter().enumerate().map(move |(at, &y)| (y, at, i)))
        .collect();
    points.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (y, at, i) = points[0];
    let end = |i: usize| all[i][all[i].len() - 1];
    let top = kept.iter().map(|&i| end(i)).fold(f64::NEG_INFINITY, f64::max);
    let bottom = kept.iter().map(|&i| end(i)).fold(f64::INFINITY, f64::min);
    let highest = *kept.iter().find(|&&i| end(i) == top).unwrap();
    let lowest = *kept.iter().find(|&&i| end(i) == bottom).unwrap();
    let told = kept.len() == 2 || top == bottom || i == highest || i == lowest;
    let repeats = told && end(i) == y;
    let level = points[points.len() - 1].0 == y;
    let held = points.iter().filter(|p| p.0 == y).count();
    let said = || match held {
        1 => format!("{y:?} (s{i}) at @{at}"),
        k => format!("{y:?} ({k} times) (s{i})"),
    };
    (!repeats && !level).then(said)
}

#[test]
fn the_peak_of_several_series_is_named_with_when() {
    let text = many(&[("a", &[1.0, 50.0, 3.0]), ("b", &[2.0, 4.0, 6.0])]);
    assert_eq!(
        text,
        "b ends 3.0 above a: 6.0 against 3.0; b rose most, from 2.0 to 6.0; peak 50.0 (a) at @1"
    );
    // Where the highest series ends: already said.
    let text = many(&[("a", &[1.0, 2.0]), ("b", &[2.0, 9.0]), ("c", &[3.0, 4.0])]);
    assert_eq!(text, "all 3 rose, b most, from 2.0 to 9.0");
    // The same series reached it before.
    let text = many(&[("a", &[9.0, 2.0, 9.0]), ("b", &[1.0, 2.0, 3.0])]);
    // `a` ends where it began, so `b`, which moved by 2, moved most.
    assert_eq!(text, "a ends 6.0 above b: 9.0 against 3.0; b rose most, from 1.0 to 3.0");
    // Not twice the next largest: nothing moved most.
    let text = many(&[("a", &[1.0, 4.0]), ("b", &[9.0, 7.0])]);
    assert_eq!(text, "a rose from 1.0 to 4.0 while b fell from 9.0 to 7.0");
    // A series whose end is not said keeps its peak.
    let text = many(&[("a", &[1.0, 9.0]), ("b", &[20.0, 5.0]), ("c", &[1.0, 2.0])]);
    assert_eq!(text, "a ends highest at 9.0, c lowest at 2.0; peak 20.0 (b) at @0");
    // The series that fell most comes before the peak of another.
    let text = many(&[("a", &[8.0, 8.5, 9.0]), ("b", &[20.0, 10.0, 5.0]), ("c", &[40.0, 1.0, 2.0])]);
    assert_eq!(
        text,
        "a ends highest at 9.0, c lowest at 2.0; c fell most, from 40.0 to 2.0; peak 40.0 (c) at @0"
    );
    // The mover's last point is the peak: the clause says it.
    let text = many(&[("a", &[1.0, 90.0]), ("b", &[3.0, 4.0])]);
    assert_eq!(text, "a rose from 1.0 to 90.0, b from 3.0 to 4.0");
}

#[test]
fn only_a_series_that_went_somewhere_rose_most() {
    // `a` moved 30, ten times as far as `b`, but that is less than half of its
    // range of 90: noise and a spike. The peak is what is left to say.
    let text = many(&[("a", &[50.0, 100.0, 10.0, 80.0]), ("b", &[1.0, 2.0, 3.0, 4.0])]);
    assert_eq!(text, "a ends 76.0 above b: 80.0 against 4.0; peak 100.0 (a) at @1");
    // Exactly half of the range is enough.
    let text = many(&[("a", &[40.0, 100.0, 10.0, 85.0]), ("b", &[2.0, 4.0])]);
    assert_eq!(text, "a rose from 40.0 to 85.0, b from 2.0 to 4.0");
    // But not where `b` grew by more: 4 times against 85 / 40.
    let text = many(&[("a", &[40.0, 100.0, 10.0, 85.0]), ("b", &[1.0, 4.0])]);
    assert_eq!(text, "a rose from 40.0 to 85.0, b from 1.0 to 4.0");
}

#[test]
fn a_larger_factor_keeps_the_largest_amount_from_being_most() {
    // `a` rose 300, `b` only 30, but fourfold against 1.3.
    let text = many(&[("a", &[1000.0, 1300.0]), ("b", &[10.0, 40.0]), ("c", &[100.0, 110.0])]);
    assert!(!text.contains(" most"), "{text}");
    // A fall by a larger factor counts as far.
    let text = many(&[("a", &[1000.0, 1300.0]), ("b", &[40.0, 10.0]), ("c", &[100.0, 110.0])]);
    assert!(!text.contains(" most"), "{text}");
    // Thirteenfold is the most both ways.
    let text = many(&[("a", &[100.0, 1300.0]), ("b", &[10.0, 40.0]), ("c", &[100.0, 110.0])]);
    assert_eq!(text, "all 3 rose, a most, from 100.0 to 1300.0");
}

/// `sN peaked at V at @i; no other series went above R`, or the low the same:
/// V is the furthest value of all, R that of the other series.
fn check_event(all: &[Vec<f64>], said: &str) {
    let up = said.contains(" peaked at ");
    let pick = |a: f64, b: f64| if up { a.max(b) } else { a.min(b) };
    let mut parts = said.splitn(2, ", ");
    let head = parts.next().unwrap();
    let went = if up { " peaked at " } else { " dropped to " };
    let (name, rest) = head.split_once(went).expect(said);
    let s: usize = name[1..].parse().expect(said);
    // `V (3 times)`, and no first time, where the series holds it more than once.
    let held = |v: f64| all[s].iter().filter(|&&y| y == v).count();
    let (v, at) = match rest.split_once(" times)") {
        Some((v, _)) => {
            let (v, times) = v.split_once(" (").expect(said);
            assert_eq!(times.parse(), Ok(held(number(v))), "{said}");
            (v, None)
        }
        None => {
            let (v, at) = rest.split_once(" at @").expect(said);
            assert_eq!(held(number(v)), 1, "{said}");
            (v, Some(at))
        }
    };
    let of = |keep: &dyn Fn(usize) -> bool| {
        let values = all.iter().enumerate().filter(|a| keep(a.0)).flat_map(|a| a.1.iter().copied());
        values.reduce(pick).unwrap()
    };
    assert_eq!(number(v), of(&|_| true), "{said}");
    if let Some(at) = at {
        assert_eq!(all[s][at.parse::<usize>().unwrap()], number(v), "{said}");
    }
    let other = parts.next().expect(said);
    assert_eq!(number(other.split("; ").next().unwrap().rsplit(' ').next().unwrap()), of(&|i| i != s), "{said}");
    assert!(all[s].len() >= 4, "{said}");
}

/// Whether `said` tells of the series by where each went, `s0 rose from 1.0 to
/// 3.0, s1 from 2.0 to 9.0` or `all 3 rose, s1 most, from 2.0 to 9.0`: then it
/// is true of all of them.
fn told_by_movement(all: &[Vec<f64>], said: &str) -> bool {
    let ends = |i: usize| (all[i][0], all[i][all[i].len() - 1]);
    let from_to = |part: &str| {
        let (a, b) = part.split_once("from ")?.1.split_once(" to ")?;
        Some((number(a), number(b)))
    };
    let up = said.contains(" rose");
    if said.starts_with("all ") || said.starts_with("both ") {
        if !(up || said.contains(" fell")) {
            return false;
        }
        let moves = (0..all.len()).map(ends).filter(|e| e.0 != e.1);
        assert!(moves.clone().all(|(a, b)| (b > a) == up), "{said}");
        let mut parts = said.splitn(3, ", ");
        if let (Some(most), Some(figures)) = (parts.nth(1), parts.next()) {
            let i: usize = most.strip_prefix('s').and_then(|m| m.strip_suffix(" most")).expect(said).parse().unwrap();
            assert_eq!(from_to(figures), Some(ends(i)), "{said}");
            let far = |(a, b): (f64, f64)| (b - a).abs();
            assert!(moves.clone().all(|e| far(e) <= far(ends(i))), "{said}");
        }
        return true;
    }
    let said = said.replace(" while ", ", ");
    let parts: Vec<&str> = said.split(", ").collect();
    if parts.len() != 2 || !parts.iter().all(|p| p.starts_with('s') && p.contains("from ")) {
        return false;
    }
    let mut rose = up;
    for part in parts {
        let i: usize = part[1..].split(' ').next().unwrap().parse().unwrap();
        rose = if part.contains(" rose ") { true } else if part.contains(" fell ") { false } else { rose };
        assert_eq!(from_to(part), Some(ends(i)), "{said}");
        assert_eq!(ends(i).1 > ends(i).0, rose, "{said}");
    }
    true
}

#[test]
fn comparisons_hold() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let k = rng.between(2, 6);
        let names: Vec<String> = (0..k).map(|i| format!("s{i}")).collect();
        // Half of the sets have lines that stop at different places.
        let together = rng.chance(0.5).then(|| rng.between(1, 6));
        let all: Vec<Vec<f64>> = (0..k)
            .map(|_| {
                let n = together.unwrap_or_else(|| rng.between(1, 6));
                values(&mut rng, n)
            })
            .collect();
        let series: Vec<(&str, &[f64])> = names
            .iter()
            .zip(&all)
            .map(|(n, v)| (n.as_str(), v.as_slice()))
            .collect();
        let full = many(&series);
        let said = full.clone();
        // Lines that stop at different places are not ranked by their ends.
        if full.is_empty() {
            assert!(all.iter().any(|v| v.len() != all[0].len()), "{all:?}");
            continue;
        }
        if let Some(rest) = full.strip_prefix("widest apart at @") {
            let at: usize = rest.split(':').next().unwrap().parse().unwrap();
            // Two lines that vary are told without the flat ones beside them.
            let vary: Vec<&Vec<f64>> = all.iter().filter(|v| v.windows(2).any(|w| w[0] != w[1])).collect();
            let told = if vary.len() == 2 { vary } else { all.iter().collect() };
            let spread = |at: usize| {
                let row: Vec<f64> = told.iter().map(|v| v[at]).collect();
                row.iter().copied().fold(f64::NEG_INFINITY, f64::max) - row.iter().copied().fold(f64::INFINITY, f64::min)
            };
            let last = told[0].len() - 1;
            assert!((0..=last).all(|i| spread(i) <= spread(at)) && spread(last) < spread(at) / 2.0, "{full}: {all:?}");
            continue;
        }
        // One event leads instead of the ranking.
        let alone = full.contains("; it peaked at ") || full.contains(", with a low of ");
        if full.contains(" peaked at ") && !alone || full.contains(" dropped to ") {
            check_event(&all, &full);
            continue;
        }
        if told_by_movement(&all, &full) {
            continue;
        }
        // The series that moved twice as far as any other, told before the peak.
        let flat = |v: &[f64]| v.windows(2).all(|w| w[0] == w[1]);
        let some_vary = all.iter().any(|v| !flat(v));
        let mut moves: Vec<(f64, usize)> = (0..k)
            .filter(|&i| !(some_vary && flat(&all[i])) && all[i].len() > 1)
            .map(|i| ((all[i][all[i].len() - 1] - all[i][0]).abs(), i))
            .collect();
        moves.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        // Only one that itself went somewhere.
        let went = |i: usize| {
            let max = all[i].iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let min = all[i].iter().copied().fold(f64::INFINITY, f64::min);
            (all[i][all[i].len() - 1] - all[i][0]).abs() >= 0.5 * (max - min)
        };
        let mover = (moves.len() > 1 && moves[0].0 > 0.0 && moves[0].0 >= 2.0 * moves[1].0)
            .then(|| moves[0].1)
            .filter(|&i| went(i))
            // Nor where another of those compared changed by a larger factor,
            // which only values above zero have.
            .filter(|&i| {
                let factor = |v: &[f64]| {
                    let (first, last) = (v[0], v[v.len() - 1]);
                    (first > 0.0 && last > 0.0).then(|| (last / first).ln().abs())
                };
                let compared = (0..k).filter(|&j| j != i && !(some_vary && flat(&all[j])));
                factor(&all[i]).is_none_or(|own| {
                    !compared.filter_map(|j| factor(&all[j])).any(|other| other > own)
                })
            });
        let mut full = full;
        if let Some(i) = mover {
            let (first, last) = (all[i][0], all[i][all[i].len() - 1]);
            let verb = if last > first { "rose" } else { "fell" };
            let clause = format!("; s{i} {verb} most, from {first:?} to {last:?}").replace('-', "−");
            full = full.replace(&clause, "");
        }
        assert!(!full.contains(" most, "), "{said}");
        let (text, peak) = match full.split_once("; peak ") {
            Some((text, peak)) => (text.to_string(), Some(peak.to_string())),
            None => (full.clone(), None),
        };
        // A series that never changes is left out when another does.
        let kept: Vec<usize> = (0..k).filter(|&i| !(some_vary && flat(&all[i]))).collect();
        if let [only] = kept[..] {
            assert_eq!(full, many(&series[only..=only]));
            continue;
        }
        if let Some(peak) = peak {
            assert_eq!(Some(peak.replace('−', "-")), peak_of(&all, &kept), "{said}");
        }
        // Among three or more a flat one may be the highest or the lowest.
        let kept: Vec<usize> = if kept.len() > 2 { (0..k).collect() } else { kept };
        assert!(kept.iter().all(|&i| all[i].len() == all[kept[0]].len()), "{said}: {all:?}");
        let k = kept.len();
        let end = |name: &str| *all[number(&name[1..]) as usize].last().unwrap();
        let ends: Vec<f64> = kept.iter().map(|&i| all[i][all[i].len() - 1]).collect();
        let max = ends.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = ends.iter().copied().fold(f64::INFINITY, f64::min);
        if k > 2 {
            if let Some(v) = text.strip_prefix(&format!("all {k} series end at ")) {
                assert!(max == min && number(v) == max, "{text}");
                continue;
            }
            let (high, low) = text.split_once(", ").unwrap_or_else(|| panic!("{text}: {all:?}"));
            let (a, va) = high.split_once(" ends highest at ").unwrap();
            let (b, vb) = low.split_once(" lowest at ").unwrap();
            assert_eq!((number(va), end(a)), (max, max), "{text}");
            assert_eq!((number(vb), end(b)), (min, min), "{text}");
        } else if max == min {
            let both = format!("s{} and s{} both end at {max:?}", kept[0], kept[1]);
            assert_eq!(text, both);
        } else {
            let (head, tail) = text.split_once(": ").unwrap_or_else(|| panic!("{text}"));
            let (a, rest) = head.split_once(" ends ").unwrap();
            let (how, b) = rest.rsplit_once(' ').unwrap();
            let (va, vb) = tail.split_once(" against ").unwrap();
            assert_eq!((number(va), number(vb)), (max, min), "{text}");
            assert_eq!((end(a), end(b)), (max, min), "{text}");
            // The difference, never a ratio.
            let how = number(&how.strip_suffix(" above").expect(&text).replace(',', ""));
            assert!((how - (max - min)).abs() <= (max - min) * 1e-9, "{text}");
        }
    }
}

#[test]
fn mean_claims_hold() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let n = rng.between(2, 40);
        // Small whole numbers: their means are exact to compare.
        let shift = if rng.chance(0.3) { 20.0 } else { 0.0 };
        let ys: Vec<f64> = (0..n).map(|_| rng.below(50) as f64 - shift).collect();
        let at = rng.between(1, n - 1);
        let p = points(&ys);
        let s = SeriesFacts { name: "v", points: &p };
        let text = split(&s, at as f64, "d", &FMT);
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (b, a) = (mean(&ys[..at]), mean(&ys[at..]));
        let rest = text.strip_prefix("averaged ").expect(&text);
        if let Some(v) = rest.strip_suffix(&format!(" both before and after @{at} (d)")) {
            assert_eq!((number(v), number(v)), (b, a), "{text}");
            continue;
        }
        let (vb, rest) = rest.split_once(&format!(" before @{at} (d) and ")).expect(&text);
        assert_eq!(number(vb), b, "{text}");
        if rest == "from then on" {
            assert!(a == b, "{text}");
            continue;
        }
        let (va, how) = rest.split_once(" from then on: ").expect(&text);
        assert_eq!(number(va), a, "{text}");
        if let Some(c) = how.strip_suffix(" as much") {
            check_change(c, b, a);
        } else {
            let (c, word) = how.rsplit_once(' ').unwrap_or(("", how));
            assert_eq!(word, if a > b { "higher" } else { "lower" }, "{text}");
            if c.is_empty() {
                assert!(!(b > 0.0 && a >= 0.0), "{text}");
            } else {
                check_change(c, b, a);
            }
        }
    }
}

#[test]
fn bar_histogram_heat_claims_hold() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let n = rng.between(4, 60);
        let ys = values(&mut rng, n);
        let names: Vec<String> = (0..n).map(|i| format!("r{i}")).collect();
        let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let of = |name: &str| ys[number(&name[1..]) as usize];
        let claim = |part: &str| {
            let (name, v) = part.split_once(" at ").unwrap();
            assert_eq!(of(name), number(v), "{part}");
            number(v)
        };

        let rows: Vec<(&str, f64)> = names.iter().map(String::as_str).zip(ys.clone()).collect();
        let text = bars(&rows, &FMT);
        if let Some(v) = text.strip_prefix("every bar is ") {
            assert!(min == max && number(v) == max, "{text}");
        } else if let Some(rest) = text.strip_prefix("largest ") {
            assert!(min < 0.0, "{text}");
            let (a, b) = rest.split_once(", smallest ").unwrap();
            assert_eq!((claim(a), claim(b)), (max, min), "{text}");
        } else {
            assert!(min >= 0.0, "{text}");
            let (head, rest) = text.split_once(" largest at ").expect(&text);
            let (at, share) = match rest.split_once(", ") {
                Some((at, s)) => (at, Some(s)),
                None => (rest, None),
            };
            assert_eq!(number(at), max, "{text}");
            let tied: Vec<&str> = (0..n).filter(|&i| ys[i] == max).map(|i| names[i].as_str()).collect();
            let who = match tied.len() {
                1 => format!("{} is", tied[0]),
                2 => format!("{} and {} tie for", tied[0], tied[1]),
                3 => format!("{}, {} and {} tie for", tied[0], tied[1], tied[2]),
                k => format!("{k} of {n} tie for"),
            };
            assert_eq!(head, who, "{text}");
            assert_eq!(share.is_some(), min > 0.0, "{text}");
            if let Some(share) = share {
                assert_eq!(share.starts_with("each "), tied.len() > 1, "{text}");
                let share = share.trim_start_matches("each ");
                let share = share.strip_suffix("% of the total").expect(&text);
                let real = max / ys.iter().sum::<f64>() * 100.0;
                assert!((number(share) - real).abs() <= 0.5 + 1e-9, "{text}: {real}");
            }
        }

        let text = histogram(&ys, &FMT);
        let (least, range) = text.split_once("half of the values lie between ").expect(&text);
        assert!(least.is_empty() || least == "at least ", "{text}");
        let (lo, hi) = range.split_once(" and ").unwrap();
        let (lo, hi) = (number(lo), number(hi));
        let inside = ys.iter().filter(|&&v| v >= lo && v <= hi).count();
        assert!(inside * 2 >= n, "{text}");
        assert_eq!(least.is_empty(), inside as f64 <= 0.55 * n as f64, "{text}");

        let cells: Vec<(&str, &str, f64)> = names
            .iter()
            .zip(&ys)
            .map(|(n, &v)| (n.as_str(), "c", v))
            .collect();
        let text = heat(&cells, &FMT);
        if let Some(v) = text.strip_prefix("every cell is ") {
            assert!(min == max && number(v) == max, "{text}");
        } else if text.is_empty() {
            assert!(ys.iter().filter(|&&v| v == max).count() > 2, "{text}");
        } else if let Some((names, v)) = text.split_once(" are highest at ") {
            assert_eq!((number(v), names.split(" and ").count()), (max, 2), "{text}");
            assert_eq!(ys.iter().filter(|&&v| v == max).count(), 2, "{text}");
            assert!(names.replace(", c", "").split(" and ").all(|n| of(n) == max), "{text}");
        } else {
            let text = text.replace(", c", "");
            let (top, rest) = match text.split_once("; ") {
                Some((top, rest)) => (top, Some(rest)),
                None => (text.as_str(), None),
            };
            let cell = |part: &str, word: &str| {
                let (name, v) = part.split_once(word).expect(part);
                assert_eq!(of(name), number(v), "{part}");
                number(v)
            };
            assert_eq!(cell(top, if n == 1 { " is " } else { " is highest at " }), max, "{text}");
            let lowest = ys.iter().filter(|&&v| v == min).count();
            if lowest == 1 {
                assert_eq!(cell(rest.expect(&text), " is lowest at "), min, "{text}");
            } else if min == 0.0 {
                let want = format!("{lowest} of {n} cells are 0");
                assert_eq!(rest, Some(want.as_str()), "{text}");
            } else {
                assert_eq!(rest, None, "{text}");
            }
        }
    }
}

#[test]
fn scatter_claims_hold() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let n = rng.between(3, 50);
        let slope = rng.unit() * 2.0 - 1.0;
        let p: Vec<(f64, f64)> = (0..n)
            .map(|_| {
                let a = rng.unit() * 100.0;
                (a, a * slope + rng.unit() * 40.0)
            })
            .collect();
        let text = scatter("a", "b", &p, &FMT);
        let mean = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).sum::<f64>() / n as f64;
        let (ma, mb) = (mean(|p| p.0), mean(|p| p.1));
        let sum = |f: &dyn Fn(f64, f64) -> f64| p.iter().map(|p| f(p.0 - ma, p.1 - mb)).sum::<f64>();
        let r = sum(&|a, b| a * b) / (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt();
        let (head, shown) = text.split_once(" (r = ").expect(&text);
        let (shown, ends) = shown.split_once(')').expect(&text);
        let shown = number(&shown.replace('−', "-"));
        assert!((shown - r).abs() <= 0.005 + 1e-9, "{text}: {r}");
        let want = if r.abs() < 0.1 {
            "no linear relation between a and b"
        } else if r > 0.0 {
            "b rises as a rises"
        } else {
            "b falls as a rises"
        };
        assert_eq!(head, want, "{text}: {r}");
        check_ends(&p, r, ends);
    }
}

/// The means a scatter's sentence gives, against five bands of x made here.
fn check_ends(p: &[(f64, f64)], r: f64, ends: &str) {
    let lo = p.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let hi = p.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let width = (hi - lo) / 5.0;
    let mut bands = vec![Vec::new(); 5];
    for &(x, y) in p {
        bands[(((x - lo) / width) as usize).min(4)].push(y);
    }
    let full: Vec<usize> = (0..5).filter(|&i| bands[i].len() >= 3).collect();
    if r.abs() < 0.3 || full.len() < 2 {
        assert_eq!(ends, "", "r = {r}");
        return;
    }
    let rest = ends.strip_prefix("; mean ").expect(ends);
    let (low, high) = rest.split_once(", ").expect(ends);
    for (part, i) in [(low, full[0]), (high, full[full.len() - 1])] {
        let mean = bands[i].iter().sum::<f64>() / bands[i].len() as f64;
        let (shown, place) = part.split_once(' ').unwrap();
        assert!(near(number(shown), mean), "{ends}: {mean}");
        let (from, to) = (lo + width * i as f64, lo + width * (i + 1) as f64);
        let outermost = |mut other: std::ops::Range<usize>| other.all(|k| bands[k].is_empty());
        if let Some(edge) = place.strip_prefix("below ") {
            assert!(outermost(0..i) && near(number(edge), to), "{ends}");
        } else if let Some(edge) = place.strip_prefix("above ") {
            assert!(outermost(i + 1..5) && near(number(edge), from), "{ends}");
        } else {
            let (a, b) = place.strip_prefix("from ").unwrap().split_once(" to ").unwrap();
            assert!(near(number(a), from) && near(number(b), to), "{ends}");
        }
    }
}

/// Equal as far as one decimal, or three significant digits, can tell.
fn near(shown: f64, exact: f64) -> bool {
    (shown - exact).abs() <= 0.05 + 1e-9 || (shown - exact).abs() <= exact.abs() * 5e-3
}

#[test]
fn a_scatter_speaks_of_both_ends() {
    let s = |p: &[(f64, f64)]| scatter("w", "h", p, &FMT);
    let at = |xs: &[f64]| -> Vec<(f64, f64)> { xs.iter().map(|&x| (x, 100.0 - x)).collect() };
    // Bands of 20: each end holds three points.
    let p = at(&[0.0, 1.0, 2.0, 50.0, 98.0, 99.0, 100.0]);
    assert_eq!(
        s(&p),
        "h falls as w rises (r = −1.00); mean 99.0 below 20, 1.0 above 80"
    );
    // Two points at the low end are too few: the next band inward speaks.
    let p = at(&[0.0, 1.0, 21.0, 22.0, 23.0, 98.0, 99.0, 100.0]);
    assert_eq!(
        s(&p),
        "h falls as w rises (r = −1.00); mean 78.0 from 20 to 40, 1.0 above 80"
    );
    // One band with enough points.
    let p = at(&[0.0, 1.0, 2.0, 100.0]);
    assert_eq!(s(&p), "h falls as w rises (r = −1.00)");
    // Too weak a relation.
    let weak: Vec<(f64, f64)> = (0..40)
        .map(|i| (f64::from(i), f64::from((i * 7) % 11) + f64::from(i) * 0.05))
        .collect();
    let text = s(&weak);
    assert!(text.ends_with("(r = 0.23)") && !text.contains("mean"), "{text}");
}

#[test]
fn series_in_different_units_are_not_compared() {
    let said = |names: &[&str]| {
        let data: Vec<Vec<(f64, f64)>> = (0..names.len())
            .map(|i| vec![(0.0, 1.0), (1.0, 10.0 * (i + 1) as f64)])
            .collect();
        let series: Vec<SeriesFacts> = names
            .iter()
            .zip(&data)
            .map(|(&name, points)| SeriesFacts { name, points })
            .collect();
        line(&series, &FMT)
    };
    assert_eq!(said(&["temp_c", "power_w"]), "temp_c rose from 1.0 to 10.0, power_w from 1.0 to 20.0");
    assert_eq!(said(&["temp (C)", "power (W)"]), "temp (C) rose from 1.0 to 10.0, power (W) from 1.0 to 20.0");
    assert_eq!(
        said(&["temp_c", "power_w", "fan_rpm"]),
        ""
    );
    assert_eq!(
        said(&["a_c", "b_w", "c_c", "d_c", "e_c"]),
        ""
    );
    // One unit, or none known: compared as before.
    for names in [["p50_ms", "p95_ms"], ["revenue", "cost"], ["a", "b"]] {
        let text = said(&names);
        assert_eq!(text, format!("{} rose from 1.0 to 10.0, {} from 1.0 to 20.0", names[0], names[1]));
    }
}
