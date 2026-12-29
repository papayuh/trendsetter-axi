import json
import time

import pytest
from hermes_sdk import ToolError
from hermes_sdk.testing import FakePolicy, FakeServices, TestHost
from PIL import Image
from trendsetter_hermes import plugin, trend_adapter
from trendsetter_hermes.delivery import Size
from trendsetter_hermes.render import _rules, cells, paint
from trendsetter_hermes.trend_adapter import Chart, ChartError, ChartParams, draw

ROWS = "name,ms\nA,3\nB,9\nC,5\n"


def call(arguments, **services):
    fake = FakeServices(**{"session_id": "one", "surface": "cli", **services})
    with TestHost(plugin, services=fake) as host:
        result = host.call_tool("chart", arguments)
        pictures = list(fake.media_dir("images").iterdir())
        size = (
            Image.open(result["image_path"]).size if isinstance(result, dict) else None
        )
    return result, pictures, size


@pytest.mark.parametrize("by_file", [True, False])
def test_file_and_rows_give_a_picture_and_numbers(tmp_path, by_file):
    (tmp_path / "a.csv").write_text(ROWS)
    given = {"file": "a.csv"} if by_file else {"data": ROWS}
    result, pictures, size = call({**given, "kind": "bar", "unit": "ms"}, cwd=tmp_path)
    assert [str(one) for one in pictures] == [result["image_path"]]
    assert size[0] == 64 * 20
    assert any("max=9 (B)" in line for line in result["numbers"])
    said = json.dumps(result, ensure_ascii=False)
    assert not any(mark in said for mark in "█▌─│⣿\x1b") and len(said) < 1500


@pytest.mark.parametrize("arguments, why", [
    ({}, "either file"),
    ({"file": "a.csv", "data": ROWS}, "either file"),
    ({"file": "gone.csv"}, "no such file"),
    ({"data": ROWS, "kind": "bar", "x": "nope"}, "nope"),
])  # fmt: skip
def test_a_failure_is_one_short_line_and_no_picture(tmp_path, arguments, why):
    result, pictures, _ = call(arguments, cwd=tmp_path)
    assert isinstance(result, ToolError) and pictures == []
    assert (
        why in result.message
        and "\n" not in result.message
        and len(result.message) < 340
    )


def test_a_file_hermes_protects_is_not_read(tmp_path):
    path = tmp_path / "a.csv"
    path.write_text(ROWS)
    result, pictures, _ = call(
        {"file": str(path)}, policy=FakePolicy(denied_reads={str(path.resolve())})
    )
    assert (
        isinstance(result, ToolError)
        and "does not let" in result.message
        and pictures == []
    )


def test_a_slow_program_is_stopped(fake_trend, monkeypatch):
    fake_trend("exec sleep 60")
    monkeypatch.setattr(trend_adapter, "TIMEOUT_S", 0.3)
    began = time.monotonic()
    result, pictures, _ = call({"data": ROWS})
    assert (
        isinstance(result, ToolError)
        and "no chart after" in result.message
        and pictures == []
    )
    assert time.monotonic() - began < 10


def test_a_stop_ends_the_program(fake_trend):
    fake_trend("exec sleep 60")
    with pytest.raises(ChartError, match="stopped"):
        draw(ChartParams(data=ROWS), Size(64), "", stopped=lambda: True)


@pytest.mark.parametrize(
    "out",
    [
        "",
        "[]",
        "{}",
        '{"width":3,"height":2,"lines":[]}',
        '{"width":3,"height":1,"lines":[[{"t":1}]]}',
    ],
)
def test_an_answer_that_is_no_chart_is_refused(fake_trend, out):
    fake_trend(f"printf %s '{out}'")
    result, pictures, _ = call({"data": ROWS})
    assert isinstance(result, ToolError) and pictures == []


def test_a_value_is_never_an_option():
    drawn = draw(ChartParams(data=ROWS, kind="bar", title="--log"), Size(64), "")
    assert "--log" in "".join(run["t"] for run in drawn.lines[1])


def test_an_option_without_a_place_is_left_out():
    drawn = draw(ChartParams(data=ROWS, kind="hist", y="ms", mark="max"), Size(64), "")
    assert drawn.left_out == ("mark",)


def test_long_stats_are_cut():
    kept = trend_adapter.numbers(["x" * 100] * 50)
    assert len(kept) == 31 and kept[-1] == "(20 more lines left out)"


def test_cells_keep_their_place_and_colour():
    line = [
        {"t": "東", "fg": "#ff0000"},
        {"t": "e\u0301"},
        {"t": "█▄", "fg": "#00ff00", "bg": "#0000ff"},
    ]
    image = paint(Chart(5, 1, [line], [], ()))
    assert image.size == (100, 40)
    assert image.getpixel((70, 5)) == (0, 255, 0) == image.getpixel((90, 35))
    assert image.getpixel((90, 5)) == (0, 0, 255)
    assert [cells(one) for one in "a東\u0301"] == [1, 2, 0]


def test_rules_meet_at_the_edges():
    assert {box[2] for box in _rules("─")} >= {20} and {
        box[0] for box in _rules("─")
    } >= {0}
    assert len(_rules("┼")) == 4 and len(_rules("╭")) == 2 and len(_rules("┄")) == 3
    widths = sorted(box[3] - box[1] for box in _rules("┿") if box[2] - box[0] > 5)
    assert widths == [5, 5]
