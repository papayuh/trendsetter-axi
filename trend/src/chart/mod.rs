//! Chart kinds, and what they share: options, header, notes, axes and labels.
//!
//! A new kind is one new file here that builds a [`crate::frame::Frame`] from
//! the scales, the canvas and these helpers.

pub mod annotate;
pub mod bar;
pub mod board;
pub mod boxes;
pub mod column;
pub mod crosstab;
pub mod dist;
pub mod ecdf;
pub(crate) mod eye;
pub mod heat;
pub mod facet;
pub mod facetby;
mod bump;
mod calendar;
mod candle;
mod corr;
mod cluster;
mod contour;
mod density;
mod fit;
mod flow;
mod map;
pub(crate) mod models;
mod network;
mod qq;
mod overview;
pub mod interval;
mod reference;
mod share;
mod pairs;
mod surface;
mod survival;
mod treemap;
mod waterfall;
pub mod forms;
pub mod fold;
pub mod hist;
pub mod line;
mod logs;
mod over;
mod lost;
mod panels;
mod indexed;
mod goal;
pub(crate) mod group;
pub mod groupmeans;
pub mod grouped;
pub mod meanrows;
mod odd;
mod smooth;
mod speech;
mod subject;
mod together;
pub mod more;
pub mod order;
pub mod checks;
pub mod pair;
pub mod range;
pub mod ridge;
pub mod runs;
mod rows;
mod calm;
pub mod scatter;
mod shape;
pub mod short;
pub mod violin;
pub mod spark;
pub mod split;
mod race;
pub mod swarm;
mod trace;
mod unasked;
pub mod words;
mod xy;

use crate::canvas::{Canvas, Pixels, Resolution, Role};
use crate::frame::{Frame, Surface};
use crate::theme::Tone;
use crate::scale::{full_date, month_day, month_year, Grain, PlacedTick, YScale};
use crate::theme::Theme;
use crate::time::{DateTime, Zone};
use crate::width::{str_width, truncate};

/// An end of the values: the one a question asks about (`--lead`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Highest,
    Lowest,
}

/// Which way is good (`--better`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Better {
    Higher,
    Lower,
}

/// The key of the period of the calendar an x stands in.
pub(crate) fn period_key(period: &str, zone: &Zone, x: f64) -> i64 {
    smooth::key(period, zone, x)
}

/// The rows of a line chart that are drawn as means.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    /// The period each point of the line is the mean of.
    pub by: &'static str,
    /// The x and value of every row, in the order of x.
    pub held: Vec<(f64, f64)>,
}

/// What a line is drawn with (`--style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// An area for one series in colour on an axis that starts at zero, else
    /// strokes.
    #[default]
    Auto,
    /// The area, from whatever the axis starts at.
    Area,
    Stroke,
    /// Painted blocks for several series in colour; one series is an area.
    Block,
}

