# trend for Pi

A [Pi](https://github.com/earendil-works/pi) extension with one tool, `chart`. The model calls it
on a data file (or on rows), and you see the `trend` chart in colour, whole, under the call. The
model gets the same chart as text with exact numbers for each series.

It needs the `trend` binary (`cargo install --path trend` from the repository root) and a terminal
with 256 colours.

## Try it for one session

```sh
pi -e /abs/path/to/trendsetter-axi/pi/trend.ts
```

Then ask, for example, `show me how latency changed in latency.csv`.

## Install for good

Either link the file into Pi's global extensions folder:

```sh
mkdir -p ~/.pi/agent/extensions
ln -s /abs/path/to/trendsetter-axi/pi/trend.ts ~/.pi/agent/extensions/trend.ts
```

or add its path to `~/.pi/agent/settings.json`:

```json
{ "extensions": ["/abs/path/to/trendsetter-axi/pi/trend.ts"] }
```

## Environment variables

| Variable | What it does |
|---|---|
| `TREND_BIN` | Path of the binary. Default: `trend` on `PATH`. |
| `TREND_THEME` | `ember`, `ink` or `paper`. Default: `paper` when Pi's theme is light, else `ember`. |

## Limits

- The chart is drawn when the tool runs, at twelve widths from 48 to 144 and the terminal's
  own. A resized window picks the widest that fits. Under 48 columns the right side is cut.
- The palette is fixed at that moment too: switching Pi's theme later does not recolour old charts.
