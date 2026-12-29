"""Paints styled runs as a PNG, one fixed cell per terminal column."""

from __future__ import annotations

import os
import unicodedata
from functools import lru_cache
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from .trend_adapter import Chart

W, H = 20, 40
_SIZE = 33  # DejaVu Sans Mono is 0.602 em wide: 19.9 pixels of the 20
_PAPER, _INK = "#1c1c1c", "#eeeeee"
_FONTS = Path(__file__).parent / "fonts"
# Scripts the shipped font lacks, where the machine has a font for them.
_OTHERS = (
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "C:/Windows/Fonts/msgothic.ttc",
    "C:/Windows/Fonts/malgun.ttf",
)
_QUADRANTS = {
    0x96: "c",
    0x97: "d",
    0x98: "a",
    0x99: "acd",
    0x9A: "ad",
    0x9B: "abc",
    0x9C: "abd",
    0x9D: "b",
    0x9E: "bc",
    0x9F: "bcd",
}
# Braille dot bits in the order of Unicode: column, row.
_DOTS = ((0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3))

Box = tuple[int, int, int, int]


def cells(char: str) -> int:
    if unicodedata.category(char) in ("Mn", "Me", "Cf"):
        return 0
    return 2 if unicodedata.east_asian_width(char) in "WF" else 1


def _rgb(color: str) -> tuple[int, int, int]:
    return int(color[1:3], 16), int(color[3:5], 16), int(color[5:7], 16)


def _mix(ink: str, paper: str, share: float) -> tuple[int, int, int]:
    a, b = _rgb(ink), _rgb(paper)
    return tuple(round(p + (i - p) * share) for i, p in zip(a, b, strict=True))  # type: ignore[return-value]


@lru_cache(maxsize=4)
def _own(bold: bool) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(
        _FONTS / f"DejaVuSansMono{'-Bold' if bold else ''}.ttf", _SIZE
    )


@lru_cache(maxsize=1)
def _others() -> tuple[ImageFont.FreeTypeFont, ...]:
    return tuple(
        ImageFont.truetype(path, _SIZE) for path in _OTHERS if os.path.exists(path)
    )


def _has(font: ImageFont.FreeTypeFont, char: str) -> bool:
    missing, drawn = font.getmask("\uffff"), font.getmask(char)
    return (drawn.size, bytes(drawn)) != (missing.size, bytes(missing))


@lru_cache(maxsize=1024)
def _font(char: str, bold: bool) -> ImageFont.FreeTypeFont:
    own = _own(bold)
    return next((font for font in (own, *_others()) if _has(font, char)), own)


