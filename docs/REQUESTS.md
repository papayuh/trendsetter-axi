# What people ask, and what the chart must choose

A chart can be exact and still answer the wrong question: the worst spray on top when the best was asked for, 253 of
420 values in one bar, a headline about a low nobody asked about. This page lists the kinds of request and fixes, for
each, the choices the tool makes: which end leads, the order, what is lit, the bins or scale, what the sentence under
the title says, and whether a chart is wanted at all.

The tool cannot read the question. The assistant can, so the question reaches the tool through four small arguments:

| Argument | Values | Meaning |
| --- | --- | --- |
| `--lead` | `highest`, `lowest` | The end the question asks about. It goes first, is lit, and leads the sentence. |
| `--better` | `higher`, `lower` | Which way is good. The words become best and worst, improved and worsened. With no `--lead`, the title says what leads: an end it asks for (slowest, best), and of lines the one it names or the way it speaks of (slower, falling). Where it says nothing, the good end leads, and of lines the one that moved most. |
| `--unit` | text | What a value is, in the person's words (`million people`, `insects per plot`). It replaces the column name after every value. |
| `--index`, `--since X` | | Lines of unlike sizes as percent change from their first value, or from X (daily series that jump: from the week before X). All rows are drawn. Real values stay in the labels and the sentence. |

`--lead` and `--better` are accepted on every kind. Without them the defaults hold: highest leads, nothing is called good
or bad.

## Rules that hold for every kind

1. **The sentence answers the question first.** It names the leading item and its value, then at most two more facts,
   each a thing a person would ask next. Never trivia (a low that occurred three times, where a line happens to end)
   ahead of the event the chart shows.
2. **Lit means the answer.** One bar, one series, one bin is lit: the one the sentence leads with.
3. **Every value has words.** No raw column name after a number: the unit if given, else the name without
   underscores. No statistical shorthand (`p95`, `n =`, `r =`) on a chart for a person; `--stats` keeps it.
4. **Nothing is left off without saying so**, and a chart never spends most of its width on nothing: long tails get
   bins that double, skewed axes a log scale, an axis starts at the tick just under the data unless bars need zero.
5. **One rule per line.** All points of a line are drawn by one rule, and every extreme the sentence names stands at
   its true height.
6. **True always.** Every printed number can be recomputed from the file; a rate is never summed, an id never added.

## A ranking: one number per name (bars)

| Kind | Asked | Leads and lit | Order | Sentence | Chart |
| --- | --- | --- | --- | --- | --- |
| R1 most | which has the most | highest | largest first | `Downtown is highest at 30 people; Brookfield is next at 29` | yes; the answer is also the first line of the reply |
| R2 least | which has the least | lowest (`--lead lowest`) | smallest first | `Brookfield is lowest at $0.67M; Maple Grove is next at $0.75M` | yes |
| R3 best, less is better | which worked best, is fastest, cheapest | lowest (`--better lower`) | best first; several measurements of each are `range`, by the median | `C is best: typically 1.5 insects per plot, 1.5 less than E, the next; half of its 12 values lie between 1.0 and 3.0; their middle halves overlap; A, F and B are not clearly apart`; a leader with a long tail adds `but 6 of its 46 values lie under 80, far below the rest`; one number per name, as bars: `Starter is best at $25; Saver is next at $30` | yes |
| R4 worst, more is better | which am I weakest on | lowest (`--lead lowest --better higher`) | smallest first | `password reset is worst at 67.36% (322 of 478); hardware is next at 67.90%` | yes |
| R5 names with an order | best month, worst weekday | the asked end | the names' own order; from a time column, `--per weekday` or `--per hour` | `Saturday is highest: $11,459 over the 10 Saturdays ($1,146 a day); Tuesday lowest at $4,083 ($408 a day)`; `Jul is highest at 78,813, Feb lowest at 54,311` | yes |
| R6 a long list | who are the top ones | highest | largest first, top 12, the rest as one row | `the top 3 hold 22% of the total; the 12 shown hold 42% of the total` after the leader | yes |
| R7 share of a whole | where does it go | highest | largest first, percent of total printed (`--share`) | `Downtown takes 16% of the total; the top three 36%` | yes |
| R8 a rate | most flaky, best conversion | the asked end of the rate | by rate (`-y A/B` or `-y COL=VALUE`) | rate in percent with its counts: `e2e-checkout is highest at 20.00% (68 of 340); build-windows is next at 14.44%`; a `COL=VALUE` rate has a counts column, `percent of rows where …`, and over months the change in points | yes; names with few rows are said; a ratio with one row a name shows both columns |
| R9 against a limit | which are over budget | those over the limit | furthest over first, a tick at the limit (`--target`) | `3 of 6 are over the limit of $30,000: compute, database, storage`; with a column of budgets `4 of 11 are over their budget: Identity by $2,400 (32%), Payments by $3,420 (19%), …` | yes |
| R10 events by category | what is there most of | highest | counted rows, largest first | `Password reset is most common: 171 of 691 rows (25%); VPN / remote access is next at 128` | yes |
| R11 before and after | which improved most | the largest change in the good direction | `change`: by percent change; by the difference where there is a `--unit` and the values are of one size | `9 of 12 improved; Cedar Park most by percent, $0.73M to $0.93M (28% more); 3 worsened, Westgate most ($1.55M to $1.43M)` | yes (bars of the change, both values beside; `--levels` for both on one axis) |
| R12 groups from raw rows | which variant did better | the better group | by mean; measurements to be judged can be `range`, as R3 | `fish_emulsion is best at 4.080 kg; compost_tea is next at 3.125`; two groups: `v2 is better at 113.9; v3 is at 74.7, 39.2 lower` | yes for three or more; two groups: a sentence with both means |

