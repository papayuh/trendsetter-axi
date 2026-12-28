import { expect, test } from 'claude-code/testing'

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

// One that changes what is said stays refused.
test('a refusal about the data stays a refusal', async ($, on) => {
  const { process } = run(['trend: no column named "n2"', 'trend: no column named "n2"'])

  on('process.run', (_: unknown, e: never) => process(e))
  const ran = await $.tool.call({ tool: TOOL, tool_use_id: 't2', data: 'w,n\na,1', y: ['n2'], mark: ['max'] } as never)

  expect(JSON.stringify(ran)).toContain('no column named')
})