/// One panel of several over one time axis: its plot rows, and, once known
/// for all, the columns and x range they share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub rows: usize,
    pub left: usize,
    pub cells: usize,
    pub x: (f64, f64),
    /// The values all of them have room for, where they share a y scale.
    pub y: Option<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Set while a chart is drawn as one panel of several.
    pub panel: Option<Panel>,
    pub width: usize,
    /// The total line budget.
    pub height: Option<usize>,
    /// The text is made plain ASCII afterwards: a mark must hold in it.
    pub ascii: bool,
    pub title: Option<String>,
    pub unit: Option<String>,
    pub log: bool,
    /// A log scale forced on one axis of a scatter (`--logx`, `--logy`).
    pub logx: bool,
    pub logy: bool,
    /// Equal bins whatever the shape (`--even`).
    pub even: bool,
    /// The limit of a histogram (`--target`).
    pub limit: Option<f64>,
    /// The column that names a scatter's points (`--label`).
    pub label: Option<usize>,
    /// Never switch a line chart to a log scale by itself.
    pub linear: bool,
    pub zone: Zone,
    pub theme: Theme,
    pub top: Option<usize>,
    pub stats: bool,
    /// Drawn by --follow: the subtitle should end with ` · live`.
    pub live: bool,
    /// Keep a row index for interactive point readouts.
    pub track_rows: bool,
    /// A sentence about the data under the subtitle (`--no-summary`).
    pub summary: bool,
    /// A close race of running totals stays as plain lines (`--no-gap`).
    pub no_gap: bool,
    /// Keep all series on one plot, even when sizes or units differ (`--overlay`).
    pub overlay: bool,
    /// Single values also where several jumpy series would be period means
    /// (`--raw`).
    pub raw: bool,
    /// The chart as it was asked for: a line is one joined stroke through its
    /// rows on an axis near them, and carries no mark that no flag asked for.
    pub as_asked: bool,
    /// Marks the chart picks itself (`--mark auto`).
    pub own_marks: bool,
    /// `--facet` asked for a panel for each group.
    pub apart: bool,
    /// `--mark` specs, for line charts.
    pub annotations: Vec<String>,
    /// The two series are a run and the one before it (`--vs`).
    pub versus: bool,
    /// The pixels point marks are drawn with; `Braille` also draws lines in
    /// dots (`--fine`).
    pub marks: Resolution,
    /// What the chart is drawn for.
    pub surface: Surface,
    pub style: Style,
    /// What bars make of a name's several values (`--sum`, `--mean`).
    pub combine: Combine,
    /// Several rows share an x and nothing splits them: no label or note gives
    /// one row's value as a line's.
    pub pooled: bool,
    /// The rows behind a line that is the mean of each period, where several
    /// rows share a time and nothing splits them.
    pub rows: Option<Rows>,
    /// The values are counts or totals per period, made from rows of events.
    pub tallied: bool,
    /// Every missing value breaks its line.
    pub every_gap: bool,
    /// The values are means of periods: they do not add up.
    pub period_means: bool,
    /// The lines of a `--by` column are the means of several rows at each x.
    pub group_means: bool,
    /// The end asked about (`--lead`): of bars, changes, ranges and lines.
    pub lead: Option<End>,
    /// Which way is good (`--better`).
    pub better: Option<Better>,
    /// Several series as their percent change (`--index`, `--since`).
    pub index: bool,
    /// The x the changes are measured from (`--since`); `-inf` where no row is
    /// at or before what was asked.
    pub since: Option<f64>,
    /// The names of groups that go first, in this order (`--order`).
    pub order: Vec<String>,
    /// `--ci`: the interval of each bar's mean, by name.
    pub intervals: std::collections::HashMap<String, interval::Interval>,
    /// `--ci`: the band of each line of means.
    pub bands: Vec<interval::Band>,
    /// The file's order (`--as-is`): of the groups of a distribution, and of
    /// the text axes of a heatmap.
    pub as_is: bool,
    /// A level a line chart or a scatter is measured against (`--target`).
    pub level: Option<f64>,
    /// The line y = x is drawn under lines or points (`--target x`).
    pub diagonal: bool,
    /// The time a line's level is to be reached by (`--due`).
    pub due: Option<f64>,
    /// Bars from zero, even where dots on a closer axis would be drawn.
    pub bars: bool,
    /// A change drawn as the two levels of each name, not as how far it moved.
    pub levels: bool,
    /// The values are a running total (`--cumulative`).
    pub cumulative: bool,
    /// What the last look at a finished chart asked for ([`eye`]).
    pub again: eye::Again,
    /// What each cell of a time folded by hour holds, set for that heat map
    /// alone.
    pub folded: Option<Folded>,
    /// The rows of the file behind each row of a grid of counts
    /// ([`crosstab::counted`]).
    pub counted: Option<Vec<Vec<usize>>>,
}

