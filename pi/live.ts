// What a drawn chart says under the mouse, from `trend --format live`. Pure
// functions over cells: the chat draws and hands in the pointer. The same file
// stands in plugin/hooks and in pi.

export type Run = { t: string; fg?: string; bg?: string; b?: boolean; u?: boolean }

// The binary names each colour as the hex of an xterm-256 entry. Sent on as
// hex, the engine picks its own nearest entry and the hues drift (a brown
// turns olive), so each is turned back into the index it came from.
const CUBE = [0, 95, 135, 175, 215, 255]

export const indexed = (color: string | undefined): string | undefined => {
  if (color === undefined) return undefined
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color)

  if (match === null) return color
  const [r, g, b] = [match[1], match[2], match[3]].map(part => parseInt(part ?? '0', 16)) as [
    number,
    number,
    number,
  ]
  const [cr, cg, cb] = [CUBE.indexOf(r), CUBE.indexOf(g), CUBE.indexOf(b)]

  if (cr >= 0 && cg >= 0 && cb >= 0) return `ansi256(${16 + 36 * cr + 6 * cg + cb})`
  if (r === g && g === b && r >= 8 && r <= 238 && (r - 8) % 10 === 0)
    return `ansi256(${232 + (r - 8) / 10})`

  return color
}

// [0, every value..] or [count, mean, min, max, some values..]
type Sums = number[]
type Unit = [area: number, x: number, y: number, w: number, h: number, words: number[], rows: number, ...sums: Sums[]]

export type Live = {
  width: number
  height: number
  // x, y, w, h, and how, added up: 1 painted whole, 2 a run of units in order,
  // 4 read only (units share rows), 8 a range marks whole units.
  areas: number[][]
  units: Unit[]
  // unit, x, y, w, h: the other boxes of a unit in pieces.
  more?: number[][]
  words?: string[]
  ys?: string[]
  ground: string[]
  ink: { cross: string; picked: string; both: string }
  thin?: boolean
  note?: string
}

export type Cell = { x: number; y: number }
// The cell under the pointer, and the two corners of a picked range.
export type Hand = { at?: Cell; from?: Cell; to?: Cell }

type Box = { x: number; y: number; w: number; h: number }

export const isLive = (value: unknown): value is Live =>
  typeof value === 'object' && value !== null && Array.isArray((value as Live).areas) && Array.isArray((value as Live).units)

type Area = [x: number, y: number, w: number, h: number, how: number]

const areaOf = (live: Live, i: number): Area => {
  const [x = 0, y = 0, w = 0, h = 0, how = 0] = live.areas[i] ?? []

  return [x, y, w, h, how]
}

const areaAt = (live: Live, c: Cell): number =>
  live.areas.findIndex(([x = 0, y = 0, w = 0, h = 0]) => c.x >= x && c.x < x + w && c.y >= y && c.y < y + h)

const boxOf = ([, x, y, w, h]: Unit | number[]): Box => ({ x: x ?? 0, y: y ?? 0, w: w ?? 0, h: h ?? 0 })

const isIn = (boxes: Box[], x: number, y: number): boolean =>
  boxes.some(box => x >= box.x && x < box.x + box.w && y >= box.y && y < box.y + box.h)

// The unit under a cell, and which of its boxes that is.
const unitAt = (live: Live, c: Cell): { unit: Unit; box: Box } | undefined => {
  const area = areaAt(live, c)
  const unit = live.units.find(one => one[0] === area && isIn([boxOf(one)], c.x, c.y))

  if (unit !== undefined) return { unit, box: boxOf(unit) }
  const more = live.more?.find(one => live.units[one[0]!]?.[0] === area && isIn([boxOf(one)], c.x, c.y))

  return more === undefined ? undefined : { unit: live.units[more[0]!]!, box: boxOf(more) }
}

const boxesOf = (live: Live, unit: Unit): Box[] => {
  if (live.more === undefined) return [boxOf(unit)]
  const i = live.units.indexOf(unit)

  return [boxOf(unit), ...live.more.filter(one => one[0] === i).map(boxOf)]
}

const grouped = (text: string): string => {
  const [whole = '', part] = text.split('.')
  const said = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',')

  return part === undefined ? said : `${said}.${part}`
}

// Four digits, as the full-screen chart says them.
export const short = (v: number): string => {
  if (v === 0 || !Number.isFinite(v)) return '0'
  const digits = Math.min(12, Math.max(0, 3 - Math.floor(Math.log10(Math.abs(v)))))

  return grouped(String(Number(v.toFixed(digits))))
}

