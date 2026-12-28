---
name: trend
description: Draw a terminal chart from worked-out data or a data file (CSV, TSV, JSON, JSONL, logs) with `trend`. Use when a picture in the terminal makes the answer clearer.
---

# trend

1. **Look, then work it out.** Check the column names before running a script: a traceback on the screen costs trust. Read the whole file in one or two: range, gaps, repeats, impossible values, rows per group. Count bad rows and leave them out; never repair one by guessing.
2. **Draw one chart of the answer**, of the very thing asked. Whoever sees only the chart must reach your verdict. Pipe in the rows you worked out; pass the file where single points matter. Always give `--unit` and a short `--title`.
3. **Answer first, in bold:** the verdict and its number in one or two sentences, in the chart's own measure (a mean stays a mean, a total a total); then one line on anything odd in the data (a gap, an outlier) or the one thing the chart cannot show. No table of the same numbers.

Run `trend` with `--color never` and paste its output unchanged in a code block. Never `--follow`.

If `trend` is not found, tell the person that it comes from npm (`npm install -g trendsetter-cli`) and ask before installing it. If they say no, answer without a chart.

| Question | Command |
| --- | --- |
| over time | `trend line F -x date -y v [--by g]` |
| unlike units over time | `trend line F -x date -y v --facet what --free` |
| who has most | `trend bar F -x name -y v` |
| per month, weekday, hour | `trend bar F -x time -y v --per month` |
| before and after, per name | `trend change F -x name -y before,after` |
| spread per group | `trend range F -x group -y v` |
| distribution | `trend hist F -y v [--target LIMIT]` |
| two measures together | `trend scatter F -x a -y b [--label name]` |
| weekday by hour | `trend heat F -x time` |

`trend --help` lists the rest. On an error, fix it once from the message.
