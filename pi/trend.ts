// A Pi extension with one tool, `chart`: it runs the `trend` binary on a file or
// on inline rows, hands the plain chart and its numbers to the model, and draws
// the coloured chart, whole, under the tool call.

import { execFile, spawnSync } from 'node:child_process'
import { createRequire } from 'node:module'
import type { ExtensionAPI } from '@earendil-works/pi-coding-agent'
import { truncateToWidth } from '@earendil-works/pi-tui'
import { drawn, indexed, isLive, moved, type Hand, type Live, type Run } from './live.ts'

const TOOL = 'chart'

// The chart is drawn once per width here, plus once at the terminal's own width,
// and the row picks the widest that fits, so a resized window or a resumed
// session still shows a chart that was made for it.
const WIDTHS = [48, 56, 64, 72, 76, 80, 90, 100, 110, 120, 132, 144]
const MIN_WIDTH = 48
const MAX_WIDTH = 144
// What the model reads: wide enough to be exact, narrow enough to stay cheap.
const MODEL_WIDTH = 80

// The binary's themes; dark and light are its older names for two of them.
const THEMES = ['ember', 'ink', 'paper', 'dark', 'light']

const DESCRIPTION =
  'Draws one coloured terminal chart, which the person sees under the call, from the rows you worked out (data) or from a data file (CSV, TSV, JSON, JSONL, logs), and gives you its text and exact numbers. Use it once, after you know the answer, for a chart that shows that answer. Kinds: line, bar, hist, scatter, heat, range, change, timeline, checks, spark, fit, qq, overview, pairs, survival, violin, ridge, box, swarm, ecdf, calendar, corr, density, candle, waterfall, bump, flow, treemap, contour, cluster, network, map, surface. Give unit and title.'

const GUIDE = [
  '# Charts',
  `To draw a chart, call the \`${TOOL}\` tool, not the trend binary through bash.`,
  '1. Look first. See the column names before a script uses them: no traceback on the screen. In one or two scripts over the whole file: range, gaps, repeats, impossible values, rows per group. Parse in a try: count bad rows and leave them out, never guess. Print little, say nothing between calls.',
  '2. Draw one chart of the very thing asked: "lost the most" is the count, with its rate in the name ("Hull, 0.6% of 4,100"), and "how often" the rate, with its count; "getting slower" has time along x with every period, not first against last; two suspects are both in it; a group is one line. Whoever sees only the chart must reach your verdict. Pass worked-out rows as data; pass the file where single points matter. Unlike units or sizes get a panel each (facet, free). Never average away the event asked about. Give unit and title.',
  '3. Answer first, in bold: the verdict with its number, one or two sentences in the measure drawn: a mean stays a mean. Then one line on anything odd (a gap, an outlier, too few rows, an end long before today), else what the chart cannot show: the rate behind a count, a likelier cause. Name the rows left out. No p-values, no table of the same numbers, under 90 words. No chart only where one number is all there is: "how much of X is online now?" has its history in the file, so draw the climb and say where it stands today.',
  'When asked for a picture file, set out to a new .png or .svg path and tell the person where it was saved.',
].join('\n\n')

// Read by the model right before it writes its answer, where it counts most.
const AFTER =
  'The person sees this chart. Your next words are the verdict itself with its number, in bold, never what you did or checked: one or two sentences in the measure the chart draws, then one line on anything odd in the data or the one fact the chart cannot show. No table of the same numbers.'

const text = (description: string) => ({ type: 'string', description })
const flag = (description: string) => ({ type: 'boolean', description })
const count = (description: string) => ({ type: 'integer', description })

