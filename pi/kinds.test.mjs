// TREND_BIN=trend/target/release/trend node --test pi/kinds.test.mjs
// The kinds that Pi and Claude Code offer: both lists are the same, and each
// kind asked for by name reaches the real program whole and is drawn.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

registerHooks({
  resolve: (specifier, context, next) =>
    specifier === '@earendil-works/pi-tui'
      ? { url: 'data:text/javascript,export const truncateToWidth = text => text', shortCircuit: true }
      : next(specifier, context),
})

const { default: register } = await import('./trend.ts')
const { CASES } = await import('../plugin/kinds.fixture.ts')
const trend = process.env.TREND_BIN ?? 'trend'

let tool
register({ on() {}, registerCommand() {}, registerTool: one => (tool = one) })

const CORE = ['line', 'bar', 'hist', 'scatter', 'heat', 'spark', 'change', 'range', 'timeline', 'checks']
const kinds = tool.parameters.properties.kind.enum

const call = input => tool.execute('t1', input, undefined, undefined, { mode: 'print', cwd: process.cwd() })

test('33 kinds are listed, each in the words of the tool too', () => {
  assert.deepEqual([...kinds].sort(), [...CORE, ...CASES.map(one => one.input.kind)].sort())
  assert.equal(kinds.length, 33)
  const said = tool.description.match(/Kinds: ([^.]*)\./)[1].split(', ')

  assert.deepEqual([...said].sort(), [...kinds].sort())
})

test('Claude Code lists the same kinds and says the same of them', () => {
  const plugin = readFileSync(new URL('../plugin/hooks/register.tsx', import.meta.url), 'utf8')
  const listed = plugin.match(/kind: \{\s*enum: \[([^\]]*)\]/)[1].match(/[a-z]+/g)
  const { kind, z, by, turn } = tool.parameters.properties

  assert.deepEqual(listed, kinds)
  for (const one of [kind, z, by, turn]) assert.ok(plugin.includes(one.description), one.description.slice(0, 60))
  assert.ok(plugin.includes(tool.description))
})

test('the program itself knows the same kinds', () => {
  const help = execFileSync(trend, ['--help'], { encoding: 'utf8' })
  const listed = help.match(/KIND {3}([^]*?)\n {2}FILE/)[1].replace(/\([^)]*\)/g, '').match(/[a-z]+/g)

  // The charts for models are in the command only: the chart tool has no inputs for them.
  const ONLY_COMMAND = ['roc', 'pr', 'calibration', 'confusion', 'residuals', 'loss']

  assert.deepEqual([...listed].sort(), [...kinds, ...ONLY_COMMAND].sort())
})

for (const { input, argv } of CASES)
  test(`${input.kind}: the program gets every argument and draws`, { skip: process.platform === 'win32' }, async () => {
    const dir = mkdtempSync(join(tmpdir(), 'trend-kinds-'))
    const spy = join(dir, 'trend')
    const seen = join(dir, 'seen')

    // Writes down what it was called with, then is the real program.
    writeFileSync(spy, `#!/bin/sh\nprintf '%s\\n' "$@" > '${seen}'\nexec '${trend}' "$@"\n`)
    chmodSync(spy, 0o755)
    const before = process.env.TREND_BIN

    process.env.TREND_BIN = spy
    try {
      const said = (await call(input)).content[0].text

      assert.deepEqual(readFileSync(seen, 'utf8').split('\n').slice(0, argv.length), argv)
      assert.doesNotMatch(said, /Drawn without/)
      assert.ok(said.split('\n').length > 8, said)
    } finally {
      if (before === undefined) delete process.env.TREND_BIN
      else process.env.TREND_BIN = before
      rmSync(dir, { recursive: true, force: true })
    }
  })

test('a turn that is no angle, and a split a ridge has no place for, are refused', async () => {
  const of = kind => CASES.find(one => one.input.kind === kind).input

  await assert.rejects(call({ ...of('surface'), turn: 'left' }), /not a number of degrees/)
  await assert.rejects(call({ ...of('ridge'), x: 'team', by: 'shift' }), /no second split/)
  await assert.rejects(call({ ...of('box'), turn: 20 }), /--turn/)
})
