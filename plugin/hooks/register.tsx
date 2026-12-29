import type { EngineInterface, Register } from 'claude-code'
import type {} from '../types'
import { indexed, isLive, type Run } from './live'

// The chart tool: runs the `trend` binary on a file or on inline rows, hands
// the plain chart and its numbers to the model, and draws the coloured chart
// under the tool's row.

const TOOL = 'chart'
const LISTED = 'mcp__trend__chart'

// The chart is drawn once per width here, and the row picks the widest that
// fits, so a resized window still shows a chart that was made for it.
const WIDTHS = [48, 56, 64, 72, 76, 80, 90, 100, 110, 120, 132, 144]
// What the model reads: wide enough to be exact, narrow enough to stay cheap.
const MODEL_WIDTH = 80
// Columns the chart is set in from the left edge of the transcript.
const INDENT = 2
const BLANK = '\u00a0'

// What the model is told about when to chart and with what.
const GUIDE = {
  id: 'trend:charts',
  scope: 'session',
  text: [
    '# Charts',
    `For data that is in a file or that you worked out from one, draw with ${LISTED}, not mcp__easel__chart.`,
    '1. Look first. See the column names before a script uses them: no traceback on the screen. In one or two scripts over the whole file: range, gaps, repeats, impossible values, rows per group. Parse in a try: count bad rows and leave them out, never guess. Print little, say nothing between calls.',
    '2. Draw one chart of the very thing asked: "lost the most" is the count, with its rate in the name ("Hull, 0.6% of 4,100"), and "how often" the rate, with its count; "getting slower" has time along x with every period, not first against last; two suspects are both in it; a group is one line. Whoever sees only the chart must reach your verdict. Pass worked-out rows as data; pass the file where single points matter. Unlike units or sizes get a panel each (facet, free). Never average away the event asked about. Give unit and title.',
    '3. Answer first, in bold: the verdict with its number, one or two sentences in the measure drawn: a mean stays a mean. Then one line on anything odd (a gap, an outlier, too few rows, an end long before today), else what the chart cannot show: the rate behind a count, a likelier cause. Name the rows left out. No p-values, no table of the same numbers, under 90 words. No chart only where one number is all there is: "how much of X is online now?" has its history in the file, so draw the climb and say where it stands today.',
  ].join('\n\n'),
} as const

// Read by the model right before it writes its answer, where it counts most.
const AFTER =
  'The person sees this chart. Your next words are the verdict itself with its number, in bold, never what you did or checked: one or two sentences in the measure the chart draws, then one line on anything odd in the data or the one fact the chart cannot show. No table of the same numbers.'

type Drawing = { width: number; height: number; lines: Run[][] }
type Stored = { text: string; drawings: Drawing[]; from?: { argv: string[]; rows?: string } }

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