const summed = (all: Sums[]): { n: number; mean: number; median: number; low: number; high: number; exact: boolean } | undefined => {
  let [n, total, low, high] = [0, 0, Infinity, -Infinity]
  let exact = true
  const held: [value: number, weight: number][] = []

  for (const sums of all) {
    const every = sums[0] === 0
    const values = every ? sums.slice(1) : sums.slice(4)
    const count = every ? values.length : sums[0]!

    if (count === 0) continue
    const mean = every ? values.reduce((a, v) => a + v / count, 0) : sums[1]!

    n += count
    total += mean * count
    low = Math.min(low, every ? values[0]! : sums[2]!)
    high = Math.max(high, every ? values[values.length - 1]! : sums[3]!)
    exact &&= every
    for (const v of values.length > 0 ? values : [mean]) held.push([v, count / Math.max(1, values.length)])
  }
  if (n === 0) return undefined
  held.sort((a, b) => a[0] - b[0])
  let median = held[held.length - 1]![0]

  if (exact) {
    const half = held.length >> 1

    median = held.length % 2 === 1 ? held[half]![0] : (held[half - 1]![0] + held[half]![0]) / 2
  } else {
    let seen = 0

    for (const [v, weight] of held) {
      seen += weight
      if (seen * 2 >= n) {
        median = v
        break
      }
    }
  }

  return { n, mean: total / n, median, low, high, exact }
}

// The range between two corners, kept to the area it began in.
const range = (live: Live, from: Cell, to: Cell): { area: number; box: Box } | undefined => {
  const area = areaAt(live, from)

  if (area < 0) return undefined
  const [x, y, w, h] = areaOf(live, area)
  const cx = Math.min(x + w - 1, Math.max(x, to.x))
  const cy = Math.min(y + h - 1, Math.max(y, to.y))
  const box = { x: Math.min(from.x, cx), y: Math.min(from.y, cy), w: Math.abs(from.x - cx) + 1, h: Math.abs(from.y - cy) + 1 }

  return { area, box }
}

const meets = ({ x, y, w, h }: Box, b: Box): boolean => x < b.x + b.w && b.x < x + w && y < b.y + b.h && b.y < y + h

const far = ([, x, y, w, h]: Unit, c: Cell): number =>
  Math.max(x - c.x, 0, c.x - x - w + 1) ** 2 + (2 * Math.max(y - c.y, 0, c.y - y - h + 1)) ** 2

// The units a range touches, whole, and the boxes they stand in.
const picked = (live: Live, hand: Hand): { units: Unit[]; boxes: Box[] } | undefined => {
  if (hand.from === undefined || hand.to === undefined) return undefined
  // Where no unit has rows of its own there is nothing to sum up.
  if (live.units.every(unit => unit[6] === 0)) return undefined
  const asked = range(live, hand.from, hand.to)

  if (asked === undefined) return undefined
  const [ax, ay, aw, ah, how] = areaOf(live, asked.area)

  // One row in several units would be counted twice.
  if (how & 4) return undefined
  if (how & 2) {
    // Days: all from the one to the other.
    const run = live.units.filter(unit => unit[0] === asked.area)
    const near = (c: Cell) => run.reduce((best, unit, i) => (far(unit, c) < far(run[best]!, c) ? i : best), 0)
    const [a, b] = [near(hand.from), near(hand.to)]
    const units = run.slice(Math.min(a, b), Math.max(a, b) + 1)

    return { units, boxes: units.map(([, x, y, w, h]) => ({ x, y, w, h })) }
  }
  const units = live.units.filter(unit => unit[0] === asked.area && boxesOf(live, unit).some(box => meets(box, asked.box)))
  if (how & 8) return { units, boxes: units.flatMap(unit => boxesOf(live, unit)) }
  // Where a direction stands for nothing the range is as long as the area.
  const own = live.units.filter(unit => unit[0] === asked.area)
  const box = { ...asked.box }

  if (own.every(unit => unit[3] === aw)) [box.x, box.w] = [ax, aw]
  if (own.every(unit => unit[4] === ah)) [box.y, box.h] = [ay, ah]

  return { units, boxes: [box] }
}

// The line under the chart: what was picked, else what is under the pointer.
export const said = (live: Live | undefined, hand: Hand): string => {
  if (live === undefined) return ''
  if (live.note !== undefined) return hand.at === undefined ? '' : live.note
  const range = picked(live, hand)

  if (range !== undefined) {
    const rows = range.units.reduce((n, unit) => n + unit[6], 0)
    const parts = [`picked ${grouped(String(rows))} ${rows === 1 ? 'row' : 'rows'}`]

    ;(live.ys ?? []).forEach((name, i) => {
      const s = summed(range.units.map(unit => unit[7 + i] as Sums))

      if (s === undefined) return
      const missing = s.n === rows ? '' : ` (${grouped(String(s.n))} with a value)`

      parts.push(`${name}${missing} mean ${short(s.mean)}, median ${s.exact ? '' : 'about '}${short(s.median)}, ${short(s.low)} to ${short(s.high)}`)
    })

    return parts.join(' · ')
  }
  const unit = hand.at === undefined ? undefined : unitAt(live, hand.at)?.unit

  return unit === undefined ? '' : unit[5].map(i => live.words?.[i] ?? '').join(' · ')
}

const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe6f\uff00-\uff60\uffe0-\uffe6]|\p{Emoji_Presentation}/u
const NONE = /\p{M}|\u200d/u
const wide = (c: string): number => (NONE.test(c) ? 0 : WIDE.test(c) ? 2 : 1)