const SCHEMA = {
  type: 'object',
  properties: {
    file: text(
      'Path of a CSV, TSV, Parquet, JSON or JSON lines file, or a log (.log, .out, .txt with key=value or JSON lines). Any size: it is read from disk, not by you.',
    ),
    out: text('Save the same chart to this new .png or .svg path. Only when asked for a picture file.'),
    data: text('Worked-out rows as CSV or JSON text, typed here, not written to a file first. Kept in row order unless sort is true.'),
    kind: {
      type: 'string',
      enum: [
        'line', 'bar', 'hist', 'scatter', 'heat', 'spark', 'change', 'range', 'timeline', 'checks', 'fit', 'qq', 'overview', 'pairs', 'survival',
        'violin', 'ridge', 'box', 'swarm', 'ecdf', 'calendar', 'corr', 'density', 'candle', 'waterfall',
        'bump', 'flow', 'treemap', 'contour', 'cluster', 'network', 'map', 'surface',
      ],
      description:
        'Left out, chosen from the columns: times and numbers make lines, names and one number bars, one number a histogram, two numbers a scatter. Name it for: change (names measured twice, before and after, as arrows; also rankings then and now; never for a question about change over time when there are more than two dates: that is a line), range (latency by endpoint, percentiles, spread of groups: p50, p95, p99 per name from raw rows), timeline (CI jobs, cron runs, trace spans: what ran when, how long, what failed), checks (test or build results run after run: broken since when, or flaky), heat with only x set to a time column (rows counted by hour), hist with by (one distribution per group, on the same bins), fit (a least-squares line of one number y on one number x, linear axes; name both), qq (one number y against normal quantiles; y only, no x), overview (every column of a file in a line: type, percent missing, spread; the first look at a file you do not know), pairs (two to four number columns named in y, in the order wanted: a scatter of every pair, and how each column is spread), survival (how long until something happens, where some have not had it yet: x is the time that passed, a number of 0 or more, its unit in unit; y is one column that is 1 where the event came and 0 where the row was last seen without it, censored, which is not a failure; by gives each group its own curve). Asked for by name only: violin, ridge, box, swarm, ecdf (how the values of one y are spread, a shape for each name in x: ecdf for the share under a limit, swarm for few rows, a dot each), calendar (x dates, one y: a cell a day), corr (which number columns move together: y lists them, or left out takes all; no x, z or by), density (x and y numbers, too many points for a scatter), candle (x time, y exactly open, high, low, close in that order, z the volume if there is one), waterfall (x the steps in order, one y of ups and downs), bump (ranks over time: x the period, by the names, one y), flow (x the first stage, y the later stages in order, five in all at most, z the amount), treemap (parts of a whole: x the names, one y, by the parent), contour (x and y numbers: where the points crowd; with z, heights at every x and y), cluster (which rows are alike: x their names, y the number columns to compare), network (x and y the two ends of a link, z its weight), map (x countries and y a value, or x longitude, y latitude and z a weight), surface (x and y numbers, z the height at every x and y; turn). None of these takes facet, per, share or target.',
    },
    x: text('The column along the chart.'),
    y: {
      type: 'array',
      items: { type: 'string' },
      description: 'The value columns, as a list even for one. a/b is the ratio of two columns row by row (also a-b, a+b, a*b, a number on one side, or 100*a/b); with unit % a ratio of two columns is times 100 by itself: use it when the question sets two things in unlike units against each other. Where kind asks for several, their order counts, and a name with a comma in it stays one item. From calendar to surface in the list of kinds, only plain column names, no a/b.',
    },
    z: text('The value column of a heatmap. Candle: the volume. Flow: the amount. Network: the weight of a link. Map of longitude and latitude: the weight of a point. Contour and surface: the height.'),
    by: text('A column that splits the rows into one series each. Bars: with x another column, a bar for each pair (x region, by tier); alone, by names the bars. Violin: with x, two values are its two halves (blank cells are no half); alone, by names the violins. Ridge: alone only, it takes no second split. Box, swarm, ecdf: with x, a colour for each value; alone, names the groups. Density: a panel for each value. Bump: the names. Treemap: the parent. The other kinds asked for by name take no by: use where.'),
    facet: text(
      'A column that splits the rows into small charts on shared scales. Lines: with by, or with several y, each of at most four panels holds those lines, such as actual and predicted per region. Bars: a bar for each pair.',
    ),
    title: text('Short.'),
    unit: text('What one value is, in the words of the person: ms, %, $, million people, insects per plot. Give it every time.'),
    lead: { type: 'string', enum: ['highest', 'lowest'], description: 'The end the question asks about: lowest for the least, the fewest, the smallest, the weakest, the cheapest. It comes first, is lit and leads the sentence. Bars, change, and lines with several series.' },
    better: { type: 'string', enum: ['higher', 'lower'], description: 'Which way is good: lower for time, cost, errors, what is left over; higher for scores, uptime, sales. The sentence then says best and worst, improved and worsened; without lead the title says what is lit (slower, worst, a name), else the good bar, or the line that moved most. Leave it out when the names are too close to call one best.' },
    label: text('Scatters: the column that names each point (a model, a country, a player). The points that stand out furthest from the trend then carry their name. For which stand out, which are the best value.'),
    index: flag('Lines with several series: each as percent change from its first value, with the real values kept in the labels. For how did they do, which did best, which fell most.'),
    cumulative: flag('Lines: the running total of y in time order, for progress towards a goal; with target.'),
    due: text('With target: the date the goal is for, such as 2027-03-31; draws the even pace and says where the present rate lands.'),
    since: text('With index: the date or x value the change is counted from, such as the day an event began; where rows lie before it, the change is counted from the level before it.'),
    log: flag('A log scale, for lines, scatters, density, candle and the kinds that show a spread; a histogram gets bins that double.'),
    linear: flag('Lines: never switch to a log scale by itself.'),
    tz: text('utc, local, +05:30 or a zone name such as America/Chicago. Left out: the offset that the times in the file carry, where they all carry one, else utc.'),
    bins: count('How many bins a histogram has, if not the default.'),
    per: {
      type: 'string',
      enum: ['day', 'week', 'month', 'quarter', 'year', 'decade', 'weekday', 'hour'],
      description: 'Bars, or lines when kind is line, with x a time column or a column of years. With no y: the rows counted per period (releases a month, errors a day). With y: the mean of y in each period (deaths a year, by decade), or its total with sum. Left out, the period is chosen. A line keeps a period with no value as a gap. weekday and hour (bar or heat only) fold the whole file onto the seven days of the week or the hours of the day: an average Tuesday, an average 9 o clock.',
    },
    sum: flag('Bars with y, or lines with per: the total of each name or period, where a mean would be drawn. Only for amounts and counts: never add up rates, percents, latencies or levels.'),
    mean: flag('Bars with y, or lines with per: the mean of each name or period, where a total would be drawn (amounts, counts).'),
    from: text('Only the rows from this x on: a time or the start of one (1950, 1950-03, 2026-11-05) or a number. With to, the period the question names.'),
    to: text('Only the rows up to this x, with the whole of a year, month or day that is named: to 1959 keeps all of 1959.'),
    top: count('How many series or bars to draw.'),
    sort: flag('Bars: largest first, even when the names have an order (months, weekdays, versions). Without an order they are sorted anyway.'),
    share: flag('Bars: each as its percent of the total.'),
    ci: flag('Means with their 95% t interval. Bars of means: a whisker and 2.74 ± 0.49. Lines with several rows at each x: the mean at each x with a faint band. A note says which intervals overlap.'),
    order: text('Groups to put first, in this order, separated by commas: Low,Medium,High. The rest follow in their usual order. Bars, hist, box, violin, ridge, swarm, ecdf, the rows of a heat map, the groups of a scatter. A name not in the data is an error that lists the real ones.'),
    target: text('A number to compare with. Bars: a tick on each bar, from a column name or one number (a budget, a limit, a goal). Histograms: a limit, and the sentence gives the share over it. Lines: the limit or the goal as a rule, and how far off it is. Scatters: a level such as 0 for residuals, or x for the line y = x (predicted against actual), with the points on each side counted. A line chart takes x too, as for a ROC curve.'),
    fine: flag(
      'Lines and scatters: braille dots: twice the vertical detail, fainter in some fonts. For long, dense series.',
    ),
    free: flag('With facet: each small chart on its own y scale, to compare shapes, not sizes.'),
    mark: {
      type: 'array',
      items: { type: 'string' },
      maxItems: 6,
      description: 'Lines: points to label, each an x value, X=LABEL, max, min, last or jump. Left out, the chart marks by itself what happened: a lasting change of level (with a rule at the mean before and after), a lone peak, a lone dip, a crossing. Add X=LABEL for an event you know of that the question is about; none leaves all marks out.',
    },
    vs: text('Lines and bars: path of a second file. file is now, this one is before.'),
    last: count('Only the last N rows.'),
    where: {
      type: 'array',
      items: { type: 'string' },
      description:
        'Only the rows where a column has a value, or with != does not: status=passed, region!=EU. When the question is about speed, size or a level and the file marks runs that failed or were cancelled, leave those out here and say so: one failed run reads as a dip or a recovery that is not there.',
    },
    style: {
      type: 'string',
      enum: ['area', 'stroke', 'block'],
      description: 'Lines: how they are drawn, if not the default.',
    },
    overlay: flag('Series of by share one plot by themselves; no longer needed.'),
    raw: flag('Lines: every single row, also where so many rows would be drawn as the mean of each day or week. Scatter: dots, also where they merge into a block.'),
    gap: flag("Lines: a close race (standings, a title fight, running totals that stay near each other) drawn as each one's distance behind the leader, where plain lines would lie on top of each other."),
    turn: { type: 'number', description: 'Surface: the degrees it is turned by, to see behind a peak, such as 120 or 22.5.' },
  },
}