const SCHEMA = {
  type: 'object',
  properties: {
    out: { type: 'string', description: 'Save the same chart to this new .png or .svg path. Only when asked for a picture file, then tell the person where it was saved.' },
    file: {
      type: 'string',
      description:
        'Path of a CSV, TSV, JSON or JSON lines file, or a log (.log, .out, .txt with key=value or JSON lines). Any size: it is read from disk, not by you.',
    },
    data: {
      type: 'string',
      description:
        'Worked-out rows as CSV or JSON text, typed here, not written to a file first. Kept in row order unless sort is true.',
    },
    kind: {
      enum: [
        'line', 'bar', 'hist', 'scatter', 'heat', 'spark', 'change', 'range', 'timeline', 'checks', 'fit', 'qq', 'overview', 'pairs', 'survival',
        'violin', 'ridge', 'box', 'swarm', 'ecdf', 'calendar', 'corr', 'density', 'candle', 'waterfall',
        'bump', 'flow', 'treemap', 'contour', 'cluster', 'network', 'map', 'surface',
      ],
      description:
        'Left out, chosen from the columns: times and numbers make lines, names and one number bars, one number a histogram, two numbers a scatter. Name it for: change (names measured twice, before and after, as arrows; also rankings then and now; never for a question about change over time when there are more than two dates: that is a line), range (latency by endpoint, percentiles, spread of groups: p50, p95, p99 per name from raw rows), timeline (CI jobs, cron runs, trace spans: what ran when, how long, what failed), checks (test or build results run after run: broken since when, or flaky), heat with only x set to a time column (rows counted by hour), hist with by (one distribution per group, on the same bins), fit (a least-squares line of one number y on one number x, linear axes; name both), qq (one number y against normal quantiles; y only, no x), overview (every column of a file in a line: type, percent missing, spread; the first look at a file you do not know), pairs (two to four number columns named in y, in the order wanted: a scatter of every pair, and how each column is spread), survival (how long until something happens, where some have not had it yet: x is the time that passed, a number of 0 or more, its unit in unit; y is one column that is 1 where the event came and 0 where the row was last seen without it, censored, which is not a failure; by gives each group its own curve). Asked for by name only: violin, ridge, box, swarm, ecdf (how the values of one y are spread, a shape for each name in x: ecdf for the share under a limit, swarm for few rows, a dot each), calendar (x dates, one y: a cell a day), corr (which number columns move together: y lists them, or left out takes all; no x, z or by), density (x and y numbers, too many points for a scatter), candle (x time, y exactly open, high, low, close in that order, z the volume if there is one), waterfall (x the steps in order, one y of ups and downs), bump (ranks over time: x the period, by the names, one y), flow (x the first stage, y the later stages in order, five in all at most, z the amount), treemap (parts of a whole: x the names, one y, by the parent), contour (x and y numbers: where the points crowd; with z, heights at every x and y), cluster (which rows are alike: x their names, y the number columns to compare), network (x and y the two ends of a link, z its weight), map (x countries and y a value, or x longitude, y latitude and z a weight), surface (x and y numbers, z the height at every x and y; turn). None of these takes facet, per, share or target.',
    },
    x: { type: 'string', description: 'The column along the chart.' },
    y: {
      type: 'array',
      items: { type: 'string' },
      description: 'The value columns, as a list even for one. a/b is the ratio of two columns row by row (also a-b, a+b, a*b, a number on one side, or 100*a/b); with unit % a ratio of two columns is times 100 by itself: use it when the question sets two things in unlike units against each other. Where kind asks for several, their order counts, and a name with a comma in it stays one item. From calendar to surface in the list of kinds, only plain column names, no a/b.',
    },
    z: { type: 'string', description: 'The value column of a heatmap. Candle: the volume. Flow: the amount. Network: the weight of a link. Map of longitude and latitude: the weight of a point. Contour and surface: the height.' },
    by: {
      type: 'string',
      description: 'A column that splits the rows into one series each. Bars: with x another column, a bar for each pair (x region, by tier); alone, by names the bars. Violin: with x, two values are its two halves (blank cells are no half); alone, by names the violins. Ridge: alone only, it takes no second split. Box, swarm, ecdf: with x, a colour for each value; alone, names the groups. Density: a panel for each value. Bump: the names. Treemap: the parent. The other kinds asked for by name take no by: use where.',
    },
    facet: {
      type: 'string',
      description:
        'A column that splits the rows into small charts on shared scales. Lines: with by, or with several y, each of at most four panels holds those lines, such as actual and predicted per region. Bars: a bar for each pair.',
    },
    title: { type: 'string', description: 'Short.' },
    unit: { type: 'string', description: 'What one value is, in the words of the person: ms, %, $, million people, insects per plot. Give it every time.' },
    lead: { enum: ['highest', 'lowest'], description: 'The end the question asks about: lowest for the least, the fewest, the smallest, the weakest, the cheapest. It comes first, is lit and leads the sentence. Bars, change, and lines with several series.' },
    better: { enum: ['higher', 'lower'], description: 'Which way is good: lower for time, cost, errors, what is left over; higher for scores, uptime, sales. The sentence then says best and worst, improved and worsened; without lead the title says what is lit (slower, worst, a name), else the good bar, or the line that moved most. Leave it out when the names are too close to call one best.' },
    label: { type: 'string', description: 'Scatters: the column that names each point (a model, a country, a player). The points that stand out furthest from the trend then carry their name. For which stand out, which are the best value.' },
    index: { type: 'boolean', description: 'Lines with several series: each as percent change from its first value, with the real values kept in the labels. For how did they do, which did best, which fell most.' },
    cumulative: { type: 'boolean', description: 'Lines: the running total of y in time order, for progress towards a goal; with target.' },
    due: { type: 'string', description: 'With target: the date the goal is for, such as 2027-03-31; draws the even pace and says where the present rate lands.' },
    since: { type: 'string', description: 'With index: the date or x value the change is counted from, such as the day an event began; where rows lie before it, the change is counted from the level before it.' },
    log: { type: 'boolean', description: 'A log scale, for lines, scatters, density, candle and the kinds that show a spread; a histogram gets bins that double.' },
    linear: { type: 'boolean', description: 'Lines: never switch to a log scale by itself.' },
    tz: {
      type: 'string',
      description: 'utc, local, +05:30 or a zone name such as America/Chicago. Left out: the offset that the times in the file carry, where they all carry one, else utc.',
    },
    bins: { type: 'integer', description: 'How many bins a histogram has, if not the default.' },
    per: {
      enum: ['day', 'week', 'month', 'quarter', 'year', 'decade', 'weekday', 'hour'],
      description: 'Bars, or lines when kind is line, with x a time column or a column of years. With no y: the rows counted per period (releases a month, errors a day). With y: the mean of y in each period (deaths a year, by decade), or its total with sum. Left out, the period is chosen. A line keeps a period with no value as a gap. weekday and hour (bar or heat only) fold the whole file onto the seven days of the week or the hours of the day: an average Tuesday, an average 9 o clock.',
    },
    sum: { type: 'boolean', description: 'Bars with y, or lines with per: the total of each name or period, where a mean would be drawn. Only for amounts and counts: never add up rates, percents, latencies or levels.' },
    mean: { type: 'boolean', description: 'Bars with y, or lines with per: the mean of each name or period, where a total would be drawn (amounts, counts).' },
    from: {
      type: 'string',
      description: 'Only the rows from this x on: a time or the start of one (1950, 1950-03, 2026-11-05) or a number. With to, the period the question names.',
    },
    to: {
      type: 'string',
      description: 'Only the rows up to this x, with the whole of a year, month or day that is named: to 1959 keeps all of 1959.',
    },
    top: { type: 'integer', description: 'How many series or bars to draw.' },
    sort: { type: 'boolean', description: 'Bars: largest first, even when the names have an order (months, weekdays, versions). Without an order they are sorted anyway.' },
    share: { type: 'boolean', description: 'Bars: each as its percent of the total.' },
    ci: { type: 'boolean', description: 'Means with their 95% t interval. Bars of means: a whisker and 2.74 ± 0.49. Lines with several rows at each x: the mean at each x with a faint band. A note says which intervals overlap.' },
    order: { type: 'string', description: 'Groups to put first, in this order, separated by commas: Low,Medium,High. The rest follow in their usual order. Bars, hist, box, violin, ridge, swarm, ecdf, the rows of a heat map, the groups of a scatter. A name not in the data is an error that lists the real ones.' },
    target: { type: 'string', description: 'A number to compare with. Bars: a tick on each bar, from a column name or one number (a budget, a limit, a goal). Histograms: a limit, and the sentence gives the share over it. Lines: the limit or the goal as a rule, and how far off it is. Scatters: a level such as 0 for residuals, or x for the line y = x (predicted against actual), with the points on each side counted. A line chart takes x too, as for a ROC curve.' },
    fine: {
      type: 'boolean',
      description:
        'Lines and scatters: braille dots: twice the vertical detail, fainter in some fonts. For long, dense series.',
    },
    free: {
      type: 'boolean',
      description: 'With facet: each small chart on its own y scale, to compare shapes, not sizes.',
    },
    mark: {
      type: 'array',
      items: { type: 'string' },
      maxItems: 6,
      description: 'Lines: points to label, each an x value, X=LABEL, max, min, last or jump. Left out, the chart marks by itself what happened: a lasting change of level (with a rule at the mean before and after), a lone peak, a lone dip, a crossing. Add X=LABEL for an event you know of that the question is about; none leaves all marks out.',
    },
    vs: {
      type: 'string',
      description: 'Lines and bars: path of a second file. file is now, this one is before.',
    },
    last: { type: 'integer', description: 'Only the last N rows.' },
    where: {
      type: 'array',
      items: { type: 'string' },
      description:
        'Only the rows where a column has a value, or with != does not: status=passed, region!=EU. When the question is about speed, size or a level and the file marks runs that failed or were cancelled, leave those out here and say so: one failed run reads as a dip or a recovery that is not there.',
    },
    style: { enum: ['area', 'stroke', 'block'], description: 'Lines: how they are drawn, if not the default.' },
    overlay: {
      type: 'boolean',
      description: 'Series of by share one plot by themselves; no longer needed.',
    },
    raw: {
      type: 'boolean',
      description: 'Lines: every single row, also where so many rows would be drawn as the mean of each day or week. Scatter: dots, also where they merge into a block.',
    },
    gap: { type: 'boolean', description: "Lines: a close race (standings, a title fight, running totals that stay near each other) drawn as each one's distance behind the leader, where plain lines would lie on top of each other." },
    turn: { type: 'number', description: 'Surface: the degrees it is turned by, to see behind a peak, such as 120 or 22.5.' },
  },
} as const

