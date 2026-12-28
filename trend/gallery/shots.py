#!/usr/bin/python3
"""Run `trend` over the gallery and screenshot its terminal output. See README.md."""
import argparse
import html
import json
import os
import re
import shlex
import struct
import subprocess
import sys
import unicodedata
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_OUT = str(HERE.parent / "target" / "shots")
FONTS = "file:///System/Applications/Utilities/Terminal.app/Contents/Resources/Fonts/"
CW, CH = 7, 14                 # cell size in CSS px
THEMES = {"dark": ("#141C1E", "#E8E8E8", "#8A9496"), "light": ("#FFFFFF", "#1A1A1A", "#6B6B6B")}
MAX_LINES = 200                # per render; a runaway output is cut
MAX_PAGE_H = 7800              # CSS px; at 2x this stays under Chrome's 16384 limit
TIMEOUT = 10

BASE16 = ["#000000", "#cd0000", "#00cd00", "#cdcd00", "#0000ee", "#cd00cd", "#00cdcd", "#e5e5e5",
          "#7f7f7f", "#ff0000", "#00ff00", "#ffff00", "#5c5cff", "#ff00ff", "#00ffff", "#ffffff"]


def xterm(n):
    if n < 16:
        return BASE16[n]
    if n < 232:
        n -= 16
        v = [0, 95, 135, 175, 215, 255]
        return "#%02x%02x%02x" % (v[n // 36], v[n // 6 % 6], v[n % 6])
    g = 8 + 10 * (n - 232)
    return "#%02x%02x%02x" % (g, g, g)


# ---------- ANSI -> cells ----------

ESC = re.compile(r"\x1b(?:\[([0-?]*)[ -/]*([@-~])|\][^\x07\x1b]*(?:\x07|\x1b\\)|.)", re.S)


def apply_sgr(st, params):
    nums = [int(p) if p.isdigit() else 0 for p in re.split("[;:]", params)] if params else [0]
    i = 0
    while i < len(nums):
        n = nums[i]
        if n == 0:
            st.update(fg=None, bg=None, bold=False, dim=False)
        elif n == 1:
            st["bold"] = True
        elif n == 2:
            st["dim"] = True
        elif n == 22:
            st["bold"] = st["dim"] = False
        elif n == 39:
            st["fg"] = None
        elif n == 49:
            st["bg"] = None
        elif n in (38, 48):
            key = "fg" if n == 38 else "bg"
            if i + 2 < len(nums) and nums[i + 1] == 5:
                st[key] = xterm(nums[i + 2] & 255)
                i += 2
            elif i + 4 < len(nums) and nums[i + 1] == 2:
                st[key] = "#%02x%02x%02x" % tuple(v & 255 for v in nums[i + 2:i + 5])
                i += 4
        elif 30 <= n <= 37:
            st["fg"] = BASE16[n - 30]
        elif 90 <= n <= 97:
            st["fg"] = BASE16[n - 82]
        elif 40 <= n <= 47:
            st["bg"] = BASE16[n - 40]
        elif 100 <= n <= 107:
            st["bg"] = BASE16[n - 92]
        i += 1


def char_width(c):
    if unicodedata.category(c) in ("Mn", "Me", "Cf"):
        return 0
    return 2 if unicodedata.east_asian_width(c) in ("W", "F") else 1


def parse(ansi):
    """List of lines; a line is a list of [text, width, (fg, bg, bold, dim)] cells."""
    st = dict(fg=None, bg=None, bold=False, dim=False)
    lines, line = [], []

    def put(s):
        nonlocal line
        for c in s:
            if c == "\n":
                lines.append(line)
                line = []
                continue
            style = (st["fg"], st["bg"], st["bold"], st["dim"])
            if c == "\t":
                col = sum(x[1] for x in line)
                line.extend([" ", 1, style] for _ in range(8 - col % 8))
                continue
            if ord(c) < 32 or ord(c) == 127:
                continue
            w = char_width(c)
            if w == 0:
                if line:
                    line[-1][0] += c
                continue
            line.append([c, w, style])

    pos = 0
    for m in ESC.finditer(ansi):
        put(ansi[pos:m.start()])
        if m.group(2) == "m":
            apply_sgr(st, m.group(1))
        pos = m.end()
    put(ansi[pos:])
    if line:
        lines.append(line)
    if len(lines) > MAX_LINES:
        cut = len(lines) - MAX_LINES
        lines = lines[:MAX_LINES]
        lines.append([[c, 1, ("#ff5f5f", None, False, False)] for c in f"[{cut} more lines cut]"])
    return lines


def columns(lines):
    return max((sum(c[1] for c in ln) for ln in lines), default=0)


# ---------- cells -> HTML ----------

def mix(a, b):
    return "#" + "".join("%02x" % ((int(a[i:i + 2], 16) + int(b[i:i + 2], 16)) // 2) for i in (1, 3, 5))


def terminal(lines, theme, width):
    """A block of fixed cells. `width` (columns) sets the box; longer lines spill past it."""
    bg0, fg0, _ = THEMES[theme]
    out = [f'<div class="term" style="width:{width * CW}px;background:{bg0};color:{fg0}">']
    for ln in lines:
        out.append('<div class="ln">')
        for text, w, (fg, bg, bold, dim) in ln:
            css = ""
            if dim:
                css += f"color:{mix(fg or fg0, bg or bg0)};"
            elif fg:
                css += f"color:{fg};"
            if bg:
                css += f"background:{bg};"
            cls = "c" + (" w" if w == 2 else "") + (" b" if bold else "")
            st = f' style="{css}"' if css else ""
            out.append(f'<i class="{cls}"{st}>{html.escape(text)}</i>')
        out.append("</div>")
    out.append("</div>")
    return "".join(out)


_font_urls = None


def font_urls():
    return _font_urls or (FONTS + "SF-Mono-Regular.otf", FONTS + "SF-Mono-Bold.otf")


def embed_fonts():
    """Fallback if Chrome refuses a file:// font: inline the same files as data URIs."""
    global _font_urls
    import base64
    d = Path(FONTS[len("file://"):])
    _font_urls = tuple("data:font/otf;base64," + base64.b64encode((d / n).read_bytes()).decode()
                       for n in ("SF-Mono-Regular.otf", "SF-Mono-Bold.otf"))


def document(body, theme, pad=16):
    bg, fg, quiet = THEMES[theme]
    reg, bold = font_urls()
    return f"""<!doctype html>
<html><head><meta charset="utf-8"><style>
@font-face{{font-family:TermMono;font-weight:400;src:url("{reg}")}}
@font-face{{font-family:TermMono;font-weight:700;src:url("{bold}")}}
/* Apple Terminal falls back to the Regular face of Apple Braille (solid dots only).
   Naming the family lets Chrome pick an Outline face, which draws unset dots as rings. */
@font-face{{font-family:TermBraille;src:url("file:///System/Library/Fonts/Apple%20Braille.ttf");unicode-range:U+2800-28FF}}
html,body{{margin:0;padding:0;background:{bg};color:{fg};font:11px/{CH}px TermMono,TermBraille,Menlo,monospace;
  font-kerning:none;font-variant-ligatures:none}}
#page{{display:inline-block;vertical-align:top;padding:{pad}px}}
.term{{flex:none}}
.ln{{height:{CH}px;white-space:nowrap;direction:ltr}}
.c{{display:inline-block;vertical-align:top;width:{CW}px;height:{CH}px;line-height:{CH}px;
  text-align:center;overflow:visible;white-space:pre;font-style:normal}}
.w{{width:{2 * CW}px}}
.b{{font-weight:700}}
.cap{{color:{quiet};height:{CH}px;white-space:pre;margin-bottom:6px}}
.cap b{{color:{fg}}}
.bad{{color:#ff5f5f}}
.row{{display:flex;gap:{2 * CW * 2}px;align-items:flex-start}}
.col{{display:flex;flex-direction:column;gap:14px}}
.tile{{margin-bottom:24px}}
.box{{outline:1px dashed {quiet}55;outline-offset:2px}}
.grid{{display:flex;gap:28px;align-items:flex-start}}
</style></head><body><div id="page">{body}</div></body></html>
"""


# ---------- running the binary ----------

class Run:
    def __init__(self, out, err, code):
        self.out, self.err, self.code = out, err, code


def run(binary, args, width, color, theme="dark"):
    cmd = [binary, *args, "--color", color]
    if color == "always":
        cmd += ["--theme", theme]
    cmd += ["-w", str(width)]
    env = dict(os.environ, TERM="xterm-256color")
    env.pop("COLUMNS", None)
    env.pop("NO_COLOR", None)
    try:
        p = subprocess.run(cmd, cwd=HERE, env=env, capture_output=True, timeout=TIMEOUT,
                           stdin=subprocess.DEVNULL)
        out, err, code = p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired as e:
        out, err, code = e.stdout or b"", f"timed out after {TIMEOUT} s".encode(), "timeout"
    except OSError as e:
        out, err, code = b"", str(e).encode(), "exec"
    return Run(out.decode("utf-8", "replace"), err.decode("utf-8", "replace"), code)


def error_lines(r, width):
    red = ("#ff5f5f", None, False, False)
    text = f"exit {r.code}: {r.err.strip() or '(no stderr)'}"
    lines = []
    for raw in text.splitlines()[:12]:
        cells, used = [], 0
        for c in ESC.sub("", raw):
            w = char_width(c)
            if used + w > width:
                lines.append(cells)
                cells, used = [], 0
            if w:
                cells.append([c, w, red])
                used += w
        lines.append(cells)
    return lines[:16]


def lines_of(r, width):
    lines = parse(r.out)
    if r.code != 0:
        lines += error_lines(r, width)
    return lines


def command_text(args, width, color, theme="dark"):
    extra = f" --color {color}" + (f" --theme {theme}" if color == "always" else "")
    return "trend " + shlex.join(args) + extra + f" -w {width}"


def block(lines, theme, width, caption):
    cols = columns(lines)
    note = f' <span class="bad">overflow: {cols} columns &gt; {width}</span>' if cols > width else ""
    return (f'<div style="min-width:{max(cols, width) * CW}px"><div class="cap">{caption}{note}</div>'
            f'<div class="box" style="width:{width * CW}px">{terminal(lines, theme, width)}</div></div>')


def clip(s, n):
    used = 0
    for i, c in enumerate(s):
        used += char_width(c)
        if used > n:
            return s[:i - 1] + "…"
    return s


# ---------- browser ----------

def axi(*args):
    env = dict(os.environ, CHROME_DEVTOOLS_AXI_SESSION="trend-shots")
    env.setdefault("CHROME_DEVTOOLS_AXI_PORT", "9537")
    env.pop("CHROME_DEVTOOLS_AXI_HEADED", None)
    if not Path("/Applications/Google Chrome.app").exists():
        # without an installed Chrome the bridge dies with BRIDGE_NOT_READY; use puppeteer's copy
        found = sorted(Path.home().glob(".cache/puppeteer/chrome/*/chrome-mac-*/Google Chrome for Testing.app"
                                        "/Contents/MacOS/Google Chrome for Testing"))
        if found:
            env.setdefault("CHROME_DEVTOOLS_AXI_EXECUTABLE_PATH", str(found[-1]))
    p = subprocess.run(["chrome-devtools-axi", *args], env=env, capture_output=True, text=True, timeout=120)
    if p.returncode != 0:
        raise RuntimeError(f"chrome-devtools-axi {args[0]} failed: {p.stdout}{p.stderr}")
    return p.stdout


MEASURE = ("async () => { await Promise.all([document.fonts.load('11px TermMono'),"
           "document.fonts.load('700 11px TermMono')]).catch(() => 0);"
           "await document.fonts.ready; const r = document.getElementById('page').getBoundingClientRect();"
           "const bad = [...document.fonts].filter(f => f.status === 'error').length;"
           "return 'SIZE ' + Math.ceil(r.width) + ' ' + Math.ceil(r.height) + ' ' + bad + ' END' }")


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    return struct.unpack(">II", head[16:24])


def shoot(body, theme, html_path, png_path, pad=16):
    png_path = Path(png_path).resolve()
    png_path.parent.mkdir(parents=True, exist_ok=True)
    html_path.parent.mkdir(parents=True, exist_ok=True)
    last = ""
    for attempt in range(3):
        try:
            html_path.write_text(document(body, theme, pad), encoding="utf-8")
            axi("open", html_path.resolve().as_uri())
            out = axi("eval", MEASURE)
            m = re.search(r"SIZE (\d+) (\d+) (\d+) END", out)
            if not m:
                raise RuntimeError(f"cannot measure page: {out}")
            w, h, bad = map(int, m.groups())
            if bad and _font_urls is None:
                embed_fonts()
                print("note: file:// fonts refused; embedding them", file=sys.stderr)
                continue
            if bad:
                raise RuntimeError("SF Mono failed to load")
            axi("emulate", "--viewport", f"{w}x{h}x2")
            png_path.unlink(missing_ok=True)
            axi("screenshot", str(png_path), "--full-page")
            got = png_size(png_path)
            if got != (2 * w, 2 * h):
                raise RuntimeError(f"PNG is {got}, expected {(2 * w, 2 * h)}")
            return got
        except (RuntimeError, OSError, subprocess.TimeoutExpired) as e:
            last = str(e)
            print(f"retry {attempt + 1} for {png_path.name}: {last}", file=sys.stderr)
    raise RuntimeError(f"could not capture {png_path}: {last}")


def stop_browser():
    try:
        axi("stop")
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as e:
        print(f"warning: stopping the browser session failed: {e}", file=sys.stderr)


# ---------- modes ----------

def load_charts(only):
    charts = []
    for n, line in enumerate((HERE / "charts.tsv").read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        cid, sep, rest = line.partition("\t")
        if not sep:
            sys.exit(f"charts.tsv line {n}: no tab")
        charts.append((cid, shlex.split(rest)))
    if only:
        want = only.split(",")
        missing = set(want) - {c for c, _ in charts}
        if missing:
            sys.exit(f"unknown chart id: {', '.join(sorted(missing))}")
        charts = [c for c in charts if c[0] in want]
    return charts


def strip_body(cid, args, widths, results, theme):
    """One row per width: colour left, plain right; stacked when that would exceed ~1500px."""
    parts = [f'<div class="cap"><b>{html.escape(cid)}</b>  trend {html.escape(shlex.join(args))}</div>']
    for w in widths:
        colour, plain = results[w]
        a, b = lines_of(colour, w), lines_of(plain, w)
        wa, wb = max(columns(a), w), max(columns(b), w)
        side = (wa + wb) * CW + 4 * CW + 32 <= 1500
        cap_a = f"<b>{html.escape(cid)}</b> w{w} {theme} colour"
        cap_b = f"<b>{html.escape(cid)}</b> w{w} no colour"
        parts.append(f'<div class="tile {"row" if side else "col"}">{block(a, theme, w, cap_a)}'
                     f'{block(b, theme, w, cap_b)}</div>')
    return "".join(parts)


def sheet_pages(tiles):
    """tiles: (html, height). Three per row; split into pages before Chrome's size limit."""
    pages, page, height = [], [], 0
    for i in range(0, len(tiles), 3):
        row = tiles[i:i + 3]
        h = max(t[1] for t in row) + 24
        if page and height + h > MAX_PAGE_H:
            pages.append("".join(page))
            page, height = [], 0
        page.append('<div class="grid tile">' + "".join(t[0] for t in row) + "</div>")
        height += h
    if page:
        pages.append("".join(page))
    return pages


def do_round(a, binary):
    charts = load_charts(a.only)
    widths = [int(w) for w in a.widths.split(",")]
    sheet_w = 80
    root = Path(a.out).resolve() / f"round-{a.round:02d}"
    for sub in ("text", "strips", "html") + (("strips-light",) if a.light else ()):
        (root / sub).mkdir(parents=True, exist_ok=True)
    tiles, ok, failed = [], 0, []
    try:
        for cid, args in charts:
            results, good = {}, True
            for w in dict.fromkeys(widths + [sheet_w]):
                pair = (run(binary, args, w, "always"), run(binary, args, w, "never"))
                results[w] = pair
                if w not in widths:
                    continue
                (root / "text" / f"{cid}.w{w}.ansi").write_text(pair[0].out, encoding="utf-8")
                (root / "text" / f"{cid}.w{w}.txt").write_text(pair[1].out, encoding="utf-8")
                errfile = root / "text" / f"{cid}.w{w}.err"
                errfile.unlink(missing_ok=True)
                if any(r.code != 0 for r in pair):
                    good = False
                    errfile.write_text("".join(f"exit {r.code}: {r.err}\n" for r in pair), encoding="utf-8")
                    failed.append(f"{cid} w{w}: exit {pair[0].code}/{pair[1].code} "
                                  f"{(pair[0].err or pair[1].err).strip()[:120]}")
            ok += good
            shoot(strip_body(cid, args, widths, results, "dark"), "dark",
                  root / "html" / f"{cid}.html", root / "strips" / f"{cid}.png")
            if a.light:
                light = {w: (run(binary, args, w, "always", "light"), results[w][1]) for w in widths}
                for w in widths:
                    (root / "text" / f"{cid}.w{w}.light.ansi").write_text(light[w][0].out, encoding="utf-8")
                shoot(strip_body(cid, args, widths, light, "light"), "light",
                      root / "html" / f"{cid}.light.html", root / "strips-light" / f"{cid}.png")
            lines = lines_of(results[sheet_w][0], sheet_w)
            cap = f"<b>{html.escape(cid)}</b>  {html.escape(clip(shlex.join(args), sheet_w - len(cid) - 2))}"
            tiles.append((block(lines, "dark", sheet_w, cap), len(lines) * CH + CH + 6))
            print(f"{'ok  ' if good else 'FAIL'} {cid}", flush=True)
        for old in root.glob("sheet-*.png"):
            old.unlink()
        for old in root.glob("sheet*.html"):
            old.unlink()
        head = (f'<div class="cap"><b>round {a.round:02d}</b>  {html.escape(a.note)}  '
                f'{ok}/{len(charts)} charts rendered</div>')
        for n, body in enumerate(sheet_pages(tiles), 1):
            name = "sheet" if n == 1 else f"sheet-{n}"
            size = shoot(head + body, "dark", root / f"{name}.html", root / f"{name}.png")
            print(f"{root / (name + '.png')}  {size[0]}x{size[1]}")
    finally:
        stop_browser()
    stamp = datetime.now().astimezone().isoformat(timespec="seconds")
    with open(Path(a.out).resolve() / "rounds.md", "a", encoding="utf-8") as f:
        f.write(f"round {a.round:02d} | {stamp} | {a.note} | {ok}/{len(charts)} charts rendered\n")
    for line in failed:
        print("  " + line)
    print(f"{ok}/{len(charts)} charts rendered -> {root}")


def do_single(a, binary):
    args = load_charts(a.single)[0][1]
    r = run(binary, args, a.width, "always", a.theme)
    lines = lines_of(r, a.width)
    png = Path(a.png).resolve()
    try:
        size = shoot(terminal(lines, a.theme, max(columns(lines), a.width)), a.theme,
                     Path(a.out).resolve() / "html" / f"single-{png.stem}.html", png, pad=24)
    finally:
        stop_browser()
    print(f"{png}  {size[0]}x{size[1]}" + (f"  (exit {r.code})" if r.code != 0 else ""))


def do_compare(a):
    src = Path(a.compare).resolve()
    files = sorted(src.glob("*.ansi"))
    if not files:
        sys.exit(f"no *.ansi files in {src}")
    rows, row, used = [], [], 0
    for f in files:
        lines = parse(f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n"))
        cols = max(columns(lines), 20)
        if row and used + cols * CW + 28 > 1480:
            rows.append(row)
            row, used = [], 0
        row.append(block(lines, a.theme, cols, f"<b>{html.escape(f.stem)}</b>"))
        used += cols * CW + 28
    rows.append(row)
    body = "".join('<div class="grid tile">' + "".join(r) + "</div>" for r in rows)
    png = Path(a.png).resolve() if a.png else src / "compare.png"
    try:
        size = shoot(body, a.theme, Path(a.out).resolve() / "html" / f"compare-{png.stem}.html", png)
    finally:
        stop_browser()
    print(f"{png}  {size[0]}x{size[1]}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--bin", help="path to the trend binary")
    p.add_argument("--round", type=int)
    p.add_argument("--note", default="")
    p.add_argument("--only", help="comma-separated chart ids")
    p.add_argument("--widths", default="60,80,120")
    p.add_argument("--out", default=DEFAULT_OUT)
    p.add_argument("--light", action="store_true")
    p.add_argument("--single", metavar="ID")
    p.add_argument("--width", type=int, default=80)
    p.add_argument("--theme", choices=("dark", "light"), default="dark")
    p.add_argument("--png")
    p.add_argument("--compare", metavar="DIR")
    a = p.parse_args()
    if a.compare:
        return do_compare(a)
    if not a.bin:
        p.error("--bin is required")
    binary = str(Path(a.bin).resolve())
    if not os.access(binary, os.X_OK):
        p.error(f"not an executable file: {binary}")
    if a.single:
        if not a.png:
            p.error("--single needs --png")
        return do_single(a, binary)
    if a.round is None:
        p.error("--round is required")
    do_round(a, binary)


if __name__ == "__main__":
    main()
