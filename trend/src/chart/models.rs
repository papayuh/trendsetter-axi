//! Model diagnostics from explicit observation, prediction, and step columns.

use std::collections::{BTreeMap, BTreeSet};

use super::{draw_plot, wrap_notes, y_gutter, Options};
use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::data::{Table, Value};
use crate::error::{Error, Result};
use crate::frame::{Frame, Meta};
use crate::scale::y_linear;
use crate::width::{str_width, truncate};

pub(crate) const KINDS: [&str; 6] = ["roc", "pr", "confusion", "calibration", "residuals", "loss"];
type Point = (f64, f64);

pub(crate) struct Ask {
    pub x: usize,
    pub ys: Vec<usize>,
    pub bins: usize,
    pub positive: Option<String>,
}

fn number(table: &Table, col: usize, row: usize) -> Result<Option<f64>> {
    match table.columns[col].values[row] {
        Value::Null => Ok(None),
        Value::Num(v) if v.is_finite() && v.abs() <= 1e150 => Ok(Some(v)),
        _ => Err(Error::new(format!("'{}' needs finite numbers within 1e150 (row {})", table.columns[col].name, row + 1))),
    }
}

fn scored(table: &Table, ask: &Ask) -> Result<Vec<(f64, bool)>> {
    let mut pairs = Vec::new();
    let label_column = &table.columns[ask.ys[0]];
    let positive = ask.positive.as_deref().unwrap_or("1");
    let mut negative = None;
    for row in 0..table.row_count {
        let (Some(label), Some(score)) = (label_column.label(row), number(table, ask.x, row)?) else { continue };
        if label != positive {
            if ask.positive.is_none() && label != "0" || negative.as_ref().is_some_and(|n| *n != label) {
                return Err(Error::new("binary scores need exactly two label values, 0 and 1 by default")
                    .hint("for other binary labels use --positive VALUE"));
            }
            negative.get_or_insert(label.clone());
        }
        pairs.push((score, label == positive));
    }
    nonempty(pairs)
}

struct Curves {
    roc: Vec<Point>,
    pr: Vec<Point>,
    thresholds: Vec<f64>,
    auc: f64,
    ap: f64,
    positives: usize,
}

fn curves(mut pairs: Vec<(f64, bool)>) -> Result<Curves> {
    let positives = pairs.iter().filter(|p| p.1).count();
    if positives == 0 {
        return Err(Error::new("no positive labels among rows with a score"));
    }
    let negatives = pairs.len() - positives;
    pairs.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let mut roc = vec![(0.0, 0.0)];
    let mut pr = vec![(0.0, 1.0)];
    let mut thresholds = Vec::new();
    let (mut tp, mut fp, mut auc, mut ap) = (0usize, 0usize, 0.0, 0.0);
    for tied in pairs.chunk_by(|a, b| a.0 == b.0) {
        let hit = tied.iter().filter(|p| p.1).count();
        tp += hit;
        fp += tied.len() - hit;
        let recall = tp as f64 / positives as f64;
        let precision = tp as f64 / (tp + fp) as f64;
        let fpr = fp as f64 / negatives.max(1) as f64;
        let (f0, t0) = roc[roc.len() - 1];
        auc += (fpr - f0) * (t0 + recall) / 2.0;
        ap += (recall - pr[pr.len() - 1].0) * precision;
        roc.push((fpr, recall));
        pr.push((recall, precision));
        thresholds.push(tied[0].0);
    }
    Ok(Curves { roc, pr, thresholds, auc, ap, positives })
}

#[derive(Clone, Copy, Default)]
struct Bin { count: usize, positives: usize, score: f64 }