def _block(code: int) -> list[Box] | None:
    """The filled parts of U+2580 to U+259F, shades aside."""
    low = code - 0x2500
    if low == 0x80:
        return [(0, 0, W, H // 2)]
    if 0x81 <= low <= 0x88:
        return [(0, H - (low - 0x80) * H // 8, W, H)]
    if 0x89 <= low <= 0x8F:
        return [(0, 0, round((0x90 - low) * W / 8), H)]
    if low == 0x90:
        return [(W // 2, 0, W, H)]
    if low == 0x94:
        return [(0, 0, W, H // 8)]
    if low == 0x95:
        return [(W - W // 8, 0, W, H)]
    x, y = W // 2, H // 2
    parts = {"a": (0, 0, x, y), "b": (x, 0, W, y), "c": (0, y, x, H), "d": (x, y, W, H)}
    return [parts[one] for one in _QUADRANTS[low]] if low in _QUADRANTS else None


@lru_cache(maxsize=256)
def _rules(char: str) -> tuple[Box, ...]:
    """Plain, heavy and dashed box drawing, so that lines meet from cell to cell. Empty for the rest."""
    name = unicodedata.name(char, "")
    if (
        not name.startswith("BOX DRAWINGS ")
        or "DOUBLE " in name
        and "DASH" not in name
        or "DIAGONAL" in name
    ):
        return ()
    words = name.removeprefix("BOX DRAWINGS ").replace(" AND ", " ").split()
    dashes = {"DOUBLE": 2, "TRIPLE": 3, "QUADRUPLE": 4}.get(
        words[1] if len(words) > 1 else "", 0
    )
    if dashes:
        thick, step = (
            (5 if words[0] == "HEAVY" else 3),
            (W if "HORIZONTAL" in words else H) / dashes,
        )
        spans = [
            (round(i * step + step * 0.2), round(i * step + step * 0.8))
            for i in range(dashes)
        ]
        at = (H if "HORIZONTAL" in words else W) // 2 - thick // 2
        return tuple(
            (a, at, b, at + thick) if "HORIZONTAL" in words else (at, a, at + thick, b)
            for a, b in spans
        )
    # The weight stands before its directions ("LIGHT DOWN HEAVY RIGHT") or after them ("DOWN HEAVY AND RIGHT LIGHT").
    arms: dict[str, int] = {}
    waiting: list[str] = []
    leads = words[0] in ("LIGHT", "HEAVY")
    weight = 3
    for word in words:
        if word in ("LIGHT", "HEAVY"):
            weight = 5 if word == "HEAVY" else 3
            if not leads:
                arms.update(dict.fromkeys(waiting, weight))
                waiting = []
        else:
            sides = {
                "HORIZONTAL": ["LEFT", "RIGHT"],
                "VERTICAL": ["UP", "DOWN"],
                "ARC": [],
            }.get(word, [word])
            waiting += sides
            if leads:
                arms.update(dict.fromkeys(sides, weight))
    x, y = W // 2, H // 2
    out: list[Box] = []
    for side, thick in arms.items():
        a = thick // 2
        out.append({
            "LEFT": (0, y - a, x + a + 1, y - a + thick), "RIGHT": (x - a, y - a, W, y - a + thick),
            "UP": (x - a, 0, x - a + thick, y + a + 1), "DOWN": (x - a, y - a, x - a + thick, H),
        }[side])  # fmt: skip
    return tuple(out)


def _glyph(
    draw: ImageDraw.ImageDraw,
    char: str,
    left: int,
    top: int,
    ink: str,
    paper: str,
    bold: bool,
) -> None:
    code = ord(char)

    def fill(
        boxes: list[Box] | tuple[Box, ...], color: str | tuple[int, int, int] = ink
    ) -> None:
        for x0, y0, x1, y1 in boxes:
            draw.rectangle(
                (left + x0, top + y0, left + x1 - 1, top + y1 - 1), fill=color
            )

    if 0x2591 <= code <= 0x2593:
        fill([(0, 0, W, H)], _mix(ink, paper, (code - 0x2590) / 4))
    elif boxes := _block(code) if 0x2580 <= code <= 0x259F else None:
        fill(boxes)
    elif 0x2800 <= code <= 0x28FF:
        for bit, (col, row) in enumerate(_DOTS):
            if code >> bit & 1:
                x, y = left + W * (2 * col + 1) / 4, top + H * (2 * row + 1) / 8
                draw.ellipse((x - 3.5, y - 3.5, x + 3.5, y + 3.5), fill=ink)
    elif rules := _rules(char):
        fill(rules)
    else:
        draw.text(
            (left + cells(char) * W / 2, top + 31),
            char,
            font=_font(char, bold),
            fill=ink,
            anchor="ms",
        )


def paint(chart: Chart) -> Image.Image:
    image = Image.new("RGB", (chart.width * W, chart.height * H), _PAPER)
    draw = ImageDraw.Draw(image)
    for row, line in enumerate(chart.lines):
        col, top = 0, row * H
        for run in line:
            text = str(run["t"])
            ink, paper = str(run.get("fg") or _INK), str(run.get("bg") or _PAPER)
            wide = sum(map(cells, text))
            draw.rectangle(
                (col * W, top, (col + wide) * W - 1, top + H - 1), fill=paper
            )
            if run.get("u"):
                draw.rectangle(
                    (col * W, top + H - 4, (col + wide) * W - 1, top + H - 3), fill=ink
                )
            for char in text:
                if char != " ":
                    _glyph(
                        draw,
                        char,
                        (col if cells(char) else col - 1) * W,
                        top,
                        ink,
                        paper,
                        bool(run.get("b")),
                    )
                col += cells(char)
    return image


def save(chart: Chart, path: Path) -> None:
    """Whole or not at all: a client may look the moment the name exists."""
    part = path.with_suffix(".part")
    try:
        paint(chart).save(part, format="PNG")
        os.replace(part, path)
    finally:
        part.unlink(missing_ok=True)
