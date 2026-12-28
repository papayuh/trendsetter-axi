# trend: terminal charts in Claude Code

Claude gets one tool, `chart`. It calls it on a data file (or on rows it worked out), and you
see the chart in colour under the call. Claude gets the same chart as text with exact numbers.
This is version 0.1.0, an early version.

![Claude Code: trend draws daily signups with the peak marked and Claude says which day jumped](https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/claude-code.png)

## Install

One command, plugin and program together (needs npm):

```sh
claude plugin install trend --marketplace papayuh/trendsetter-cli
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

## What it runs, reads and sends

- It runs one program, `trend`: the one set in the plugin's `bin` option, else the one npm
  installed beside the plugin, else `trend` on your `PATH`.
- `trend` reads the file Claude names, or the rows it passes in. It writes no files.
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