/// The cells of a value folded onto weekday (or date) and hour.
#[derive(Debug, Clone)]
pub struct Folded {
    /// The subtitle: what a cell is and over how long.
    pub about: String,
    /// `on average` or `in total`, empty where a cell is one hour; `None`
    /// for counted rows, which keep their own sentence.
    pub each: Option<&'static str>,
    /// `total` or `mean`, and that figure for each row of the grid.
    pub side: (&'static str, Vec<Option<f64>>),
    /// The rows of the file behind each row of the grid's own table.
    pub rows: Vec<Vec<usize>>,
    /// The column of the file that was folded; none where rows were counted.
    pub value: Option<usize>,
}

/// How bars put the values of one name together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Combine {
    /// The mean where the column surely does not add up, else the total.
    #[default]
    Auto,
    Sum,
    Mean,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            panel: None,
            width: 80,
            height: None,
            ascii: false,
            title: None,
            unit: None,
            log: false,
            logx: false,
            logy: false,
            even: false,
            limit: None,
            label: None,
            linear: false,
            zone: Zone::Utc,
            theme: Theme::Ember,
            top: None,
            stats: false,
            live: false,
            track_rows: false,
            summary: true,
            no_gap: false,
            overlay: false,
            raw: false,
            as_asked: false,
            own_marks: false,
            apart: false,
            annotations: Vec::new(),
            versus: false,
            marks: Resolution::default(),
            combine: Combine::Auto,
            bars: false,
            levels: false,
            pooled: false,
            rows: None,
            tallied: false,
            every_gap: false,
            period_means: false,
            group_means: false,
            lead: None,
            better: None,
            index: false,
            since: None,
            order: Vec::new(),
            intervals: Default::default(),
            bands: Vec::new(),
            as_is: false,
            level: None,
            diagonal: false,
            due: None,
            folded: None,
            counted: None,
            cumulative: false,
            again: eye::Again::default(),
            surface: Surface::Plain,
            style: Style::Auto,
        }
    }
}

/// The sentence without a unit that is a phrase, `visits a day`, after its
/// numbers: the heading says it. `9 of 40 late visits` keeps its words, and a
/// sentence led by one keeps its first, as a rate is told by them.
fn without_phrase(said: &str, unit: &str) -> String {
    let unit = unit.trim();
    if !unit.contains(' ') {
        return said.to_string();
    }
    let after = format!(" {unit}");
    let mut out = String::new();
    let mut rest = said;
    while let Some(at) = rest.find(&after) {
        let (before, tail) = (&rest[..at], &rest[at + after.len()..]);
        let mut words = before.rsplit(' ');
        let number = words.next().is_some_and(|w| w.ends_with(|c: char| c.is_ascii_digit() || c == 'k' || c == 'M'));
        let counted = words.next() == Some("of");
        let ends = !tail.starts_with(char::is_alphanumeric);
        out.push_str(before);
        if !(number && ends && !counted) {
            out.push_str(&after);
        }
        rest = tail;
    }
    out + rest
}

impl Options {
    /// The end that goes first, is lit and leads the sentence: `--lead`, else
    /// the good end of `--better`, else the highest.
    pub(crate) fn leading(&self) -> End {
        let asked = || subject::end(self.title.as_deref(), self.better?);
        self.lead.or_else(asked).unwrap_or(match self.better {
            Some(Better::Lower) => End::Lowest,
            _ => End::Highest,
        })
    }

    /// Whether the question was passed on at all.
    pub(crate) fn asked(&self) -> bool {
        self.lead.is_some() || self.better.is_some()
    }

    /// The options for what goes inside the card, which on the colour surface
    /// has a margin of one cell on every side.
    fn content(&self) -> Options {
        let mut inner = self.clone();
        if self.surface == Surface::Colour {
            inner.width = inner.width.saturating_sub(2);
            inner.height = inner.height.map(|h| h.saturating_sub(2));
        }
        inner
    }

    /// Put the card around a chart drawn with [`Self::content`]. Returns how
    /// far its cells moved right and down.
    fn card(&self, frame: &mut Frame) -> usize {
        if self.surface == Surface::Plain {
            return 0;
        }
        frame.canvas = frame.canvas.card();
        frame.surface = self.surface;
        for plot in &mut frame.meta.plots {
            plot.x += 1;
            plot.y += 1;
            plot.axis_row += 1;
        }
        for mark in &mut frame.meta.marks {
            mark.column += 1;
        }
        1
    }
}

impl Options {
    /// The headline as header lines: one fact of at most [`HEADLINE`] characters.
    /// Of a sentence with more clauses the first is said, and what warns of the
    /// data ([`crate::summary::caveat`]) after it where both fit. One that is
    /// still too long loses what it adds in brackets at its end, or is left out.
    fn summary_lines(&self, sentence: impl FnOnce() -> String) -> Vec<String> {
        self.summary_within(HEADLINE_ROWS, sentence)
    }

