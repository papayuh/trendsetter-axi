import { expect, test } from 'claude-code/testing'
import { CASES } from './kinds.fixture'

const DRAWING = JSON.stringify({ width: 48, height: 1, lines: [[{ t: 'TREND' }]] })
const TOOL = 'mcp__trend__chart'

const CALLS = [
  { name: 'worked-out rows', input: { data: 'w,n\na,1\nb,2' }, isExpanded: false, shows: /worked-out numbers/ },
  { name: 'a file', input: { file: '/a/b/used cars.csv' }, isExpanded: false, shows: /used cars\.csv/ },
  { name: 'ctrl+o', input: { data: 'w,n\na,1' }, isExpanded: true, shows: /HOST ROW/ },
]

// The rows typed into a call must not stand above the chart.
for (const one of CALLS)
  test(`the call's row: ${one.name}`, async ($, on) => {
    on('ui.render', $inner => {
      const { Text } = $inner.ui.resolve({ surface: 'terminal', component: 'ToolUse' } as never)

      return <Text>HOST ROW</Text>
    })
    const ui = await $.ui.mount({
      plugin: 'trend',
      surface: 'terminal',
      component: 'ToolUse',
      requestId: 't1',
      props: { tool_use_id: 't1', tool: TOOL, input: one.input, isRunning: false, isErrored: false, isInterrupted: false, isExpanded: one.isExpanded },
    } as never)

    expect((await ui.find({ type: 'Text', text: one.shows })) !== undefined).toBe(true)
    expect(await ui.find({ type: 'Text', text: /a,1/ })).toBe(undefined)
    await ui.unmount()
  })

const run = (refusals: string[]) => {
  const seen: string[][] = []
  const process = (e: { argv?: string[]; cmd?: string[] }) => {
    const argv = (e.argv ?? e.cmd ?? []) as string[]

    seen.push(argv)
    const refusal = argv.includes('runs') ? undefined : refusals.shift()

    return refusal === undefined
      ? { value: { exitCode: 0, stdout: argv.includes('runs') ? DRAWING : 'CHART', stderr: '' } }
      : { value: { exitCode: 2, stdout: '', stderr: refusal } }
  }

  return { seen, process }
}

// An option that only dresses a chart never costs the chart.
test('a mark the chart has no place for is left out, and said so', async ($, on) => {
  const { seen, process } = run(['trend: --mark works with line charts only\n  drop --mark'])

  on('process.run', (_: unknown, e: never) => process(e))
  const ran = await $.tool.call({ tool: TOOL, tool_use_id: 't1', data: 'w,n\na,1\nb,2', kind: 'bar', mark: ['none'] } as never)

  expect(JSON.stringify(ran)).toContain('Drawn without mark')
  expect(seen.filter(argv => argv.includes('runs')).some(argv => argv.includes('--mark'))).toBe(false)
})

test('a bar split by a second column is asked for whole, the first time', async ($, on) => {
  const { seen, process } = run([])

  on('process.run', (_: unknown, e: never) => process(e))
  await $.tool.call({ tool: TOOL, tool_use_id: 't3', data: 'r,t\na,g', kind: 'bar', x: 'r', by: 't' } as never)

  expect(seen[0].join(' ')).toContain('-x r --by t')
  expect(seen[0]).toContain('--as-is')
})

test('a line by period is asked for with its period, the first time', async ($, on) => {
  const { seen, process } = run([])

  on('process.run', (_: unknown, e: never) => process(e))
  await $.tool.call({ tool: TOOL, tool_use_id: 't4', data: 'd,n\n2026-01-01,1', kind: 'line', x: 'd', y: ['n'], per: 'month' } as never)

  expect(seen[0].join(' ')).toContain('line -')
  expect(seen[0].join(' ')).toContain('--per month')
})

// The kinds asked for by name: every column goes to the program, in its order.
for (const { input, argv } of CASES)
  test(`${input.kind}: every argument reaches the program`, async ($, on) => {
    const { seen, process } = run([])

    on('process.run', (_: unknown, e: never) => process(e))
    await $.tool.call({ tool: TOOL, tool_use_id: 't5', ...input } as never)

    expect(seen.length > 0).toBe(true)
    for (const one of seen) expect(one.slice(1, argv.length + 1)).toEqual(argv)
  })

