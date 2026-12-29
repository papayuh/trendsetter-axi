//! Several series on one plot that jump from value to value, drawn as the means
//! of whole periods: seven days, a day of hours, a year of months, or else the
//! smallest block that leaves them calm. The points of each series are replaced
//! before anything is drawn or told, so that lines, labels and the sentence all
//! speak of the same means. The chart says so in its subtitle, a note and the
//! sentence; `--raw` keeps the single values.

use crate::time::Written;
use super::line::{self, Axis, Data, Series};
use super::{annotate, Options};
use crate::num::{format_value, group_thousands};
use crate::scale::Grain;
use crate::summary::{self, Fmt, SeriesFacts};

/// The most values of a series that are drawn as period means: ten years of
/// days. A number of its own, never the width: a chart is drawn alike at every
/// width.
const MOST_VALUES: usize = 4000;
/// A series of up to so many values takes the shortest period that is right
/// for its steps; a longer one takes the shortest of them that leaves
/// [`MOST_PERIODS`] or fewer, or the lines would lie over each other again.
const SHORT: usize = 240;
const MOST_PERIODS: usize = 60;
/// How often two series change places before they lie over each other.
const OVER: usize = 4;
/// How many times as far as its means a line goes up and down to be lost in a
/// thicket. A year of weather goes over 5 times as far, a slow rate 1.2 times.
const ROAMS: f64 = 2.0;
/// The least periods worth drawing.
const LEAST_PERIODS: usize = 6;
/// The blocks tried where the steps of x make no period of their own.
const BLOCKS: [usize; 11] = [2, 3, 4, 5, 7, 10, 14, 20, 30, 50, 100];
/// The least means [`crate::stats::noisy_from`] judges a block by.
const JUDGED: usize = 8;
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;
/// `--stats` lines of changes of places.
const MOST_CROSSED: usize = 4;

/// The regular grid the x of all series stand on.
struct Grid {
    /// Where the first row stands, and the usual step from it.
    from: f64,
    step: f64,
    /// Places from the first row to the last.
    len: usize,
    /// A last period of under half its length is part of the one before.
    joined: bool,
}

impl Grid {
    /// How many periods of `size` steps there are. Of a long series a last one
    /// of under half its steps belongs to the one before: the end of a line of
    /// weeks is no single day.
    fn periods(&self, size: usize) -> usize {
        let left = self.len % size;
        match (self.joined || self.len > SHORT) && left * 2 < size && self.len > size {
            true => self.len / size,
            false => self.len.div_ceil(size),
        }
    }
}

/// What [`apply`] draws: how long a period is and what it is counted in.
struct Plan {
    grid: Grid,
    size: usize,
    /// One step of the grid: `day`, `hour`, `value`.
    one: &'static str,
}

/// What was done, kept for the words.
pub(super) struct Means {
    /// `7 days`
    pub(super) each: String,
    /// The word before the x of a single value: `on` a day, `in` a month.
    before: &'static str,
    size: usize,
    one: &'static str,
    /// The first and last x of the values themselves.
    pub(super) ends: (f64, f64),
    /// The first x of each period.
    starts: Vec<f64>,
    /// The values each series has in each period: none where it has none.
    counts: Vec<Vec<usize>>,
    /// The mean of each series in each period.
    means: Vec<Vec<Option<f64>>>,
    /// The values the means are of.
    raw: Vec<Vec<(f64, f64)>>,
    /// Whether the names of all series end in one unit word, as `a_ms`, `b_ms`.
    one_word: bool,
    /// Whether the last period stops before its full length, or runs past it.
    cut: bool,
    /// So many values that where the lines end is not what they say.
    long: bool,
}

/// Where an x stands: in months or days where every time is one.
fn place(axis: &Axis, x: f64) -> f64 {
    line::step_index(axis, x).map_or(x, |i| i as f64)
}

/// The x of a place, the other way round.
fn x_of(axis: &Axis, place: f64) -> f64 {
    match axis {
        Axis::Time { .. } => line::step_x(axis, place as i64),
        _ => place,
    }
}