    /// [`Self::summary_lines`] with `most` lines to fit in.
    fn summary_within(&self, most: usize, sentence: impl FnOnce() -> String) -> Vec<String> {
        if !self.summary {
            return Vec::new();
        }
        let fits = |text: &str| {
            let whole = text.split_whitespace().all(|w| str_width(w) <= self.width);
            let lines = wrap_notes(&[text.to_string()], self.width);
            (whole && str_width(text) <= HEADLINE && lines.len() <= most).then_some(lines)
        };
        if let Some(said) = &self.again.said {
            return if said.is_empty() { Vec::new() } else { wrap_notes(std::slice::from_ref(said), self.width) };
        }
        let text = match &self.unit {
            Some(unit) => without_phrase(&sentence(), unit),
            None => sentence(),
        };
        let text = eye::tidy(&text);
        headlines(&text).iter().filter(|t| speech::whole(t)).find_map(|t| fits(t)).unwrap_or_default()
    }

    /// Whether a chart this tall breaks `--height` while the summary is one of
    /// the things that could go: the plot is already as short as it gets.
    fn over_budget(&self, height: usize) -> bool {
        self.summary && self.height.is_some_and(|h| height > h)
    }

    fn without_summary(&self) -> Options {
        Options {
            summary: false,
            ..self.clone()
        }
    }

    /// The subtitle, ending in ` · live` under --follow.
    fn live_subtitle(&self, subtitle: &str) -> String {
        const LIVE: &str = " · live";
        match (self.live, subtitle.is_empty()) {
            (false, _) => subtitle.to_string(),
            (true, true) => "live".to_string(),
            (true, false) => {
                let room = self.width.saturating_sub(str_width(LIVE));
                format!("{}{LIVE}", truncate(subtitle, room))
            }
        }
    }
}

/// The most characters of a headline, and the rows it may take on a card too
/// narrow to hold it on one.
pub(crate) const HEADLINE: usize = 90;
const HEADLINE_ROWS: usize = 3;

/// What a headline may say of a sentence, the fullest first.
fn headlines(sentence: &str) -> Vec<String> {
    let clauses = speech::clauses(sentence);
    let lead = clauses[0];
    if lead.is_empty() {
        return Vec::new();
    }
    let last = clauses[clauses.len() - 1];
    let mut said = Vec::new();
    // One value the drawn means hide is worth more than how the means ended.
    said.extend(clauses.iter().find(|c| c.starts_with("lowest single ")).map(|c| c.to_string()));
    if clauses.len() > 1 && crate::summary::caveat(last) {
        said.push(format!("{lead}; {last}"));
    }
    // What the other values lie within says how far off a spike is.
    if last.starts_with("otherwise ") {
        said.push(sentence.to_string());
        said.extend(sentence.strip_suffix(", no clear trend").map(str::to_string));
    }
    // How far a line went, and the ends it reached on the way.
    let bare = lead.split_once(", from ").is_some_and(|(_, ends)| ends.split_once(" to ").is_some_and(|(a, _)| !a.contains(' ')));
    if clauses.len() == 2 && bare && (last.starts_with("high ") || last.starts_with("low ")) {
        said.push(sentence.to_string());
    }
    said.push(lead.to_string());
    // That a figure is a mean is never left out: without it the figure is false.
    let bracket = lead.strip_suffix(')').and_then(|l| l.rsplit_once(" ("));
    if let Some((short, _)) = bracket.filter(|(_, held)| !held.contains("mean")) {
        said.push(short.to_string());
    }
    // Without its date the way back would read as where the series ends.
    said.extend(lead.split_once(", then ").map(|(start, _)| start.to_string()));
    said
}

/// The summary lines, from canvas row `row` down.
fn draw_summary(canvas: &mut Canvas, lines: &[String], row: usize) {
    for (i, line) in lines.iter().enumerate() {
        canvas.text(0, row + i, line, Role::Summary, None);
    }
}

/// The glyph for `eighths` of a cell from the left; whole from 8 up.
fn across(eighths: usize) -> char {
    ['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'][eighths.clamp(1, 8) - 1]
}

/// Plot rows to use when no `--height` is given.
pub fn default_rows(width: usize) -> usize {
    (width / 4).clamp(10, 20)
}