fn calibration(pairs: &[(f64, bool)], n: usize) -> Result<Vec<Bin>> {
    let edges: Vec<_> = (1..n).map(|i| i as f64 * (1.0 / n as f64)).collect();
    let mut bins = vec![Bin::default(); n];
    for &(score, positive) in pairs {
        if !(0.0..=1.0).contains(&score) {
            return Err(Error::new("calibration needs probabilities between 0 and 1"));
        }
        let bin = &mut bins[edges.partition_point(|e| *e < score)];
        bin.count += 1;
        bin.positives += usize::from(positive);
        bin.score += score;
    }
    Ok(bins)
}

fn nonempty<T>(v: Vec<T>) -> Result<Vec<T>> {
    if v.is_empty() { Err(Error::new("no complete rows for this diagnostic")) } else { Ok(v) }
}

#[derive(Clone, Copy)]
enum Draw { Line, Step, Dots }

struct Plot<'a> {
    title: &'a str,
    note: String,
    x: &'a str,
    y: &'a str,
    series: Vec<(&'a str, Vec<Point>, Draw)>,
    probability_axes: bool,
    guide: Option<(Point, Point)>,
    best: Option<Point>,
}

fn finish(canvas: Canvas, stats: Vec<String>, opts: &Options) -> Frame {
    Frame { canvas, theme: opts.theme, surface: opts.surface, meta: Meta { stats, ..Meta::default() } }
}

fn plot(p: Plot<'_>, stats: Vec<String>, opts: &Options) -> Frame {
    let w = opts.width.max(20);
    let clean = |s: &str| s.replace(char::is_control, " ");
    let notes = wrap_notes(&[p.note], w);
    let top = notes.len() + 4;
    let h = opts.height.unwrap_or(24).min(120).saturating_sub(top + 2).max(3);
    let points = p.series.iter().flat_map(|(_, v, _)| v.iter().copied()).chain(p.guide.into_iter().flat_map(|(a, b)| [a, b]));
    let (mut xmin, mut xmax, ymin, ymax) = points.filter(|(x, y)| x.is_finite() && y.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY), |(a,b,c,d), (x,y)| (a.min(x), b.max(x), c.min(y), d.max(y)));
    if xmin == xmax {
        let pad = (xmin.abs() * 0.01).max(1.0);
        xmin -= pad;
        xmax += pad;
    }
    let ((xmin, xmax), (ymin, ymax)) = if p.probability_axes { ((0.0, 1.0), (0.0, 1.0)) } else { ((xmin, xmax), (ymin, ymax)) };
    let y = y_linear(ymin, ymax, h, false).with_marks(Resolution::Braille);
    let left = y_gutter(&y);
    let width = w.saturating_sub(left).max(1);
    let high = y.rows();
    let mut canvas = Canvas::new(w, top + high + 2);
    canvas.text(0, 0, &truncate(&clean(opts.title.as_deref().unwrap_or(p.title)), w), Role::Title, None);
    for (i, line) in notes.into_iter().enumerate() {
        canvas.text(0, i + 1, &line, Role::Subtitle, None);
    }
    canvas.text(0, top - 3, &truncate(&format!("{} ↑   {} →", clean(p.y), clean(p.x)), w), Role::Subtitle, None);
    let mut at = 0;
    for (i, (label, _, _)) in p.series.iter().enumerate() {
        let label = format!("● {}", clean(label));
        canvas.text(at, top - 2, &truncate(&label, w.saturating_sub(at)), Role::Label, Some(i));
        at += str_width(&label) + 3;
        if at >= w { break; }
    }
    let project = |(x, v): Point| {
        let px = ((x - xmin) / (xmax - xmin) * (width * 2 - 1) as f64).round() as usize;
        let py = y.dot(v);
        (px.min(width * 2 - 1), py.min(high * 4 - 1))
    };
    let mut dots = Pixels::new(width, high);
    for (i, (_, points, style)) in p.series.iter().enumerate() {
        let mut last = None;
        for &(x, value) in points {
            if !value.is_finite() { last = None; continue; }
            let dest = project((x, value));
            match (*style, last) {
                (Draw::Line, Some(src)) => dots.line(src, dest, i),
                (Draw::Step, Some(src)) => {
                    let corner = (src.0, dest.1);
                    dots.line(src, corner, i);
                    dots.line(corner, dest, i);
                }
                (Draw::Dots, _) => dots.dash(dest.0, dest.1, i),
                _ => dots.set(dest.0, dest.1, i),
            }
            last = Some(dest);
        }
    }
    draw_plot(&mut canvas, &y, &dots, left, top);
    if let Some((a, b)) = p.guide {
        let (a, b) = (project(a), project(b));
        for px in (a.0..=b.0).step_by(4) {
            let frac = (px - a.0) as f64 / (b.0 - a.0).max(1) as f64;
            let py = a.1 as f64 + frac * (b.1 as f64 - a.1 as f64);
            let (x, y) = (left + px / 2, top + py.round() as usize / 4);
            if canvas.get(x, y).ch == ' ' { canvas.put(x, y, '·', Role::Note, None); }
        }
    }
    if let Some(point) = p.best {
        let (x, y) = project(point);
        canvas.put(left + x / 2, top + y / 4, '◆', Role::Mark, Some(1));
    }
    let n = if width < 40 { 2 } else { 4 };
    for i in 0..=n {
        let f = i as f64 / n as f64;
        let tick = crate::num::format_value(xmin + f * (xmax - xmin));
        let position = ((width - 1) as f64 * f).round() as usize;
        let x = (left + position).min(w.saturating_sub(str_width(&tick)));
        canvas.text(x, top + high, &tick, Role::XTick, None);
    }
    finish(canvas, stats, opts)
}

