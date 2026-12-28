"""Contact sheet: run trend for each chart in charts.tsv, compose with the Apple Terminal atlas.
usage: sheet.py BIN OUT.png --atlas DIR [--behind N] [--theme T] [--only a,b,c] [--cols N] [--width W] [--plain] [--extra 'args']"""
import sys, subprocess, shlex, pathlib, argparse
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import numpy as np
from PIL import Image
import compose
ap = argparse.ArgumentParser()
ap.add_argument('bin'); ap.add_argument('out')
ap.add_argument('--theme', default=None); ap.add_argument('--only', default=None)
ap.add_argument('--cols', type=int, default=3); ap.add_argument('--width', type=int, default=72)
ap.add_argument('--plain', action='store_true'); ap.add_argument('--extra', default='')
ap.add_argument('--gallery', default=str(pathlib.Path(__file__).resolve().parent), help='folder with charts.tsv and data/')
ap.add_argument('--atlas', required=True, help='folder made by calib.py build')
ap.add_argument('--behind', type=float, default=None, help='grey level 0-255 behind a translucent window (default: as captured)')
ap.add_argument('--strips', default=None, help='directory for one png per chart')
a = ap.parse_args()
atlas = compose.Atlas(a.atlas)
if a.behind is not None: atlas.set_behind(a.behind)
G = pathlib.Path(a.gallery)
charts = []
for line in (G / 'charts.tsv').read_text().splitlines():
    if not line.strip() or line.startswith('#'): continue
    name, cmd = line.split('\t', 1)
    charts.append((name, cmd))
if a.only:
    want = a.only.split(',')
    charts = [c for n in want for c in charts if c[0] == n]
tiles = []
# each chart runs inside the gallery folder, so a relative BIN would be lost
if pathlib.Path(a.bin).is_file(): a.bin = str(pathlib.Path(a.bin).resolve())
for name, cmd in charts:
    args = shlex.split(cmd)
    if not any(x in ('-w', '--width') for x in args): args += ['-w', str(a.width)]
    args += ['--color', 'never'] if a.plain else ['--color', 'always']
    if a.theme and '--theme' not in args: args += ['--theme', a.theme]
    args += shlex.split(a.extra)
    r = subprocess.run([a.bin] + args, cwd=G, capture_output=True, text=True)
    text = r.stdout if r.returncode == 0 else f'{name}: exit {r.returncode}\n{r.stderr}'
    rows = compose.parse(text)
    ncols = max([len(r) for r in rows] + [a.width])
    img = compose.render(atlas, rows, ncols, pad=1)
    tiles.append((name, img))
    if a.strips:
        pathlib.Path(a.strips).mkdir(parents=True, exist_ok=True)
        compose.save(img, str(pathlib.Path(a.strips) / f'{name}.png'))
bgc = np.array(atlas.default_bg, dtype=np.float32)
# pack into columns, shortest column first
cw = max(t[1].shape[1] for t in tiles)
colsl = [[] for _ in range(a.cols)]; hs = [0] * a.cols
for name, img in tiles:
    k = hs.index(min(hs)); colsl[k].append(img); hs[k] += img.shape[0]
H = max(hs)
sheet = np.zeros((H, cw * a.cols, 3), dtype=np.float32) + bgc
for k, col in enumerate(colsl):
    y = 0
    for img in col:
        sheet[y:y + img.shape[0], k * cw:k * cw + img.shape[1]] = img; y += img.shape[0]
compose.save(sheet, a.out)
print(a.out, sheet.shape, len(tiles), 'charts')
