import { expect, test } from 'claude-code/testing'

const DRAWING = JSON.stringify({ width: 48, height: 1, lines: [[{ t: 'TREND' }]] })
const DATA = 'w,n\na,1\nb,2'

const ONE = 'w,n\na,1\nb,2'
const THREE = 'w,a,b,c\nx,1,2,3\ny,4,5,6'
const LONG = 'w,s,n\na,p,1\na,q,2\nb,p,3\nb,q,4'

const CASES = [
  { name: 'one-series line', input: { data: DATA, form: 'line', y: ['n'] }, exit: 0, isOurs: true },
  { name: 'bars', input: { data: DATA, form: 'bars' }, exit: 0, isOurs: true },
  { name: 'columns from records', input: { data: [{ w: 'a', n: 1 }], form: 'columns' }, exit: 0, isOurs: true },
  { name: 'three series', input: { data: THREE, form: 'line', y: ['a', 'b', 'c'] }, exit: 0, isOurs: false },
  { name: 'three number columns, y left out', input: { data: THREE, form: 'line' }, exit: 0, isOurs: false },
  { name: 'by set', input: { data: LONG, form: 'line', y: ['n'], by: ['s'] }, exit: 0, isOurs: false },
  { name: 'rows that share an x', input: { data: LONG, form: 'line', y: ['n'] }, exit: 0, isOurs: false },
  { name: 'combine', input: { data: DATA, form: 'line', combine: 'sum' }, exit: 0, isOurs: false },
  { name: 'data missing', input: { form: 'line' }, exit: 0, isOurs: false },
  { name: 'an earlier id', input: { data: 'toolu_1', form: 'line' }, exit: 0, isOurs: false },
  { name: 'form left out', input: { data: DATA }, exit: 0, isOurs: false },
  { name: 'sparks', input: { data: DATA, form: 'sparks' }, exit: 0, isOurs: false },
  { name: 'share', input: { data: DATA, form: 'share' }, exit: 0, isOurs: false },
  { name: 'trend refuses', input: { data: DATA, form: 'line' }, exit: 2, isOurs: false },
]

for (const one of CASES)
  test(one.name, async ($, on) => {
    const answered = { result: 'easel says' }

    on('tool.call', () => answered)
    on('process.run', () => ({ value: { exitCode: one.exit, stdout: DRAWING, stderr: '' } }))
    on('ui.render', $inner => {
      const { Text } = $inner.ui.resolve({ surface: 'terminal', component: 'ToolResult' } as never)

      return <Text>EASEL</Text>
    })

    const ran = await $.tool.call({ tool: 'mcp__easel__chart', tool_use_id: 't1', ...one.input } as never)

    expect(ran.result).toBe('easel says')

    const ui = await $.ui.mount({
      plugin: 'trend',
      surface: 'terminal',
      component: 'ToolResult',
      requestId: 't1',
      props: { tool_use_id: 't1', tool: 'mcp__easel__chart', output: 'easel says', isErrored: false },
    } as never)
    const shown = await ui.find({ type: 'Text', text: /TREND|EASEL/ })

    expect(shown?.text).toBe(one.isOurs ? 'TREND' : 'EASEL')
    await ui.unmount()
  })

// The off switch: with `easel: false` nothing of ours is hooked onto Easel.
// Its result comes back untouched, its own drawing shows, trend is never run.
test('easel: false leaves Easel alone', { options: { easel: false } }, async ($, on) => {
  let ran = 0

  on('tool.call', () => ({ result: 'easel says' }))
  on('process.run', () => {
    ran += 1

    return { value: { exitCode: 0, stdout: DRAWING, stderr: '' } }
  })
  on('ui.render', $inner => {
    const { Text } = $inner.ui.resolve({ surface: 'terminal', component: 'ToolResult' } as never)

    return <Text>EASEL</Text>
  })

  const answer = await $.tool.call({
    tool: 'mcp__easel__chart',
    tool_use_id: 't1',
    data: DATA,
    form: 'line',
    y: ['n'],
  } as never)

  expect(answer.result).toBe('easel says')
  expect(ran).toBe(0)

  const ui = await $.ui.mount({
    plugin: 'trend',
    surface: 'terminal',
    component: 'ToolResult',
    requestId: 't1',
    props: { tool_use_id: 't1', tool: 'mcp__easel__chart', output: 'easel says', isErrored: false },
  } as never)
  const shown = await ui.find({ type: 'Text', text: /TREND|EASEL/ })

  expect(shown?.text).toBe('EASEL')
  await ui.unmount()
})
