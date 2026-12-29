# trend: terminal charts in Claude Code

Claude gets one tool, `chart`. It calls it on a data file (or on rows it worked out), and you
see the chart in colour under the call. Claude gets the same chart as text with exact numbers.
This is version 0.2.0, an early version.

![a timeline of CI jobs with the failed one marked, saved by trend](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/gallery/timeline.png)

## Install

One command, plugin and program together (needs npm and git):

```sh
claude plugin install trend --marketplace papayuh/trendsetter-cli
```

With npm 12 it stops with `EALLOWREMOTE`: Claude Code fetches plugins by address, which npm 12
refuses. Allow it for this one command:

```sh
NPM_CONFIG_ALLOW_REMOTE=all claude plugin install trend --marketplace papayuh/trendsetter-cli
```

If you installed the plugin from Anthropic's directory, it does not carry the program. Install
it once:

```sh
npm install -g trendsetter-cli
```

Then ask, for example:

- how did latency change in latency.csv?
- which endpoint is slowest, and how sure are you?
- when are errors most common, by weekday and hour?

## Look closer

Put the mouse on a chart: the line at its foot says what lies there. Drag over a range for its
count, mean and median; a click lets go. This needs the fullscreen terminal (`/tui
fullscreen`); elsewhere the chart is a still picture. Keys always go to the prompt, and the
wheel to the chat. The file is read again for this; if it no longer draws the same chart, the
chart says so and stays a picture. Lines, scatters, bars and histograms can be read out.

`/explore-chart` opens the last chart of this session in the whole terminal (`trend explore`), to
zoom, filter and change it by keys; `/explore-chart data.csv -x day -y price` opens a file. `q`
comes back to the chat. No model is asked, and what you did is not told to it.

`/explore-chart` needs a terminal on this machine, on macOS or Linux.

## What it runs, reads and sends

- It runs one program, `trend`: the one set in the plugin's `bin` option, else the one npm
  installed beside the plugin, else `trend` on your `PATH`.
- `trend` reads the file Claude names, or the rows it passes in. It writes a file
  only when asked: a PNG or SVG of a chart, or the rows you pick in `/explore-chart` and save
  with `w`.
- To find the program it asks Claude Code which system this is, and on Windows reads `APPDATA`
  to look in npm's global folder.
- Neither the plugin nor the program makes a network request, and they keep no data of their
  own. The chart text and numbers are the tool's result, so they go to the model like any other
  tool result.
- Its call shows as one short line; `ctrl+o` shows everything that was passed.
- With the `easel` setting on (the default), it also redraws Claude Code's built-in one-series
  charts with `trend`. It only reads that tool's input; Claude still gets the built-in answer.

## Limits

- The coloured chart needs a terminal with 256 colours.
- Mods need Claude Code 2.1.287 or later.
