# trend: design

`trend` is one Rust binary that reads a data file and draws a chart as terminal
text. This document records what it is for, what was measured, what it draws,
and what was tried and dropped.

## 1. What it is for

A person in a terminal, mostly inside Claude Code, who wants to see the shape of
a file. The person gets the chart. The model gets exact numbers as text
(`--stats`) and quotes those. It does not read values off glyphs. A tool that
hands a chart to a model asks for `--format text --color always`: the colour
drawing without its paint. Plain text alone is the drawing for a terminal with
no colour, which marks series by stroke and has notes of its own; a model given
that one told the person of medians under a chart whose note said means.

The command reads the file itself, so no rows pass through the model.

```
trend [KIND] [FILE] [-x COL] [-y COL,COL] [--by COL] [--facet COL] [options]
```

`KIND` is `line`, `bar`, `hist`, `scatter`, `heat`, `spark`, `change`, `range`,
`timeline` or `checks`. Left out, it is
chosen from the columns. `FILE` is CSV, TSV, JSON, JSON lines or a `key=value`
log. A wrong column name is refused with the columns that exist. A flag
from another kind is taken where its meaning is plain (`hist -x`, `-z` as a bar's
values, `--by` as the names of bars that have none) and refused where taking it
would draw a different chart. See `trend --help`.

A `-y` can be computed from two columns, or one and a number: `a/b`, `a-b`,
`a+b`, `a*b`. A real column of that name wins. A ratio is kept to 6 significant
digits, as every divided number is. A row that cannot be computed is a gap and a
note counts them. `bar` refuses to add up a ratio over rows that share a name,
since a sum of ratios is not a ratio of anything. Held by: `ratios.rs`.

In Claude Code, `plugin/` offers a `chart` tool that runs the binary, hands the
model the plain chart and the stats, and draws the colour chart under the tool
row. A skill covers the case without the tool: the agent pastes the plain chart.
In a pipe the output is plain text, 80 columns unless `-w` says otherwise. On a
terminal it is colour at the terminal's width.

## 2. What the terminal can and cannot draw

Measured from window captures of a real terminal: Apple Terminal 2.14 on
macOS 15, profile Basic, SF Mono 11, a cell of 7 by 14 points (14 by 28 device
pixels).

- No true colour. `38;2` and `48;2` are not understood. Only 256 colours work.
  `COLORTERM=truecolor` is set inside Herdr anyway, so it is never trusted.
- Block glyphs do not fill the cell. The full, half, eighth and quadrant blocks
  are 22 of 28 pixels tall, bottom aligned. Stacked block marks show a seam of
  background above every row. A lower block of n eighths is n × 2.75 pixels.
  An underline (SGR 4) in the block's colour fills the seam below it, and shows
  nowhere else, since where blocks fill the cell it lies on the block.
- A painted background fills the whole cell.
  A full block on paint of its own colour still shows a stripe of paint over every
  row, since the two are different tones. So in colour output such a cell is paint
  alone, a blank: 9 of 9 blind readers took the solid columns. Plain text and the
  cells the tests read keep the `█`. The price: bars copied out of a colour chart
  as text are blank, their names and values are not.
- Painted backgrounds are 85% opaque and ink is 100%. One colour index shows as
  two colours, depending on whether it is ink or background and on what is
  behind the window.
- Ink on the default background is lifted for legibility. Ink on a painted
  background is not.
- Sextants and octants are in no installed font. Braille renders, small and faint.
  Its four dot rows are not at even quarters of the cell: their middles are 9.9,
  14.65, 19.4 and 24.2 of 28 pixels down, and the rule `─` is at 16.6. Between the
  lowest dot of a row and the highest of the row below is a band of about half a
  row with no dot.
- Box-drawing lines (light, heavy, double, arcs) join across cells and rows. The
  scan lines `⎺⎻⎼⎽` join across columns, and `▁` with them. With `─` they give six
  heights inside a row: 6, 10, 16, 19, 23 and 26 of 28 pixels down.
- No glyph but the uprights and arcs has ink in the top 5 pixels of a cell. A line
  that crosses from one row to the next without an upright has a gap of 6 pixels
  or more.
- An ink block leaves one pixel of its cell's background under it. That is a
  hairline under the top cell of a filled column.

Two rules follow.

1. **256 colours only.** `trend` sends xterm-256 indices, never RGB.
2. **Ink is never asked to match a painted background.** No "erasing" with
   panel-coloured ink: the two would not look alike.

## 3. The marks

Test files are in `trend/tests/`. Most of them read the drawn cells back and
compare them with the data.

### The card

Colour output is a painted card. Every cell has a background: ground around,
panel behind the plot. The theme owns every colour. Plain text has no card.

- Exact: every row of a colour chart is the full width in painted columns, and
  no block glyph is inked in a background tone.
- Held by: `ribbons.rs`.

### Strokes: plain text, and `--style stroke`

In colour the default for lines is a line of dots (below); what follows is the
mark of plain text and of `--style stroke`.

Box-drawing arcs in each series' colour. A column's stroke leaves on the row
holding its value and enters on the row the column before left. The row is the
one whose centre is nearest the value. A tick's value is the centre of its label
row, and the gridline runs through that row. Where two series share a cell the
glyph is the union of both paths in the front series' colour, so the line behind
is never cut.

In plain text the series differ by stroke style: light, heavy, double, dashed.

**Calm lines are placed inside the row.** When no line of a plot turns back by a
row or more oftener than once in ten columns, each column takes one of eight
pieces: six level ones, `╱` and `╲`, or an upright with its arcs. The pieces are
chosen over the whole line at once, for the least sum of distance from the values
and gaps between neighbours, none farther than a seventh of a row from its value.
A slant is on its value when the line climbs or falls through the column that
way. An upright is for a real jump: readers took one in a gentle fall for a
fault. No slant ends a line or meets another in a point,
since its tip would pass the value. A plot has one style for all its lines:
mixed pieces on a line that swings look like fragments.

A line behind keeps out of the cells of one in front where its value allows, and
never on the wrong side of it. Two level lines that must share a cell take turns
by column, so neither disappears.