## A distribution: one number, many rows (histogram)

| Kind | Asked | Bins | Lit | Sentence | Chart |
| --- | --- | --- | --- | --- | --- |
| D1 long tail | how big are they, typically | bins that double, as rows with range, count and share; all values kept | the bin that holds the median | `half are between $4,935 and $10,338.23; the median is $6,610.67, the largest $185,400` | yes |
| D2 a hump on a bounded scale | how did the class do | even, on the data's step (5 or 10 points) | the median's bin | `half are between 63.8 and 81 points; lowest 35, highest 100`; the median is in the subtitle | yes |
| D3 durations and a limit | how long, how often late | doubling where the tail is long; `--target` draws the limit; two time columns as `-y 'end-start'` | the bins over the limit | `8.1% are over 400 ms (532 of 6,602); the median is 136.7 ms` | yes |
| D4 two groups | are they different | shared bins, one histogram each (`--by`) | the medians | `median 299.8 s for hit, 320.6 for miss` | yes |
| D5 two clusters | what is typical | even bins fine enough to keep both humps | both peaks | `two groups: 371 values around 498.3 g and 266 around 509.7 g`; two humps: `one around 23.5 (about 31% of the values), one around 35.8; few lie near 29` | yes |

## A series over time (lines)

| Kind | Asked | Drawn | Marked | Sentence | Chart |
| --- | --- | --- | --- | --- | --- |
| T1 a long history | what has it done | a line through every value where it is calm, an axis that fits the data | each turn the sentence names | the path in two turns, each the furthest of its leg: `fell from 4.1% in Jan 2001 to 3.1% in Sep 2022 and ended at 4.4%` | yes |
| T2 noisy, better or worse | is it getting better | period means, the single days as dots | first and last period | `temp max c rose 2.1 (39%), from 5.42 in the first 10 weeks to 7.52 in the last 10: better` (`: better` with `--better`); a slow drift with a clear slope over all rows: `resting hr fell 3.5%, from 62.9 in Jan to 60.7 in Dec: better`; else `no clear change: 35.43 min in the first 3 weeks, 38.07 min in the last 3` | yes |
| T3 a step | when did it change | line, the means broken at the step | the step, with size, day and the row's id | `kb gzip jumped 188.7 KB on Nov 5, from 312.7 to 501.4; ends at 501.4 KB`, the id in the mark: `+188.7 KB, Nov 5 · 280defe` | yes |
| T4 a spike or an outage | what happened | line; a short event of a long series again in a zoom panel below | the peak, the raised stretch | `latency ms averages 189.8 from 20:14:05 to 20:31:55 and 23.79 before and after; high 327 at 20:27:45` | yes |
| T5 a cycle | is there a pattern | line | | `repeats about every 7 days, highest on Mondays` | yes |
| T6 several of unlike size | how did they do | `--index`: percent change since the start; end labels keep the real value and the change; a ratio scale where one change dwarfs the others | the leader | `KLPT rose most, 73.4% ($18.40 to $31.90); SUNQ fell 25.5% ($96 to $71.50)`; the largest by value is named too | yes |
| T7 several hit by one event | which was hit hardest | `--index --since` the event, or the values as given | the one that fell furthest | `Arts and recreation fell furthest: 32.7% by 2020 (441.2 to 296.8), ends 1.1% down; Accommodation and food fell 30.1% by 2020, ends 19.1% up` | yes |
| T8 two that belong together | are we keeping up | both lines; two flows over two years or more as period means; a total with its parts | the largest gap | `opened was above closed in 4 of 6 weeks, most on Oct 12 (95 against 58); opened ends above closed, 95 against 58; 416 opened in all, 384 closed`; over years, what one covered of the other: `Produced was 114% of Consumed in 2023, 112% in 2024, 87% in 2025, 83% in 2026; …`, a sharp step kept sharp; events of two kinds: `Adoption was 91% of Intake over the 23 months: 1,191 against 1,311; …` | yes |
| T9 before and after an event | did it help | line, `--mark X=LABEL` (bars over periods: `--mark DATE=LABEL`); a column of notes is drawn as marks; many rows on a date as the mean of each day, with `--target` the share of rows past it before and since | the event | `revenue averaged $9,273 before Oct 1 (launch) and $10,601 from then on: 14% more` | yes |
| T10 towards a limit | when will it be full | line, `--target` rule | the limit | the level, the rate and when it is reached at that rate: `at 12.87 of 16 TB (80%); grew 0.0256 TB a day over the last 30 days; at that rate 16 is reached around Apr 24, 2027`; a level refilled on the way: `it reaches 250 L between Mar 17, 2027 and Apr 4, 2027, at 12.1 L a day (the last 30 days) or 9.9 L a day (since the refill on Oct 12); now 1,266 L`, the axis run on to the landing | yes |
| T11 a running total | are we on track | `--cumulative --target`: the running total and the goal; for a year, the even pace to Dec 31 | the goal | `at $221,361 of $250,000 on Dec 17: $28,639 short with 14 days of the year left; $22,535 a week over the last 30 days, at which rate $250,000 is reached around Dec 25, 2026; behind the even pace since Jan 2` | yes |
| T12 events per period | how often | rows counted per period as bars (`bar --per`); by kind (`--by`) as lines | the asked end | `97.4 rows a week over the last 8 whole weeks, 155.3 over the 9 before: 37% fewer; most 193 in the week of Aug 17; 2,296 rows in 18 weeks` | yes |
| T13 a short series | how did the year go | columns with values for 15 points or fewer of one series (years, months, seasons, quarters, weeks) | `--mark` and notes over their columns | the line's: `members rose 28% from 1,200 to 1,533` | yes |
| T14 a goal with a date | will we make it by then | `--target N --due DATE` (`--cumulative` for amounts): the even pace to DATE, dashed | the goal | `at the pace since Jan 2 (646 a week) it reaches about 33,700 by Dec 31, 2026, at that of the last 30 days (1,460) about 36,100: 13,900 to 16,300 short` | yes |

