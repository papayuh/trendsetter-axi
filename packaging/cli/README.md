# trend

`trend` draws a chart from a data file as terminal text. It reads CSV, TSV, Parquet, JSON,
JSON Lines and logs. This is version 0.2.0, an early version.

```sh
npm install -g trendsetter-cli
trend line sales.csv -x month -y revenue
trend --help
```

The package brings a ready-built program for macOS (Apple silicon and Intel), Linux (x64,
arm64, 32-bit ARM) and Windows x64. Nothing is compiled or downloaded by a script.

Source, limits and the plugins for Claude Code and Pi:
<https://github.com/papayuh/trendsetter-cli>