Under `--height` few row counts let a scale end on its ticks. Where that would
span more than the default height's scale or leave rows unused, an end lies
between ticks instead: the ticks stay round and on their own rows. Under about
a dozen lines no such scale has two ticks, and the axis is wide as before.

**A close race** (`line::render_gap`) is drawn as each line's distance behind the
highest at each x. It is drawn so unasked when the first two keep within a row
of each other at half of the xs while the lead changes, and every series is a
running total (never less than before, eight points or more): as plain lines a
title fight lost 4 of 5 blind votes, as gaps it won 5 of 5. `--gap` asks for
it, `--no-gap` and `--mark` keep the lines, and where the lines stay `--stats`
offers it. The leader's label has its total, the others their distance.
A line that ends far behind the contenders is left out and named in the note.

Who leads is told from what every line stands at, not from the rows of that
x alone. A running total (never less than before) with no row at an x stands
where it stood: a team with a day off still has its wins. Read from the rows
alone, a division race of 181 days said "the lead changed hands 42 times" where
it was 9, drew the second team level with a leader that was five ahead, and
could name the wrong winner when the leader had no row on the last day. The
note then says `where a line has no row, its last total stands`, and such a
line gets a point at each x of the race, so its label is its distance at the
end. A line that is no total is not guessed at: an x where it has no value, with
values on both sides, is left out for every line and the note counts those xs.
Level at the front, the lead stays where it was; taken by several at once, it
goes to the one of them that stays in front longest, so that the count is the
fewest changes of hands the race can be told with.

- Precision: calm lines are within a seventh of a row, the others within half a
  row; the note states the largest distance in data units, rounded up. Read back
  over random calm lines, the mean is 0.08 of a row, against 0.24 for the nearest
  row. Exact values are printed in the end labels and the sentence.
- Held by: `fine.rs` (distance, joins, sides, gaps), `races.rs` (who leads, by how
  much, how often it changed), `ribbons.rs` (strokes on the rows), `versus.rs`; tick positions in `properties.rs`.

```text
Revenue and cost
Jan 2024 – Dec 2026
cost ends $19,111 above revenue: $208,479 against $189,368

$250k ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·


                                                   ┏  ━ cost $208,479
$200k ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·┃
                                               ┏┓  ╭  ─ revenue $189,368
                                            ╭────╮━│
                                         ╭──╯┛   ╰─╯
$150k ·   ·   ·   ·   ·   ·   ·   · ╭╮╭──╯┏┛  ·   ·
                          ╭─────────╯╰╯━━━┛
                        ╭─╯ ┏━━━━┓ ┏┛┃┃
            ┏━╭╮    ╭╮╭─╯┏━━┛    ┗━┛ ┗┛
$100k · ┏━━╭──╯╰────╯╰╯━━┛·   ·   ·   ·   ·   ·   ·
      ━╭───╯     ┗┛  ┗┛
      ─╯

 $50k ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·
      ▏Jan    ▏Jul    ▏Jan   │Jul    │Jan    ▏Jul
       2024            2025           2026

drawn within half a row, $6,250
```

### Area: one series on a zero floor

One tone from the top edge to the floor. It is used in colour, for a single
series, when the axis starts at zero on a linear scale and no column holds
several values (else it is the line of dots, on the same axis). The axis of a lone series
is made to start there when its values still use two fifths of it. A series that
crosses zero, or moves on a narrower band, is a stroke: an area's height should
mean an amount. `--style area` forces it for one series; a column with several
values then shows their mean, every column alike, and the note says so.

- Precision: the top edge is the block whose measured top in Apple Terminal is
  nearest the value: an eighth of a row at most, 0.04 on average. Where blocks fill
  the cell it is within 0.16 of a row. A value on the floor is drawn one eighth above it, so that it can be seen.
- Held by: `ribbons.rs`.

### Dense data: one value per column

When there are more points than columns, a stroke still takes one value per
column (an area that was asked for takes every column's mean). In this order:

1. the series' first value in its first column, its last value in its last;
2. the series' largest or smallest value, in the first column that holds it (the
   largest if one holds both); where the value comes again, those columns are as
   any other: a load that touches 100% in every column is not drawn at 100%
   throughout;
3. otherwise, inside the rows, the mean of the column: a median
   of a cycle and a part depends on where the column starts, and drew falls in a
   rising series that were not in the data;
4. otherwise the column's median: the middle value, or half way between the two
   middle ones of an even count. Held by `ribbons.rs` (`strokes_read_back`).