export const fit = (text: string, width: number): string => {
  let [out, used] = ['', 0]
  const whole = [...text].reduce((n, c) => n + wide(c), 0) <= width

  for (const c of text) {
    if (used + wide(c) > (whole ? width : width - 1)) return `${out}…`
    out += c
    used += wide(c)
  }

  return out + ' '.repeat(Math.max(0, width - used))
}

const readable = (bg: string): string => {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map(i => parseInt(bg.slice(i, i + 2), 16))

  return 3 * r + 6 * g + b > 1280 ? '#000000' : '#ffffff'
}

// The runs of a row with some of its cells on another ground. Bars are paint:
// only the ground between them changes, or a mark would hide what it is on.
// Where whole cells are paint, the mark stands on them in ink that shows.
const marked = (runs: Run[], ground: string[], inkOf: (x: number) => string | undefined, isTile: (x: number) => boolean): Run[] => {
  const out: Run[] = []
  let x = 0

  for (const run of runs) {
    if (run.bg !== undefined && !ground.includes(run.bg)) {
      const ink = readable(run.bg)
      let open: Run | undefined
      let wasMarked = false

      for (const c of run.t) {
        const isMarked = (c === ' ' || c === '█') && isTile(x) && inkOf(x) !== undefined

        if (open === undefined || wasMarked !== isMarked) {
          open = { ...run, t: '', ...(isMarked ? { fg: ink } : {}) }
          out.push(open)
          wasMarked = isMarked
        }
        open.t += isMarked ? '·' : c
        x += wide(c)
      }
      continue
    }
    let open: Run | undefined

    for (const c of run.t) {
      const bg = wide(c) === 0 ? open?.bg : (inkOf(x) ?? run.bg)

      if (open === undefined || open.bg !== bg) {
        open = { ...run, t: '' }
        if (bg !== undefined) open.bg = bg
        out.push(open)
      }
      open.t += c
      x += wide(c)
    }
  }

  return out
}

// The chart with the cross, the picked range and the line that says them. With
// nothing under the hand it is the drawing itself, not a copy.
export const drawn = (lines: Run[][], width: number, live: Live | undefined, hand: Hand): Run[][] => {
  if (live === undefined) return lines
  const text = said(live, hand)

  if (text === '') return lines
  const { cross, picked: held, both } = live.ink
  const boxes = picked(live, hand)?.boxes ?? []
  const under = hand.at === undefined ? undefined : unitAt(live, hand.at)
  const at = under?.box
  const area = under === undefined ? undefined : areaOf(live, under.unit[0])
  const isTiled = live.areas.map(one => (one[4] ?? 0) % 2 === 1)
  const inkAt = (x: number, y: number): string | undefined => {
    const isPicked = isIn(boxes, x, y)
    let isCross = false

    // A day is one place: lines through it would cross names and other months.
    if (at !== undefined && area !== undefined && (area[4] & 2) === 0 && x >= area[0] && x < area[0] + area[2] && y >= area[1] && y < area[1] + area[3])
      isCross = (at.w < area[2] && x >= at.x && x < at.x + at.w) || (at.h < area[3] && y >= at.y && y < at.y + at.h)

    return isPicked && isCross ? both : isPicked ? held : isCross ? cross : undefined
  }
  // On paint only what is picked, or else the one cell pointed at, is marked.
  const isTile = (x: number, y: number): boolean => {
    if (!isTiled[areaAt(live, { x, y })]) return false
    if (boxes.length > 0) return isIn(boxes, x, y)

    return at !== undefined && isIn([at], x, y)
  }
  const out = lines.map((runs, y) => marked(runs, live.ground, x => inkAt(x, y), x => isTile(x, y)))
  // The blank row at the foot of the card: nothing moves when the line comes.
  const last = lines[lines.length - 1] ?? []
  const isBlank = last.every(run => run.t.trim() === '')
  const ink = lines.flat().find(run => run.b === true && run.t.trim() !== '')?.fg
  const foot: Run = { t: ` ${fit(text, width - 2)} `, ...(ink === undefined ? {} : { fg: ink }) }
  const bg = last[0]?.bg ?? live.ground[0]

  if (bg !== undefined) foot.bg = bg
  if (isBlank) out.pop()
  out.push([foot])

  return out
}

// What a press, a move or a release does. A press that does not move lets go of
// the range that was there.
export const moved = (hand: Hand, type: 'down' | 'move' | 'up' | 'leave', c: Cell, isHeld: boolean): Hand => {
  switch (type) {
    case 'down':
      return { at: c, from: c }
    case 'move':
      if (!isHeld || hand.from === undefined) return { ...hand, at: c }
      return hand.to === undefined && c.x === hand.from.x && c.y === hand.from.y ? hand : { at: c, from: hand.from, to: c }
    case 'up':
      return hand.to === undefined ? { at: c } : hand
    case 'leave':
      return hand.from !== undefined && hand.to !== undefined ? { from: hand.from, to: hand.to } : {}
  }
}