// One that changes what is said stays refused.
test('a refusal about the data stays a refusal', async ($, on) => {
  const { process } = run(['trend: no column named "n2"', 'trend: no column named "n2"'])

  on('process.run', (_: unknown, e: never) => process(e))
  const ran = await $.tool.call({ tool: TOOL, tool_use_id: 't2', data: 'w,n\na,1', y: ['n2'], mark: ['max'] } as never)

  expect(JSON.stringify(ran)).toContain('no column named')
})

const command = (args: string) => ({ command: 'explore-chart', args }) as never

// The chart in the chat is still; the command hands the terminal to trend.
test('explore-chart opens a file by the words typed, in the terminal itself', async ($, on) => {
  const calls: { argv: string[]; terminal?: boolean }[] = []

  on('process.run', (_: unknown, e: never) => {
    calls.push({ argv: (e as { argv: string[] }).argv, terminal: (e as { init?: { terminal?: boolean }; terminal?: boolean }).terminal ?? (e as { init?: { terminal?: boolean } }).init?.terminal })

    return { value: { exitCode: 0, stdout: 'CHART', stderr: '' } } as never
  })
  await $.command.run(command('"used cars.csv" -y price'))
  const opened = calls.filter(one => one.terminal === true)

  expect(opened.length).toBe(1)
  expect(opened[0]!.argv.slice(1, 5)).toEqual(['explore', 'used cars.csv', '-y', 'price'])
})

test('explore-chart with a wrong column says why and opens nothing', async ($, on) => {
  let runs = 0

  on('process.run', () => {
    runs += 1

    return { value: { exitCode: 2, stdout: '', stderr: "trend: no column 'nope'" } } as never
  })
  const ran = await $.command.run(command('a.csv -y nope'))

  expect(ran.text).toBe("no column 'nope'")
  expect(runs).toBe(1)
})

test('explore-chart before any chart asks for a file', async $ => {
  expect((await $.command.run(command(''))).text).toContain('No chart yet')
})

// The model reads the stats; the person never does, whatever was saved.
const MODEL_TEXT = 'CHART\n\nv: first 1, last 2'

for (const [name, output] of [
  ['no drawings', JSON.stringify({ text: MODEL_TEXT, drawings: [] })],
  ['drawings that are not drawings', JSON.stringify({ text: MODEL_TEXT, drawings: [{ width: 48, lines: ['x'] }] })],
  ['an old or broken result', MODEL_TEXT],
] as const)
  test(`the chart's row with ${name} says so and keeps the model text back`, async ($, on) => {
    on('ui.render', $inner => {
      const { Text } = $inner.ui.resolve({ surface: 'terminal', component: 'ToolResult' } as never)

      return <Text>{MODEL_TEXT}</Text>
    })
    const ui = await $.ui.mount({
      plugin: 'trend',
      surface: 'terminal',
      component: 'ToolResult',
      requestId: 'r1',
      props: { tool_use_id: 'r1', tool: TOOL, output, isErrored: false, isExpanded: false },
    } as never)

    expect((await ui.find({ type: 'Text', text: /not drawn here/ })) !== undefined).toBe(true)
    expect(await ui.find({ type: 'Text', text: /first 1/ })).toBe(undefined)
    await ui.unmount()
  })

test('only the first draw writes the requested image', async ($, on) => {
  const { seen, process } = run([])
  on('process.run', (_: unknown, e: never) => process(e))
  await $.tool.call({ tool: TOOL, tool_use_id: 'img', data: 'label,value\na,3\nb,5', kind: 'bar', out: 'chart.svg' } as never)
  const writes = seen.filter(argv => argv.includes('--out'))
  expect(writes.length).toBe(1)
  expect(writes[0].join(' ')).toContain('--out chart.svg')
})

test('pairs hands its columns over in the order given', async ($, on) => {
  const { seen, process } = run([])

  on('process.run', (_: unknown, e: never) => process(e))
  await $.tool.call({ tool: TOOL, tool_use_id: 't9', data: 'a,b,c\n1,2,3', kind: 'pairs', y: ['c', 'a', 'b'] } as never)

  expect(seen[0].join(' ')).toContain('pairs - -y c -y a -y b')
})