fn count_note(n: usize, total: usize) -> String {
    format!("{n} rows · {} skipped", total - n)
}

fn ratio(a: usize, b: usize) -> String {
    if b > 0 { (a as f64 / b as f64).to_string() } else { "undefined".to_string() }
}

fn confusion(table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let (mut levels, mut counts) = (BTreeSet::new(), BTreeMap::new());
    for row in 0..table.row_count {
        if let (Some(actual), Some(pred)) = (table.columns[ask.ys[0]].label(row), table.columns[ask.x].label(row)) {
            levels.extend([actual.clone(), pred.clone()]);
            *counts.entry((actual, pred)).or_insert(0usize) += 1;
        }
    }
    let names = nonempty(levels.into_iter().collect::<Vec<_>>())?;
    let n: usize = counts.values().sum();
    let get = |a: &String, b: &String| counts.get(&(a.clone(), b.clone())).copied().unwrap_or(0);
    let correct: usize = names.iter().map(|a| get(a, a)).sum();
    let accuracy = ratio(correct, n);
    let mut stats = Vec::new();
    if opts.stats { stats.push(format!("accuracy={accuracy} n={n} skipped={}", table.row_count - n)); }
    let width = opts.width.max(20);
    let min_size = counts.values().max().map_or(3, |n| (n.to_string().len() + 1).max(3));
    let score_size = width.saturating_sub(19) / (names.len() + 1);
    let show_scores = score_size >= min_size;
    let size = if show_scores { score_size } else { (width - 2) / (names.len() + 1) }.min(16);
    if size < min_size || names.len() > opts.height.unwrap_or(35).saturating_sub(6) {
        return Err(Error::new("confusion matrix does not fit; use a wider or taller terminal"));
    }
    let mut canvas = Canvas::new(width, names.len() + 5);
    let title = opts.title.as_deref().unwrap_or("Confusion matrix").replace(char::is_control, " ");
    canvas.text(0, 0, &truncate(&title, width), Role::Title, None);
    canvas.text(0, 1, &truncate(&format!("accuracy {:.3} · {}", correct as f64 / n as f64, count_note(n, table.row_count)), width), Role::Subtitle, None);
    canvas.text(0, 2, "rows: actual / columns: predicted", Role::Subtitle, None);
    let field = |s: &str| truncate(&s.replace(char::is_control, " "), size - 1);
    for (j, pred) in names.iter().enumerate() {
        canvas.text((j + 1) * size, 3, &field(pred), Role::Label, None);
    }
    let score_x = (names.len() + 1) * size;
    if show_scores {
        canvas.text(score_x, 3, "Precision  Recall", Role::Label, None);
    }
    for (i, actual) in names.iter().enumerate() {
        canvas.text(0, 4 + i, &field(actual), Role::Label, None);
        let tp = get(actual, actual);
        let support = names.iter().map(|b| get(actual, b)).sum();
        let predicted = names.iter().map(|a| get(a, actual)).sum();
        if show_scores {
            let short_ratio = |n| if n == 0 { "  —  ".to_string() } else { format!("{:.3}", tp as f64 / n as f64) };
            canvas.text(score_x, 4 + i, &format!("{}      {}", short_ratio(predicted), short_ratio(support)), Role::Label, None);
        }
        if opts.stats {
            stats.push(format!("class={actual:?} precision={} recall={} support={support}", ratio(tp, predicted), ratio(tp, support)));
        }
        for (j, pred) in names.iter().enumerate() {
            let count = get(actual, pred);
            canvas.text((j + 1) * size, 4 + i, &field(&count.to_string()), if i == j { Role::Mark } else { Role::Label }, (i == j).then_some(0));
            if opts.stats { stats.push(format!("actual={actual:?} predicted={pred:?} count={count}")); }
        }
    }
    Ok(finish(canvas, stats, opts))
}

