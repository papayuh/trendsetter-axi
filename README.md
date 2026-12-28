# trendsetter

Charts in your terminal from a CSV, TSV, JSON, JSON Lines or log file. Run `trend` yourself, or
let Claude Code or Pi draw the chart while you talk. This is version 0.1.0, an early version.

![p95 latency by endpoint, drawn by trend](docs/trend.png)

## Install

One command. All three need npm. No Rust and no compiler.

Claude Code:

```sh
claude plugin install trend --marketplace papayuh/trendsetter-cli
```

![Claude Code: trend draws daily signups with the peak marked and Claude says which day jumped](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/claude-code.png)

Pi:

```sh
pi install npm:pi-trendsetter
```

![Pi: a question is typed, trend draws a line chart with the spike marked, and Pi answers](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/pi.gif)

![Pi: trend draws a bar chart of support channels and Pi says which is slowest](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/pi-bar.png)

Just the command:

```sh
npm install -g trendsetter-cli
```

`trend --help` lists every chart and option.

## Gallery

Every picture is `trend` 0.1.0 drawing made-up data from
[`examples/gallery/`](examples/gallery/). Run the commands in that folder. In Claude Code or Pi,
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

![a training loss chart redrawing as the log grows](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/follow.gif)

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

<!-- New kinds (violin and others) go here once they are in the program. -->

## Beside plain Claude Code and plain Pi

Tried on 2026-12-27: one run of each, same question, same file. Claude Code 2.1.358 (`sonnet`)
and Pi 1.7.0 (`gpt-6.1-terra`), with no user settings, then the same with trend 0.1.0 added.
One run is an example, not a measurement.

| Question | Plain Claude Code | With trend | Plain Pi | With trend |
|---|---|---|---|---|
| "chart when each job ran in ci.csv and which failed" | wrote a matplotlib script and saved a PNG | timeline under the call, in the chat | a table in the chat | timeline under the call, in the chat |
| "chart the p50 and p95 latency per endpoint in requests.csv" | saved a PNG, with a table in the chat | p50, p95 and p99 chart in the chat | saved a PNG, with a table in the chat | a chart of medians and quartiles, **without p95**; p95 given in the text |

## Interactive charts (Python library)

Hover, box select and live dashboards are part of the Python library,
[`trendsetter-cli`](PYTHON.md). They run in your own terminal, not inside the Claude Code or Pi
chat.

![Python library: hover and box select on a scatter chart in the terminal](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/scatter-brush.gif)

![Python library: a live dashboard updating in the terminal](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/dashboard-live.gif)

## Limits

- The package has programs for macOS (Apple silicon and Intel), Linux (x64, arm64, 32-bit ARM)
  and Windows x64.
- Colour needs a terminal with 256 colours. `--ascii` draws with plain characters.
- Charts are 40 to 200 columns wide.
- The plugins draw a chart once, at set widths. A resized window picks the widest that fits.

## Privacy

`trend` and the plugins make no network requests. In Claude Code and Pi the chart text and its
numbers are a tool result, so they go to your model provider like the rest of the conversation.

## Also here

- [`trend/`](trend/README.md): the program, in Rust with no dependencies.
  `cargo build --release --manifest-path trend/Cargo.toml`
- [`PYTHON.md`](PYTHON.md): `trendsetter-cli`, a Python library that draws matplotlib figures
  and SVG as terminal text.
