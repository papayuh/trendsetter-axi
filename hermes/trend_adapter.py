"""Runs the `trend` program: the tool's inputs as an argument list, its answer as checked JSON."""

from __future__ import annotations

import json
import os
import platform
import re
import subprocess
import tempfile
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from shutil import which
from typing import Literal

from hermes_sdk import ToolParams
from pydantic import Field

MAX_ROWS_BYTES = 1_000_000
MAX_FILE_BYTES = 1_000_000_000
MAX_OUTPUT_BYTES = 16_000_000
MAX_STATS_CHARS = 3_000
TIMEOUT_S = 30.0

Kind = Literal[
    "line", "bar", "hist", "scatter", "heat", "spark", "change", "range", "timeline", "checks",
    "violin", "ridge", "box", "swarm", "ecdf", "calendar", "corr", "density", "candle",
    "waterfall", "bump", "flow", "treemap", "contour", "cluster", "network", "map", "surface",
]  # fmt: skip
Period = Literal["day", "week", "month", "quarter", "year", "decade", "weekday", "hour"]
Value = str | int | float


class ChartError(Exception):
    """An expected failure, in one short line."""


class ChartParams(ToolParams):
    file: str | None = Field(
        None,
        description="Path of a CSV, TSV, JSON, JSON lines or log file. Any size: it is read from disk, not by you. Give file or data, not both.",
    )
    data: str | None = Field(
        None,
        description="Worked-out rows as CSV or JSON text, typed here. Bars keep this order unless sort is true.",
    )
    kind: Kind | None = Field(
        None,
        description="Left out, chosen from the columns: times and numbers make lines, names and one number bars, one number a histogram, two numbers a scatter. Name it for the others: change (before and after), range (p50, p95, p99 per name), timeline (what ran when), checks (pass or fail, run after run), heat with only x a time column (rows by hour).",
    )
    x: str | None = Field(None, description="The column along the chart.")
    y: list[str] | str | None = Field(
        None,
        description="The value columns. a/b is the ratio of two columns, row by row.",
    )
    z: str | None = Field(None, description="The value column of a heatmap.")
    by: str | None = Field(
        None, description="A column that splits the rows into one series each."
    )
    facet: str | None = Field(
        None,
        description="A column that splits the rows into small charts on shared scales.",
    )
    title: str | None = Field(None, description="Short.")
    unit: str | None = Field(
        None,
        description="What one value is: ms, %, $, million people. Give it every time.",
    )
    lead: Literal["highest", "lowest"] | None = Field(
        None, description="The end the question asks about; it is lit and leads."
    )
    better: Literal["higher", "lower"] | None = Field(
        None, description="Which way is good."
    )
    label: str | None = Field(
        None, description="Scatters: the column that names each point."
    )
    target: Value | None = Field(
        None, description="A number to compare with, or for bars a column."
    )
    due: str | None = Field(
        None, description="Lines with target: the date the goal is for."
    )
    since: Value | None = Field(
        None, description="With index: the x the change is counted from."
    )
    per: Period | None = Field(
        None,
        description="Bars or lines over a time column: one value per period. With no y, the rows counted.",
    )
    from_: Value | None = Field(
        None,
        alias="from",
        description="Only the rows from this x on: 1950, 2026-11-05 or a number.",
    )
    to: Value | None = Field(None, description="Only the rows up to this x.")
    last: int | None = Field(None, ge=1, description="Only the last N rows.")
    top: int | None = Field(None, ge=1, description="How many series or bars to draw.")
    bins: int | None = Field(None, ge=1, description="Histograms: how many bins.")
    tz: str | None = Field(
        None, description="utc, local, +05:30 or a zone such as America/Chicago."
    )
    vs: str | None = Field(
        None, description="Lines and bars: path of a second file, the one before."
    )
    where: list[str] | str | None = Field(
        None,
        description="Only rows where a column has a value: status=passed, region!=EU.",
    )
    mark: list[str] | str | None = Field(
        None,
        description="Lines: points to label: an x, X=LABEL, max, min, last or jump.",
    )
    sum: bool = Field(
        False,
        description="The total of each name or period. Never for rates or percents.",
    )
    mean: bool = Field(False, description="The mean of each name or period.")
    share: bool = Field(False, description="Bars: each as its percent of the total.")
    sort: bool = Field(
        False, description="Bars: largest first, even when the names have an order."
    )
    index: bool = Field(
        False, description="Lines: each as percent change from its first value."
    )
    cumulative: bool = Field(False, description="Lines: the running total.")
    log: bool = Field(False, description="A log scale.")
    free: bool = Field(
        False, description="With facet: each small chart on its own scale."
    )
    overlay: bool = Field(
        False, description="Series share one plot by themselves; no longer needed."
    )