pub(crate) fn render(kind: &str, table: &Table, ask: &Ask, opts: &Options) -> Result<Frame> {
    let mut stats = Vec::new();
    let mut stat = |line| { if opts.stats { stats.push(line); } };
    let names = |col: usize| table.columns[col].name.as_str();
    let base = Plot { title: "", note: String::new(), x: "", y: "", series: Vec::new(), probability_axes: false, guide: None, best: None };
    let p = match kind {
        "confusion" => return confusion(table, ask, opts),
        "roc" | "pr" | "calibration" => {
            let pairs = scored(table, ask)?;
            let n = pairs.len();
            let positive = ask.positive.as_deref().unwrap_or("1").replace(char::is_control, " ");
            let about = format!("positive: {positive} · {}", count_note(n, table.row_count));
            if kind == "calibration" {
                let bins = calibration(&pairs, ask.bins)?;
                let brier = pairs.iter().map(|&(s, p)| (s - f64::from(u8::from(p))).powi(2)).sum::<f64>() / n as f64;
                stat(format!("brier={brier} n={n} bins={}", ask.bins));
                let mut points = Vec::new();
                for (i, b) in bins.into_iter().enumerate().filter(|(_, b)| b.count > 0) {
                    let point = (b.score / b.count as f64, b.positives as f64 / b.count as f64);
                    stat(format!("bin={i} n={} mean_probability={} fraction_positive={}", b.count, point.0, point.1));
                    points.push(point);
                }
                Plot { title: "Calibration", note: format!("Brier {brier:.3} · {} uniform bins · {about}", ask.bins), x: "Mean predicted probability", y: "Fraction positive", series: vec![("Observed", points, Draw::Line)], probability_axes: true, guide: Some(((0.0,0.0),(1.0,1.0))), ..base }
            } else {
                let c = curves(pairs)?;
                let roc = kind == "roc";
                if roc && c.positives == n { return Err(Error::new("ROC needs at least one negative label")); }
                let prevalence = c.positives as f64 / n as f64;
                let points = if roc { c.roc } else { c.pr };
                let metric = if roc { c.auc } else { c.ap };
                let key = if roc { "auc" } else { "average_precision" };
                stat(format!("{key}={metric} n={n} positives={}", c.positives));
                for (&(x, y), &threshold) in points.iter().skip(1).zip(&c.thresholds) {
                    stat(format!("threshold={threshold} {}={x} {}={y}", if roc { "fpr" } else { "recall" }, if roc { "tpr" } else { "precision" }));
                }
                Plot {
                    title: if roc { "ROC" } else { "Precision–recall" },
                    note: format!("{} {metric:.3} · {about}", if roc { "AUC" } else { "Average precision" }),
                    x: if roc { "False positive rate" } else { "Recall" }, y: if roc { "True positive rate" } else { "Precision" },
                    series: vec![("Threshold curve", points, if roc { Draw::Line } else { Draw::Step })], probability_axes: true,
                    guide: Some(((0.0, if roc { 0.0 } else { prevalence }), (1.0, if roc { 1.0 } else { prevalence }))), ..base
                }
            }
        }
        "residuals" => {
            let mut points = Vec::new();
            for row in 0..table.row_count {
                if let (Some(x), Some(y)) = (number(table, ask.x, row)?, number(table, ask.ys[0], row)?) { points.push((x, y - x)); }
            }
            let points = nonempty(points)?;
            let n = points.len();
            let (mut xmin, mut xmax, mut squared, mut absolute, mut signed) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0, 0.0);
            for &(x, r) in &points {
                xmin = xmin.min(x); xmax = xmax.max(x);
                squared += r.powi(2) / n as f64;
                absolute += r.abs() / n as f64;
                signed += r / n as f64;
            }
            let rmse = squared.sqrt();
            stat(format!("rmse={rmse} mae={absolute} mean_residual={signed} n={n}"));
            Plot { title: "Residuals", note: format!("RMSE {} · MAE {} · {}", crate::num::format_value(rmse), crate::num::format_value(absolute), count_note(n, table.row_count)), x: names(ask.x), y: "Actual − predicted", series: vec![("Residual", points, Draw::Dots)], guide: Some(((xmin,0.0),(xmax,0.0))), ..base }
        }
        "loss" => {
            let (mut train, mut val) = (Vec::new(), Vec::new());
            for row in 0..table.row_count {
                let Some(x) = number(table, ask.x, row)? else { continue };
                train.push((x, number(table, ask.ys[0], row)?.unwrap_or(f64::NAN)));
                val.push((x, number(table, ask.ys[1], row)?.unwrap_or(f64::NAN)));
            }
            train.sort_by(|a,b| a.0.total_cmp(&b.0));
            val.sort_by(|a,b| a.0.total_cmp(&b.0));
            let (best_at, &(step, v)) = val.iter().enumerate().filter(|(_, p)| p.1.is_finite())
                .min_by(|a,b| a.1.1.total_cmp(&b.1.1)).ok_or_else(|| Error::new("no validation loss with a step"))?;
            let (last_at, &(last_step, last)) = val.iter().enumerate().rev().find(|(_, p)| p.1.is_finite()).unwrap();
            let trend = match (train[best_at].1, train[last_at].1) {
                (before, after) if last_step > step && last > v && after < before => " · validation rose as training fell",
                _ => "",
            };
            let count = |series: &[Point]| series.iter().filter(|p| p.1.is_finite()).count();
            let (nt, nv) = (count(&train), count(&val));
            stat(format!("best_step={step} best_validation_loss={v} last_step={last_step} last_validation_loss={last} validation_change={} n_train={nt} n_validation={nv}", last - v));
            let f = crate::num::format_value;
            Plot { title: "Training loss", note: format!("◆ validation minimum {} at {} · final {}{trend} · {nt} training, {nv} validation of {} rows", f(v), f(step), f(last), table.row_count), x: names(ask.x), y: "Loss", series: vec![(names(ask.ys[0]), train, Draw::Line), (names(ask.ys[1]), val, Draw::Line)], best: Some((step,v)), ..base }
        }
        _ => unreachable!(),
    };
    Ok(plot(p, stats, opts))
}
