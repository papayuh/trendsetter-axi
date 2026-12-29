# trend for Pi

A [Pi](https://github.com/earendil-works/pi) extension with one tool, `chart`. The model calls it
on a data file (or on rows), and you see the `trend` chart in colour, whole, under the call. The
model gets the same chart as text with exact numbers for each series.

It needs the `trend` binary (`cargo install --path trend` from the repository root) and a terminal
with 256 colours.

## Try it for one session

```sh
pi -e /abs/path/to/trendsetter-cli/pi/trend.ts
```

Then ask, for example, `show me how latency changed in latency.csv`.

## Install for good

Either link the file into Pi's global extensions folder:

```sh
mkdir -p ~/.pi/agent/extensions
ln -s /abs/path/to/trendsetter-cli/pi/trend.ts ~/.pi/agent/extensions/trend.ts
```

or add its path to `~/.pi/agent/settings.json`:

```json
{ "extensions": ["/abs/path/to/trendsetter-cli/pi/trend.ts"] }
```

## Look closer

Put the mouse on a chart: the line at its foot says what lies there. Drag over a range for its
count, mean and median; a click lets go. This needs Pi's fullscreen mode, its default. Under
tmux, screen or zellij Pi hears clicks and drags, not a mouse that only moves. Keys always go
to the prompt, and the wheel to the chat. The file is read again for this; if it no longer
draws the same chart, the chart says so and stays a picture. Lines, scatters, bars and
histograms can be read out.

`/explore-chart` opens the last chart of this session in the whole terminal (`trend explore`), to
zoom, filter and change it by keys; `/explore-chart data.csv -x day -y price` opens a file. `q`
comes back to the chat. No model is asked, and what you did is not told to it.

`/explore-chart` works on macOS and Linux.

## Environment variables

| Variable | What it does |
|---|---|
| `TREND_BIN` | Path of the binary. Default: `trend` on `PATH`. |
| `TREND_THEME` | `ember`, `ink` or `paper`. Default: `paper` when Pi's theme is light, else `ember`. |

## Limits

- The chart is drawn when the tool runs, at twelve widths from 48 to 144 and the terminal's
  own. A resized window picks the widest that fits. Under 48 columns the right side is cut.
- The palette is fixed at that moment too: switching Pi's theme later does not recolour old charts.