/// The grid of all the series, where their x go up by one same step and only a
/// few steps are some whole number of it.
fn grid(data: &Data) -> Option<Grid> {
    if matches!(data.axis, Axis::Text(_)) {
        return None;
    }
    let mut all = Vec::new();
    for series in &data.series {
        let at: Vec<f64> = series.points.iter().map(|p| place(&data.axis, p.0)).collect();
        // Two rows at one x make no period of a known length.
        if at.windows(2).any(|w| w[1] <= w[0]) {
            return None;
        }
        all.extend(at);
    }
    all.sort_by(f64::total_cmp);
    all.dedup();
    let mut steps: Vec<f64> = all.windows(2).map(|w| w[1] - w[0]).collect();
    let count = steps.len();
    steps.sort_by(f64::total_cmp);
    let step = *steps.get(count / 2)?;
    let whole = |s: f64| (s / step - (s / step).round()).abs() < 1e-6 && s / step > 0.5;
    let longer = steps.iter().filter(|&&s| (s - step).abs() > step * 1e-6).count();
    if !steps.iter().all(|&s| whole(s)) || longer > (count / 20).max(1) {
        return None;
    }
    let len = ((all[all.len() - 1] - all[0]) / step).round() as usize + 1;
    Some(Grid { from: all[0], step, len, joined: false })
}

/// The name of one step of the grid.
fn unit(axis: &Axis, step: f64) -> &'static str {
    let Axis::Time { grain, .. } = axis else {
        return "value";
    };
    let step = step.round() as i64;
    match grain {
        Grain::Month | Grain::Year => match step {
            1 => "month",
            12 => "year",
            _ => "value",
        },
        Grain::Day => match step {
            1 => "day",
            7 => "week",
            _ => "value",
        },
        _ => match step {
            MINUTE_MS => "minute",
            HOUR_MS => "hour",
            DAY_MS => "day",
            _ => "value",
        },
    }
}

/// The values of a series by period of `size` steps: the sum of each and how
/// many there are.
fn blocks(axis: &Axis, grid: &Grid, series: &Series, size: usize) -> Vec<(f64, usize)> {
    let mut found = vec![(0.0, 0usize); grid.periods(size)];
    let last = found.len() - 1;
    for (x, y) in series.drawn() {
        let at = ((place(axis, x) - grid.from) / grid.step).round() as usize;
        let block = &mut found[(at.min(grid.len - 1) / size).min(last)];
        *block = (block.0 + y, block.1 + 1);
    }
    found
}

fn mean_of(&(sum, n): &(f64, usize)) -> Option<f64> {
    (n > 0).then(|| sum / n as f64)
}

/// Whether enough periods hold a value.
fn enough(data: &Data, grid: &Grid, size: usize) -> bool {
    let mut held = vec![false; grid.periods(size)];
    for series in &data.series {
        for (i, block) in blocks(&data.axis, grid, series, size).iter().enumerate() {
            held[i] |= block.1 > 0;
        }
    }
    held.iter().filter(|&&h| h).count() >= LEAST_PERIODS
}

/// Whether some pair of series changes places [`OVER`] times or more, one of
/// them jumpy where `jumpy` asks for that: lines that keep apart can be read as
/// they are.
fn run_over(data: &Data, jumpy: bool) -> bool {
    let drawn: Vec<(bool, Vec<(f64, f64)>)> =
        data.series.iter().map(|s| (s.noisy, s.drawn().collect())).collect();
    drawn.iter().enumerate().any(|(i, a)| {
        drawn[i + 1..]
            .iter()
            .any(|b| (!jumpy || a.0 || b.0) && annotate::changes(&a.1, &b.1) >= OVER)
    })
}