@dataclass(frozen=True)
class Size:
    width: int
    height: int | None = None


@dataclass(frozen=True)
class Chart:
    """`lines` is one list of styled runs per row; every row is `width` cells."""

    width: int
    height: int
    lines: list[list[dict[str, object]]]
    stats: list[str]
    left_out: tuple[str, ...]


_VALUES = ("z", "by", "facet", "title", "unit", "lead", "better", "label", "target", "due", "since",
           "per", "from_", "to", "last", "top", "bins", "tz")  # fmt: skip
_FLAGS = (
    "sum",
    "mean",
    "share",
    "sort",
    "index",
    "cumulative",
    "log",
    "free",
    "overlay",
)
# These only dress a chart. Where a kind has no place for one, the chart is drawn without it.
_SOFT = ("--mark", "--better", "--lead", "--label", "--free", "--overlay")
_OURS = ("--as-is", "--height")


def _many(value: list[str] | str | None) -> list[str]:
    return [] if value is None else [value] if isinstance(value, str) else value


def options(params: ChartParams, size: Size) -> list[list[str]]:
    """Every option with its value as one group, so that one can be left out whole. A value follows
    its option directly and `trend` never reads it as an option of its own."""
    out: list[list[str]] = []
    if params.x is not None:
        out.append(["-x", params.x])
    if y := _many(params.y):
        out.append(["-y", ",".join(y)])
    for name in _VALUES:
        if (value := getattr(params, name)) is not None:
            out.append(["-z" if name == "z" else f"--{name.rstrip('_')}", str(value)])
    out += [[f"--{name}"] for name in _FLAGS if getattr(params, name)]
    out += [["--mark", mark] for mark in _many(params.mark)]
    out += [["--where", where] for where in _many(params.where)]
    if params.data is not None and not params.sort and params.kind in (None, "bar"):
        out.append(["--as-is"])
    if size.height is not None:
        out.append(["--height", str(size.height)])
    return out


def data_file(name: str, cwd: str, refusal: Callable[[str], str | None]) -> str:
    """`name` as the full path of a file this process can read. Hermes runs tools where it is
    served, which is not always where the session's shell runs."""
    path = Path(name.removeprefix("@")).expanduser()
    if not path.is_absolute():
        if not cwd:
            raise ChartError(
                f"{name}: this chat has no folder here, so give the full path, or the rows as data"
            )
        path = Path(cwd) / path
    path = path.resolve()
    if refusal(str(path)):
        raise ChartError(f"{name}: Hermes does not let tools read this file")
    try:
        if not path.is_file():
            raise ChartError(
                f"{name}: no such file on the machine Hermes runs on; give the rows as data"
            )
        if path.stat().st_size > MAX_FILE_BYTES:
            raise ChartError(
                f"{name}: larger than 1 GB; give the worked-out rows as data"
            )
    except OSError as error:
        raise ChartError(f"{name}: {error.strerror or 'cannot be read'}") from None
    return str(path)


def program() -> str | None:
    """TREND_BIN, else the one shipped in this package, else `trend` on PATH."""
    if named := os.environ.get("TREND_BIN"):
        return named
    system = {"Darwin": "darwin", "Linux": "linux", "Windows": "win32"}.get(
        platform.system(), ""
    )
    machine = {
        "arm64": "arm64",
        "aarch64": "arm64",
        "x86_64": "x64",
        "amd64": "x64",
        "armv7l": "arm",
    }.get(platform.machine().lower(), "")
    own = (
        Path(__file__).parent
        / "bin"
        / f"{system}-{machine}"
        / ("trend.exe" if system == "win32" else "trend")
    )
    return str(own) if own.is_file() else which("trend")


