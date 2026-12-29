import { expect, test } from 'claude-code/testing'
import { drawn, moved, said, type Live } from './hooks/live'

// Two columns of a line: one row on the first, two on the second.
const LIVE: Live = {
  width: 12,
  height: 3,
  areas: [[2, 0, 4, 2]],
  words: ['day 1', 'v 4', 'day 2', '2 rows'],
  ys: ['v'],
  units: [
    [0, 2, 0, 2, 2, [0, 1], 1, [0, 4]],
    [0, 4, 0, 2, 2, [2, 3], 2, [0, 6, 11]],
  ],
  ground: ['#111111'],
  ink: { cross: '#222222', picked: '#333333', both: '#444444' },
}
const LINES = [
  [{ t: '      ', bg: '#111111' }, { t: '██', fg: '#ffffff', bg: '#ffffff' }, { t: '    ', bg: '#111111' }],
  [{ t: '            ', bg: '#111111' }],
  [{ t: '            ', bg: '#111111' }],
]

test('a cell says its row, a range its sums', () => {
  expect(said(LIVE, { at: { x: 2, y: 1 } })).toBe('day 1 · v 4')
  expect(said(LIVE, { at: { x: 9, y: 1 } })).toBe('')
  expect(said(LIVE, { from: { x: 3, y: 0 }, to: { x: 30, y: 9 } })).toBe('picked 3 rows · v mean 7, median 6, 4 to 11')
})

test('thinned values say about, and count and mean stay exact', () => {
  const thin: Live = { ...LIVE, units: [[0, 2, 0, 4, 2, [0], 1000, [1000, 5.5, 1, 9, 3, 5, 8]]] }

  expect(said(thin, { from: { x: 2, y: 0 }, to: { x: 3, y: 0 } })).toBe('picked 1,000 rows · v mean 5.5, median about 5, 1 to 9')
})

test('untouched, the drawing itself is drawn', () => {
  expect(drawn(LINES, 12, LIVE, {}) === LINES).toBe(true)
  expect(drawn(LINES, 12, undefined, { at: { x: 2, y: 0 } }) === LINES).toBe(true)
})

test('a mark keeps every character, hides no bar, and adds no row', () => {
  const out = drawn(LINES, 12, LIVE, { from: { x: 2, y: 0 }, to: { x: 5, y: 0 }, at: { x: 5, y: 0 } })
  const text = (runs: { t: string }[]) => runs.map(run => run.t).join('')

  expect(out.length).toBe(3)
  expect(text(out[0]!)).toBe(text(LINES[0]!))
  expect(out[0]!.find(run => run.t === '██')!.bg).toBe('#ffffff')
  expect(out[0]!.some(run => run.bg === '#333333')).toBe(true)
  expect(text(out[2]!).trim()).toMatch(/^picked/)
})

test('a drag picks, a click lets go, leaving clears the cross alone', () => {
  const down = moved({}, 'down', { x: 2, y: 0 }, true)
  const dragged = moved(down, 'move', { x: 5, y: 0 }, true)

  expect(dragged.to).toEqual({ x: 5, y: 0 })
  expect(moved(dragged, 'leave', { x: 0, y: 0 }, false)).toEqual({ from: { x: 2, y: 0 }, to: { x: 5, y: 0 } })
  expect(moved(moved(dragged, 'down', { x: 3, y: 0 }, true), 'up', { x: 3, y: 0 }, false)).toEqual({ at: { x: 3, y: 0 } })
})

test('in a calendar a range runs from day to day, and paint is marked in ink', () => {
  const days: Live = {
    ...LIVE,
    areas: [[0, 0, 4, 2, 3]],
    units: [
      [0, 0, 0, 2, 1, [0], 1, [0, 1]],
      [0, 0, 1, 2, 1, [1], 1, [0, 2]],
      [0, 2, 0, 2, 1, [2], 1, [0, 3]],
      [0, 2, 1, 2, 1, [3], 1, [0, 4]],
    ],
  }
  const lines = [[{ t: '    ', bg: '#ffff00' }], [{ t: '    ', bg: '#ffff00' }], [{ t: '            ', bg: '#111111' }]]
  const hand = { from: { x: 0, y: 1 }, to: { x: 2, y: 0 } }

  // The second and the third day: not the rectangle about them.
  expect(said(days, hand)).toBe('picked 2 rows · v mean 2.5, median 2.5, 2 to 3')
  const out = drawn(lines, 12, days, hand)

  expect(out[0]!.map(run => run.t)).toEqual(['  ', '··'])
  expect(out[1]!.map(run => run.t)).toEqual(['··', '  '])
  expect(out[0]![1]!.fg).toBe('#000000')
})

test('where units have no rows of their own a drag only reads out', () => {
  const pairs: Live = { ...LIVE, ys: [], units: [[0, 2, 0, 4, 2, [0], 0]] }

  expect(said(pairs, { from: { x: 2, y: 0 }, to: { x: 4, y: 1 }, at: { x: 4, y: 1 } })).toBe('day 1')
})

// Marks that know their rows: a unit in two pieces around another one.
const EXACT: Live = {
  ...LIVE,
  areas: [[2, 0, 4, 2, 9]],
  words: ['a · 2 rows', 'b · 1 row'],
  units: [
    [0, 2, 0, 1, 2, [0], 2, [0, 4, 6]],
    [0, 3, 0, 2, 1, [1], 1, [0, 11]],
  ],
  more: [[0, 5, 1, 1, 1]],
}

test('a unit in pieces is read and picked as one, its rows once', () => {
  expect(said(EXACT, { at: { x: 5, y: 1 } })).toBe('a · 2 rows')
  expect(said(EXACT, { at: { x: 4, y: 1 } })).toBe('')
  expect(said(EXACT, { from: { x: 2, y: 1 }, to: { x: 5, y: 1 } })).toBe('picked 2 rows · v mean 5, median 5, 4 to 6')
})

test('units that share rows are read, never summed up', () => {
  const shared: Live = { ...EXACT, areas: [[2, 0, 4, 2, 13]] }

  expect(said(shared, { at: { x: 3, y: 0 }, from: { x: 2, y: 0 }, to: { x: 3, y: 0 } })).toBe('b · 1 row')
})
