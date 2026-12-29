# trend

trend reads a CSV, TSV, Parquet, JSON, JSON lines or log file, also gzipped, and draws a chart
as terminal text or saves it as PNG or SVG. It is one Rust program that needs nothing beside it.

## Install

```sh
# from the repository root
cargo install --path trend --locked
```

## Command

```sh
trend [KIND] [FILE] [options]
```

With no KIND, trend picks one. With no FILE, it reads stdin. See `trend --help`;
`--version` prints the version. `-w N` or `--width N` sets the width (40 to 200
columns; else the terminal's, else 80) and `--height N` the height. `--where
COL=VAL` keeps only those rows (`COL!=VAL` the others; it may repeat). Two values
of one column mean either; `>=`, `<=`, `>` and `<` bound numbers and times.
`--na VALUE` names a code for missing, such as `-999` or `?` (it may repeat).

A `-y` can be worked out of two columns: `-y 'a/b'`, also `a*b`, `a+b`, `a-b`,
with a number on one side if wanted. A column that has that very name wins. A
ratio is kept to 6 significant digits. A row that cannot be worked out is a gap,
and a note counts such rows. With `--unit %` (or `percent`, `pct`) a column over
a column is times 100 and named so: `failures / runs, in percent`. A number on
one side is never scaled by the tool; write it yourself as `100*a/b`, `a/b*100`
or `a*100/b`. `--sum` on a ratio over rows that share a name is refused.
`tests/ratios.rs` and `tests/ids.rs` hold this.

A column nobody named is never added up. `heat -x A -y B` with no `-z` counts
the rows of each pair, unless each pair has one row: then the last number column
is its value, and a note names it. `bar` with no `-y`, where a name stands
on several rows, counts the rows, except that the one number column beside ids
is added up when its name says it holds counts (`count`, `n`, `hits`,
`*_total`). With no kind, a file whose only numbers are ids has its rows counted
per period, else per name. A column that is an id or a running number (by
a name such as `ticket_id`, `seq` or `#`, or by values that rise by one a row)
is not chosen as a value while another number column is there, and a line chart
also passes over a column that never changes, unless its name says it is a limit
or a goal (`slo_ms`, `target`, `max`); a note says what was left out.
Under a `-y` whose names repeat, the mean is drawn for a column that does not add
up (percents, ratios, rates, latencies, percentiles, levels) and the total for
the rest; `--mean` and `--sum` choose, and a note says which was done. An id
named with `-y` is counted, not added. `tests/ids.rs` holds this.

## Example

The examples here are run from `trend/`.

```sh
trend line gallery/data/revenue.tsv --title 'Revenue and cost' -w 72 --color never
```

```text
Revenue and cost
Jan 2024 – Dec 2026
revenue was 98% of cost in 2024, 113% in 2025, 102% in 2026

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
```

Under the subtitle is one sentence about the data. It is computed from all of the
data, not read off the drawing. `--no-summary` drops it. The notes under the chart
say what was done to fit the data in.

## What it reads

- **Dates** as people write them: `08/03/26` and `8/3/2026` (day or month
  first is decided from the whole column, else month first with a note),
  `10.04.2026` (day first), `28 May 2026`, `28-May-2026`, `May 2026`,
  `2026-W14`, `Q3 2026`. Seasons and fiscal years (`2011/12`, `2011-12`,
  `FY2025`) stay as written, in order. Flags take ISO dates whatever the file
  writes. A column named `time`, `clock`, `hour` or `uhrzeit` beside a date is
  joined to it where the hour matters.
- **Numbers** with a decimal comma where `;` or a tab separates the fields.
- **Logs** of `key=value` after a time: a column a key, and `event` for the
  bare words. `trend heat app.log` counts the lines by weekday and hour.
- **Nested JSON**: records that each hold an array of records become one row
  per inner record, with the outer fields repeated.

## Lines

A line is a joined stroke through its rows, each series in its own colour, on an
axis that starts near the lowest value. Nothing is averaged, split into panels or
marked unless a flag asks: `--auto`, `--facet COL`, `--mark auto`. Two
exceptions, and the chart says both: with several rows at each x and `-x` and
`-y` named, the line is their mean there (`--by COL` for a line each), and with
over 50 rows of a series to a column it is the mean of each day, week or longer
that fits (`--raw` for every row).

`--fine` draws lines of braille dots: every
dot column is joined to the next, so a line reads as one line, and it passes
through every value: a dot column that holds several is lit from the lowest to
the highest, however many it holds. Only a noisy series (see below) with more
than one and a half values to a column is drawn as the mean of each column. Alone on its plot it has the single
values as faint dots behind it, where any show; with several series `--stats`
says how far single values lie from what is drawn. Where two lines pass
through one cell, the cell holds the dots of both and has the colour of the one
with more dots there; lines that run together, even on the very same dots, take
turns by column, and a note names them.

A dot stands where the terminal draws it. The four dot rows of a braille cell are
not evenly spaced in Apple Terminal, and between one text row's dots and the
next's is a band with no dot. Each value goes to the dot drawn nearest to it,
measured from the rule of its tick.

In plain text several series are box-drawing strokes that differ by style (light,
heavy, double, dashed), drawn on the rows; a lone line that is calm and gentle
enough is placed inside the row, in steps finer than a row. `--style stroke` draws these strokes in colour too. The
`--stats` says how near the values a line is, at worst.

With `--auto`, one series on an axis that starts at zero is, in colour, an area where every
column holds one value at most: one tone from the value down to zero, placed to
an eighth of a row. Otherwise it is a line.
`--style stroke`, `area` or `block` picks the mark. `block` is finer than a stroke
and harder to follow.

An area asked for on more values than it has columns shows the mean in every
column, and says so. A stroke (plain text or `--style stroke`) over a calm series
runs through every value, and the note says `every one on the line`; else it
shows one value a column: the mean inside the rows, the median on them (the middle value, or half
way between the two middle ones of an even count), but a value the chart names
stands at its own height: a mark, the series' first and last value, its highest
and lowest. `--fine` draws braille dots, each dot column spanning its minimum to
maximum.

A noisy series is the exception: one whose steps up are followed by steps down
more often than chance has it (builds, latencies, anything scattered around a
level), with steps large enough to see on the plot, and at least one in four of
them going the other way from the one before, which a climb by uneven steps does
not. There a single value says little, so a lone series has none drawn at its
own height in a column of several, its end label gives no value, and the
sentence speaks of means. Several series on a plot are drawn alike, and where
one of them is noisy each still ends on its last value, which its label gives. A failed build at 69 s is then
no hole in the shape, and a failed last build no recovery. `--where
status=passed` leaves such rows out; the note says how many rows were kept.

Where the level of a noisy series changes once, the sentence says so, a mark
names the place and a rule stands at the mean of each part. `gallery/data/flow.csv` here is
one value a year:

```sh
trend line gallery/data/flow.csv -w 72 --height 20 --color never
```

```text
flow
1871 – 1970
flow averages 1,097 before 1899 and 841.5 from then on, 23% lower; high
1,306 in 1898, low 548 in 1944

                        level drops 23%, 1899
1,500 ·   ·   ·   ·   · ┊ ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·
                       ╭╮
      ─╮▁▁╭──╮╭─╮▁▁╭─╮╭╯│
1,000 ·╰──╯  ╰╯ │╭─╯ ╰╯ ╰╮·   ·   ·   · ╭──╮  · ╭╮·╭╮ ·╭─╮╭─╮ ╭╮  · ╭╮
                ╰╯      ╌╰─────────────╮│╌╌╰──╮╭╯│╭╯│╌╌│╌╰╯╌╰╮│╰────╯╰
                        ┊              ╰╯     ╰╯ ╰╯ ╰──╯     ╰╯
  500 ·   ·   ·   ·   · ┊ ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·
                        ┊
                        ┊
    0 ·   ·   ·   ·   · ┊ ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·
            ▏1880        ▏1900       │1920        │1940        │1960

100 points in 64 columns: column medians · rules: the mean before and
from 1899
```

A rule is broken where the cell holds the partly filled top of an area: that
cell is left as it is, so the data is never painted over. `--mark none` removes the mark and the rules. A change has
to be sure before it is told: in simulation fewer than 3 series of pure noise in
1,000 showed one, and a change of 1.5 spreads in 100 values was found 98 times in
100, within 3 values of its place 88 times. With no single change but two ends at
different levels, the sentence gives both: `averages 7.97 up to 1610 and 2.47
from 1765 on, 69% lower`. When neither is found, nothing is said about levels:
finding none does not show there is none. `tests/levels.rs` holds this.

With several series, two columns not known to share a unit are each told of
alone and never compared: the unit is shared by `--by` groups, by `--unit`, or by
a unit word, currency or percent sign the names and values have in common. Three
or more are not ranked either: the sentence says where each went. Where one series has a peak far above, or a
low far below, everything else, the sentence leads with it: `ap-south peaked at
7.71% on Dec 17, 06:00; no other series went above 0.79%; all three end between
0.45% and 0.64%`. In colour, when the other series then lie too close to tell
apart, they are drawn fainter, each still in a hue of its own up to six series
and in one grey from seven, and a note says so. `tests/stories.rs` and
`tests/quiet.rs` hold this.

A lone series with more points than columns, evenly spaced, drawn as an area or
a stroke, gets columns that hold the same number of points where the plot keeps
85% of its width or more: one column a point when there is room, else the same
number in each (for an area only when `--style area` asks for it). Where columns
show means, the note says so: `130 points in 65 columns: each column shows the
mean of its 2 values`.

## Distributions

A histogram says how many values there are, their median, and where half of them
lie (the quartiles, interpolated as numpy does). Where equal bins would put half
of all values or more in the first bin, or leave values off the chart, and all
values are above zero, the bins double in width and are drawn as rows with range,
count and share. No value is left out. `--log` asks for those rows, `--bins N`,
`--even` or `--linear` for equal bins. Where the largest 5% of the values hold
over half of a total that means something, the sentence says so. It speaks of two
groups only where next to nothing lies between them, with the counts: a dip
alone may be round numbers. From 2,000 values on a bin is as narrow as a column
of the plot. A long unit is said once in a
sentence. `--target N` is a limit: the sentence
leads with the share over it, and `--better higher` with the share under it.
With `--by` all groups have the same bins. `tests/requests_hist.rs` holds this.

Where doubling needs over 12 rows, or edges finer than the data, the edges are
1, 3, 10, 30, ... (else 1, 10, 100, ...), the end rows read `under 3` and
`10,000 and over`, and a note gives the smallest value.

The time between two columns of times is a value: `-y 'Delivered At-Placed At'`,
in the unit of `--unit` (s, min, h, days), else one that reads well. It is
averaged, not added.

With `--target` the bins past the limit keep the accent colour.

A histogram whose largest value lies on a bin edge counts it in the last bin
and says so, so the axis does not run past it.

## Scatters

An axis whose most is 100 times its least, and whose middle half would lie in
under 4% of a plain axis, gets a log scale by itself, and the
subtitle says so. Distributions follow the same rule. Not so for values from 0 to 1 that reach past 0.5: scores and
shares keep a plain axis, here and in the distributions and `range`, until
`--log` is given. `--log` asks for one on the crowded axes, else on those that
span a factor of 10; `--logx` and `--logy` force one, `--linear` none. Where the
rows have names (the one text column with a different value in each that holds
neither ids nor codes such as `L325`, or `--label COL`),
the points furthest above and below the straight line of best fit are named;
`--stats` prints the line and the distances.

The key of `--by` runs in the order of the names where they have one (0 to 9,
Mon to Sun), else from the largest group. Groups 9 to 16 take the eight colours
again with hollow dots, `○` in the key; past 16 the rest share one grey and a note
says how many. Plain text has no colours to tell groups apart.

`--by` gives each group a colour on one plot. With `--facet` 2 to 4 groups each has a small panel on shared scales, and the
sentence gives the slope of a straight-line fit for each, per a round step of x
(`falls about 1,400 per 20,000 km`), or `hardly changes` for a flat one.
Where 5,000 points or more fill the plot, the number in each cell is drawn as by
`trend density`, and a note says so; `--raw` draws the dots. The points named in the sentence are named beside their dots, else
the dot takes a digit that a line under the plot spells out.

With no `-y` and no `-z` a heat map over times counts the rows.
A heat map of a value over times (`heat FILE -x TIME -z VALUE`) folds it onto
weekday and hour: a cell is the plain mean of its rows, or with `--sum` their
total. A column at the right gives each row's total or mean, and a line
under the grid the three highest cells, where they fit. A time with no `-y` is always folded, and an id column is no axis
unless named. Wherever a cell holds several rows the subtitle says average or total.

## What the sentence answers

A calm series with more than one turn of at least a quarter of its range is
told as its path, each turn marked: `rose from 2.03 in Jan 2016 to 2.96 in May
2018, fell to 1.77 in Apr 2020 and ended at 3.32`. At most two turns are named,
each the furthest value the series reached since the one before it.

Two series of one unit that cross or run close are told by their relation:
`opened was above closed in 7 of 15 weeks, most on Nov 9 (131 against 69);
closed ends above opened, 79 against 61; closed was 99% of opened: 1,007 against
1,015`.
Totals only for counts of what happens in a period. Three or more are told by
who ends highest and lowest, and by a low reached on the way.

`--index` draws several series (`--by`, or `-y a,b`) as percent change since
each began, and `--since X` since the level before X. Where the series jump
about, that level is the mean of the 12 rows before X (of days, the week before)
and the change at the end is of the mean of the last 4 rows (the last week);
where they wander calmly, as prices do, it is the row at X, or the one before
where the step into X is already a big one. The subtitle says which. A series
that starts later is measured from its first row, and a note says so. Every row
is drawn, with a rule at X; a series of more rows than twice the columns is
drawn as means that never run across X or a mark. `--from` narrows. End labels
give a value and its change against that level: the last value, or, where the
change at the end is of a mean, that mean (`Kettle & Co Cafe £5,181 -2.3%`), so
that it need not be the line's last point. The sentence has the real values, and
`--stats` the first, last, change, lowest and highest of every series. With a
later `--mark` to end what began at X (`--mark '2026-06-08=works start' --mark
'2026-08-31=works end'`), the sentence tells both halves: who fell furthest
below the level before X during it, where that one is now, and who is still
furthest under. Asked for the falls (`--lead lowest`, `--better lower`) or the
peaks (`--lead highest`), where a series went at least twice as far as where it
ends, the sentence leads with how far and when. A series that starts at zero or
below is an error. Where one change is over four times the others' and a series
rises by over 300%, the axis goes by ratios (equal steps for equal factors:
-50%, 0%, +100%, +300%) and the subtitle says `ratio scale`. Without `--since`,
where the values are counts of things, a series at least twice the next is
named as the largest if the sentence has not named it.

Two to four `-y` columns that do not share a scale (without `--unit`, headers
that name their measure at the end, as `asleep_min` and `sleep_score` or
`weight (kg)`, that do not end alike and give other units or have medians more
than four times apart) are drawn as panels, one above the other over one time axis, each as its column
would be alone but without the single dots, with a sentence apiece, the clear
changes first. Columns one of which is the others added up stay on one axis;
more than four unlike columns are an error.

`--lead highest|lowest` puts the series that ends so first: in the first colour,
the others quiet (fainter hues up to six series, grey beyond), and first in the
sentence; on an indexed chart a series the sentence also names for its fall
keeps its colour. `--better higher|lower` says which
way is good: without `--lead` the best series leads (past three series the
colours stay).

Where several rows share a time and nothing splits them, the line is the mean
of each day (of each moment, or of a longer period, so that it has at most 100
points). Its sentence is told from the rows themselves: with a `--mark`, the
mean before and since, and the last two weeks where they differ; without one,
the first whole period against the last. With `--target N` the sentence adds the
share of rows past N, on each side of the mark where there is one. A note that comes three times or more in its column is
a tag and no mark.

`--due DATE` with `--target N` gives the goal a date (add `--cumulative` where
the rows are amounts to be added up):
the even pace from the first row to N at DATE is drawn as a dashed line, the
pace of the last 30 days is carried on to DATE in the series' colour with the
value it comes to at its end, and the
sentence says where the rate of the last 30 days lands by then, what it is short
of, or that it is on track. Where those days hold under 4 rows, the last 8 give
the rate. Where the rate since the first row lands more than a tenth of the
remaining gap from it, both are said.

With `--auto`, a lone series of 60 rows or more that goes to and fro by more than half of what
its periods differ by is drawn as period means, and its change is told from the
first whole period to the last, never from two single rows. A period at either
end that holds under half the usual rows is left out. A series under 30
rows with one value 30% or more under both neighbours is told by that fall, where
it ends within a quarter of the level before it; else by its change, with the
low named after.

Behind a line of means every single reading is on the axis where that stretches
it by no more than a third; readings further out are left off and counted in the
note.

`--target N` draws a rule at N and, for one series, says where it stands:
`at 414.8 of 500 GB (83%); grew 1.21 GB a day over the last 30 days; at that
rate 500 is reached around Mar 4, 2027`. The rate is the least-squares slope
over the last 30 rows, or the last third where there are fewer than 90; a date
is given only while the series is under N and rising. A series that is not
climbing or falling steadily towards N has N as a limit instead: `above -80 for
2 h 30 min, from 08:20 to 10:50; highest -50 …`, on the side of N where fewer
rows lie.

A level that has been refilled (a single step over 5 times the usual one, away
from N), so that the series as a whole is not on its way there, but has run
straight towards N over the 10 rows or more since, is told by
where it lands: `it reaches 250 L between Mar 17, 2027 and Apr 4, 2027, at 12.1 L
a day (the last 30 days) or 9.9 L a day (since the refill on Oct 12); now 1,266
L`. One date is given where the two rates lie within a fifth of each other. The
x axis runs on to the landing, with a dashed continuation, where that no more
than doubles the span drawn.

A step the tool finds that way has one label, with its size and date
(`+10,350 kg, Nov 9`), where only bare values would stand there.

The target is a tick of the y axis, on the row of its rule, and no other tick
stands on that row or the next.

`--cumulative` draws the running total of y in time order (with `--by`, one
per group). With `--target`, rows that start in the first 14 days of a year and
end in it make N the goal of the year: the even pace is drawn as a dashed line
to Dec 31, and the sentence says what is short, how many days are left, the
rate of the last 30 days and since when the total has been behind the pace.
`--stats` gives the total of each calendar month.

Two flows counted or totalled per period (`opened` and `closed`, `Intake` and
`Adoption`, any two groups counted by `--per`) are told by their balance:
`Adoption was 91% of Intake over the 23 months: 1,191 against 1,311; in the last
6 months 73%; widest gap in Aug 2026: Intake 78 against Adoption 53`. The
leaving one is told as a share of the arriving one where the names say which is
which, else the smaller of the larger.

Two flows of one unit over two calendar years or more are told by what one
covered of the other each year, and drawn as the means of 12 to 30 periods. A
lasting step the sentence tells is a jump in that line: the period holding it
is split at its date. A
series that is the others added up is told as one series. A target crossed in
more than 10 stretches is a level the series keeps to: it is drawn and not told.

Told by its first and last whole periods, such a change is clear where their
means lie twice the standard error of the single rows apart and the periods in
between move the same way (rank correlation with time of 0.5 or more); or where
the straight line through all the rows has a slope over three standard errors
from none, the same way (and still over two without the first period's rows, or
without the last's, so that a dip at one end is no drift).
A series that jumps is said to have risen or fallen only when the means of its
two ends lie twice their standard error apart or more; else `no clear change:
49.89 in the first 8 weeks, 49.91 in the last 8`. With `--better` the change is
said to be better or worse. `--mark X` or `X=LABEL` gives the means
before X and from X on. A series that repeats every week, day or year says when
it peaks (`highest on Mondays`), and `--stats` lists the mean of each.

```sh
trend line stocks.csv -y price --by symbol --index --unit '$'
```

## Log scale

`--log` asks for a log scale. With several series on one plot, trend also picks one
by itself when the lowest would lie flat on a linear axis and varies (its largest
value at least 1.5 times its smallest). It says so, and `--linear` forces
linear. The notes under a chart say what was done to the data; advice that names
a flag is in `--stats`, as `hint:` lines.

```sh
trend line gallery/data/latency.csv --title 'API latency' --unit ms -w 72 --color never
```

```text
API latency
Dec 14 – Dec 20, 2026 · ms · log scale
p99 peaked at 2,743; no other series went above 789.1; all three end
between 16.8 and 338.8

                               p99 peak 2,743 ms, Dec 17, 11:00
10k ·   ·   ·   ·   ·   ·   ·  ┊·   ·   ·   ·   ·   ·   ·
                               ┊
                               ┊
                              ╔═╗
                              ║ ║
 1k ·   ·   ·   ·   ·   ·   · ║ ╚╗  ·  ╔═╗  ·   ·   ·   ·
       ╔══╗    ╔═╗     ╔══╗   ║  ║     ║ ║    ╔══╗     ╔═╗
      ╔╝  ║╔═══╝ ╚╗ ╔╗╔╝  ║ ╔╗┏━┓╚╗ ╔══╝ ╚╗╔╗ ║  ╚═══╗╔╝ ╚═  ═ p99 338.8
    ══╝   ╚╝      ╚═╝╚╝   ╚═╝╚┃ ┃ ╚═╝  ┏┓ ╚╝╚═╝      ╚╝
       ┏━━┓    ┏━━┓    ┏━━┓   ┃ ┗━┓   ┏┛┗┓    ┏━┓      ┏┓
100 ━━━┛· ┗━━━━┛· ┗━━━━┛· ┗━━━┛ · ┗━━━┛ ·┗━━━━┛ ┗━━━━━━┛┗━━  ━ p95 81.3


       ╭──╮    ╭──╮   ╭───╮   ╭──╮    ╭──╮    ╭──╮    ╭──╮
    ───╯  ╰────╯  ╰───╯   ╰───╯  ╰────╯  ╰────╯  ╰────╯  ╰─  ─ p50 16.8
 10 ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·
    ▏14     ▏15     ▏16    │17     │18     │19     ▏20
     Dec 2026

log scale, because p50_ms would lie flat on a linear one · 168 points
each in 55 columns: each column shows the median of its values, but each
series' last value and 1 marked value stand at their own height
```

## A close race

Running totals (none ever goes down) whose first two keep within a row of each
other while the lead changes are drawn as each one's distance behind the leader.
`--gap` asks for that view for any lines, `--no-gap` keeps the plain lines.
`--stats` still gives each series' own numbers.

A running total with no row at an x stands where it stood: a team with a day
off keeps its wins and its place, and the note says so. A line that is no total
is not guessed at: an x where it has no value is left out and counted.

## Jumpy series

All of this is what `--auto` does; without it every row is drawn.

Two or more series on one plot are drawn by one rule. Where jumpy lines run
over each other (a pair changes places four times or more) and each series has
at most 240 values, every line is the mean of whole periods instead (7 days, 24
hours, 12 months or 3, else the smallest block that calms them), counted from
the first row; the subtitle, a note and the sentence say so, and `--stats` keeps
the raw figures beside the means. A lone peak or dip, or a series that calls for
a log scale, is never averaged. The width of the chart has no part in it.
`--raw` draws every single value.

One jumpy series of more than 40 values is drawn the same way, as the mean of
each week, month, quarter or year (hour or day for finer times), with the single
values as faint dots behind. Its sentence tells a lasting step, dated to the
day, or else how its two ends compare.

Several `--by` series of events at uneven times, each of more than 40 rows, where
one jumps, are drawn as one value per period for all (the median where the values
are skewed), and a step that two or more share is told once: `all 3 rose on Dec
11: api-3 from about 104 to about 247, ...`. A text column filled on only a few rows
(notes, versions) is drawn as marks, unless `--mark none`.

## Panels

`--by` series share one plot. Of more than eight the eight highest are drawn and a
note names the rest. `--facet COL` gives each a small panel
on shared scales, `--free` its own scale.

```sh
trend line gallery/data/regions.csv -x month -y sales --by region
trend line gallery/data/regions.csv -x month -y sales --facet region
trend line gallery/data/regions.csv -x month -y sales --facet region --free
```

## Themes

`--theme ember` (dark, the default), `ink` (quiet dark) or `paper` (light). `dark`
and `light` still work. Colour output is a painted card in xterm-256 colours.
On a terminal the output is colour; in a pipe it is plain text. `--color always`
or `never` overrides. `--format text`, `ansi`, `runs` or `live` picks the output itself:
plain text, colour codes, coloured runs as JSON, or, for the chats, what lies under
each cell of the chart as JSON.

## Kinds

```sh
trend line gallery/data/revenue.tsv
trend bar gallery/data/endpoints.csv -x endpoint -y p95_ms --unit ms
trend hist gallery/data/scores.csv -y score
trend scatter gallery/data/ads.csv -x spend -y revenue
trend heat gallery/data/commits.csv -x hour -y weekday -z commits
trend spark gallery/data/metrics.csv
```

The others: `change` (before and after per name), `range` (the spread per name),
`timeline` (what ran when) and `checks` (pass or fail, run after run).

`fit` draws a least-squares line through one number against another, on linear
axes: `trend fit gallery/data/ads.csv -x spend -y revenue`.
A scatter is read against a line with `--target`: `--target 0` for residuals,
`--target x` for y = x, as for predicted against actual. The sentence counts the
points on each side. `trend line roc.csv -x fpr --target x` is a ROC curve with
its diagonal. On log axes the line still goes through equal values.
`qq` sets one column of numbers against the quantiles of a normal, with a line
through the quartiles: `trend qq gallery/data/commute.csv -y minutes`.

`overview` is the first look at a file: a line per column with its type, the
percent missing, a small histogram with low, median and high, or the top three
names, and two charts to try next: `trend overview gallery/data/cars.csv`. A file
passed alone gets it where no one chart fits its columns (that was an error
before, exit code 2). `-y a,b` keeps some columns, `--top N` shows more than 30.

How values are spread, per name with `-x`: `violin` (the density), `ridge` (one
hill behind the other), `box` (quartiles and whiskers), `swarm` (every value a
dot) and `ecdf` (the percent at or below each value).

For two numeric columns (or time on x), `trend density FILE -x X -y Y --by GROUP`
shows a labelled panel per group with shared axes and one count key. `--top N`
limits the panels; the chart counts the groups left out and their points, and names
the largest four.

`trend pairs FILE -y a,b,c` is a scatterplot matrix of two to four columns of
numbers, in the order named: a scatter of every pair under the diagonal, how each
column is spread on it. A column keeps one domain, that of all its values. A
scatter uses the rows that hold both its columns, and says how many. It never picks
columns by itself, and says which width it needs where there is too little.

`trend survival FILE -x TIME -y EVENT` draws the share still without an event, by
the Kaplan–Meier estimate. `-x` is the time that passed for a row, a number of 0 or
more; `--unit` says in what (`days`). `-y` is `1` where the event came (failed) and
`0` where the row was last seen without it (censored). A censored row counts among
those at risk until then, is marked `+`, and never lowers the curve; at a tied time
the fall is worked out before anyone is taken away. Rows with a blank cell are left
out and counted; any other code and a time below zero are refused. `--by` gives each
group its own curve on shared axes, four or `--top N` of them, the largest, and says
what is not drawn. `--stats` lists those at risk, the events, the censored and the
estimate at each time, or past 40 times at the first 40 with an event. No confidence
band is drawn and no test is made.

```sh
trend pairs gallery/data/homes.csv -y sqft,age_years,price_k
trend survival gallery/data/drives.csv -x days -y failed --by model --unit days
```

```sh
trend bar gallery/data/endpoints.csv -x endpoint -y p95_ms --unit ms -w 72 --color never
```

```text
p95_ms by endpoint
ms · largest first
POST /v1/reports/export is highest at 2,875 ms; POST /v1/payments is
next at 1,240

POST /v1/reports/export  █████████████████████████████████████████ 2,875
      POST /v1/payments  █████████████████▋ 1,240
         GET /v1/search  █████████████ 912
        POST /v1/orders  █████▌ 388
      POST /v1/sessions  ██ 143
    GET /v1/orders/{id}  █▌ 107
       GET /v1/products  █▍ 96
          GET /v1/users  █▎ 84
           PUT /v1/cart  █ 74
     GET /v1/users/{id}  ▉ 61
    DELETE /v1/sessions  ▌ 39
           GET /healthz  ▏ 3
```

A histogram's bins are a whole number of the data's own steps wide, so
ratings in tenths never get bins of 0.25. A count stands over every bin where
each fits with a blank on both sides; else the fullest bin alone is named, `peak
65, 70–75`. `tests/binsteps.rs` and `tests/hists.rs` hold this.

`-y COL=VALUE` (bar only) is the percent of each name's rows where COL is VALUE:
`trend bar answers.csv -x topic -y correct=no`. Each bar has its counts beside it
(`19 of 86`) in a column, the subtitle says `percent of rows where ...`, and over
months (`--per month`) the sentence tells the change in points; `--per weekday`
and `--per hour` work too. A text column that is filled only in the matched rows (the
reasons) is counted in a note: `reason, where passed is no: oom 28, timeout 23`.

Names that repeat are averaged under `--better`, and so is a column of durations
or times taken (`_ms`, `_min`, `duration`, `--unit min`); `--sum` still adds. A
total over groups where one holds twice the rows of another says that more rows
make a longer bar. A `--target` column with one value per name is that name's
target, counted once; the sentence says who is over, furthest first.

`-y A/B` over names (or periods) that repeat is the sum of A over the sum of B,
so a day of few rows weighs as little as it is, and the sentence gives both
sums (`68 of 340`); `--mean` takes the mean of the row ratios instead. Where
every amount of money is negative, bars show sizes, the signs are kept and the
sentence says `largest`. Money under 100,000 is written whole. A column named
`year`, or such as `Fiscal Year`, is read as years.

`trend change` draws how far each name moved: a bar right or left of a line of
no change, in percent (in amounts where a value before is zero or below), with
both values beside it. With a `--unit` and values of one size it draws the
difference in that unit, with the percent in a column; percentages (`--unit %`)
differ in points. `--levels` draws both values on one axis instead.

`bar` also counts rows per period: `trend bar FILE -x TIME --per
day|week|month|quarter|year`. A table with a column of times and no column of
numbers needs no kind. `gallery/data/issues.csv` here has a date and a title a row:

```sh
trend bar gallery/data/issues.csv -x opened --per quarter -w 72 --color never
```

```text
rows per quarter
13.7 rows a quarter over the last 3 whole quarters, 13 over the 3
before: 5.1% more; most 18 in Q4 2025; 104 rows in 8 quarters; Q4 2026
is not over

                          18
                         █████    15              14
  13              13     █████   ▅▅▅▅▅    12     ▂▂▂▂▂
 ▆▆▆▆▆           ▆▆▆▆▆   █████   █████   ▃▃▃▃▃   █████    11
 █████     8     █████   █████   █████   █████   █████   ▇▇▇▇▇
 █████   ▄▄▄▄▄   █████   █████   █████   █████   █████   █████
 █████   █████   █████   █████   █████   █████   █████   █████
 █████   █████   █████   █████   █████   █████   █████   █████
▁█████▁▁▁█████▁▁▁█████▁▁▁█████▁▁▁█████▁▁▁█████▁▁▁█████▁▁▁█████
  Q1      Q2      Q3      Q4      Q1      Q2      Q3      Q4
  2025                            2026

the first quarter holds 51 days (13 rows) and the last quarter holds 78
days (11 rows)
```

A first or last period that the rows do not fill is named with what it holds,
and the rate is over the whole periods only. Weeks run from Monday, as a note
says. This was drawn with `TREND_NOW=2026-12-24`, which sets the day trend takes for
today: a period that holds today `is not over` and is not ranked lowest. Bars
that share the largest or smallest value are said as a tie, by name when two or
three do, else by count. `tests/periods.rs` holds this.

With `-y COL` each bar is the mean of COL over the rows of its period, and
`--sum` makes it the total. `--per decade` also works; a column of whole years
named `year` or `yr` is read as times. The subtitle says what a bar is (`mean
of deaths per decade`) and a note how many rows it holds (`each decade holds 10
years; the 1900s hold 9 and the 2010s 8 (rows run to 2017)`). The sentence
tells the change from the first period to the last, then the highest and the
lowest: `deaths fell 89% from 499,761 in the 1900s to 56,869 in the 2010s (8
years); the highest was 872,629 in the 1920s, the lowest 52,761 in the 1990s`. Bars are
never scaled to thousands: they stand upright where every whole figure fits, and
lie in rows where one does not. A period with no value is `–`. A first or last
period that the rows do not reach the end of says how many it holds, and its
total is compared with none.

```sh
trend bar deaths.csv -x year -y deaths --per decade
```

Without `--unit`, the subtitle of a bar chart names the value column, with
spaces for underscores, and the sentence gives the bare value. Five-digit values
are written whole (`18,420`) where they fit. An amount of money of 1 or more that is
not scaled to millions has two decimals or none (`$408.30`, `$408`). A unit that begins with `%` is written against the
number (`20.21%`), and words after the sign (`--unit '%of staff'`) go to the
subtitle. A `--unit` with the word `per`
(`insects per plot`) says each value is one row's worth, so rows that share a
name are averaged.

## The end a question asks about

`--lead highest|lowest` and `--better higher|lower` are accepted on every kind.
They shape bar, change and range charts, lines with several series (above) and a
histogram's `--target`. On bars the leading end is `--lead`, else the good end of `--better`, else
the highest. It goes first (names with an order of their own keep it), is lit
and leads the sentence, which says `highest` or `lowest`, or with `--better`
`best` or `worst`:

```sh
trend bar sprays.csv -y insects --better lower --unit 'insects per plot'
```

The sentence names the next one, and says that some `stand apart` from the rest
where one gap between sorted values is at least 40% of the range, three times the
next gap, with two or more names on both sides and five or more in all. Two bars
are told with their difference. Counted rows are told as `187 of 635 rows`,
`--share` (each bar as its percent of the total) as `rent takes 38% of the total;
the top three 71%`, a rate of two
count columns with its counts (`38 of 260`; a name with under 20 is noted), and
`--target N` as `3 of 8 are over the limit of 500: api, web, batch`. More than 20
names with no order, and no `--top`, draw the 12 leading bars and one row for
`the other 39`: their total where the values add up, else their lowest and
highest. A `change` chart orders by how far each moved that way: `7 of 10
improved; checkout most, 412 to 255 ms (157 ms less)`. A long list
whose values add up also says `the 12 shown hold 42% of the total`.
`tests/requests_bars.rs` holds this.

Bars whose names have no order of their own are drawn largest first; `--sort`
does that whatever the names are, `--as-is` keeps the file's order, and `--top N`
sets how many are drawn. `--order Fair,Good,'Very Good'` puts those names first, as
listed, and the rest after them in the order they had. It works for bars, hist, box,
violin, ridge, swarm, ecdf, the rows of a heat map and the key and panels of a
scatter; a name the data lacks is an error that lists the real ones. `--as-is`
works for the distributions too.

`--ci` on bars of means adds the 95% t interval of each: a whisker over the end of
the bar and `2.735 ± 0.491` for its value. On lines with several rows at an x it
draws the mean at each x with its interval as a faint band. Without `--ci` such
lines are drawn as before, through every row. Under 3 rows there is no interval,
and a note says so. A note says which intervals overlap and nothing about what that
proves; `--stats` lists the ends.

A `heat` axis of weekdays or months reads Monday or January first; `trend heat
--as-is` keeps the order the text comes in.

## Which option is best

`trend range FILE -x NAME -y COL` draws, where any name has under 100 values or
with `--lead`/`--better`, the typical value (`●`, the median) of each name, a
thick part for the middle half of its values and a thin line from the lowest to
the highest, ordered by the median. The columns give the median, the mean, the
middle half and the count, and the sentence the leader's typical value, its lead
over the next and its middle half; where the leader has a long tail it adds `but
6 of its 46 values lie under 80, far below the rest`. Names with 100 values or more each, and no question flag, keep
p50, p95 and p99. `--stats` gives both kinds of numbers.

## Weekdays and hours

`trend bar FILE -x TIME --by COL --per P` (or `line`; P is `day` to `year`) draws the rows of each
group counted in each period as lines, and `-y COL --sum` their totals: at most
six lines, the smaller groups together as `other`. A first or last period that
the rows do not reach (short by more than a tenth of it, or a week) is left out,
and a note says so.

`trend bar FILE -x TIME --per weekday` (Monday first) and `--per hour` (hour of
the day; times written as text such as `07:00` will do beside a column of dates)
show the rows on an average day of each, over every day the file spans, days
with no rows counted as zero. With `-y COL --sum` a bar is the day's total,
averaged the same way; with `-y COL` alone it is the mean of COL over the rows.
`--tz` applies to times that carry a zone.

## Values close together

Where the smallest of three or more values is at least 90% of the largest, bars
from zero would all look alike, so each name gets a dot on an axis of its own,
and the subtitle says `axis from 98.5 to 100, not from zero`. `--bars` draws
bars from zero instead. Counts of rows, shares, rates from `COL=VALUE` and
charts with `--target` are always bars.

A scatter with r of 0.3 or more says the mean of y at both ends of x, over the
fifth of the points lowest in x and the fifth highest, at least three each,
points that share an x kept together: `volume_ft3 averages 14.28 over the 6 points
with girth_in up to 10.8, and 58.15 over the 6 from 17.3 up`. `tests/ids.rs` holds
this.

A computed `-y` works here too; a ratio with one row a name shows both of its
columns at the right:

```sh
trend bar gallery/data/budget.csv -x team -y actual/budget -w 72 --color never
```

```text
actual / budget by team
actual / budget · largest first
Growth is highest at 1.45; Platform is next at 1.18

                                                         actual   budget
  Growth  ███████████████████████████████████████ 1.45  174,000  120,000
Platform  ███████████████████████████████▋ 1.18         412,000  350,000
 Support  ████████████████████████████▊ 1.07             64,200   60,000
  Design  ██████████████████████████▏ 0.97               87,500   90,000
    Data  █████████████████████████▉ 0.96               288,000  300,000
  Mobile  █████████████████████████▏ 0.94               196,500  210,000
Security  ██████████████████▉ 0.70                       98,000  140,000
Research  ██████████████▊ 0.55                           41,000   75,000
```

## Save a picture

`trend line gallery/data/revenue.tsv --theme paper --out revenue.svg` saves the
same chart alongside its terminal output. Use `.svg` for scalable text and
marks in documents, or `.png` for slides and messages. Pick a new path: trend
won't overwrite a file. PNGs render without an external charting program.

Parquet files are read by signature, even without `.parquet` in the filename.
Flat tables support nulls, dictionary encoding, dates and timestamps, with
uncompressed, Snappy, Zstandard, gzip and LZ4 pages. Nested fields and binary
cells are reported as unsupported rather than shown as misleading values.

## Explore

`trend explore FILE`, with any kind and options, opens the same chart full screen
(macOS and Linux). The cross moves with the arrows or the mouse and the line below
reads out the rows it is on.

| Key | What it does |
|---|---|
| `+` `-`, wheel | zoom; `[` `]`, shift and arrows, or a drag along the x axis move the window |
| `space`, move, `space`, or drag | pick a range: count, mean, median, spread |
| `enter`, `w` | zoom to the picked rows, or write them to a CSV; a file that exists is asked about first |
| `k` `x` `y` `g` `l` `f` | change the kind, x, y, group, log scale; filter a column |
| `u` `U` `r` | undo, redo, back to the start |
| `c` | copy the `trend` command that draws this chart |
| `p` `P` | save the displayed chart to `chart.png` or `chart.svg` (numbered if taken) |
| `q` | leave: the still chart and its command stay in the terminal |

Without a terminal it draws the still chart and says so. `line`, `scatter`, `bar`,
`hist`, `violin`, `box`, `swarm`, `ridge`, `density`, `calendar`, `heat`, `candle`,
`waterfall`, `treemap` and `bump` read out their rows, `ecdf` its counts and `corr` its pairs;
in a calendar a range runs from day to day. A range of tiles is whole tiles, each row once. Left and right turn a `surface`. Other
kinds, and forms that cannot say which rows lie under a cell, say that. A new kind gives its read-out with one call, described in `src/under.rs`; marks that know their rows one by one use `src/hits.rs`.
`tests/explore.rs` holds this.

## Tail, compare, annotate

`--from X` and `--to X`, either or both, keep only rows with x in that range,
ends included, before anything is computed: `--from 1950 --to 1959` on monthly
dates keeps 1950-01 to 1959-12. X is a number, or a time given to the year,
month (`1950-03`), quarter (`1950Q2`) or day, meaning all of it. A note counts
the rows kept: `rows from 1950 to 1959 only: 120 of 144`.

Without `--tz`, times that all carry the same offset are shown in it, named in
the subtitle (`UTC−06:00`); times whose offsets differ are shown in `UTC`.

```sh
trend train.log --follow
tail -n 500 app.log | trend --last 100
trend line after.csv --vs before.csv
trend line stock.csv -x date -y close --mark max --mark 2026-03-02=launch
```

- The first reads `key=value` pairs from a log and redraws as the file grows.
  It needs a terminal. `--every SECS` sets how often.
- The second draws only the last 100 rows of what it is given.
- The third draws both files as `now` and `before`, and says how their means differ.
- The last labels places above the plot. `--mark` takes an x value, `X=LABEL`,
  `max`, `min`, `last` or `jump`, up to six. With one series and a marked x, the
  sentence compares the mean before and after it.
- A line of one series of up to 15 points (years, months, seasons, quarters,
  weeks) is drawn as upright columns with every value on them, under the line
  chart's sentence; `--mark` and a column of notes are labels over their columns.
  `--style` keeps the line. Seasons, quarters (`Q3 2025`) and weeks (`2026-W14`)
  stay in their order, labelled from what is written.
- Bars over periods take one `--mark DATE=LABEL`: a rule at that date, and the
  sentence compares the whole periods before it with those from then on. A
  period with no rows among full ones is `–`, is left out of those rates, and a
  note says so.

With no `--mark`, trend may set a note of its own: a change of level, a lone
peak, and for one series a lone low, as an outage is (below). One, two or three
lasting steps of a calm series, each made from one row to the next, are marked with the exact change between
the two rows, the day and, where the file has one column of ids (a commit, a
release), the id of the first row at the new level: `+188.6 KB, Nov 5 ·
563165b`. The sentence then leads with them (`kb_gzip jumped 188.6 KB on Nov 5
and fell 143.3 KB on Nov 26; ends at 501.2 KB`) and `--stats` gives each step
with both rows, and the level before and after where every value of those
stretches lies within a tenth of the step of it. A change over several rows is no
step: no day is the one it happened on.

A lone, evenly spaced series that repeats gets `; repeats about every 10 years`
at the end of its sentence and a `cycle:` line in `--stats` with the
autocorrelation at that lag and at half of it. It is said only where the data
holds four periods or more, the autocorrelation of the detrended values is 0.47
or more after a clear trough, and the raw values fall and rise again in three
of four periods; stairs, drifts and noise are not called cycles (no more than 1
in 100 of generated series of each kind, `tests/cycles.rs`).

```sh
trend line gallery/data/outage.csv -w 72 --height 18 --color never
```

```text
rps
00:00 – 23:45, Dec 9, 2026
rps fell 94% from 558 at 05:45 to 35 at 13:30, then rose to 408 by 23:45

                                       low 35, 13:30
600 ·   ·   ·   · ╭───╮╷·   ·   ·   ·  ┊·   ·   ·   ·   ·   ·   ·
      ╭╮╭─────────╯   ╰┴────────╮      ┊
400 ──╯╰╯   ·   ·   ·   ·   ·   ╰──────╮·   ·   ·   ·   ·   · ╭────  408
                                       │ ╭─────╮╭╮╭───────────╯
200 ·   ·   ·   ·   ·   ·   ·   ·   ·  │·│  ·  ╰╯╰╯ ·   ·   ·   ·
                                       │ │
  0 ·   ·   ·   ·   ·   ·   ·   ·   ·  ╰─╯  ·   ·   ·   ·   ·   ·
    ▏00:00          ▏06:00          ▏12:00         │18:00
     Dec 9, 2026

96 points in 63 columns: every one on the line
```


```sh
trend line gallery/data/stock.csv -x date -y close --mark max --mark 2026-03-02=launch -w 72 --color never
```

```text
close
Dec 23, 2021 – Dec 22, 2026
averaged 178.9 before Mar 2, 2026 (launch) and 383.9 from then on: 115%
higher

                                                  max 417.3, Jun 3, 2026
                                                      launch
500 ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   · ┊ · ┊ ·   ·
                                                      ┊   ┊
                                                      ┊  ╷╷    ╷
400 ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   · ┊ ╭┴┴╮·╭─┴╮
                                                      ┊╷│  ╰─╯  ╰  354.7
                                                    ╷╷╭┴╯
300 ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ╭╮╷╭┼┴╯ ·   ·   ·
                                              ╭┬╯╰┴╯╵ ┊
                                       ╷╷  ╷ ╭╯╵      ┊
200 ·   ·   ·   ·   ·   ·   · ╷╷╷╭────┬┴┴──┴─╯  ·   · ┊ ·   ·   ·
                        ╭┬┬╮╭─┴┴┴╯    ╵               ┊
    ─────────╮ ╷╷    ╭──╯╵╵╰╯                         ┊
100 ·   ·   ·╰─┴┴────╯  ·   ·   ·   ·   ·   ·   ·   · ┊ ·   ·   ·
                                                      ┊
                                                      ┊
  0 ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   ·   · ┊ ·   ·   ·
    │Jan  │Jul  │Jan  │Jul  │Jan   ▏Jul  ▏Jan  ▏Jul  ▏Jan  ▏Jul
     2022        2023        2024         2025        2026

1,304 points in 61 columns: every one on the line
```

## Accuracy

- A stroke is within half a row of its value, a line of dots through its values
  within about a quarter of a row. `--stats` gives the true farthest distance.
  Exact numbers are in the end labels and in `--stats`.
- `--stats` prints a value from the data in full, as the file has it, sums and
  differences exactly, and means, percents, shares and correlations to 6
  significant digits at most (the mean of a line: one decimal more than its
  values have).
- An area or histogram top is placed to an eighth of a row.
- Tick labels are exact.
- Bars start from zero. With `--target`, bars that would all look alike from zero
  show their distance from the target instead, and the subtitle says so.
- The mean rules of a change of level are placed to an eighth of a row, and are
  broken where the top of an area crosses them. A slow wave on a short series
  can pass for a change of level.
- Nothing is smoothed. What is combined, cut or left out is noted on the chart.
- A gap in the data that can be seen on the chart is shown as a gap. Gaps too
  narrow to see, or so many that no line would be left, are drawn straight across
  and counted in a note. A row that a regular series does not have is named in a
  note.

The design and its limits are in [`docs/DESIGN.md`](../docs/DESIGN.md).

## Tests and gallery

```sh
# from trend/
cargo test
cargo build --release
```

[`gallery/README.md`](gallery/README.md) says how to draw every chart as Apple
Terminal shows it.
