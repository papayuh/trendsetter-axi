# trendsetter

Charts in your terminal from a CSV, TSV, JSON, JSON Lines or log file. Run `trend` yourself, or
let Claude Code or Pi draw the chart while you talk. This is version 0.1.0, an early version.

![p95 latency by endpoint, drawn by trend](docs/trend.png)

## Install

One command. All three need npm. No Rust and no compiler.

Claude Code:

```sh
claude plugin install trend --marketplace papayuh/trendsetter-axi
```

Pi:

```sh
pi install npm:pi-trendsetter
```

Just the command:

```sh
npm install -g trendsetter-cli
```

## Three questions to try

In Claude Code or Pi, ask in your own words. In the shell, type the command.

| Question | Command |
|---|---|
| How did revenue change over the year? | `trend line sales.csv -x date -y revenue` |
| Which endpoint is slowest? | `trend range requests.jsonl -x endpoint -y latency_ms --unit ms` |
| When do errors happen, by weekday and hour? | `trend heat errors.csv -x time` |

`trend --help` lists every chart and option.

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
- [`PYTHON.md`](PYTHON.md): `trendsetter-axi`, a Python library that draws matplotlib figures
  and SVG as terminal text.
