# pi-trendsetter

Terminal charts for [Pi](https://github.com/earendil-works/pi). The model gets one tool,
`chart`: it calls it on a data file (or on rows), and you see the chart in colour under the
call. The model gets the same chart as text with exact numbers. This is version 0.1.0, an early
version.

![Pi: a question is typed, trend draws a line chart with the spike marked, and Pi answers](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/pi.gif)

![Pi: trend draws a bar chart of support channels and Pi says which is slowest](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/pi-bar.png)

```sh
pi install npm:pi-trendsetter
```

The `trend` program comes with the package, for macOS (Apple silicon and Intel), Linux (x64,
arm64, 32-bit ARM) and Windows x64. Nothing is compiled and no install script runs.

Then ask, for example:

- how did latency change in latency.csv?
- which endpoint is slowest, and how sure are you?
- when are errors most common, by weekday and hour?

## Settings

| Variable | What it does |
|---|---|
| `TREND_BIN` | Path of another `trend` program. |
| `TREND_THEME` | `ember`, `ink` or `paper`. Default: `paper` when Pi's theme is light, else `ember`. |

## Privacy

The extension and the program make no network requests. The chart text and numbers are the
tool's result, so they go to your model provider like anything else in the conversation.

## Limits

- Needs a terminal with 256 colours.
- The chart is drawn when the tool runs, at set widths from 48 to 144 columns and your
  terminal's own. Under 48 columns the right side is cut.
- Switching Pi's theme later does not recolour old charts.