/// Whether the single values hold an event, which a mean would take away: a
/// series a linear scale would flatten, so that the chart takes a log scale by
/// itself, or one that the sentence or a mark of the chart's own tells to have
/// peaked or dropped alone.
fn has_event(full: &Data, opts: &Options) -> bool {
    let plain = Options { log: false, linear: false, versus: false, ..opts.clone() };
    let values = || full.series.iter().flat_map(|s| s.drawn()).map(|p| p.1);
    let (low, high) = crate::stats::range(values());
    // The fewest rows a chart takes by itself: a series flat on more is flat
    // on these.
    let rows = super::default_rows(0);
    let flat = line::lies_flat(full, &line::line_scale(&plain, low, high, rows), &plain);
    let points: Vec<Vec<(f64, f64)>> = full.series.iter().map(|s| s.drawn().collect()).collect();
    let facts: Vec<SeriesFacts> = full
        .series
        .iter()
        .zip(&points)
        .map(|(s, points)| SeriesFacts { name: &s.name, points })
        .collect();
    let told: Vec<usize> = (0..facts.len()).filter(|&i| !facts[i].points.is_empty()).collect();
    let value = |v: f64| format_value(v);
    let at = |x: f64| x.to_string();
    let fmt = Fmt { value: &value, x: &at, year: false };
    let name = |i: usize| facts[i].name.to_string();
    let alone = summary::event(&facts, &told, &name, &fmt, &[]).is_some();
    let named: Vec<annotate::Named> = full
        .series
        .iter()
        .map(|s| annotate::Named { name: &s.name, points: &s.points })
        .collect();
    let id = |_| None;
    let marked = annotate::telling(&annotate::Scene {
        year: false,
        series: &named,
        word: None,
        value: &value,
        x: &at,
        day: &at,
        id: &id,
        log: false,
        percent: false,
    });
    flat.is_some() || alone || marked.iter().any(|m| m.top)
}

/// The lengths of period that the last look at a chart may ask for, one after
/// the other.
pub(super) const LADDER: usize = 3;

/// The periods for lines that were found to run into each other: the `rung`th
/// of those that leave enough of them.
fn asked(data: &Data, full: &Data, rung: usize) -> Option<Plan> {
    if data.not_positive > 0 || data.too_large > 0 {
        return None;
    }
    let grid = Grid { joined: true, ..grid(full)? };
    let one = unit(&full.axis, grid.step);
    let sizes: &[usize] = match one {
        "day" => &[7, 14, 28],
        "hour" => &[24, 168],
        "month" => &[3, 12],
        "week" => &[4, 13],
        _ => &BLOCKS[3..],
    };
    let fits = |size: &&usize| enough(data, &grid, **size);
    let size = *sizes.iter().filter(fits).nth(rung - 1)?;
    Some(Plan { grid, size, one })
}

/// The periods to draw `data` in, when it holds several series on a regular x,
/// jumpy ones running over each other, with at most [`MOST_VALUES`] values each
/// and no event among them. `full` has every series, shown or not.
fn plan(data: &Data, full: &Data, opts: &Options) -> Option<Plan> {
    if opts.again.calm > 0 {
        return asked(data, full, opts.again.calm);
    }
    let most = data.series.iter().map(|s| s.drawn().count()).max()?;
    // Long lines that cross and cross again lie over each other however calmly
    // each goes from value to value.
    let jumps = run_over(data, true);
    if most > MOST_VALUES || !(jumps || most > SHORT && run_over(data, false)) || has_event(full, opts) {
        return None;
    }
    // A mean of the values that a log scale can show is no mean of the data.
    if data.not_positive > 0 || data.too_large > 0 {
        return None;
    }
    let grid = grid(full)?;
    let one = unit(&full.axis, grid.step);
    let few = |size: usize| most <= SHORT || grid.len.div_ceil(size) <= MOST_PERIODS;
    // A day, a week and a year are whole at every one of these sizes.
    let fixed: Option<&[usize]> = match one {
        "day" if matches!(full.axis, Axis::Time { grain: Grain::Day, .. }) => Some(&[7, 28, 91]),
        "hour" => Some(&[24, 168]),
        "month" if grid.len >= 12 * LEAST_PERIODS => Some(&[12, 60]),
        "month" => Some(&[3]),
        _ => None,
    };
    let calm = |size: usize| {
        let found: Vec<Vec<f64>> = data
            .series
            .iter()
            .map(|s| blocks(&data.axis, &grid, s, size).iter().filter_map(mean_of).collect())
            .collect();
        let range = crate::stats::range(found.iter().flatten().copied());
        !found.iter().any(|means| crate::stats::noisy_from(means, range, opts.log, JUDGED))
    };
    let size = match fixed {
        Some(sizes) => sizes.iter().copied().find(|&size| few(size)),
        None => BLOCKS.into_iter().find(|&size| few(size) && enough(data, &grid, size) && calm(size)),
    }?;
    (enough(data, &grid, size) && (jumps || parted(data, &grid, size))).then_some(Plan { grid, size, one })
}