type Input = {
  file?: string
  out?: string
  data?: string
  kind?: string
  x?: string
  y?: string[] | string
  z?: string
  by?: string
  facet?: string
  title?: string
  unit?: string
  lead?: string
  better?: string
  index?: boolean
  label?: string
  since?: string
  due?: string
  cumulative?: boolean
  log?: boolean
  linear?: boolean
  tz?: string
  bins?: number
  per?: string
  sum?: boolean
  mean?: boolean
  from?: string
  to?: string
  top?: number
  sort?: boolean
  share?: boolean
  ci?: boolean
  order?: string
  target?: string
  fine?: boolean
  free?: boolean
  mark?: string[] | string
  vs?: string
  last?: number
  where?: string[] | string
  style?: string
  overlay?: boolean
  raw?: boolean
  gap?: boolean
  turn?: number
}

type Drawing = { width: number; lines: string[] }
type From = { argv: string[]; rows?: string; palette: string }
type Details = { drawings: Drawing[]; from?: From }

// A model sometimes sends one column or mark as a bare string where a list is asked.
const columns = (value: string[] | string | undefined): string[] =>
  value === undefined ? [] : Array.isArray(value) ? value : [String(value)]

// Some models put @ in front of a path, as Pi's own tools allow.
const path = (value: string): string => value.replace(/^@/, '')