// A model sometimes sends one column or mark as a bare string where a list is asked.
const columns = (value: string[] | string | undefined): string[] =>
  value === undefined ? [] : typeof value === 'string' ? [value] : value

const args = (input: Input): string[] => {
  const out: string[] = []
  const y = columns(input.y)

  if (input.kind !== undefined) out.push(input.kind)
  out.push(input.file ?? '-')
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
  if (input.vs !== undefined) out.push('--vs', input.vs)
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

// What was drawn, in a few words: the file by name, or how the rows came about.
const called = (input: unknown): string => {
  const { file } = (input ?? {}) as Input

  return typeof file === 'string' ? `· ${file.split('/').pop() ?? file}` : '· from the worked-out numbers'
}

// The binary's themes; dark and light are its older names for two of them.
const THEMES = ['ember', 'ink', 'paper', 'dark', 'light']

const isRun = (value: unknown): value is Run =>
  typeof value === 'object' && value !== null && typeof (value as Run).t === 'string'

const isDrawing = (value: unknown): value is Drawing =>
  typeof value === 'object' &&
  value !== null &&
  Array.isArray((value as Drawing).lines) &&
  (value as Drawing).lines.every(line => Array.isArray(line) && line.every(isRun)) &&
  typeof (value as Drawing).width === 'number'

// Shown where there is no chart drawn for the person. The stored text is the
// model's, stats and all, so it never stands in.
const NOT_DRAWN = '  chart not drawn here'

const isStored = (value: unknown): value is Stored =>
  typeof value === 'object' &&
  value !== null &&
  typeof (value as Stored).text === 'string' &&
  Array.isArray((value as Stored).drawings)

const parse = (output: unknown): Stored | undefined => {
  if (isStored(output)) return output
  if (typeof output !== 'string') return undefined
  try {
    const value: unknown = JSON.parse(output)

    return isStored(value) ? value : undefined
  } catch {
    return undefined
  }
}

// Easel's one-series charts: Easel keeps the call and its result, and only the
// drawing the person sees is replaced. Anything in doubt stays Easel's.
const EASEL = 'mcp__easel__chart'
const CREDIT = "drawn by trend from Easel's input"
const EASEL_STATE = { plugin: 'trend', key: 'easel' } as const

// The arguments of Easel's this plugin can honour. A call with any other
// (combine, or one added by a later Easel) is left for Easel to draw.
const EASEL_KEYS = ['data', 'x', 'y', 'by', 'form', 'log', 'marks', 'title', 'unit', 'top', 'zone']

type Row = Record<string, unknown>

const isRow = (value: unknown): value is Row =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

// The rows of the table in the call: records, JSON records, or plain CSV or
// TSV. Nothing for what is not read with certainty (an earlier result's id,
// markdown, quoted fields).
const table = (data: unknown): Row[] | undefined => {
  if (Array.isArray(data)) return data.length > 0 && data.every(isRow) ? data : undefined
  if (typeof data !== 'string') return undefined
  const text = data.trim()

  if (text.startsWith('[')) {
    try {
      return table(JSON.parse(text) as unknown[])
    } catch {
      return undefined
    }
  }
  if (!text.includes('\n') || text.startsWith('|') || text.startsWith('{') || text.includes('"'))
    return undefined
  const [head = '', ...body] = text.split(/\r?\n/).filter(line => line.trim() !== '')
  const mark = head.includes('\t') ? '\t' : ','
  const names = head.split(mark).map(name => name.trim())
  const cells = body.map(line => line.split(mark).map(cell => cell.trim()))

  if (cells.length === 0 || cells.some(row => row.length !== names.length)) return undefined

  return cells.map(row => Object.fromEntries(names.map((name, i) => [name, row[i]])))
}

const isNumbers = (rows: Row[], name: string): boolean => {
  const values = rows.map(row => row[name]).filter(value => value !== undefined && value !== null && value !== '')

  return values.length > 0 && values.every(value => Number.isFinite(Number(value)))
}

// Easel's input as a trend run, only where the chart has one series and the
// mapping is faithful; nothing otherwise.
const fromEasel = (
  input: Record<string, unknown>,
): { args: string[]; stdin: string } | undefined => {
  if (Object.keys(input).some(key => !EASEL_KEYS.includes(key))) return undefined
  const { data, x, y, by, form, log, marks, title, unit, top, zone } = input

  if (form !== 'line' && form !== 'columns' && form !== 'bars') return undefined
  if (by !== undefined && !(Array.isArray(by) && by.length === 0)) return undefined
  if (x !== undefined && typeof x !== 'string') return undefined
  const rows = table(data)

  if (rows === undefined) return undefined
  const names = [...new Set(rows.flatMap(row => Object.keys(row)))]

  if (x !== undefined && !names.includes(x)) return undefined
  if (y !== undefined && !(Array.isArray(y) && y.length <= 1)) return undefined
  const numbers = names.filter(name => name !== x && isNumbers(rows, name))
  const wanted: unknown = Array.isArray(y) && y.length === 1 ? y[0] : numbers.length === 1 ? numbers[0] : undefined

  if (typeof wanted !== 'string' || !names.includes(wanted) || !isNumbers(rows, wanted))
    return undefined
  // Rows that share an x are Easel's to combine: a column that splits them
  // would be a second series.
  const along = x ?? names.find(name => name !== wanted)

  if (along !== undefined && new Set(rows.map(row => String(row[along]))).size !== rows.length)
    return undefined

  const kind = form === 'line' || (form === 'columns' && rows.length > 24) ? 'line' : 'bar'
  const args: string[] = [kind, '-']

  if (x !== undefined) args.push('-x', x)
  args.push('-y', wanted)
  if (log === true) args.push('--log')
  if (title !== undefined) args.push('--title', String(title))
  if (unit !== undefined) args.push('--unit', String(unit))
  if (top !== undefined) args.push('--top', String(top))
  if (zone !== undefined) {
    if (zone !== 'utc' && zone !== 'local') return undefined
    args.push('--tz', zone)
  }
  if (marks !== undefined) {
    if (!Array.isArray(marks) || (marks.length > 0 && kind !== 'line')) return undefined
    for (const one of marks) {
      const { at, label } = (one ?? {}) as { at?: unknown; label?: unknown }

      if (typeof at !== 'string' && typeof at !== 'number') return undefined
      args.push('--mark', typeof label === 'string' ? `${at}=${label}` : String(at))
    }
  }

  return { args, stdin: typeof data === 'string' ? data : JSON.stringify(data) }
}

// The program: the bin option, else the one installed beside this plugin, else
// `trend` on PATH (on Windows also npm's global folder, whose `trend` is a .cmd
// that cannot be run without a shell).
const locate = async ($: EngineInterface, bin: string): Promise<string> => {
  if (bin !== 'trend') return bin
  try {
    const { sysname, machine } = await $.session.machine()
    const os = sysname === 'Darwin' ? 'darwin' : sysname === 'Linux' ? 'linux' : 'win32'
    const arch = /^(arm64|aarch64)$/.test(machine) ? 'arm64' : machine.startsWith('arm') ? 'arm' : 'x64'
    const exe = os === 'win32' ? 'trend.exe' : 'trend'
    const own = `trendsetter-cli-${os}-${arch}/bin/${exe}`
    const places = [`${$.plugin.root}/node_modules/${own}`]
    if (os === 'win32') {
      const global = `${await $.env.get('APPDATA')}/npm/node_modules`
      places.push(`${global}/${own}`, `${global}/trendsetter-cli/node_modules/${own}`)
    }
    for (const place of places) if (await $.fs.exists(place)) return place
  } catch {
    // Unknown machine: PATH is left to answer.
  }
  return bin
}

// What was typed after the command, split as a shell splits plain words: quotes
// keep a name with spaces together.
const words = (typed: string): string[] =>
  [...typed.matchAll(/(?:[^\s"']+|"[^"]*"|'[^']*')+/g)].map(one => one[0].replace(/"([^"]*)"|'([^']*)'/g, '$1$2'))

// Rows that were typed into a call go in by a pipe; the keys come from the
// terminal itself.
const PIPE = 'printf %s "$TREND_ROWS" | "$0" "$@"'

const EXPLORE = 'explore-chart'

// What a Client takes is at most 100,000 characters.
const MOST = 95_000
// A chart with nothing to say under the mouse but a note.
const NOTHING = { height: 0, areas: [], units: [], ground: [], ink: { cross: '', picked: '', both: '' } }

export const register: Register = (on, options) => {
  // What the last chart of this session was drawn from.
  let last: { argv: string[]; rows?: string } | undefined
  // The charts on the screen, by call, and those that are to stay still.
  const shown = new Map<string, Stored>()
  const still = new Set<string>()

  const bin =
    typeof options.bin === 'string' && options.bin !== '' ? options.bin : 'trend'
  // The palette is fixed xterm colours, so the terminal's background has to be
  // told: there is no way to ask Apple Terminal for it.
  const theme =
    typeof options.theme === 'string' && THEMES.includes(options.theme) ? options.theme : 'ember'

  on('session.start', async ($, e, next) => {
    await $.tool.register({
      name: TOOL,
      title: 'trend',
      description:
        'Draws one coloured terminal chart, which the person sees under the call, from the rows you worked out (data) or from a data file (CSV, TSV, JSON, JSONL, logs), and gives you its text and exact numbers. Use it once, after you know the answer, for a chart that shows that answer. Kinds: line, bar, hist, scatter, heat, range, change, timeline, checks, spark, fit, qq, overview, pairs, survival, violin, ridge, box, swarm, ecdf, calendar, corr, density, candle, waterfall, bump, flow, treemap, contour, cluster, network, map, surface. Give unit and title.',
      inputSchema: SCHEMA,
      isDeferred: false,
      isReadOnly: true,
      isConcurrencySafe: true,
      searchHint: 'chart graph plot histogram scatter heatmap sparkline csv',
    })
    await $.command.register({
      name: EXPLORE,
      description: 'Open the last chart, or a data file, full screen: move, zoom, pick, filter; q comes back',
      argumentHint: '[file and trend options]',
      isTerminalOnly: true,
    })

    return next(e)
  })

  // The chart in the chat is a still picture. This hands the whole terminal to
  // `trend explore` until the person leaves it.
  on('command.run', { command: EXPLORE }, async ($, e) => {
    const typed = words(e.args)
    const chart = typed.length > 0 ? { argv: typed } : last

    if (chart === undefined) return { text: `No chart yet. Name a file: /${EXPLORE} data.csv` }

    const program = await locate($, bin)
    const rows = 'rows' in chart ? chart.rows : undefined
    const argv = [program, 'explore', ...chart.argv, ...(chart.argv.includes('--theme') ? [] : ['--theme', theme])]

    try {
      // Without a terminal it draws the still chart, or says what is wrong.
      const tried = await $.process.run(argv, rows === undefined ? {} : { stdin: rows })

      if (tried.exitCode !== 0) return { text: tried.stderr.trim().replace(/^trend: /, '') || `${bin} exited with ${tried.exitCode}` }
      if (rows === undefined) await $.process.run(argv, { terminal: true })
      else await $.process.run(['/bin/sh', '-c', PIPE, ...argv], { terminal: true, env: { TREND_ROWS: rows } })
    } catch (error) {
      return { text: `The chart did not open: ${error instanceof Error ? error.message : String(error)}` }
    }

    return { text: 'Back from the chart.' }
  })

  // Without this the model never calls the tool: the engine's own prompt names
  // another chart tool, which needs the rows typed into the call.
  on('prompt.compose', async ($, e, next) => {
    const composed = await next(e)

    if (!e.tools.includes(LISTED) || composed.sections.some(one => one.id === GUIDE.id))
      return composed

    return { sections: [...composed.sections, GUIDE] }
  })

  on('tool.run', { tool: LISTED }, async ($, e) => {
    let input = e as unknown as Input

    if (input.file === undefined && input.data === undefined)
      return { deny: 'Give file (a path) or data (rows as CSV or JSON text).' }

    const program = await locate($, bin)
    const init = input.file === undefined ? { stdin: input.data } : {}
    const run = (argv: string[], extra: string[]) =>
      $.process.run([program, ...argv, ...extra], init).catch(() => undefined)
    const image = input.out === undefined ? [] : ['--out', input.out, '--theme', theme]
    const read = (argv: string[]) =>
      run(argv, ['--format', 'text', '--color', 'always', '--stats', '-w', String(MODEL_WIDTH), ...image])
    const dropped: string[] = []
    let isKept =
      input.data !== undefined && input.sort !== true && (input.kind === undefined || input.kind === 'bar')
    let active = isKept ? [...args(input), '--as-is'] : args(input)
    let plain = await read(active)

    while (plain !== undefined && plain.exitCode !== 0) {
      const less = without(input, plain.stderr)

      if (less !== undefined) {
        input = less[0]
        dropped.push(less[1])
      } else if (isKept && input.kind === undefined && plain.stderr.includes('--as-is')) isKept = false
      else break
      active = isKept ? [...args(input), '--as-is'] : args(input)
      plain = await read(active)
    }

    if (plain === undefined)
      return {
        deny: `The ${bin} program did not start; install it with: npm install -g trendsetter-cli`,
      }
    if (plain.exitCode !== 0)
      return { deny: plain.stderr.trim() || `${bin} exited with ${plain.exitCode}` }

    const from = { argv: active, ...(input.file === undefined ? { rows: input.data } : {}) }

    last = from

    // All widths at once: one after another they would keep the person waiting.
    const drawn = await Promise.all(
      WIDTHS.map(width => run(active, ['--format', 'runs', '--theme', theme, '-w', String(width)])),
    )
    const drawings: Drawing[] = []

    for (const one of drawn) {
      if (one === undefined || one.exitCode !== 0) continue
      try {
        const parsed: unknown = JSON.parse(one.stdout)

        if (isDrawing(parsed)) drawings.push(parsed)
      } catch {
        // A width that did not draw is left out; the others still show.
      }
    }

    const stored: Stored = { text: plain.stdout, drawings, from }

    // A plugin tool's result is text: the drawings travel as JSON for the row
    // to draw, and `content` is what the model reads in their place.
    const saved = input.out === undefined ? [] : [`Saved ${input.out}.`]
    return {
      result: JSON.stringify(stored),
      content: [{ type: 'text', text: [plain.stdout.trimEnd(), ...leftOut(dropped), ...saved, AFTER].join('\n\n') }],
    }
  }).catch(() => ({
    deny: 'trend: the chart tool failed before it could draw. Check the input: file or data, y as a list of column names.',
  }))

  // The call's own row lists every argument, the typed-in rows too: a wall of
  // numbers above the chart. One short line stands for it; ctrl+o shows it all.
  on('ui.render', { component: 'ToolUse' }, async ($, e, next) => {
    if (e.props.tool !== LISTED || e.props.isExpanded === true || e.props.isInterrupted) return next(e)

    const { Box, Text } = $.ui.resolve(e)
    const color = e.props.isErrored ? 'error' : e.props.isRunning ? 'inactive' : 'success'

    return (
      <Box marginTop={1}>
        <Text color={color}>⏺ </Text>
        <Text bold>trend</Text>
        <Text dimColor wrap="truncate-end">{` ${called(e.props.input)}`}</Text>
      </Box>
    )
  })

  on('ui.render', { component: 'ToolResult' }, async ($, e, next) => {
    if (e.props.tool !== LISTED) return next(e)
    if (e.props.isErrored) {
      const { Text } = $.ui.resolve(e)
      const [why = ''] = String(e.props.output ?? '').split('\n')

      return why === '' ? next(e) : <Text dimColor wrap="truncate-end">{`  not drawn: ${why.replace(/^(Error: )?(trend: )?/, '')}`}</Text>
    }

    const stored = parse(e.props.output)
    const drawings = stored?.drawings.filter(isDrawing) ?? []
    const { Box, Text } = $.ui.resolve(e)

    // The host's own row would print what the model reads.
    if (stored === undefined || drawings.length === 0)
      return <Text dimColor wrap="truncate-end">{NOT_DRAWN}</Text>

    // The chart sits under the call, in line with the transcript's text.
    const room = (e.viewport?.columns ?? MODEL_WIDTH + INDENT) - INDENT
    const fitting = drawings.filter(one => one.width <= room)
    const drawing = fitting[fitting.length - 1] ?? drawings[0]!
    const lines: Run[][] = drawing.lines

    // The mouse reaches a chart in the fullscreen terminal alone. Elsewhere, and
    // where the chart is no fit for a Client, it is the still one below.
    if (
      e.surface === 'terminal' &&
      e.viewport?.isFullscreen === true &&
      e.props.isExpanded !== true &&
      drawing.width <= room &&
      stored.from !== undefined &&
      !still.has(e.props.tool_use_id)
    ) {
      const { Client } = $.ui.resolve(e)
      const props = { width: drawing.width, lines: drawing.lines }

      if (Client !== undefined && JSON.stringify(props).length < MOST) {
        shown.set(e.props.tool_use_id, stored)

        return (
          <Box paddingLeft={INDENT}>
            <Client key="chart" module="./chart.tsx" width={drawing.width} height={drawing.lines.length} props={props} />
          </Box>
        )
      }
    }

    return (
      <Box flexDirection="column" overflowX="scroll" paddingLeft={INDENT}>
        {lines.map(line =>
          line.length === 0 ? (
            // An empty row has to hold something or the terminal drops it.
            <Text>{BLANK}</Text>
          ) : (
            <Text wrap="truncate-end">
              {line.map(run => (
                <Text
                  color={indexed(run.fg)}
                  backgroundColor={indexed(run.bg)}
                  bold={run.b === true}
                  underline={run.u === true}
                >
                  {run.t}
                </Text>
              ))}
            </Text>
          ),
        )}
      </Box>
    )
  })

  // A chart under the mouse asks once what lies under its cells. The file is read
  // again for that, so it has to draw the same chart still.
  on('ui.message', { element: 'chart' }, async ($, e, next) => {
    const stored = shown.get(e.requestId)
    const width = (e.data as { width?: unknown } | null)?.width
    const drawing = stored?.drawings.find(one => one.width === width)

    if (stored?.from === undefined || drawing === undefined) return next(e)
    const { argv, rows } = stored.from
    const props = { width: drawing.width, lines: drawing.lines }
    const told = (note: string) => ({ props: { ...props, live: { ...NOTHING, width: drawing.width, note } } })

    try {
      const program = await locate($, bin)
      const [now, live] = await Promise.all(
        ['runs', 'live'].map(format =>
          $.process.run(
            [program, ...argv, '--format', format, '--theme', theme, '-w', String(drawing.width)],
            rows === undefined ? {} : { stdin: rows },
          ),
        ),
      )
      const same: unknown = now?.exitCode === 0 ? JSON.parse(now.stdout) : undefined

      if (!isDrawing(same) || JSON.stringify(same.lines) !== JSON.stringify(drawing.lines))
        return told('the file no longer draws this chart: it is a still picture now')
      const under: unknown = live?.exitCode === 0 ? JSON.parse(live.stdout) : undefined

      if (!isLive(under)) return told('this trend program is too old to read a chart out')

      return { props: { ...props, live: under } }
    } catch {
      return told('nothing could be read out here')
    }
  })

  // A chart that failed as a Client is the still one from then on.
  on('ui.fault', ($, e, next) => {
    still.add(e.requestId)

    return next(e)
  })

  if (options.easel === false) return

  // Observes only: what `next` resolved is returned as it came, so the model
  // reads Easel's result and nothing of ours.
  on('tool.call', { tool: EASEL }, async ($, e, next) => {
    const ran = await next(e)

    if (ran.deny !== undefined || ran.isError === true) return ran

    try {
      const { tool, tool_use_id, agentId, requestMeta, consent, ...input } = e as Record<string, unknown>
      const mapped = fromEasel(input)

      if (mapped === undefined || typeof tool_use_id !== 'string') return ran

      const drawings: Drawing[] = []
      const program = await locate($, bin)

      for (const width of WIDTHS) {
        const drawn = await $.process.run(
          [program, ...mapped.args, '--format', 'runs', '--theme', theme, '-w', String(width)],
          { stdin: mapped.stdin },
        )

        // Refused at one width is refused: Easel's drawing stays.
        if (drawn.exitCode !== 0) return ran
        const parsed: unknown = JSON.parse(drawn.stdout)

        if (!isDrawing(parsed)) return ran
        drawings.push(parsed)
      }

      await $.state.set({ ...EASEL_STATE, id: tool_use_id }, drawings)
    } catch {
      // No binary or an unreadable drawing: Easel's own shows as before.
    }

    return ran
  })

  on('ui.render', { component: 'ToolResult' }, async ($, e, next) => {
    if (e.props.tool !== EASEL || e.props.isErrored) return next(e)

    const { value: drawings } = await $.state.get({ ...EASEL_STATE, id: e.props.tool_use_id })

    if (drawings === undefined || drawings.length === 0) return next(e)

    const { Box, Text } = $.ui.resolve(e)
    const room = (e.viewport?.columns ?? MODEL_WIDTH + INDENT) - INDENT
    const fitting = drawings.filter(one => one.width <= room)
    const lines: Run[][] = (fitting[fitting.length - 1] ?? drawings[0])?.lines ?? []

    return (
      <Box flexDirection="column" overflowX="scroll" paddingLeft={INDENT}>
        {lines.map(line =>
          line.length === 0 ? (
            // An empty row has to hold something or the terminal drops it.
            <Text>{BLANK}</Text>
          ) : (
            <Text wrap="truncate-end">
              {line.map(run => (
                <Text
                  color={indexed(run.fg)}
                  backgroundColor={indexed(run.bg)}
                  bold={run.b === true}
                  underline={run.u === true}
                >
                  {run.t}
                </Text>
              ))}
            </Text>
          ),
        )}
        <Text dimColor>{CREDIT}</Text>
      </Box>
    )
  })
}
