#!/usr/bin/python3
"""Draw ANSI text as Apple Terminal draws it, from an atlas cut out of a real capture.

    compose.py ATLAS_DIR IN.ansi OUT.png [--cols N] [--pad P]

Every cell is 14x28 device pixels (7x14 points at 2x). Backgrounds fill the whole cell; a glyph is
the real bitmap of that character, tinted. Characters the atlas does not hold are drawn with SF Mono.
"""
import json, re, sys, unicodedata
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont

CW, CH = 14, 28
ESC = re.compile(r"\x1b(?:\[([0-?]*)[ -/]*([@-~])|\][^\x07\x1b]*(?:\x07|\x1b\\)|.)", re.S)
FONT_DIR = "/System/Applications/Utilities/Terminal.app/Contents/Resources/Fonts/"


class Atlas:
    def __init__(self, d):
        d = Path(d)
        j = json.loads((d / "atlas.json").read_text())
        self.sheet = np.asarray(Image.open(d / "glyphs.png")).astype(np.float32) / 255.0
        self.index = {k: {int(c): i for c, i in v.items()} for k, v in j["index"].items()}
        self.fg = {int(k): np.array(v, dtype=np.float32) for k, v in j["fg"].items()}
        self.bg = {int(k): np.array(v, dtype=np.float32) for k, v in j["bg"].items()}
        self.fg_on_bg = {int(k): np.array(v, dtype=np.float32) for k, v in j["fg_on_bg"].items()}
        self.default_bg = np.array(j["default_bg"], dtype=np.float32)
        self.default_fg = np.array(j["default_fg"], dtype=np.float32)
        self.bold_fg = np.array(j["bold_fg"], dtype=np.float32)
        self.vs = j.get("vspill", 0)
        self.gh = CH + 2 * self.vs
        self.fallback = {}
        self.fonts = None

    def set_behind(self, level, alpha=0.8514):
        """Recompute painted backgrounds for a window whose backdrop has this grey level.
        The measured profile paints backgrounds at 85% opacity; ink stays opaque."""
        b = (1 - alpha) * float(level)
        self.bg = {i: alpha * self.fg_on_bg[i] + b for i in self.fg_on_bg}
        self.default_bg = alpha * np.array([28.0, 37.0, 40.0], dtype=np.float32) + b

    def mask(self, ch, bold):
        """alpha of the glyph in a box 2 cells wide (half a cell of spill on each side)"""
        cp = ord(ch)
        row = "bold" if bold and cp in self.index["bold"] else "regular"
        k = self.index[row].get(cp)
        if k is not None:
            y = self.gh if row == "bold" else 0
            return self.sheet[y:y + self.gh, 2 * CW * k:2 * CW * (k + 1)]
        key = (ch, bold)
        if key not in self.fallback:
            if self.fonts is None:
                self.fonts = (ImageFont.truetype(FONT_DIR + "SF-Mono-Regular.otf", 22),
                              ImageFont.truetype(FONT_DIR + "SF-Mono-Bold.otf", 22))
            im = Image.new("L", (2 * CW, self.gh), 0)
            ImageDraw.Draw(im).text((CW // 2, self.vs + CH - 6), ch, font=self.fonts[1 if bold else 0], fill=255, anchor="ls")
            self.fallback[key] = np.asarray(im).astype(np.float32) / 255.0
        return self.fallback[key]


def char_width(c):
    if unicodedata.category(c) in ("Mn", "Me", "Cf"):
        return 0
    return 2 if unicodedata.east_asian_width(c) in ("W", "F") else 1


def parse(ansi):
    """rows of (char, fg index|None, bg index|None, bold)"""
    fg = bg = None
    bold = under = False
    rows, row, pos = [], [], 0

    def put(s):
        nonlocal row
        for c in s:
            if c == "\n":
                rows.append(row)
                row = []
            elif ord(c) >= 32 and char_width(c) > 0:
                row.append((c, fg, bg, int(bold) | 8 * under))
                if char_width(c) == 2:
                    row.append(("", fg, bg, bold))

    for m in ESC.finditer(ansi):
        put(ansi[pos:m.start()])
        pos = m.end()
        if m.group(2) != "m":
            continue
        nums = [int(p) if p.isdigit() else 0 for p in re.split("[;:]", m.group(1))] if m.group(1) else [0]
        i = 0
        while i < len(nums):
            n = nums[i]
            if n == 0:
                fg = bg = None
                bold = under = False
            elif n == 1:
                bold = True
            elif n == 22:
                bold = False
            elif n in (4, 24):
                under = n == 4
            elif n == 39:
                fg = None
            elif n == 49:
                bg = None
            elif n in (38, 48) and i + 2 < len(nums) and nums[i + 1] == 5:
                if n == 38:
                    fg = nums[i + 2] & 255
                else:
                    bg = nums[i + 2] & 255
                i += 2
            elif n in (38, 48) and i + 4 < len(nums) and nums[i + 1] == 2:
                i += 4          # Apple Terminal has no true colour: ignored here
            elif 30 <= n <= 37:
                fg = n - 30
            elif 90 <= n <= 97:
                fg = n - 82
            elif 40 <= n <= 47:
                bg = n - 40
            elif 100 <= n <= 107:
                bg = n - 92
            i += 1
    put(ansi[pos:])
    if row:
        rows.append(row)
    return rows


def render(atlas, rows, cols=None, pad=1):
    """numpy RGB image of the rows, `pad` cells of default background around them"""
    cols = cols or max((len(r) for r in rows), default=1)
    h = (len(rows) + 2 * pad) * CH
    w = (cols + 2 * pad) * CW
    img = np.empty((h, w, 3), dtype=np.float32)
    img[:] = atlas.default_bg
    ink = []
    for y, row in enumerate(rows):
        for x, (ch, fg, bg, bold) in enumerate(row):
            if x >= cols + pad:
                break
            px, py = (x + pad) * CW, (y + pad) * CH
            if bg is not None:
                img[py:py + CH, px:px + CW] = atlas.bg[bg]
            if ch and ch != " ":
                ink.append((px, py, ch, fg, bold, bg is not None))
    for px, py, ch, fg, bold, on_bg in ink:
        m = atlas.mask(ch, bold)
        if fg is None:
            colour = atlas.bold_fg if bold else atlas.default_fg
        else:
            colour = atlas.fg_on_bg[fg] if on_bg else atlas.fg[fg]   # ink on the default ground is lifted
        x0 = px - CW // 2
        a0 = max(0, -x0)
        a1 = min(2 * CW, w - x0)
        if a1 <= a0:
            continue
        y0 = py - atlas.vs - 1   # the masks were cut one pixel above where Terminal paints a row's background
        b0 = max(0, -y0)
        b1 = min(atlas.gh, h - y0)
        a = m[b0:b1, a0:a1, None]
        reg = img[y0 + b0:y0 + b1, x0 + a0:x0 + a1]
        reg[:] = reg * (1 - a) + colour * a
        if int(bold) & 8:       # Terminal's underline: the last two pixel rows of the cell
            img[py + CH - 2:py + CH, px:px + CW] = colour
    return img


def save(img, path):
    Image.fromarray(img.round().clip(0, 255).astype(np.uint8)).save(path)


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    cols = None
    pad = 1
    for i, a in enumerate(sys.argv):
        if a == "--cols":
            cols = int(sys.argv[i + 1]); args.remove(sys.argv[i + 1])
        if a == "--pad":
            pad = int(sys.argv[i + 1]); args.remove(sys.argv[i + 1])
    atlas = Atlas(args[0])
    save(render(atlas, parse(Path(args[1]).read_text()), cols, pad), args[2])