const args = (input: Input): string[] => {
  const out: string[] = []
  const y = columns(input.y)

  if (input.kind !== undefined) out.push(input.kind)
  out.push(input.file === undefined ? '-' : path(input.file))
  if (input.x !== undefined) out.push('-x', input.x)
  // One flag for each: a name may hold a comma of its own.
  for (const one of y) out.push('-y', one)
  if (input.z !== undefined) out.push('-z', input.z)
  if (input.by !== undefined) out.push('--by', input.by)
  if (input.facet !== undefined) out.push('--facet', input.facet)
  if (input.title !== undefined) out.push('--title', input.title)
  if (input.unit !== undefined) out.push('--unit', input.unit)
  if (input.lead !== undefined) out.push('--lead', input.lead)
  if (input.better !== undefined) out.push('--better', input.better)
  if (input.index === true) out.push('--index')
  if (input.label !== undefined) out.push('--label', input.label)
  if (input.since !== undefined) out.push('--since', String(input.since))
  if (input.due !== undefined) out.push('--due', String(input.due))
  if (input.cumulative === true) out.push('--cumulative')
  if (input.log === true) out.push('--log')
  if (input.linear === true) out.push('--linear')
  if (input.tz !== undefined) out.push('--tz', input.tz)
  if (input.bins !== undefined) out.push('--bins', String(input.bins))
  if (input.per !== undefined) out.push('--per', input.per)
  if (input.sum === true) out.push('--sum')
  if (input.mean === true) out.push('--mean')
  if (input.from !== undefined) out.push('--from', String(input.from))
  if (input.to !== undefined) out.push('--to', String(input.to))
  if (input.top !== undefined) out.push('--top', String(input.top))
  if (input.sort === true) out.push('--sort')
  if (input.share === true) out.push('--share')
  if (input.ci === true) out.push('--ci')
  if (input.order !== undefined) out.push('--order', input.order)
  if (input.target !== undefined) out.push('--target', String(input.target))
  if (input.fine === true) out.push('--fine')
  if (input.free === true) out.push('--free')
  for (const mark of columns(input.mark)) out.push('--mark', mark)
  if (input.vs !== undefined) out.push('--vs', path(input.vs))
  if (input.last !== undefined) out.push('--last', String(input.last))
  for (const where of columns(input.where)) out.push('--where', where)
  if (input.style !== undefined) out.push('--style', input.style)
  if (input.overlay === true) out.push('--overlay')
  if (input.raw === true) out.push('--raw')
  if (input.gap === true) out.push('--gap')
  if (input.turn !== undefined) out.push('--turn', String(input.turn))

  return out
}