/// Whether the means of `size` steps change places at most half as often as
/// the values, and two lines that cross each travel [`ROAMS`] times as far as
/// their means: waves that cross for good reason are no thicket, and nor is a
/// line that goes its way calmly beside one that does not.
fn parted(data: &Data, grid: &Grid, size: usize) -> bool {
    let count = |lines: &[Vec<(f64, f64)>]| -> usize {
        let pairs = lines.iter().enumerate().flat_map(|(i, a)| lines[i + 1..].iter().map(move |b| (a, b)));
        pairs.map(|(a, b)| annotate::changes(a, b)).sum()
    };
    let values: Vec<Vec<(f64, f64)>> = data.series.iter().map(|s| s.drawn().collect()).collect();
    let means: Vec<Vec<(f64, f64)>> = data
        .series
        .iter()
        .map(|s| {
            let found = blocks(&data.axis, grid, s, size);
            found.iter().enumerate().filter_map(|(k, b)| Some((k as f64, mean_of(b)?))).collect()
        })
        .collect();
    let travel = |line: &[(f64, f64)]| line.windows(2).map(|w| (w[1].1 - w[0].1).abs()).sum::<f64>();
    let roams: Vec<bool> = values.iter().zip(&means).map(|(v, m)| travel(v) >= ROAMS * travel(m)).collect();
    let both = (0..values.len()).any(|i| {
        (i + 1..values.len()).any(|j| roams[i] && roams[j] && annotate::changes(&values[i], &values[j]) >= OVER)
    });
    both && count(&means) * 2 <= count(&values)
}

/// Replace the points of each series by the means of the periods.
fn apply(data: &mut Data, plan: &Plan) {
    let Plan { grid, size, one } = plan;
    let (size, axis) = (*size, &data.axis);
    let ends = line::x_ends(&data.series);
    let periods = grid.periods(size);
    let at = |i: usize| x_of(axis, grid.from + i as f64 * grid.step);
    let starts: Vec<f64> = (0..periods).map(|k| at(k * size)).collect();
    // Each mean stands at the middle of the rows of its period.
    let middles: Vec<f64> = (0..periods)
        .map(|k| (starts[k] + at(if k + 1 == periods { grid.len } else { (k + 1) * size } - 1)) / 2.0)
        .collect();
    let (mut counts, mut means, mut raw) = (Vec::new(), Vec::new(), Vec::new());
    for series in &mut data.series {
        let found = blocks(axis, grid, series, size);
        let inside = |x: f64| (((place(axis, x) - grid.from) / grid.step).round() as usize / size).min(periods - 1);
        let span = match (series.points.first(), series.points.last()) {
            (Some(first), Some(last)) => inside(first.0)..inside(last.0) + 1,
            _ => 0..0,
        };
        let points: Vec<(f64, Option<f64>)> =
            span.map(|k| (middles[k], mean_of(&found[k]))).collect();
        let present: Vec<(f64, Option<f64>, bool)> =
            points.iter().map(|p| (p.0, p.1, p.1.is_some())).collect();
        raw.push(series.drawn().collect());
        counts.push(found.iter().map(|b| b.1).collect());
        means.push(found.iter().map(mean_of).collect());
        series.gaps = line::count_gaps(present.iter().map(|p| p.2));
        series.gap_spans = crate::stats::gap_spans(&present);
        series.points = points;
        series.keep.clear();
        series.noisy = false;
    }
    let each = format!("{} {one}s", group_thousands(&size.to_string()));
    let word = |s: &Series| s.name.rsplit_once('_').map(|p| p.1.to_string());
    let one_word = data.series.first().and_then(word).is_some_and(|first| {
        data.series.iter().all(|s| word(s).as_ref() == Some(&first))
    });
    let before = match axis {
        Axis::Time { grain: Grain::Day, written: Written::Date, .. } => "on",
        Axis::Time { grain: Grain::Month | Grain::Year, .. } => "in",
        Axis::Time { written: Written::Week, .. } => "in",
        _ => "at",
    };
    data.means = Some(Means {
        each,
        before,
        size,
        one,
        ends,
        starts,
        counts,
        means,
        raw,
        one_word,
        cut: !grid.len.is_multiple_of(size),
        long: grid.len > SHORT,
    });
    data.ids = None;
}

