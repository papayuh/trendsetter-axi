// One call for each kind that is drawn only when asked for by name, and the
// arguments `trend` must get for it. The plugin's test and Pi's share them.

type Case = { input: Record<string, unknown>; argv: string[] }

const rows = (head: string, lines: (string | number)[][]): string => [head, ...lines.map(one => one.join(','))].join('\n')
const upTo = (n: number): number[] => Array.from({ length: n }, (_, i) => i)
const wave = (i: number): number => (i * 37) % 101

const SPREAD = rows('team,shift,wait', upTo(48).map(i => [`team ${i % 3}`, i % 2 ? 'day' : 'night', 20 + (wave(i) % 40) + 9 * (i % 3)]))
const TALL = rows('east,north,height', upTo(64).map(i => [i % 8, Math.floor(i / 8), 40 - ((i % 8) - 3) ** 2 - (Math.floor(i / 8) - 4) ** 2]))
// Two of these names hold a comma of their own.
const MEASURES = rows('car,"weight, kg",power,"range, km"', upTo(9).map(i => [`car ${i}`, 900 + 90 * i, 60 + 14 * i + (wave(i) % 20), 700 - 45 * i + (wave(i) % 30)]))
const COLUMNS = ['weight, kg', 'power', 'range, km']
const EACH = COLUMNS.flatMap(one => ['-y', one])

const HOMES = 'price,age,sqft\n210,30,900\n340,12,1500\n290,21,1300\n415,5,2100'
const DRIVES = 'days,failed,model\n10,1,A\n25,0,A\n40,1,A\n15,0,B\n30,1,B\n60,0,B'

export const CASES: Case[] = [
  { input: { kind: 'fit', data: MEASURES, x: 'power', y: ['weight, kg'] }, argv: ['fit', '-', '-x', 'power', '-y', 'weight, kg'] },
  { input: { kind: 'qq', data: SPREAD, y: ['wait'] }, argv: ['qq', '-', '-y', 'wait'] },
  { input: { kind: 'overview', data: SPREAD }, argv: ['overview', '-'] },
  { input: { kind: 'pairs', data: HOMES, y: ['price', 'age', 'sqft'] }, argv: ['pairs', '-', '-y', 'price', '-y', 'age', '-y', 'sqft'] },
  { input: { kind: 'survival', data: DRIVES, x: 'days', y: ['failed'], by: 'model' }, argv: ['survival', '-', '-x', 'days', '-y', 'failed', '--by', 'model'] },
  { input: { kind: 'violin', data: SPREAD, x: 'team', y: ['wait'], by: 'shift' }, argv: ['violin', '-', '-x', 'team', '-y', 'wait', '--by', 'shift'] },
  { input: { kind: 'ridge', data: SPREAD, y: ['wait'], by: 'team' }, argv: ['ridge', '-', '-y', 'wait', '--by', 'team'] },
  { input: { kind: 'box', data: SPREAD, x: 'team', y: ['wait'], by: 'shift' }, argv: ['box', '-', '-x', 'team', '-y', 'wait', '--by', 'shift'] },
  { input: { kind: 'swarm', data: SPREAD, x: 'team', y: ['wait'] }, argv: ['swarm', '-', '-x', 'team', '-y', 'wait'] },
  { input: { kind: 'ecdf', data: SPREAD, y: ['wait'], by: 'team' }, argv: ['ecdf', '-', '-y', 'wait', '--by', 'team'] },
  {
    input: { kind: 'calendar', data: rows('day,runs', upTo(28).map(i => [`2026-02-${String(i + 1).padStart(2, '0')}`, wave(i)])), x: 'day', y: ['runs'] },
    argv: ['calendar', '-', '-x', 'day', '-y', 'runs'],
  },
  { input: { kind: 'corr', data: MEASURES, y: COLUMNS }, argv: ['corr', '-', ...EACH] },
  { input: { kind: 'density', data: SPREAD.replace(/team (\d)/g, '$1'), x: 'team', y: ['wait'], by: 'shift' }, argv: ['density', '-', '-x', 'team', '-y', 'wait', '--by', 'shift'] },
  {
    input: {
      kind: 'candle',
      data: rows('day,first,most,least,last one,sold', upTo(12).map(i => [`2026-03-${String(i + 1).padStart(2, '0')}`, 50 + i, 56 + i, 47 + i, 53 + i - 2 * (i % 3), 900 + wave(i)])),
      x: 'day',
      y: ['first', 'most', 'least', 'last one'],
      z: 'sold',
    },
    argv: ['candle', '-', '-x', 'day', '-y', 'first', '-y', 'most', '-y', 'least', '-y', 'last one', '-z', 'sold'],
  },
  { input: { kind: 'waterfall', data: 'step,change\nsales,120\nrefunds,-18\nwages,-60\ngrants,15', x: 'step', y: ['change'] }, argv: ['waterfall', '-', '-x', 'step', '-y', 'change'] },
  {
    input: { kind: 'bump', data: rows('year,club,points', upTo(20).map(i => [2020 + Math.floor(i / 4), `club ${i % 4}`, wave(i)])), x: 'year', by: 'club', y: ['points'] },
    argv: ['bump', '-', '-x', 'year', '-y', 'points', '--by', 'club'],
  },
  {
    // Three stages in order, and the amount.
    input: { kind: 'flow', data: 'source,page,end,visits\nsearch,home,bought,30\nsearch,home,left,50\nmail,offer,bought,25\nmail,home,left,10', x: 'source', y: ['page', 'end'], z: 'visits' },
    argv: ['flow', '-', '-x', 'source', '-y', 'page', '-y', 'end', '-z', 'visits'],
  },
  { input: { kind: 'treemap', data: 'folder,part,mb\nsrc,ui,40\nsrc,core,90\ndocs,site,25\ndocs,api,12', x: 'part', y: ['mb'], by: 'folder' }, argv: ['treemap', '-', '-x', 'part', '-y', 'mb', '--by', 'folder'] },
  { input: { kind: 'contour', data: TALL, x: 'east', y: ['north'], z: 'height' }, argv: ['contour', '-', '-x', 'east', '-y', 'north', '-z', 'height'] },
  { input: { kind: 'cluster', data: MEASURES, x: 'car', y: COLUMNS }, argv: ['cluster', '-', '-x', 'car', ...EACH] },
  {
    // Both ends of a link are names, not numbers.
    input: { kind: 'network', data: 'from,to,calls\nweb,auth,40\nweb,cart,30\ncart,stock,22\ncart,pay,18\npay,auth,9', x: 'from', y: ['to'], z: 'calls' },
    argv: ['network', '-', '-x', 'from', '-y', 'to', '-z', 'calls'],
  },
  { input: { kind: 'map', data: 'country,share\nFrance,41\nSpain,33\nItaly,28\nPoland,19', x: 'country', y: ['share'] }, argv: ['map', '-', '-x', 'country', '-y', 'share'] },
  { input: { kind: 'surface', data: TALL, x: 'east', y: ['north'], z: 'height', turn: 22.5 }, argv: ['surface', '-', '-x', 'east', '-y', 'north', '-z', 'height', '--turn', '22.5'] },
]