/// Join notes with ` · ` and wrap them to `width` columns.
pub fn wrap_notes(notes: &[String], width: usize) -> Vec<String> {
    let joined = notes.join(" · ");
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in joined.split_whitespace() {
        let word = truncate(word, width);
        if !line.is_empty() && str_width(&line) + 1 + str_width(&word) > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Title, subtitle and a blank row. Returns the rows used.
pub fn header_rows(subtitle: &str) -> usize {
    if subtitle.is_empty() {
        2
    } else {
        3
    }
}

pub fn draw_header(canvas: &mut Canvas, title: &str, subtitle: &str) {
    let width = canvas.width;
    canvas.text(0, 0, &truncate(title, width), Role::Title, None);
    if !subtitle.is_empty() {
        canvas.text(0, 1, &truncate(subtitle, width), Role::Subtitle, None);
    }
}

/// Columns the y tick labels and their space take.
pub fn y_gutter(scale: &YScale) -> usize {
    scale
        .ticks
        .iter()
        .map(|t| str_width(&t.label))
        .max()
        .unwrap_or(0)
        + 1
}

/// Tick labels, rules in the tick rows, and the data pixels. The top rule is on
/// canvas row `top`; the pixels start one row below it, at column `x`.
pub fn draw_plot(canvas: &mut Canvas, scale: &YScale, dots: &Pixels, x: usize, top: usize) {
    let gutter = y_gutter(scale);
    for tick in &scale.ticks {
        let at = x.saturating_sub(1 + str_width(&tick.label));
        debug_assert!(gutter > str_width(&tick.label));
        canvas.text(at, top + tick.row, &tick.label, Role::TickLabel, None);
    }
    draw_rules(canvas, scale, dots, x, top);
}

/// [`draw_plot`] without the tick labels.
pub fn draw_rules(canvas: &mut Canvas, scale: &YScale, dots: &Pixels, x: usize, top: usize) {
    let spans_zero = !scale.log && scale.lo < 0.0 && scale.hi > 0.0;
    // The pixels start in the top rule's row: a value on the top tick sits there.
    dots.blit(canvas, x, top);
    for tick in &scale.ticks {
        let role = if spans_zero && tick.value == 0.0 {
            Role::ZeroRule
        } else {
            Role::Rule
        };
        for column in 0..dots.cells_wide {
            if dots.is_blank(column, tick.row) {
                canvas.rule(x + column, top + tick.row, column, role);
            }
        }
    }
}

/// On the colour surface, put the panel behind a plot drawn in ink: `w` cells
/// by `rows` from `(x, top)`. A full block is ink on paint of its own tone, so
/// that the whole cell reads as one colour. With `area`, marks take that tone
/// instead of their series'.
fn paint_panel(
    canvas: &mut Canvas,
    (x, top): (usize, usize),
    w: usize,
    rows: usize,
    area: bool,
) {
    for row in top..top + rows {
        for column in x..x + w {
            let cell = canvas.get(column, row);
            let (ch, series) = (cell.ch, cell.series);
            let ink = match cell.role {
                Role::Mark if area => Some(Tone::Area),
                Role::Mark => Some(Tone::Series(series.unwrap_or(0))),
                Role::Density(tone) => Some(Tone::Density(tone)),
                Role::Rule => Some(Tone::Rule),
                Role::ZeroRule => Some(Tone::ZeroRule),
                _ => None,
            };
            let (ch, fg, bg) = match ink {
                Some(tone) if ch == '█' => (ch, tone, tone),
                Some(tone) => (ch, tone, Tone::Panel),
                None => (' ', Tone::Panel, Tone::Panel),
            };
            canvas.put(column, row, ch, Role::Paint { fg, bg }, series);
            // The top of a column, closed onto the painted cell below it.
            let below = row + 1 < top + rows && canvas.get(column, row + 1).role == Role::Mark;
            if ink == Some(Tone::Area) && ch != '█' && below {
                canvas.underline(column, row);
            }
        }
    }
}

/// Flag ticks on `row`, with second-row labels below.
pub fn draw_x_axis(canvas: &mut Canvas, ticks: &[PlacedTick], x: usize, row: usize) {
    for t in ticks {
        canvas.put(x + t.cell, row, t.mark, Role::XTick, None);
        canvas.text(x + t.cell + 1, row, &t.label, Role::XTick, None);
        if let Some((text, start)) = &t.group {
            canvas.text(x + start, row + 1, text, Role::XTick, None);
        }
    }
}

/// Give labels distinct rows in `0..rows`, keeping their order and moving each
/// as little as possible from where it wants to be. `wanted` must be sorted.
pub fn spread_rows(wanted: &[usize], rows: usize) -> Vec<usize> {
    let n = wanted.len().min(rows);
    // Subtracting the index turns "strictly increasing" into "non-decreasing",
    // which pooling adjacent violators solves with least squared movement.
    let mut blocks: Vec<(f64, usize)> = Vec::new();
    for (i, &w) in wanted[..n].iter().enumerate() {
        let mut block = (w as f64 - i as f64, 1);
        while let Some(&(mean, count)) = blocks.last() {
            if mean <= block.0 {
                break;
            }
            blocks.pop();
            let total = count + block.1;
            block = (
                (mean * count as f64 + block.0 * block.1 as f64) / total as f64,
                total,
            );
        }
        blocks.push(block);
    }
    let slack = (rows - n) as f64;
    blocks
        .iter()
        .flat_map(|&(mean, count)| std::iter::repeat_n(mean.round().clamp(0.0, slack), count))
        .enumerate()
        .map(|(i, base)| base as usize + i)
        .collect()
}

/// A label at the end of a series.
#[derive(Debug, Clone)]
pub struct DirectLabel {
    /// Orders the labels: the largest value is on top.
    pub value: f64,
    /// The plot row the label wants, 0 being the top rule's row.
    pub row: usize,
    pub series: usize,
    pub text: String,
    /// `Label`, or `AreaLabel` for a series drawn as an area.
    pub role: Role,
}

/// Write labels from column `x`, in the order of their values (ties by series)
/// and each as near its own row as that allows. The plot's `rows` start on
/// canvas row `top`; labels past that many are left out. Rows must not fall as
/// values rise, which holds when both come from one y scale.
pub fn draw_direct_labels(
    canvas: &mut Canvas,
    mut labels: Vec<DirectLabel>,
    x: usize,
    top: usize,
    rows: usize,
) {
    labels.sort_by(|a, b| b.value.total_cmp(&a.value).then(a.series.cmp(&b.series)));
    let wanted: Vec<usize> = labels.iter().map(|l| l.row).collect();
    for (label, row) in labels.iter().zip(spread_rows(&wanted, rows)) {
        canvas.text(x, top + row, &label.text, label.role, Some(label.series));
    }
}

/// The subtitle's x range.
pub fn time_range(min: i64, max: i64, grain: Grain, zone: &Zone) -> String {
    let a = DateTime::from_ms(zone.wall_ms(min));
    let b = DateTime::from_ms(zone.wall_ms(max));
    let pair = |x: String, y: String| {
        if x == y {
            x
        } else {
            format!("{x} – {y}")
        }
    };
    let dates = || {
        if (a.year, a.month, a.day) == (b.year, b.month, b.day) {
            full_date(&a)
        } else if a.year == b.year {
            pair(month_day(&a), full_date(&b))
        } else {
            pair(full_date(&a), full_date(&b))
        }
    };
    match grain {
        Grain::Year => pair(a.year.to_string(), b.year.to_string()),
        Grain::Month => pair(month_year(&a), month_year(&b)),
        Grain::Day => dates(),
        _ if (a.year, a.month, a.day) == (b.year, b.month, b.day) => {
            let clock = |d: &DateTime| {
                if grain == Grain::Fine {
                    format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second)
                } else {
                    format!("{:02}:{:02}", d.hour, d.minute)
                }
            };
            format!("{}, {}", pair(clock(&a), clock(&b)), full_date(&a))
        }
        _ => dates(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_keep_order_and_move_little() {
        assert_eq!(spread_rows(&[5, 5, 5], 10), [4, 5, 6]);
        assert_eq!(spread_rows(&[0, 0], 10), [0, 1]);
        assert_eq!(spread_rows(&[9, 9], 10), [8, 9]);
        assert_eq!(spread_rows(&[1, 7], 10), [1, 7]);
        assert_eq!(spread_rows(&[2, 2, 2, 2], 3), [0, 1, 2]);
        assert!(spread_rows(&[], 3).is_empty());
    }
}