A marked value is drawn at its own height too. No other value is, however far from
the rest. A "spike" rule once kept values far from their column, and in three
blind rounds in a row a single value kept that way bent a shape (a three week
bitcoin column drawn at one day's low).

The note says `column means` or `column medians`. The end
label is therefore true. An extreme that falls in the first or last column gives
way to the end value, unless a mark or the sentence names it: a series' highest,
lowest or last value that the chart speaks of is drawn at its own height, and its
column leaves its level for it. The last column is the exception: the series
ends on its last value, where the end label stands, and a named high or low that
shares that column is drawn one column before (when that column holds values and
shows no first value or extreme of its own). The high of a last year is then
drawn, and the line still ends where its label says.

**How near.** (A line of means gives no distance in its note: see below.) The distance is measured against every value of the data, each against
the height drawn in its column, and rounded up. Where columns hold several values
and it is more than a row, the note promises no nearness and says only what is
drawn, column by column: `322 points in 104 columns: each column shows the median of
its values, but the first, last, highest and lowest value stand at their own
height`. The clause after "but" is made from what the columns show and no more: a
value is named only where a column of several values stands at it, marked values
are counted, and a reader who checks every column against its mean finds no other
that is off. The distance is not in the note, since readers took it as a warning
against the chart. It is the last line of `--stats`: `columns: each shows the mean
of the values in it; a single value lies up to 11 points from what its column
shows`. It is measured from what is drawn, not from the mean.

- Precision: the value shown is a value of the data, a column's mean or median,
  or for a column with no point, the line between its neighbours. `--stats` bounds the other values of the column.
- Held by: `ribbons.rs`, `near.rs`.

**Columns of equal counts.** Where a lone, evenly spaced series has more points
than the plot has columns, some columns hold one more point than others. So the
plot of a stroke, or of an area that was asked for, narrows: one column a point when the width has room,
else `k` points a column, when 85% of the plot's width or more is kept and the x
scale gives each column its `k`. Else it stays as it was. Why: a column of two
beside a column of one is a mean beside a single value. A plot much narrower than
its card was not worth it. Where columns show means the note says `130 points in
65 columns: each column shows the mean of its 2 values`. Held by: `levels.rs`.

### Lines in colour: a line of dots

In colour, every plot that is not an area is drawn as braille lines: several
series, and a lone one that is not from zero. Until round 6 of the blind test only
lines that swing were; calm ones were box-drawing pieces inside the rows (six
level heights, slants, uprights). Twelve of twelve readers called those broken:
"loose dashes and hooks with gaps", and they lost to a plain dotted line that can
be followed. A level piece and a slant do not meet in a cell, whatever the fit.
So the default is the line that reads as one line. Plain text keeps the strokes,
as it has no colour to tell dotted lines apart, and `--style stroke` and `--fine`
keep their meaning.

All lines of a plot are drawn into one layer of dots. A cell two lines pass
through holds the dots of both, in the colour of the one with more dots there;
with as many each they take turns by column, so two lines that run together are
both seen. A line never loses dots to the one in front: that was the other way a
whole series came to look broken. The note names lines that share half their
cells: `Germany and India lie too close to tell apart in places`. A dot both
lines light counts for both, so two lines on the very same dots take turns too;
before, the one in front hid the other.

- Two dot columns to a cell, four dot rows to a row.
- What is expected does not look measured. Towards a target with `--due` the
  values are the thick line; the way it would go on is one dot thick, in dashes and
  the quiet tone, as is its label, and `data ends Jun 22` stands where the values
  stop. Held by: `look.rs`, `requests_lines.rs`.
- With up to four lines on a plot a line is two dots thick: a dot column with one
  lit dot gets the one below it, or in a cell's last row the one above it, never
  one in the next cell. Distances are measured from the middle of the two. More
  lines than four stay one dot thick, since they would run together. Held by:
  `look.rs`.
- A value goes to the dot drawn nearest to where it belongs, measured from the
  rule of its tick, by the places measured in section 2. So a dot is within about
  a quarter of a row of its value (a third from the middle of a thick line), and the note `drawn within N of each value`
  gives the true farthest distance, measured the same way. Placed as if the dots
  were evenly spaced, the note promised half of what was true: readers saw a peak
  of 8.3M standing at 7.5M. A test in `lines.rs` reads the dots back against the
  gridlines.
- A line passes through **every value**: each is lit at its own dot column and
  dot row and joined to the next, so a dot column with several is lit from the
  lowest to the highest. Every column by the same rule. Before, a column showed
  its mean but for the highest, lowest, first and last value, and a blind round
  saw two peaks 4% apart drawn 80% apart. The note says `114 points, every one a
  dot of the line`, or `144 points in 120 dot columns: the line passes through
  every value` where some dot column holds several.
- A series is **dense** when it has more than three values to a cell of the
  plot, or is noisy and has more than one and a half. Only such a one is not
  drawn through every value: past three values a cell the line through every
  value is a band of upright runs in which nothing can be read.
- A dense series is a line through means. It has one level a cell, the mean of
  the cell's values, at the cell's middle, joined by straight runs. It starts
  and ends on the means of its first and last cells. Where the means turn, both
  dot columns of the cell take the mean, so that a peak is not cut short. A
  value the chart names is a bright dot at its own place, and the line does not
  bend to it. With two or three values to a dot column, a line
  through the means of dot columns still jumped, and two such series read as one
  cloud of dots.
- Alone on its plot, a dense series lies over its single values: every value is
  one faint dot at its own dot column and row. A cell with any of the line has
  no faint dot. The faint tone is the series' hue, about halfway to the panel in
  lightness (`Theme::faint`). With several series on a plot there are no faint
  dots: a reader took them for two more dashed lines around each line, and two
  noisy series for confetti. `--stats` gives the distance instead.
- Each column is joined to the next by the dots between. A stretch without
  values is a hole, left open, when it is at least three times the middle
  spacing of the series' values, or when it leaves two dot columns blank and so
  can be seen. Shorter ones are joined straight across, and so are all the short
  ones when they come before a quarter of the values or more, which would leave
  loose dots for a line. The note counts both: `30 gaps drawn straight across`,
  `3 gaps`.
- Where two series use a cell it holds the dots of both, as said above.
- A lone dense series has the note `365 points · the line averages the points
  that fall in one column · faint dots are the single values` (the last part only
  where a faint dot is seen), and no distance. Several have `323 points each ·
  each line averages the points that fall in one column`, and the last line of
  `--stats` gives the farthest any value lies from what is drawn, in rows on a
  log scale. Where a mark names a value of one of several dense lines, that note
  adds `but a value the chart names is a dot at its own height` (`means.rs`,
  `dense_lines_with_a_named_value_say_that_it_stands_off_the_line`). Where some
  series beside them are not dense, each kind is named: `a: the line averages
  ... · b: the line passes through every value, drawn within N of each value`.
- Held by: `every_value.rs`, `lines.rs`, `means.rs`.

`--fine` draws braille instead: two dot columns per cell, each spanning its
minimum to maximum. Held by `properties.rs` and `cases.rs`.

**One quiet tone.** In colour, when the sentence tells an event of one series
and the others, two or more, lie too close to tell apart, those are drawn in one
grey and the note says `… are in one tone: they lie too close to tell apart`.
Why: the eye should find the series the sentence speaks of, and several hues
that cannot be followed say nothing. A series whose own hue is near that grey
keeps the hues. Plain text is unchanged. Held by: `quiet.rs`.

### Noisy series: means, and no single value

A series is **noisy** when it has 20 values or more, each step is followed by a
step the other way more often than chance has it (Spearman's correlation of each
step with the next at or below -0.25: about -0.5 for values scattered around a
level, 0 for a walk, above 0 for a curve), and its usual step is at least a
fortieth of the range of everything on the plot. Ranks, so that one spike in a
smooth line does not make it noisy; the range, so that jitter nobody can see does
not either.

In a noisy series one value says no more than the next. So:

- no first, last, highest or lowest value stands at its own height
  in a column of several values: every such column of an area or a stroke is its
  level, the mean in an area and the median in a stroke on the rows. A failed build of 69 s among
  builds of 400 s cut a hole in October, and a failed last build drew a recovery,
  in the blind round that asked "did our builds get slower";
- a mean line does not bend to its first or last value, and the end label gives
  no value: the line does not end on one;
- the sentence gives the range and the mean, or the change of level below;
- several series of one measure are compared by their means (`main averages
  higher than pr`), never by their last values, and none is said to have moved
  most;
- `--stats` adds a line that says so.

A point that `--mark` names is still drawn where it is.

**A change of level.** The split that parts the values best, each part a tenth
of them and five at least, counts when all of these hold: a t between the two
means of 4.4 or more (5.0 under 50 values), the means a pooled spread apart or
more, the medians agreeing (half as far apart or more, the same way), two levels
fitting better than one straight line, and no worse than 1.1 times what a cubic
curve leaves. Why: a few far values, a steady climb and a wave are no change of
level. It is told three ways:

- the sentence: `flow_1e8_m3 averages 1,098 before 1899 and 850 from then on,
  23% lower; …`;
- for a lone series, a mark `level drops 23%, 1899` and a rule at the mean of
  each part. A rule is broken where a cell holds the partly filled top of an
  area: that cell is left as it is, so the data is never painted over. `--mark none` removes both;
- `--stats`: `noisy: …; mean 1097.8 before 1899, 850 from then on (−22.6%)`.

Measured by simulation: a false change in fewer than 0.3% of series of pure
noise (normal, uniform and with far values; 20 to 500 values); a change of 1.5
spreads in 100 values is found 98% of the time, and within 3 places 88%.

**Two ends at different levels.** With no single change, a fifth of the values at
each end (five at least) may still lie apart: a t of 6 between their means, the
mean of the values between them lying between the two, and the values following
their order with a correlation of 0.5 or more. Then: `averages 7.97 up to 1610
and 2.47 from 1765 on, 69% lower`, and `--stats` has `mean A up to X, B from Y on
(−69.0%)`.

When neither is found, nothing is said about levels. "No lasting change of level
found" was said before and is gone: finding none does not show there is none.

- Held by: `noisy.rs`, `levels.rs`, and the simulations in `stats.rs`.

### Log scale

`--log` asks for it. A chart with several series on one plot also takes it
unasked when all of these hold: every value drawn is above zero, the median of
the smallest series is less than a row above the floor of the linear axis, the
largest value is at least 30 times that median, and the smallest series itself
varies (its largest value at least 1.5 times its smallest). The notes say so and name the
series. `--linear` keeps the linear scale. `--vs` charts, single series and
panels never switch by themselves.

- Exact: ticks sit at their true log positions. Values at or below zero are left
  out under `--log` and counted in a note.
- Held by: `cases.rs` (the switch), `properties.rs` (positions and ticks).

### How many series

Up to eight share a plot, each in its own colour. Past that the eight with the highest peaks are drawn, whatever their
place in the file, and a note names those left out (three or fewer) or counts
them. `--top` sets the number.

- Held by: `causes.rs`.

### Panels: more than four series

`--by` with more than four series draws one small chart each on shared scales.
`--overlay` keeps one plot. `--free` gives each panel its own scale and says so.
`--top` and `--mark` also keep one plot. `--facet COL` asks for panels directly.
Each panel chooses area or stroke by the rules above.

- Precision: that of the mark, on a shorter plot, so a row is worth more.
- Held by: `facets.rs`, `header.rs`.

### `--style`

`--style stroke|area|block` overrides the default. `block` paints several series
as eighth-block marks whose top edge is the column's largest value, exact to an
eighth of a row. It is the more precise mark. Readers found it much uglier and
harder to follow, so it is not the default. Held by `ribbons.rs`.

### Histogram

Columns in the area tone from zero. A long tail is cut and a note gives how many
values lie beyond and the true maximum. The fullest bin is named in the empty row
over its column, `peak 3,760, 50–75 ms`, unless another is as full.

The bin width comes from the data alone, the one an 80-column chart shows, at
most 40 bins; a wider chart draws each bin in more cells. So the text one reader
gets and the picture another gets name the same bins and counts. Only a plot
with less than one cell for each bin merges neighbours, by whole multiples, and
the subtitle gives the merged width. `--bins N` is fitted to the cells.

A width is a whole multiple of the data's own step, found as the gcd of the
differences of the values (of the values themselves when fewer than five are
distinct). Why: ratings in tenths in bins of 0.25 would hold 2 and 3 possible
values in turn, a comb the data does not have. Among such widths the number of
bins aims at a quarter of the cells; a handful of possible values get a bin
each.

With `--target` no bin holds values of both sides of it, so the lit columns add
up to the count the sentence gives. A value equal to the target is not over it:
where one is there, each bin holds its upper edge and a note says so, `each bin
includes its upper edge: 30 is in 25–30`. Round widths come first; else a width that
goes into the target (3 into 27), else the edges move to it. Before, a target
of 30 lit 76 values under a sentence that said 59. Held by: `look.rs`.

A count is printed over every bin where each count fits with a blank on both
sides, and then the `peak` note is left out. Held by: `binsteps.rs`.

With `--by` or `--facet`, one histogram per group, stacked, on the same bins and
x axis, each headed by its name, n, median, p95 and fullest bin. One count scale
while the fullest bins are within three times of each other, else, or with
`--free`, each its own; the subtitle says which.
The eight largest groups are drawn (`--top`) and a note names the rest. They
stand in an order of their own, or by median. The long tail of all values
together is cut, unless most of a group lies in it: a small group far away stays
in view. The sentence compares the medians of all groups.

Several number columns are drawn the same way, one under the other; columns too
unlike for one axis get one each. Where a single histogram has two separate
heaps, the sentence says where they part and how many values are in each.

- Precision: the top cell is exact to an eighth of a row. Bin counts are exact in
  `--stats`, with p10 to p99 (interpolated, as numpy and pandas do).
- Held by: `hists.rs`, `splits.rs`.

### Scatter

One glyph per cell. Plain text: `·` one point, `•` two or three, `●` four or
more. Colour: `•` one point, `●` two or more, and the tone rises with the count.
A lone point as one braille dot kept its height within the row, but was a speck
beside the round dots: 12 of 12 blind readers took the round one, and 6 of 6 took
it over four braille dots. A tall plot in plain text still has the braille dot. The
faintest tone is used only where cells hold many points; elsewhere it would hide
the lone point that matters. `--fine` keeps braille.

- Precision: the cell. The note gives points and cells.
- Held by: `scatters.rs`.

### Bars

Horizontal, from zero, with the value at the end. Negative bars grow left. The
highest bar has the accent. The others stand back in a quieter tone
(`Tone::Rest`), so that the eye goes to one bar first; where none is lit, all have
the area tone. Held by: `look.rs`.

- Order: largest first, and the subtitle says so. Names with an order of their
  own (months, weekdays, sizes, severities, versions, ranges) keep it, and so do
  amounts in mixed units that run one way (`512 MB`, `1 GB`). Where five bars or
  more only rise in the file's order, that rise is the finding and the order
  stays. `--sort` and `--as-is` overrule that.
- Times are named as a time axis would name them (`Jan`, `Mar 2`, `14:00`), with
  the year or day they share in the subtitle, earliest first.
- Bars that do not fit are counted in a note with their sum, where such values
  add up, or with the highest of them: `showing 40 of 140 bars · the rest: none
  over 1.46`. They are named only where all of them can be, five or fewer and
  every name whole. Four names of a hundred, cut short, were "clutter" to five
  of six blind readers; the count and the bound were what they used.
- Names are never cut while there is room: they take up to half the width, then a
  second line in a quieter tone. What still has to be cut keeps both ends where
  the starts are alike.
- `--target` draws a tick to compare with. A bar is past its tick exactly when its
  value is over, however close the two are; such bars have the accent.
- Where bars from zero would all end within 3 cells of each other and of the
  target, they would say nothing, so the chart shows the distance from the target
  instead: its line `┃` stands in a column of its own, bars over it grow right and
  bars under it grow left, each labelled with its value, and the subtitle says
  `bars show the distance from 99.9%`. The two sides keep the two hues of bars
  over and under zero: which side a bar is on is the answer.
- Where two different values, or a value and the target, would print the same at
  the usual precision, all labels of the chart take the decimals the values were
  written with, up to 6: 99.964% is not printed as `100.0%` against a target of
  99.9%.
- With a target the sentence names the bars on the side with fewer of them, when
  that is three or fewer: `4 of 6 are over 99.9%; below it: exports at 99.743%,
  search at 99.871%`.
- Precision: eighths of a cell to the right, halves to the left. The label carries
  the number.
- Held by: `bars.rs`.

**Rows counted per period.** `bar FILE -x TIME --per
day|week|month|quarter|year`; a table with a time column and no number column
needs no kind. Without `--per` the finest period with at most 40 bars and two
rows to a bar is taken. Every period from the first row to the last has a bar,
also an empty one. The sentence gives the total, the mean, the most and the
fewest: `94 rows in 23 months, 4.1 a month; 9 of 23 months have the most, 5; 5
months have the fewest, 3, the first and last month aside; Dec 2026 is not
over`. The first and last are set aside, and the note says `the first and last
period may be cut short: rows run from … to …`: a file that starts on the 20th
did not have a quiet month. Held by: `periods.rs`.

**Ties, and a period that is not over.** A value that several bars share is not
given to one of them: `a and b` for two or three, else `9 of 23 share the
highest, 5`. A last bar whose period holds today is said to be not over and is not ranked
lowest. Today is the clock's, or `TREND_NOW`. `--stats` says the same: `max=5
(Feb 2025 and 8 more)`, `largest=5 in 9 bars (Feb 2025 first)`, `(Dec 2026 is
not over)`. Held by: `periods.rs`.

Where many share an end, the lowest are counted among the periods that are over:
`9 of 23 share the highest, 5; 5 of the 22 that are over share the lowest, 3; Dec
2026 is not over`. Held by `periods.rs`
(`the_lowest_of_many_are_counted_among_the_periods_that_are_over`).

### Columns: a short series

`bar` over steps (months, days, sizes that rise through the file) stands upright
when it fits: 4 to 40 steps, each with its value on it, around a zero line where
values have both signs. Where the values would not fit, the same data is drawn
as rows. `--sort`, `--share`, `--target` and `--top` ask for rows.

- A level that moves little is no columns: five values or more, of one sign, that
  span less than a quarter of their height are a line on a close axis. A yearly
  water level from 18.36 to 17.58 m looked flat as columns from zero, and three of
  three blind readers chose another chart over it. `bar` still draws bars. Held by: `look.rs`.
- Hours (`09:00`) and months (`2024-07`) written as names are steps too, when they
  follow one another without a hole. What a name adds in brackets, `2024-07 (to
  20th)`, goes to a note.
- A mark over a column does not repeat the value that stands there: `last`, not
  `last 126 loans`.
- A missing step keeps its place, marked `–`. Steps that are not equal are told in
  a note (`size doubles from column to column`).
- A tie names no single column as the highest or lowest, and a column whose
  period is not over is not the lowest (see "Bars").
- Precision: eighths of a row upwards. On the card a hanging column has whole
  rows, since an upper half block hangs loose there; the scale is the one that
  rounds least, and the value is printed on every column.
- Held by: `columns.rs`.

### Rows with a panel: change, range, timeline, checks

A row per name, a panel with one x axis, and columns of exact numbers. The panel
shows where things lie, to the nearest cell; the columns print them, so nothing
has to be read off the panel. In a narrow chart the least needed column goes first
and a note names it.

- `change`: a ring before, a dot after. Largest rise first, by what the change
  column shows, and "moved most" in the sentence is chosen the same way. That is a
  percent, points where the values are percents, a difference where a base is zero
  or below. A unit of more than 4 cells is said once, over the rows, and not after
  every change. Up is the accent and down blue, never red: down is often good. Columns
  of ranks are told by their names: 1 is best, less is up, `▲2`.
- `range`: median, p95 and p99 for times, worked out of the rows; p5 to p95 with
  the median for other values; or columns that are percentiles already. A log axis
  where the values span 50 times or more. A p99 from under 100 values is noted.
- `timeline`: a bar from each start to its end, to half a cell at the start and an
  eighth at the end, never nothing. Failures have the accent. Runs that share a
  cell fill it, and a note says how much time a column is.
- `checks`: a block per run. Most failures first. The sentence tells what is broken
  now, and for how long, from what fails on and off. With no room for all runs
  the last are drawn; the counts are over all, and a note says so.
- Held by: `pairs.rs`, `ranges.rs`, `timelines.rs`, `checks.rs`, `versus.rs`. Each
  reads the marks back from the cells against the printed axis.

### Heat

A grid of cells on one ramp; values of both signs take a diverging ramp. Cells
hold their number when wide enough, else a shade glyph in plain text. Where the
full numbers do not fit but whole numbers do, and the values span 10 or more,
each cell prints its value rounded, and a note says so: `each cell's number is
rounded to whole min`. Such a cell takes the colour of the number it prints, so
two cells that say `0` look the same whichever side of zero they came from.

The ramp has nine equal steps of colour on each side. With both signs a step is
the same value on either side, but the scale and the key cover only what the data
has: the lowest value is at the left end of the key, the highest at the right, and
zero is marked where it falls. On a scale that starts at exactly 0, a cell that is
exactly 0 is neutral grey and the first colour starts above zero. A unit word
(`--unit min`) goes with the numbers of the sentence and the key, and does not
stand alone under the title. Plain text has no colour for the sign, so where
cells hold no numbers a note says `without colour the shade shows size, not
sign`.

- Precision: the printed number, or one of the steps.
- `by_hour` counts the rows of a table by hour from one column of times: a row per
  date under two weeks, else per weekday. An hour without rows counts zero, and
  the note says how many days each weekday sums.
- Held by: `heats.rs`.

### Sparks

One row per series in eighth blocks, with the last value and the range.

- Precision: eight levels. A cell that holds several points shows their median
  (half way between the middle two for an even count),
  but for the row's last, highest and lowest values, which are kept so that the
  numbers beside the row are found in it. The footer says how many points a cell
  holds.
- Held by: `sparks.rs`.

### A table of numbers alone

With no kind named, a table of three or more number columns and eight rows or
more whose first column rises at every row (a round, a step, a year) is lines
over that column; it was refused. A flag only a line takes (`--gap`, `--no-gap`,
`--mark`, `--log`, `--overlay`, `--style stroke`) also settles the kind. Held by
`cli.rs`.

## 4. Themes

`ember` (default, warm dark), `ink` (quiet greys), `paper` (light). `dark` and
`light` still work as names for `ember` and `paper`. All values are xterm-256
indices, from `trend/src/theme.rs`.

| Tone | ember | ink | paper |
| --- | --- | --- | --- |
| ground | 234 | 235 | 255 |
| panel | 235 | 236 | 254 |
| rule | 238 | 239 | 251 |
| zero rule | 244 | 245 | 245 |
| text | 245 | 245 | 243 |
| title | 255 | 253 | 235 |
| sentence | 250 | 250 | 238 |
| series 1 to 6 | 214 110 150 175 146 80 | 253 110 180 108 139 245 | 236 167 67 136 97 30 |
| series 7 and 8 | 40 207 | 151 182 | 21 165 |
| series past 8 | 242 | 241 | 248 |
| area and histogram | 179 | 246 | 67 |
| mark labels | 231 | 215 | 160 |
| scatter density, few to many | 94 136 178 220 | 244 248 252 231 | 180 172 166 94 |

Series 7 and 8 were searched for in the colour cube: within the OKLab lightness
of the six before them, the two furthest from those, from each other and from
ground and panel. `ink` takes none more colourful than its own six. Held by
`theme.rs`: no two of a theme's eight are closer than the closest of its six.

The heat ramps are shared by the two dark themes and differ for `paper`.

The theme is chosen by the caller. `trend` does not ask the terminal what its
background is. The plugin has a `theme` option.

## 5. Words

Two pieces of text go with a chart. Both are computed from the data, and the rule
is that both are always true. A wording that could be false for some input is not
used.

**The sentence**, under the subtitle. It speaks of all the data, not of the
drawing, so it covers series that `--top` cut.

- One series that went somewhere (first and last at least half the range apart):
  the change, then the high and the low with when, leaving out one that is the
  first or last value or that a mark states. One that went nowhere: `ranged from
  LOW on X to HIGH on Y` when the low came first, else `high HIGH on Y, low LOW
  on X`, so that it never reads as time running backwards; and `ends at V` when
  the end is neither.
- Two columns not known to share a unit (not `--by` groups, no `--unit`, no
  common unit word in the names, no common currency or percent sign): each is
  told of alone, never compared. A difference of a price and a wage means
  nothing. Three or more are taken for one measure.
- One series with an event: the sentence leads with it, `ap-south peaked at
  7.71% on Dec 17, 06:00; no other series went above 0.79%; all three end between
  0.45% and 0.64%`. The rule, for a peak: with `top` the highest value of all, in
  series S, `rest` and `floor` the highest and lowest value of the others, and
  `usual` the median of S (four values at least): `top - rest` and `top - usual`
  are both at least twice `rest - floor`, and `usual` lies no more than a quarter
  of `top - rest` above `rest`. A low is the mirror of this. Held by:
  `stories.rs`.
- Two of one measure: the difference between their last values, `high_c ends 17.8 °C above
  low_c: 18.5 against 0.7`, never a ratio or a percent: two series on one axis
  need not be amounts.
- Three or more: who ends highest and lowest; then `NAME rose most, from A to B` when
  one series' change from first to last is at least twice the next largest and at
  least half of its own range (it went somewhere), and no other series changed
  by a larger factor (a small series that tripled beside a large one that rose
  by a third), then
  the peak of all, unless it is where a series just named ends. The sentence
  takes two lines at most: the peak is the first to go.
- A noisy series, alone or among others: means, not ends. See "Noisy series".
- Bars: the largest and its share of the total; ties, periods that are not over
  and rows per period as in "Bars".
- Histogram: a range holding half of the values, with its unit; `at least half`
  when ties or few values put more than 55% inside.
- `change`: what moved most, and how many rose and fell; for ranks who climbed and
  who fell most.
- `range`: the highest p95 against its median, or the highest median and the widest
  spread.
- `timeline`: what failed, what took longest, how much ran at once.
- `checks`: what failed in the last run and since when, and what is unsteady.
- Scatter: direction and r.
- One series with a marked x: the mean after it against the mean before.
- `--vs`: which is higher on average, or the bar category that changed most, by
  percent where the change column shows percents.

A value that is a percent itself changes in points (`rose 1.97 points from
4.34% to 6.31%`), in the sentence and in `--stats`: the unit is `%`, or the
name ends in `pct`, `percent` or `_rate` and every value is from 0 to 100.
No percent is given over a base of zero or below. `--no-summary` drops it. Sparks
have none. Held by `summaries.rs` (every wording, then claims checked on random
data) and `header.rs`.

**A sentence cut to the card.** It has two lines. One that needs more loses
clauses from the end, but a last clause `X is not over` stays and the clause
before it goes: what warns of the data outlasts what describes it. No word is
cut. At 64 columns: `94 rows in 23 months, 4.1 a month; 9 of 23 months have the
most, 5; Dec 2026 is not over`. Held by `periods.rs`
(`a_sentence_cut_to_a_narrow_card_keeps_the_word_that_the_period_is_not_over`).

**The notes**, under the chart. They say only what was done to the data and how
exact the drawing is: the log switch, how near the values a line is, how many
points share how many columns, gaps, values left out, series not shown, overlaps.
Every line that runs over others for half its length or more is named, not the
worst pair alone: a reader looks for each line the labels promise, and one that
is behind three others in turn is seen nowhere. A row that a regular series
does not have is said too (`no row for Oct 2025, drawn straight across`): the
line runs across it as across any two neighbours, and nothing in the picture
shows that. A series is regular when all but five in a hundred of its steps,
or all but one, are of one length; a file that leaves out every eighth day has
days off and no rows missing.
They name no flag and give no advice: readers took that for leftover debug text.
Advice that names a flag is for the assistant and follows the numbers of
`--stats` as `hint:` lines. Error messages keep theirs. Held by `cases.rs`.

`--mark` puts a label above a line chart and a leader down to the x. On the
panel the leader has the colour of the axis text, so that only the label is
bright and the leader does not read as data; over a fill it is bright. It takes
`X`, `X=LABEL`, `max`, `min`, `last` or `jump`, up to six, and reads all series:
the label names the one that holds it. An asked `max` or `min` says when, `max
7.38%, Nov 17, 2022`, as the automatic note does: a reader is asked for the
peak and when from the picture alone. Where a mark would be left without room,
labels give the date up, as few as it takes. `X=peak` is held to the data: where a
higher value comes later it reads `highest until 2023`, where one came before, the
x alone; so with `low` and the other words for either. Without a `--mark` one note is set where
something happened: a change of level of a noisy series (see "Noisy series"), a
lasting step of any other, a lone peak, of one series a lone low, or two series
changing places once. A low is lone by the test of a peak turned over, or when it
stands apart below the lowest twentieth of the values, or when it lies in a hole
with a cliff on both sides, as an outage does: `low 35, 13:30`, with the
leader running down inside the notch. A lone series with none of these that climbs or drops slowly has both ends
marked, `low V, X` and `high V, X`, and the sentence leaves them to the chart. An
end in the first or last twentieth of the x range gets no mark, since a leader
down the side of the plot distracts; the sentence names it with when. Where one
end is at a side, the other gets a mark only if it stands outside the first and
last tenth: three blind readers called the lone full-height `low 104, Nov 1949`
on a series that climbs from start to end the loudest thing on the chart, for a
trivial fact. Up to three lasting steps of a calm series are the marks in place
of all these, each with the exact change between its two rows, the day and the
id of its row where the file has one column of ids (`+188.6 KB, Nov 5 ·
563165b`): a chart of two steps marked `low` and `high` lost a blind round 0 to
3 against a rival that named both commits. A lone series that repeats says so
at the end of its sentence (`repeats about every 10 years`), by a test that
calls stairs, drifts and noise a cycle in no more than 1 of 100 generated
series (`tests/cycles.rs`).

A shade in the cells under a lone line of dots was tried (round 9) and voted
down 6 of 6: cells cannot follow dots, the stepped top "looks like a second,
broken bar chart". A line of dots has no fill.
Slowly: the largest rise or fall (the `rise:` and `fall:` of `--stats`, so from
the lowest value to the highest or back) takes a tenth of the points or more,
keeps three fifths of the range after its worst setback, and is not just first
to last. `--mark none` leaves it out. A label with no room becomes a note. Held by `marks.rs`.

`--stats` on a line chart also times what changed, since a reader takes times
off a drawing badly. `step: X +D from V to W` is a sharp step: V and W are
neighbouring values, X the time of W. It is followed by `; level about A before,
about B after` only where every value of both stretches lies within a tenth of
the step of its median; a stretch that stops short of the next step says where
(`since X`, `up to X`). One test decides for `--stats`, the marks and the
sentence. A step is found where the k points before lie within 0.3 of the change
of the old median and the k after within 0.3 of the new (k = n/40, from 3 to 8;
fewer, but two, at an end of the series), and it is stated only when it is made
from one point to the next. A change over several points is none: told as
`about 2,495 from Oct 3` it named a value the series did not have that day. From
20 points on, `rise: +S from A (x) to B (x)` and `fall: −S …` give the largest
climb from a low to a later high and the largest drop from a high to a later low,
when a quarter of the range or more and not simply first to last. `crosses: A
above B from X` is a change of places that stayed for a twentieth of the points.
At most four of each, the largest steps and the longest-lasting crossings, in
time order; `crosses: 12 shorter changes of places are not listed` counts the
rest, so that four lines are not read as four crossings and no more.
Held by `causes.rs`.

A `rise:` or `fall:` line also says when one of its two values is not drawn at
its own height, because its column holds other values and it is more than an
eighth of a row from their mean: `; the chart does not show 43,020.45 apart: its
column holds 15 values`. An assistant should not quote a number to a reader as if
they could find it in the picture.

In the `--stats` of every kind, a value taken from the data is printed in full as
the file has it, a sum, total or difference exactly (float dust removed), and a
mean, percent, share or correlation to 6 significant digits at most. The mean
of a line is shorter: one decimal more than its values have, and four digits at
least.

A time in `--stats` is as fine as the data is dated and no finer: `1899`,
`2026-01`, a date, or a date and a time (`…T04:00`). Held by: `quiet.rs`.

On a time axis `--stats` also gives means by the calendar, so that "typical in
July" need not be read off the drawing: `high_c mean by month: Jan 17.3, …` when
the data cover 3 to 24 months with four values a month on average (with the year
when they span more than twelve), and `ppm mean by year: 1958 315.2, …` for
three years or more with four values a year: every year up to sixty, past that
every k-th so that the first and the last are in. Twelve at most was tried: of
every fourth year an assistant called a falling sunspot cycle "climbing again".
Held by `stats.rs`.

### The last look

A finished chart is read once more before it is printed (`trend/src/chart/eye/`),
from its own cells and from the rows, never by the code that drew or wrote it.
What fails is drawn again, or said again, in a better form:

- **Ink.** A tone that writes a name or a number, or marks a point, and has less
  than 3 to 1 against its ground is replaced everywhere by the nearest colour of
  its hue that has. Rules and the faint values behind a line of means stay quiet.
- **Tangle.** Where lines go to and fro through one another over a fifth of the
  plot (three tenths where there are two), all are drawn as means of whole periods: the shortest that can be followed, else a panel each. The
  headline then compares their averages.
- **Direction.** With `--better` and no `--lead`, a line that alone went the
  wrong way (a tenth or more, twice any other) is lit and told.
- **Turns.** A sentence that follows a line from its start to its end may not pass
  over a turn of more than a quarter of what the line spans.
- **One value.** Lines that jump are not ranked by where the last value fell.
- **A part of a whole.** A count beside the column it is a part of (`failures`,
  `runs`) is told as a share too, where the share puts another name first.

`--raw`, `--overlay` and `--lead` still settle what they name.
`trend/tests/eye/count.py` draws random questions and counts such faults with code
of its own.

## 6. Tried and rejected

The same data was drawn each way and composed with the terminal's own glyphs
(see `trend/gallery/README.md`). A fresh reader judged each on one question: is
this beautiful, read three values.

| Mark | Verdict |
| --- | --- |
| quadrant blocks (round one) | choppy: seams between rows |
| braille, per-cell colour | faint, reads as dust |
| sextants and octants | not drawable in this terminal |
| half blocks with antialiasing in 256 colours | muddy mosaic; no true colour to blend with |
| ribbon one row thick, shaded underside, glow bands | "muddy", "reads as several stacked series", "slabs" |
| eighth-block top edge down to the column's smallest value, soft fill | "broken Tetris", "ragged undersides", one series hides another |
| **box-drawing strokes in the series colour** | ranked first for several series; heights read the same as from blocks |
| fine line over a soft grey fill, three ways | "a misregistered print", "I don't know which to believe" |
| level pieces with no slants, uprights where needed | trusted, but "looks broken" |
| level pieces on lines that swing | "floating fragments"; stepped strokes preferred |
| braille dots two thick | dust, still; but against the line one dot thick 12 of 12 blind readers took it, and it is the line in colour since |
| splitting lines that share many rows into panels by itself | two readers kept the overlay in 7 of 8 votes: panels hide the gap between lines |
| quadrants or braille for scatter | striped blocks, or faint; one round dot a cell stays |
| area with a bright cap over a darker fill | "a bright cap of random height ... chipped teeth", two edges |
| row gradient inside the area | "looks like stacked series ... thresholds ... alarm" |
| area in greys with an accent on the peak | "bands imply meaning" |
| area in halftone dots | "rendering fault" |
| exact level pieces on one swinging series | "shattered"; 2 of 10 wanted it, 7 the solid area |
| **area in one calm tone** | ranked first for one series: "the top of the fill is the value" |
| the rule of a level drawn through cells that hold the area's partly filled top | it lifted the drawn value by up to half a row: exactness first |
| the larger of the two middle values as the median of a stroke's column | a drawn column was always a real value, but columns of two drew every column at its top; rejected |
| narrowing a plot to half its width for equal columns | a small chart in an empty card; kept only where 85% of the width stays |

Round one was judged in headless Chrome, where blocks fill the cell, so the seam
never showed there.

## 7. Limits

- Lines that swing are exact to the row, not finer. This was a choice: readers could not
  follow block marks. `--style block` is the exact one. It is the one place where
  drawing precision was given up for legibility, and why numbers are printed.
- The hairline and the 22 of 28 block height belong to the terminal. A top edge
  can sit up to 0.19 row lower on screen than its eighth says.
- No fresh reader answered "yes, beautiful". The verdict moved from "broken
  Tetris" to "handsome and calm", "clean and consistent", "a competent terminal
  tool". Every reader from round 3 on read three values correctly.
- A dense series shows one value per column. That is a choice of what to show,
  and the note states it.
- The rules of a level are broken where the top of an area crosses them.
- A slow wave can still pass as a change of level on a short series: in
  simulation a wave 1.4 spreads high over 100 values passed about a third of the
  time.
- The place of a change of level is uncertain: at 1.5 spreads it is within 3
  values of the true one in 88% of cases.
- Unlike columns are told apart only when there are two. Three unlike columns are
  still ranked.
- A period is known to be not over only from the clock.
- Counts over histogram bins appear only where they fit: a 3 digit count needs
  bins 5 cells wide or more.
- Tested in Apple Terminal (composed pictures, checked against real captures),
  Claude Code 2.1.357 in tmux with `--plugin-dir`, and Pi's shell escape. Herdr
  panes were not driven. With the Easel plugin also loaded, Easel's chart
  tool answered first.

## 8. Build

Rust, standard library only. A library returns a `Frame` (a grid of styled cells
and the scales used) and the binary prints it. Tests use both. The Python package
in this repository is separate.