// Options that only dress a chart. Where the kind asked for has no place for
// one, the chart is drawn without it: a refusal would cost the person a wait and
// leave a failed call on the screen, and nothing false is drawn without it.
const SOFT = ['mark', 'better', 'lead', 'label', 'free', 'overlay', 'fine', 'style', 'unit', 'order'] as const

const without = (input: Input, refusal: string): [Input, string] | undefined => {
  const asked = /--([a-z]+)/.exec(refusal.split('\n')[0] ?? '')?.[1]
  const name = SOFT.find(one => one === asked)

  if (name === undefined || input[name] === undefined) return undefined
  const { [name]: _, ...rest } = input

  return [rest, name]
}

const leftOut = (names: string[]): string[] =>
  names.length === 0 ? [] : [`Drawn without ${names.join(', ')}: this chart has no place for it.`]

// The program: TREND_BIN, else the one npm installed with this package, else
// `trend` on PATH.
const program = (): string => {
  if (process.env.TREND_BIN) return process.env.TREND_BIN
  const exe = process.platform === 'win32' ? 'trend.exe' : 'trend'
  try {
    return createRequire(import.meta.url).resolve(`trendsetter-cli-${process.platform}-${process.arch}/bin/${exe}`)
  } catch {
    return 'trend'
  }
}

// Runs the binary and gives back its stdout. A failure throws with its stderr,
// which Pi shows to the person and the model as the tool's error.
const run = (
  argv: string[],
  cwd: string,
  stdin: string | undefined,
  signal: AbortSignal | undefined,
): Promise<string> => {
  const bin = program()

  return new Promise((resolve, reject) => {
    const child = execFile(
      bin,
      argv,
      { cwd, signal, timeout: 60_000, maxBuffer: 16 * 1024 * 1024, encoding: 'utf8' },
      (error, stdout, stderr) => {
        if (error === null) return resolve(stdout)
        if ((error as NodeJS.ErrnoException).code === 'ENOENT')
          return reject(
            new Error(
              `The ${bin} program did not start; install it with: npm install -g trendsetter-cli`,
            ),
          )
        reject(new Error(stderr.trim() || error.message))
      },
    )
    // The binary may exit before it has read all of stdin; its own message says why.
    child.stdin?.on('error', () => {})
    child.stdin?.end(stdin ?? '')
  })
}

const paletteFor = (appearance: string | undefined): string => {
  const asked = process.env.TREND_THEME

  if (asked !== undefined && THEMES.includes(asked)) return asked
  return appearance === 'light' ? 'paper' : 'ember'
}

// What the person may be shown: a whole chart drawn for them. The model's text
// carries its stats, so it never stands in, for a new result or a saved one.
const NOT_DRAWN = 'chart not drawn here'

