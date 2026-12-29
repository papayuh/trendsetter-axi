// node --test pi/trend.test.mjs
// What the person is shown under a `chart` call. Pi's own packages are not
// needed: the one value the extension takes from them is stood in for.
import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'

registerHooks({
  resolve: (specifier, context, next) =>
    specifier === '@earendil-works/pi-tui'
      ? { url: 'data:text/javascript,export const truncateToWidth = (text, width) => text.slice(0, width)', shortCircuit: true }
      : next(specifier, context),
})

const { default: register } = await import('./trend.ts')

let tool
register({ on() {}, registerCommand() {}, registerTool: one => (tool = one) })

const theme = { fg: (_, text) => text, bold: text => text }
const MODEL = 'CHART\n\nv: first 1, last 2'

const shown = details =>
  tool
    .renderResult({ content: [{ type: 'text', text: MODEL }], details }, {}, theme, { state: {}, outputPad: 0, isError: false })
    .render(80)
    .join('\n')

test('a drawing is shown as it is, with none of the model text', () => {
  const said = shown({ drawings: [{ width: 48, lines: ['DRAWN'] }] })

  assert.match(said, /DRAWN/)
  assert.doesNotMatch(said, /first 1/)
})

for (const [name, details] of [
  ['no drawings', { drawings: [] }],
  ['an old saved result without them', undefined],
  ['drawings that are not drawings', { drawings: [{ width: 48 }, { width: 48, lines: [1] }] }],
  ['drawings that are not a list', { drawings: 'CHART' }],
])
  test(`${name}: a short line, never the model text`, () => {
    assert.equal(shown(details), 'chart not drawn here')
  })

test('an image is saved once without adding its output path to redraws', async () => {
  process.env.TREND_BIN = '/bin/echo'
  try {
    const result = await tool.execute('t', { file: 'stats.parquet', out: 'chart.png' }, undefined, undefined, { cwd: '/', mode: 'print' })
    assert.match(result.content[0].text, /--out chart\.png/)
    assert.match(result.content[0].text, /Saved chart\.png/)
    assert.ok(!result.details.from.argv.includes('--out'))
  } finally {
    delete process.env.TREND_BIN
  }
})

test('pairs hands its columns over in the order given, and survival says what 1 and 0 are', async () => {
  // Stands in for the program: prints what it was asked.
  process.env.TREND_BIN = '/bin/echo'
  try {
    const ran = await tool.execute('t', { file: 'homes.csv', kind: 'pairs', y: ['price', 'age', 'sqft'] }, undefined, undefined, { cwd: '/', mode: 'print' })

    assert.match(ran.content[0].text, /^pairs homes\.csv -y price -y age -y sqft /)
  } finally {
    delete process.env.TREND_BIN
  }
  const { kind } = tool.parameters.properties

  assert.ok(kind.enum.includes('pairs') && kind.enum.includes('survival'))
  assert.match(kind.description, /1 where the event came and 0 where the row was last seen without it/)
})
