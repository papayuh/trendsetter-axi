---
name: trend
description: Draw a terminal chart or save a PNG or SVG from worked-out data or a data file (CSV, TSV, Parquet, JSON, JSONL, logs) with `trend`. Use when a picture in the terminal makes the answer clearer.
---

# trend

1. **Look, then work it out.** Check the column names before running a script: a traceback on the screen costs trust. Read the whole file in one or two: range, gaps, repeats, impossible values, rows per group. Count bad rows and leave them out; never repair one by guessing.
2. **Draw one chart of the answer**, of the very thing asked. Whoever sees only the chart must reach your verdict. Pipe in the rows you worked out; pass the file where single points matter. Give a short `--title` that answers the question, in words: `--title 'Richer countries live longer'`, not `life_expectancy against gdp`. Give `--unit` when you know it from the data or the person (`years`); do not guess one, or spell out a short name you are not sure of.
3. **Answer first, in bold:** the verdict and its number in one or two sentences, in the chart's own measure (a mean stays a mean, a total a total); then one line on anything odd in the data (a gap, an outlier) or the one thing the chart cannot show. No table of the same numbers.

## Show it

The person has to see the chart itself, in colour. Take the first of these that works:

1. **A chart tool.** `mcp__trend__chart` in Claude Code, `chart` in Pi: use it, not the shell.
2. **The shell**, where the person sees what a command prints, whole and in colour. The shell tools of Claude Code and Pi are not such places: one folds the output away, the other cuts it and strips the colour. There go on to 3. Run the chart alone in its own command, with `--color always`:

   ```sh
   trend bar waits.csv -x clinic -y wait --title 'Hull patients wait longest' --unit min --color always
   ```

3. **One picture**, when asked for an image or when terminal output is hidden. If the chart tool is present, pass `out` with a new `.png` or `.svg` path; otherwise pass `--out PATH` to the `trend` command. Look at the saved picture, then attach it once or give its path.
4. **None of these:** say in one line that you cannot show a chart here, and answer in words. Do not say it stands above, or draw it for yourself. Give one whole command for the person to run: in Claude Code typed after `!`, as in `! trend bar … --color always`, which shows it in colour; elsewhere, Pi too, in a terminal of its own.

One chart for one question worth a chart; none where one number is all there is. "How much of X happens online now?" is not that: its history is in the file, so draw the climb and say where it stands today. Never type a chart, or a part of one, into your answer: the copy loses its colours and its columns. Never draw the same chart twice, and never `--follow`.

## Numbers for you

The chart has no `--stats` or `--stats-only`. When you need exact numbers to work the answer out, ask for them in a command of their own; it prints no chart, and its output stays out of your answer:

```sh
trend bar waits.csv -x clinic -y wait --unit min --stats-only
```

A program that reads `--format runs --stats` gets both in one run, the numbers apart under `stats`.

## Which chart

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
| three or four measures, each with each | `trend pairs F -y a,b,c` |
| how long until it happens | `trend survival F -x time -y event [--by g]` (1 event, 0 censored: not yet) |
| weekday by hour | `trend heat F -x time` |

`trend --help` lists the rest. On an error, fix it once from the message.