const isDrawing = (value: unknown): value is Drawing =>
  typeof value === 'object' &&
  value !== null &&
  typeof (value as Drawing).width === 'number' &&
  Array.isArray((value as Drawing).lines) &&
  (value as Drawing).lines.every(line => typeof line === 'string')

// A component is anything with render(width) and invalidate().
const component = (render: (width: number) => string[]) => ({ render, invalidate() {} })

// What was typed after the command, split as a shell splits plain words: quotes
// keep a name with spaces together.
const words = (typed: string): string[] =>
  [...typed.matchAll(/(?:[^\s"']+|"[^"]*"|'[^']*')+/g)].map(one => one[0].replace(/"([^"]*)"|'([^']*)'/g, '$1$2'))

// Rows that were typed into a call go in by a pipe; the keys come from the
// terminal itself.
const PIPE = 'printf %s "$TREND_ROWS" | "$0" "$@"'

// The palette is xterm's: a colour goes to the shared code as hex and comes
// back as the index it was.
const hex = (index: number): string => {
  const cube = (n: number) => (n === 0 ? 0 : 55 + 40 * n)
  const i = index - 16
  const rgb = index < 232 ? [cube(Math.floor(i / 36)), cube(Math.floor(i / 6) % 6), cube(i % 6)] : Array(3).fill(8 + 10 * (index - 232))

  return `#${rgb.map(n => n.toString(16).padStart(2, '0')).join('')}`
}

const runsOf = (line: string): Run[] => {
  const out: Run[] = []
  let style: Omit<Run, 't'> = {}

  for (const [, codes, text] of line.matchAll(/\x1b\[([\d;]*)m|([^\x1b]+)/g)) {
    if (text !== undefined) {
      out.push({ t: text, ...style })
      continue
    }
    const n = (codes || '0').split(';').map(Number)

    for (let i = 0; i < n.length; i += 1) {
      if (n[i] === 0) style = {}
      else if (n[i] === 1) style = { ...style, b: true }
      else if (n[i] === 4) style = { ...style, u: true }
      else if (n[i] === 38 || n[i] === 48) {
        style = { ...style, [n[i] === 38 ? 'fg' : 'bg']: hex(n[i + 2] ?? 16) }
        i += 2
      }
    }
  }

  return out
}

const coded = (runs: Run[]): string =>
  runs
    .map(run => {
      const index = (color: string | undefined) => /\d+(?=\))/.exec(indexed(color) ?? '')?.[0]
      const [fg, bg] = [index(run.fg), index(run.bg)]
      const codes = [run.b ? '1' : '', run.u ? '4' : '', fg === undefined ? '' : `38;5;${fg}`, bg === undefined ? '' : `48;5;${bg}`]

      return `\x1b[${codes.filter(one => one !== '').join(';')}m${run.t}\x1b[0m`
    })
    .join('')

// What a mouse did on one chart, and what was told of it.
type Hands = { hand: Hand; isHeld: boolean; live?: Live; asked?: number; timer?: ReturnType<typeof setTimeout> }

// Pi does not say when the pointer leaves: the read-out goes by itself.
const REST = 4000
const NOTHING = { height: 0, areas: [], units: [], ground: [], ink: { cross: '', picked: '', both: '' } }

export default function (pi: ExtensionAPI) {
  // What the last chart of this session was drawn from.
  let last: { argv: string[]; rows?: string } | undefined

  // The chart in the chat is a still picture. This hands the whole terminal to
  // `trend explore` until the person leaves it.
  pi.registerCommand('explore-chart', {
    description: 'Open the last chart, or a data file, full screen: move, zoom, pick, filter; q comes back',
    handler: async (typed, ctx) => {
      const argv = words(typed)
      const chart = argv.length > 0 ? { argv, rows: undefined } : last

      if (ctx.mode !== 'tui') return ctx.ui.notify('explore-chart needs a terminal', 'error')
      if (chart === undefined) return ctx.ui.notify('No chart yet. Name a file: /explore-chart data.csv', 'info')

      const palette = chart.argv.includes('--theme') ? [] : ['--theme', paletteFor(ctx.ui.theme.appearance)]
      const all = ['explore', ...chart.argv, ...palette]

      try {
        // Without a terminal it draws the still chart, or says what is wrong.
        await run(all, ctx.cwd, chart.rows, undefined)
      } catch (error) {
        return ctx.ui.notify(error instanceof Error ? error.message : String(error), 'error')
      }

      await ctx.ui.custom<void>((tui, _theme, _keys, done) => {
        tui.stop()
        try {
          const own = { stdio: 'inherit' as const, cwd: ctx.cwd }

          if (chart.rows === undefined) spawnSync(program(), all, own)
          else spawnSync('/bin/sh', ['-c', PIPE, program(), ...all], { ...own, env: { ...process.env, TREND_ROWS: chart.rows } })
        } finally {
          tui.start()
          tui.requestRender(true)
          done()
        }

        return component(() => [])
      })
    },
  })

  pi.on('before_agent_start', event => {
    const options = event.systemPromptOptions

    if (options.selectedTools.includes(TOOL)) options.sections.trend_charts = GUIDE
  })

  pi.registerTool<any, Details>({
    name: TOOL,
    label: 'trend',
    description: DESCRIPTION,
    promptSnippet: 'Draw a chart from a data file; the person sees it in colour under the call',
    parameters: SCHEMA as any,
    // The chart is a painted card of its own, so no tinted tool box around it.
    renderShell: 'self',

    async execute(_id, params, signal, _onUpdate, ctx) {
      let input = params as Input

      if (input.file === undefined && input.data === undefined)
        throw new Error('Give file (a path) or data (rows as CSV or JSON text).')

      const stdin = input.file === undefined ? input.data : undefined
      const trend = (argv: string[], extra: string[]) => run([...argv, ...extra], ctx.cwd, stdin, signal)
      const dropped: string[] = []
      const palette = ctx.mode === 'tui' ? paletteFor(ctx.ui.theme.appearance) : ''
      const image = input.out === undefined ? [] : ['--out', path(input.out), ...(palette ? ['--theme', palette] : [])]
      let isKept =
        input.data !== undefined && input.sort !== true && (input.kind === undefined || input.kind === 'bar')
      let active: string[]
      let plain: string | undefined

      do {
        active = isKept ? [...args(input), '--as-is'] : args(input)
        try {
          plain = await trend(active, ['--format', 'text', '--color', 'always', '--stats', '-w', String(MODEL_WIDTH), ...image])
        } catch (error) {
          const why = error instanceof Error ? error.message : String(error)
          const less = without(input, why)

          if (less !== undefined) {
            input = less[0]
            dropped.push(less[1])
          } else if (isKept && input.kind === undefined && why.includes('--as-is')) isKept = false
          else throw error
        }
      } while (plain === undefined)

      const drawings: Drawing[] = []
      const from: From = { argv: active, rows: stdin, palette }

      last = from

      if (ctx.mode === 'tui') {
        // Two columns go to the padding on the left and right.
        const room = (process.stdout.columns || MODEL_WIDTH + 2) - 2
        const own = Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, room))
        const widths = [...new Set([...WIDTHS, own])].sort((a, b) => a - b)
        const drawn = await Promise.allSettled(
          widths.map(width => trend(active, ['--color', 'always', '--theme', palette, '-w', String(width)])),
        )

        drawn.forEach((one, i) => {
          if (one.status === 'fulfilled')
            drawings.push({ width: widths[i]!, lines: one.value.replace(/\n+$/, '').split('\n') })
        })
      }

      const saved = input.out === undefined ? [] : [`Saved ${path(input.out)}.`]
      return { content: [{ type: 'text', text: [plain.trimEnd(), ...leftOut(dropped), ...saved, AFTER].join('\n\n') }], details: { drawings, from } }
    },

    renderCall(input, theme, context) {
      const { file } = (input ?? {}) as Input
      // The title stands on the chart itself, so it is not said twice.
      const shown = file === undefined ? '· from the worked-out numbers' : `· ${path(file).split('/').pop() ?? file}`
      const pad = ' '.repeat(context.outputPad)
      const line = `${pad}${theme.fg('toolTitle', theme.bold('trend'))} ${theme.fg('muted', shown)}`

      return component(width => [truncateToWidth(line, width)])
    },

    // `expanded` is not looked at: the chart is always shown whole.
    renderResult(result, _options, theme, context) {
      const pad = ' '.repeat(context.outputPad)
      const said = result.content.map(one => (one.type === 'text' ? one.text : '')).join('\n')
      const saved: unknown = result.details?.drawings
      const drawings = Array.isArray(saved) ? saved.filter(isDrawing) : []

      const from = result.details?.from
      const hands: Hands = ((context.state as { hands?: Hands }).hands ??= { hand: {}, isHeld: false })
      let shown: Drawing | undefined

      // Asked once for a width, the first time the mouse is on the chart. The
      // file is read again for that, so it has to draw the same chart still.
      const ask = async (from: From, drawing: Drawing) => {
        const told = (note: string): Live => ({ ...NOTHING, width: drawing.width, note })
        const flags = ['--theme', from.palette, '-w', String(drawing.width)]
        const trend = (format: string[]) => run([...from.argv, ...format, ...flags], context.cwd, from.rows, undefined)

        try {
          const now = await trend(['--color', 'always'])

          if (now.replace(/\n+$/, '') !== drawing.lines.join('\n'))
            hands.live = told('the file no longer draws this chart: it is a still picture now')
          else {
            const live: unknown = JSON.parse(await trend(['--format', 'live']))

            hands.live = isLive(live) ? live : told('nothing could be read out here')
          }
        } catch {
          hands.live = told('nothing could be read out here')
        }
        context.invalidate()
      }

      // No keys and no wheel are taken: those are the prompt's and the chat's.
      const handleMouse = (e: { type: string; button: string; x: number; y: number }) => {
        if (shown === undefined || from === undefined || context.isError || e.type === 'wheel') return undefined
        const x = e.x - context.outputPad

        if (!hands.isHeld && (x < 0 || x >= shown.width)) return undefined
        if (e.type !== 'move' && e.button !== 'left' && e.type !== 'release') return undefined
        if (hands.asked !== shown.width) {
          hands.asked = shown.width
          hands.live = undefined
          void ask(from, shown)
        }
        const kind = e.type === 'press' ? 'down' : e.type === 'release' || e.type === 'click' ? 'up' : 'move'

        if (kind === 'down') hands.isHeld = true
        hands.hand = moved(hands.hand, kind, { x, y: e.y }, hands.isHeld)
        if (kind === 'up') hands.isHeld = false
        clearTimeout(hands.timer)
        hands.timer = setTimeout(() => {
          if (hands.isHeld) return
          hands.hand = moved(hands.hand, 'leave', { x, y: e.y }, false)
          context.invalidate()
        }, REST)
        hands.timer.unref?.()

        return { handled: true, capture: kind === 'down', render: true }
      }

      const chart = component(width => {
        const room = Math.max(1, width - context.outputPad * 2)

        // The model reads the whole refusal; the person gets one quiet line.
        if (context.isError)
          return [truncateToWidth(pad + theme.fg('muted', `not drawn: ${(said.split('\n')[0] ?? '').replace(/^trend: /, '')}`), width)]
        if (drawings.length === 0) return [truncateToWidth(pad + theme.fg('muted', NOT_DRAWN), width)]

        const fitting = drawings.filter(one => one.width <= room)
        const drawing = fitting[fitting.length - 1] ?? drawings[0]!

        // Each line ends in a reset, so the card's background stops at its edge.
        // Only a window under the narrowest drawing cuts a line.
        const { hand, live } = hands
        const isTouched = live?.width === drawing.width && (hand.at !== undefined || hand.to !== undefined)
        const lines = isTouched ? drawn(drawing.lines.map(runsOf), drawing.width, live, hand).map(coded) : drawing.lines

        shown = drawing.width <= room ? drawing : undefined

        return lines.map(one => `${pad}${truncateToWidth(one, room, '')}\x1b[0m`)
      })

      return Object.assign(chart, { handleMouse })
    },
  })
}