/// Draw `data`, and the data the sentence speaks of, as period means where
/// [`plan`] has it so.
pub(super) fn draw_means(data: &mut Data, whole: Option<&mut Data>, opts: &Options) {
    let Some(plan) = plan(data, whole.as_deref().unwrap_or(data), opts) else {
        return;
    };
    apply(data, &plan);
    if let Some(whole) = whole {
        apply(whole, &plan);
    }
}

/// The spreads (median distances from the median) under its series at which one
/// value is a drop.
const DROPPED: f64 = 5.0;

impl Means {
    /// Every single value of each series.
    pub(super) fn raw_points(&self) -> &[Vec<(f64, f64)>] {
        &self.raw
    }

    /// The note: what every point of a line is, and which periods are short.
    pub(super) fn note(&self, x: &dyn Fn(f64) -> String) -> String {
        let totals: Vec<usize> = self.raw.iter().map(Vec::len).collect();
        let values = match totals[..] {
            [first, ..] if totals.iter().all(|&n| n == first) => {
                format!("{} values each", group_thousands(&first.to_string()))
            }
            _ => format!("{} values", group_thousands(&totals.iter().sum::<usize>().to_string())),
        };
        let mut note = format!(
            "{values}: every point of a line is the mean of {}, counted from {}",
            self.each,
            x(self.starts[0])
        );
        let last = self.starts.len() - 1;
        // Short of values: in a series that has some in the period.
        let short = |k: usize| self.counts.iter().any(|c| c[k] > 0 && (c[k] < self.size || k == last && c[k] != self.size));
        let before = (0..last).filter(|&k| short(k)).count();
        if before > 0 {
            let (periods, hold) = if before == 1 { ("period", "holds") } else { ("periods", "hold") };
            note.push_str(&format!(
                "; {before} {periods} {hold} fewer than {} values",
                self.size
            ));
        }
        let more = self.counts.iter().map(|c| c[last]).max().unwrap_or(0);
        if more > self.size {
            note.push_str(&format!("; the last, from {}, holds {more} values", x(self.starts[last])));
        } else if short(last) {
            let held: Vec<usize> =
                self.counts.iter().map(|c| c[last]).filter(|&n| n > 0).collect();
            let what = match held[..] {
                [n, ..] if held.len() == self.counts.len() && held.iter().all(|&m| m == n) => {
                    format!("{n} value{}", if n == 1 { "" } else { "s" })
                }
                _ => format!("other than {} values", self.size),
            };
            note.push_str(&format!("; the last, from {}, holds {what}", x(self.starts[last])));
        }
        note
    }

    /// How the sentence names the period its end figures are means of.
    fn last_words(&self, x: &dyn Fn(f64) -> String) -> String {
        let last = self.starts.len() - 1;
        let full = !self.cut && self.counts.iter().all(|c| c[last] == self.size);
        if !full {
            format!("(means of the period from {})", x(self.starts[last]))
        } else if self.one == "value" {
            format!("(means of {})", self.each)
        } else {
            format!("({}-{} means)", group_thousands(&self.size.to_string()), self.one)
        }
    }

    /// The one value far under what its series holds, which the means hide,
    /// where it stands out well past the highest one.
    fn dropped(&self) -> Option<(usize, f64, f64)> {
        let spread: Vec<(f64, f64)> = self
            .raw
            .iter()
            .map(|series| {
                let middle = |mut v: Vec<f64>| {
                    v.sort_by(f64::total_cmp);
                    v.get(v.len() / 2).copied().unwrap_or(0.0)
                };
                let typical = middle(series.iter().map(|p| p.1).collect());
                (typical, middle(series.iter().map(|p| (p.1 - typical).abs()).collect()))
            })
            .collect();
        // How many spreads each value lies from its series, signed.
        let all = self.raw.iter().zip(&spread).enumerate().flat_map(|(i, (series, &(typical, mad)))| {
            series.iter().filter(move |_| mad > 0.0).map(move |p| ((p.1 - typical) / mad, i, p.0, p.1))
        });
        let low = all.clone().min_by(|a, b| a.0.total_cmp(&b.0))?;
        let high = all.map(|p| p.0).fold(0.0, f64::max);
        // The lowest of its own series, on the one day it was: another series
        // may lie lower all along.
        let once = self.raw[low.1].iter().filter(|p| p.1 == low.3).count() == 1;
        (once && -low.0 > DROPPED && -low.0 > 1.5 * high).then_some((low.1, low.2, low.3))
    }

