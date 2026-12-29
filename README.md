# trendsetter

Charts in your terminal from a CSV, TSV, Parquet, JSON, JSON Lines or log file. Run `trend` yourself, or
let Claude Code or Pi draw the chart while you talk. This is version 0.2.0, an early version.

## Install

One command. All three need Node.js with npm. No Rust, no Python and no compiler.

**0.2.0 is not on npm yet.** Until it is, these commands install 0.1.0, which has 10 kinds of chart. To
try 0.2.0 now, build it with Rust: `cargo install --path trend` in a copy of this repository.

Claude Code (needs `git` too):

```sh
claude plugin install trend --marketplace papayuh/trendsetter-cli
```

Pi:

```sh
pi install npm:pi-trendsetter
```

Just the command:

```sh
npm install -g trendsetter-cli
```

If it stops, or to take it off again: [Install problems](#install-problems).

## First chart

```sh
printf 'month,revenue\n2026-01,120\n2026-02,135\n2026-03,160\n' | trend line -x month -y revenue --title 'Revenue is growing'
```

An agent without the Claude Code or Pi plugin runs the same command; [this skill](plugin/skills/trend/SKILL.md)
tells it how to show you the chart. For matplotlib figures there is a separate
[Python library](PYTHON.md).

![latency per endpoint: p50, p95 and p99 on one scale](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/range.png)

## New in 0.2.0

- **39 kinds of chart, 29 of them new.** How values spread: `violin`, `ridge`, `box`, `swarm`,
  `ecdf`, `density`, `qq`. How columns go together: `fit`, `corr`, `pairs`, `cluster`, `contour`,
  `surface`. Money and rank over time: `candle`, `waterfall`, `bump`, `calendar`. Parts, links and
  places: `treemap`, `flow`, `network`, `map`. For models: `roc`, `pr`, `calibration`,
  `confusion`, `residuals`, `loss`. And `survival`, and `overview` for a first look at a file. The
  six for models are in the `trend` command only, not yet in the chart tool of Claude Code and Pi.
- **Parquet and gzip files are read as they are.** Flat tables only: a file with nested columns is
  refused, not guessed at.
- **Save a chart as PNG or SVG** with `--out chart.png`. Every chart picture on this page was made
  that way. In `trend explore`, `p` and `P` do the same.
- **A chart shows what you asked for.** Every row is on the line, groups share one plot, and bars
  of several rows are their mean and say so. Averages, marks and panels come when you ask:
  `--auto`, `--mark auto`, `--facet`; `--sum` adds up. **If a script relied on the old picks, add
  those flags.**
- **Panels hold several lines**: `--facet` with `--by` or several `-y`, such as actual and predicted
  per region, four panels at most.
- **`trend explore FILE`** opens a chart full screen: move, zoom, read out points, filter, and copy
  the command that draws what you see.
- **`trend FILE`** in a terminal opens a list of the file's columns: walk through them, see how each
  is spread, compare two. In a script or a pipe it still prints a chart, or an overview of the
  columns where it used to stop with an error; the exit code there is now 0, not 2.

The [changelog](CHANGELOG.md) has the rest.

## Three questions to try

In Claude Code or Pi, ask in your own words. In the shell, type the command.

| Question | Command |
|---|---|
| How did revenue change over the year? | `trend line sales.csv -x date -y revenue` |
| Which endpoint is slowest? | `trend range requests.jsonl -x endpoint -y latency_ms --unit ms` |
| When do errors happen, by weekday and hour? | `trend heat errors.csv -x time` |

`trend --help` lists every chart and option. `trend explore sales.csv` opens a chart full screen,
to move, zoom, pick and filter; `/explore-chart` does that from Claude Code and Pi.

## Gallery

Every picture is `trend` 0.2.0 drawing made-up data from
[`examples/gallery/`](examples/gallery/). Run the commands in that folder; add `--out chart.png`
to save the picture. In Claude Code or Pi,
ask the question in your own words and name the file. The assistant picks the chart, so it may
pick another one than shown here.

### Range: how spread out, not only the average

"Which endpoint is slowest at p95?"

```sh
trend range requests.csv -x endpoint -y latency_ms --unit ms
```

![p50, p95 and p99 per endpoint on one scale](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/range.png)

### Change: before and after

"Who improved and who got worse?"

```sh
trend change scores.csv -x team -y before,after
```

![percent change per team, rises and falls](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/change.png)

### Timeline: what ran when

"When did each CI job run, and which failed?"

```sh
trend timeline ci.csv
```

![CI jobs on a time axis with the failed one marked](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/timeline.png)

### Checks: broken or flaky

"Which tests are broken and which are flaky?"

```sh
trend checks tests.csv
```

![pass and fail for five tests over thirty runs](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/checks.png)

### Spark: many series at a glance

"How did the server do today?"

```sh
trend spark servers.csv
```

![three server measures, one row each](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/spark.png)

### Heat: by weekday and hour

"When do errors happen?"

```sh
trend heat errors.csv -x time
```

![error counts by weekday and hour](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/heat.png)

### A goal with a due date

"Will we reach 6,000 signups by November 15?"

```sh
trend line signups_total.csv -x date -y signups --target 6000 --due 2026-11-15
```

![signups against a target, with the pace carried forward](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/target.png)

### Facets: one panel per group

"How is each region doing?"

```sh
trend line regions.csv -x week -y orders --facet region
```

![orders for four regions in four panels on shared scales](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/facets.png)

### Compare two files

"How does this week compare with last week?"

```sh
trend line this_week.csv -x hour -y visits --vs last_week.csv
```

![this week and last week by hour](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/vs.png)

### Follow a log that is still being written

"Is the loss still going down?"

```sh
trend train.log --follow
```

It draws again as the file grows. This is the chart once the log is complete:

![training loss falling over 160 steps](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/follow.png)

### Line

"Was there a latency spike, and when?"

```sh
trend line latency.csv -x date -y p95_latency_ms --unit ms
```

![p95 latency by day with the peak marked](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/line.png)

### Bar

"Which support channel is slowest?"

```sh
trend bar tickets.csv -x channel -y median_hours --sort --unit h
```

![median hours by support channel](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/bar.png)

### Histogram, one per group

"What does latency look like on each endpoint?"

```sh
trend hist requests.csv -y latency_ms --unit ms --by endpoint
```

![latency histograms for four endpoints](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/hist.png)

### Scatter

"Do heavier cars get fewer miles per gallon?"

```sh
trend scatter cars.csv -x weight_kg -y mpg
```

![miles per gallon against weight](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/scatter.png)

## Gallery: some of the new kinds

Run these in [`trend/gallery/data/`](trend/gallery/data/).

### Overview: a first look at a file

"What is in this file?"

```sh
trend overview cars.csv
```

![each column with its type, missing values and a small histogram](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/overview.png)

### Box: groups side by side

"Does fuel economy differ by origin?"

```sh
trend box cars.csv -x origin -y mpg
```

![miles per gallon by origin as box plots](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/box.png)

### Ridge: the shape of each group

"What do those three groups look like?"

```sh
trend ridge cars.csv -y mpg --by origin
```

![miles per gallon by origin as overlapping hills](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/ridge.png)

### Pairs: every column against every other

"How do size, age and price go together?"

```sh
trend pairs homes.csv -y sqft,age_years,price_k
```

![a scatterplot matrix of size, age and price](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/pairs.png)

### Fit: a straight line through the points

"Does more ad spend bring more revenue?"

```sh
trend fit ads.csv -x spend -y revenue
```

![revenue against spend with a least-squares line](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/fit.png)

### Survival: how long until it fails

"Which drive model lasts longer?"

```sh
trend survival drives.csv -x days -y failed --by model --unit days
```

![Kaplan-Meier curves of two drive models](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/survival.png)

### ROC: how well a model tells two classes apart

"How good is the classifier?"

```sh
trend roc preds.csv --score score --label actual
```

![ROC curve with the area under it](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/roc.png)

## Interactive charts (Python library)

Hover, box select and live dashboards are part of the Python library,
[`trendsetter-cli`](PYTHON.md). They run in your own terminal, not inside the Claude Code or Pi
chat.

![Python library: hover and box select on a scatter chart in the terminal](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/scatter-brush.gif)

![Python library: a live dashboard updating in the terminal](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/dashboard-live.gif)

## Install problems

| It says | Do this |
|---|---|
| `Executable not found in $PATH: "git"` | Install `git`. Claude Code fetches plugin lists with it. |
| `EALLOWREMOTE` (npm 12) | Claude Code fetches plugins by address, which npm 12 refuses. Allow it for this one command: `NPM_CONFIG_ALLOW_REMOTE=all claude plugin install trend --marketplace papayuh/trendsetter-cli` |
| `EACCES` at `npm install -g` | Your Node came with the system, and its folder belongs to root. Use a folder of your own: `npm install -g --prefix ~/.local trendsetter-cli`, with `~/.local/bin` on your `PATH`. |

Uninstall:

```sh
claude plugin uninstall trend@trendsetter && claude plugin marketplace remove trendsetter
pi remove npm:pi-trendsetter
npm uninstall -g trendsetter-cli
```

## Limits

- The package has programs for macOS (Apple silicon and Intel), Linux (x64, arm64, 32-bit ARM)
  and Windows x64.
- Colour needs a terminal with 256 colours. `--ascii` draws with plain characters.
- Charts are 40 to 200 columns wide.
- The plugins draw a chart once, at set widths. A resized window picks the widest that fits.
  In a fullscreen terminal the mouse reads out most kinds in the chat, among them lines, scatters,
  bars, histograms, heat maps and boxes; other kinds, and other places, show a still picture.

## Privacy

`trend` and the plugins make no network requests. In Claude Code and Pi the chart text and its
numbers are a tool result, so they go to your model provider like the rest of the conversation.

## Also here

- [`trend/`](trend/README.md): the program, in Rust. The built program needs nothing beside it.
  `cargo build --release --manifest-path trend/Cargo.toml`
- [`PYTHON.md`](PYTHON.md): `trendsetter-cli`, a Python library that draws matplotlib figures
  and SVG as terminal text.