## Two numbers per thing (scatter)

| Kind | Asked | Scale | Lit | Sentence | Chart |
| --- | --- | --- | --- | --- | --- |
| S1 does one go with the other | do richer countries live longer | a log scale on an axis whose values crowd at one end, said in the subtitle | | `fish species count averages 5.31 where surface area ha is lowest (the 32 points up to 28.3) and 16.06 where it is highest (the 32 from 320.5 up)` | yes |
| S2 which stand out | which are far off the trend; which is the best value | as S1, `--label COL` | the named points | `…; furthest above the trend: Kestrel Endure X; furthest below: Pedalux Prestige` | yes for what stands out; best value is a small table and a sentence, no chart |
| S3 groups | does it hold in every group | `--by`: a panel a group on shared scales | | a slope for each: `on a straight-line fit, final score falls about 4.7 per 2 absences in In-person (118 points), 3.4 in Hybrid (87 points), 0.33 in Online (63 points)`; a flat one `hardly changes` | yes |

## A grid

| Kind | Asked | Sentence | Chart |
| --- | --- | --- | --- |
| H1 when is it busiest | hours by weekdays (`heat -x TIME`; `-z COL` for the mean of the rows, `--sum` for totals) | `Mon 11:00 is busiest with 181; 96 of 168 cells are 0`; with `-z`: `Tue 19:00 is highest at 2.14 kWh on average; Mon 04:00 is lowest at 0.251 kWh` | heat map |

## No chart

| Kind | Asked | Answer |
| --- | --- | --- |
| N1 one number, nothing behind it | how many this week | a sentence |
| N1 now, with a history | how much of X is online now | a line of the whole history, its last value named |
| N2 a lookup | what runs on each port | a table |
| N3 a choice with several facts | which plan | a small table and a sentence |
| N4 one name from four or fewer | which of the three is cheapest | a sentence with the numbers |

## How this is tested

Each kind has fresh data sets made by writers who know nothing of the tool, a request as a person types it, and five
questions with answers. The assistant answers each request with and without the tool; blind readers choose between
the two screens. Three files in `trend/tests/` fix the choices of this page on small files:

- `requests_bars.rs`: which end leads, best and worst, ties, rates, limits, long lists, change, range, periods, weekdays and hours, dots on a close axis.
- `requests_hist.rs`: doubling bins, limits, two groups and two clusters, durations between two times, scatters (log scales, named points, panels), heat maps.
- `requests_lines.rs`: the path, relations of two series, index, targets and goals, steps, marks and notes, jumpy series as period means, short events, two flows and totals with parts.