    /// The highest single value of all, said to be single, where the series can
    /// be ranked.
    fn highest(
        &self,
        names: &[String],
        value: &dyn Fn(f64) -> String,
        x: &dyn Fn(f64) -> String,
    ) -> String {
        let all = || {
            self.raw.iter().enumerate().flat_map(|(i, s)| s.iter().map(move |p| (i, p.0, p.1)))
        };
        if let Some((i, at, low)) = self.dropped() {
            return format!(
                "; lowest single {} of {}: {} {} {}",
                self.one,
                names[i],
                value(low),
                self.before,
                x(at)
            );
        }
        let Some(high) = all().map(|p| p.2).reduce(f64::max) else {
            return String::new();
        };
        let mut holders = all().filter(|p| p.2 == high);
        let (Some(first), more) = (holders.next(), holders.count()) else {
            return String::new();
        };
        if more > 0 {
            return format!(
                "; highest single {} {}, reached {} times",
                self.one,
                value(high),
                more + 1
            );
        }
        format!(
            "; highest single {} {} ({}) {} {}",
            self.one,
            value(high),
            names[first.0],
            self.before,
            x(first.1)
        )
    }

    /// Which of three long series or more lies highest over all of its values,
    /// and which lowest: lines that cross all along end where they do by chance.
    fn averages(&self, names: &[String], value: &dyn Fn(f64) -> String) -> String {
        let all: Vec<f64> =
            self.raw.iter().map(|s| s.iter().map(|p| p.1 / s.len() as f64).sum::<f64>()).collect();
        let finest = 1 + super::smooth::decimals(&self.raw.iter().flatten().map(|p| p.1).collect::<Vec<_>>());
        let shown = |i: usize| value(super::smooth::figures(all[i], 3, finest));
        let by = |a: &usize, b: &usize| all[*a].total_cmp(&all[*b]);
        let (Some(high), Some(low)) = ((0..all.len()).max_by(by), (0..all.len()).min_by(by)) else {
            return String::new();
        };
        match shown(high) == shown(low) {
            true => format!("all {} series average {}", names.len(), shown(high)),
            false => format!("{} averages highest at {}, {} lowest at {}", names[high], shown(high), names[low], shown(low)),
        }
    }

    /// The sentence under the title, from the means: who ends above whom and
    /// since when. `alike` says the series share a unit.
    pub(super) fn sentence(
        &self,
        names: &[String],
        value: &dyn Fn(f64) -> String,
        x: &dyn Fn(f64) -> String,
        alike: bool,
        word: Option<&str>,
    ) -> String {
        let long = |v: f64| value(v).replace('-', "−");
        let last = self.starts.len() - 1;
        let suffix = self.last_words(x);
        let ranked = alike || self.one_word || names.len() > 2;
        let ends: Vec<(usize, f64)> =
            self.means.iter().enumerate().filter_map(|(i, m)| Some((i, m[last]?))).collect();
        if !ranked || ends.len() < names.len() {
            // Where each ends stands beside its line.
            return String::new();
        }
        if self.long && names.len() > 2 {
            return self.averages(names, &long);
        }
        let peak = self.highest(names, &long, x);
        let ((mut high, mut top), (mut low, mut bottom)) = (ends[0], ends[0]);
        for &(i, v) in &ends {
            if v > top {
                (high, top) = (i, v);
            }
            if v < bottom {
                (low, bottom) = (i, v);
            }
        }
        if long(top) == long(bottom) {
            let who = match names {
                [a, b] => format!("{a} and {b} both"),
                all => format!("all {} series", all.len()),
            };
            return format!("{who} end at {} {suffix}{peak}", long(top));
        }
        if names.len() > 2 {
            let at = |v: f64| {
                let held: Vec<&str> = ends
                    .iter()
                    .filter(|e| long(e.1) == long(v))
                    .map(|e| names[e.0].as_str())
                    .collect();
                match held.as_slice() {
                    [one] => ((*one).to_string(), "ends"),
                    [a, b] => (format!("{a} and {b}"), "end"),
                    many => (format!("{} series", many.len()), "end"),
                }
            };
            let ((first, ends_high), (second, _)) = (at(top), at(bottom));
            return format!(
                "{first} {ends_high} highest at {}, {second} lowest at {} {suffix}{peak}",
                long(top),
                long(bottom)
            );
        }
        // Where both have a mean, how far the one that ends higher is above.
        let apart: Vec<(usize, f64)> = (0..=last)
            .filter_map(|k| Some((k, self.means[high][k]? - self.means[low][k]?)))
            .collect();
        let (a, b) = (&names[high], &names[low]);
        // The difference of the two numbers as they stand in the sentence.
        let printed = |v: f64| crate::summary::printed(v, &long);
        let gap = long(crate::stats::difference(printed(top), printed(bottom)).abs());
        let gap = match gap.strip_suffix('%') {
            Some("1") => "1 point".to_string(),
            Some(points) => format!("{points} points"),
            // A unit that is a word; a symbol is in the number already.
            None => match word {
                Some(word) => format!("{gap} {word}"),
                None => gap,
            },
        };
        let figures = format!("{} against {} {suffix}", long(top), long(bottom));
        let lead = match apart.iter().rposition(|d| d.1 <= 0.0) {
            None => format!("{a} stays above {b}"),
            // Above in every period from the first after it was last not.
            Some(i) => format!("{a} is above {b} from {} on", x(self.starts[apart[i + 1].0])),
        };
        let long = format!("{lead} and ends {gap} above it: {figures}");
        let said = match long.chars().count() <= super::HEADLINE {
            true => long,
            false => format!("{lead}, ends at {figures}"),
        };
        said + &peak
    }