def _run(
    argv: list[str], rows: str | None, deadline: float, stopped: Callable[[], bool]
) -> tuple[int, bytes, str]:
    # Files, not pipes: nothing can fill up and block while this waits for a stop or the time limit.
    with (
        tempfile.TemporaryFile() as given,
        tempfile.TemporaryFile() as out,
        tempfile.TemporaryFile() as err,
    ):
        given.write((rows or "").encode())
        given.seek(0)
        try:
            child = subprocess.Popen(argv, stdin=given, stdout=out, stderr=err)
        except OSError as error:
            raise ChartError(
                f"the trend program did not start: {error.strerror}"
            ) from None
        try:
            while child.poll() is None:
                if stopped():
                    raise ChartError("stopped")
                if time.monotonic() > deadline:
                    raise ChartError(
                        f"no chart after {TIMEOUT_S:.0f} seconds; give fewer rows"
                    )
                if os.fstat(out.fileno()).st_size > MAX_OUTPUT_BYTES:
                    raise ChartError("the chart is too large to show")
                time.sleep(0.02)
        finally:
            if child.poll() is None:
                child.kill()
            child.wait()
        out.seek(0)
        err.seek(0)
        return (
            child.returncode,
            out.read(MAX_OUTPUT_BYTES + 1),
            err.read(4_000).decode(errors="replace"),
        )


def _said(stderr: str) -> str:
    line = next((one for one in stderr.splitlines() if one.strip()), "trend failed")
    return line.removeprefix("trend: ")[:300]


def draw(
    params: ChartParams,
    size: Size,
    cwd: str,
    refusal: Callable[[str], str | None] = lambda path: None,
    stopped: Callable[[], bool] = lambda: False,
) -> Chart:
    if (params.file is None) == (params.data is None):
        raise ChartError("give either file (a path) or data (rows as CSV or JSON text)")
    if params.data is not None and len(params.data.encode()) > MAX_ROWS_BYTES:
        raise ChartError("data is larger than 1 MB; write it to a file and give file")
    source = "-" if params.file is None else data_file(params.file, cwd, refusal)
    fixed = (
        [["--vs", data_file(params.vs, cwd, refusal)]] if params.vs is not None else []
    )
    binary = program()
    if binary is None:
        raise ChartError("this package has no trend program for this machine")

    asked = options(params, size) + fixed
    left_out: list[str] = []
    deadline = time.monotonic() + TIMEOUT_S
    while True:
        argv = [binary, *([params.kind] if params.kind else []), source, *(part for one in asked for part in one),
                "--format", "runs", "--stats", "-w", str(size.width)]  # fmt: skip
        code, out, err = _run(argv, params.data, deadline, stopped)
        if code == 0:
            return parse(out, tuple(left_out))
        said = _said(err)
        refused = next((name for name in re.findall(r"--[a-z-]+", said)
                        if name in _SOFT + _OURS and any(one[0] == name for one in asked)), None)  # fmt: skip
        if refused is None:
            raise ChartError(said)
        asked = [one for one in asked if one[0] != refused]
        if refused in _SOFT:
            left_out.append(refused.removeprefix("--"))


def parse(out: bytes, left_out: tuple[str, ...] = ()) -> Chart:
    if len(out) > MAX_OUTPUT_BYTES:
        raise ChartError("the chart is too large to show")
    try:
        made = json.loads(out)
        width, height, lines = made["width"], made["height"], made["lines"]
        stats = [str(one) for one in made.get("stats", [])]
        sound = (
            type(width) is int and type(height) is int and 0 < width <= 400 and 0 < height <= 400
            and len(lines) == height and all(isinstance(run["t"], str) for line in lines for run in line)
        )  # fmt: skip
    except (ValueError, KeyError, TypeError, AttributeError):
        sound = False
    if not sound:
        raise ChartError("trend gave no chart that can be read")
    return Chart(width, height, lines, stats, left_out)


def numbers(stats: list[str]) -> list[str]:
    """The stats for the model, cut where they would cost more than they say."""
    kept: list[str] = []
    room = MAX_STATS_CHARS
    for i, line in enumerate(stats):
        room -= len(line)
        if room < 0:
            return [*kept, f"({len(stats) - i} more lines left out)"]
        kept.append(line)
    return kept
