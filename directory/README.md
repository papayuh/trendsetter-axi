# trend

A skill that teaches Claude to answer a question about data with one clear chart in the terminal: lines, bars, histograms, scatters, heat maps, before and after, ranges and more.

## Setup

The skill uses the `trend` command, a separate open source program (MIT) on npm:

```sh
npm install -g trendsetter-cli
```

Then ask, for example: "how did latency change in latency.csv?"

## This version and the full one

This version holds only the skill. Claude runs `trend` and pastes the chart into its answer as plain text. The full plugin, from the project's own marketplace, also draws the chart in colour inside Claude Code:

```sh
claude plugin install trend --marketplace papayuh/trendsetter-cli
```

Install one of the two, not both.

## Data

The plugin holds no code, makes no network requests and stores nothing. The `trend` program reads only the file it is given and makes no network requests. The chart text and its numbers become part of the conversation with Claude, like any other command output.

## Help

https://github.com/papayuh/trendsetter-cli/issues