    /// The `--stats` lines of what is drawn: every mean, and where the means
    /// change places.
    pub(super) fn stats(
        &self,
        data: &Data,
        at: &dyn Fn(f64) -> String,
        mean: fn(f64, &[(f64, f64)]) -> String,
    ) -> Vec<String> {
        let name = |i: usize| data.series[i].name.replace(char::is_control, " ");
        let mut lines: Vec<String> = self
            .means
            .iter()
            .enumerate()
            .map(|(i, means)| {
                let said: Vec<String> = means
                    .iter()
                    .map(|m| m.map_or("none".to_string(), |m| mean(m, &self.raw[i])))
                    .collect();
                format!(
                    "drawn: mean of each {} from {}; {} {}",
                    self.each,
                    at(self.starts[0]),
                    name(i),
                    said.join(", ")
                )
            })
            .collect();
        let mut crossed = Vec::new();
        for i in 0..self.means.len() {
            for j in i + 1..self.means.len() {
                let mut ahead = 0.0;
                for k in 0..self.starts.len() {
                    let (Some(a), Some(b)) = (self.means[i][k], self.means[j][k]) else {
                        continue;
                    };
                    let now = a - b;
                    if now == 0.0 {
                        continue;
                    }
                    if ahead != 0.0 && (now > 0.0) != (ahead > 0.0) {
                        let (over, under) = if now > 0.0 { (i, j) } else { (j, i) };
                        crossed.push((k, over, under));
                    }
                    ahead = now;
                }
            }
        }
        crossed.sort_by_key(|c| c.0);
        let more = crossed.len().saturating_sub(MOST_CROSSED);
        lines.extend(crossed.iter().skip(more).map(|&(k, over, under)| {
            format!(
                "drawn crosses: {} above {} from the {} from {}",
                name(over),
                name(under),
                self.each,
                at(self.starts[k])
            )
        }));
        if more > 0 {
            let s = if more == 1 { "" } else { "s" };
            lines.push(format!("drawn crosses: {more} earlier change{s} not listed"));
        }
        lines
    }
}

/// The note that gives each line's last value, where no label does.
pub(super) fn last_values(
    data: &Data,
    names: &[String],
    value: &dyn Fn(f64) -> String,
) -> Option<String> {
    let said: Vec<String> = data
        .series
        .iter()
        .zip(names)
        .filter_map(|(s, name)| Some(format!("{name} {}", value(s.drawn().last()?.1))))
        .collect();
    (!said.is_empty()).then(|| format!("last values: {}", said.join(", ")))
}
