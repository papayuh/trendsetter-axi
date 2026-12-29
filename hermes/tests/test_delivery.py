import os
import time
from pathlib import Path

import pytest
from hermes_sdk import ModelOutput, model
from hermes_sdk.testing import FakeServices, TestHost
from trendsetter_hermes import outbox, plugin
from trendsetter_hermes.delivery import KEEP_S, Outbox, expire, new_path, size_for

ROWS = "name,ms\nA,3\nB,9\n"


@pytest.fixture
def pictures(tmp_path):
    made = [tmp_path / f"{i}.png" for i in range(3)]
    for one in made:
        one.touch()
    return made


def reply(session_id, text="Done."):
    return ModelOutput(
        response_text=text, session_id=session_id, model="m", platform="", turn_id=None
    )


@pytest.mark.parametrize(
    "surface, attached", [("desktop", 2), ("telegram", 2), ("cli", 0), ("tui", 0)]
)
def test_the_plugin_puts_each_chart_in_the_reply_once(surface, attached):
    with TestHost(
        plugin, services=FakeServices(session_id="s", surface=surface)
    ) as host:
        paths = [
            host.call_tool("chart", {"data": ROWS})["image_path"] for _ in range(2)
        ]
        [text] = host.fire_hook(model.output, reply("s"))
        again = host.fire_hook(model.output, reply("s"))
    assert again == [None]
    if attached:
        assert text.splitlines() == [
            "Done.",
            "",
            f"MEDIA:{paths[0]}",
            "",
            f"MEDIA:{paths[1]}",
        ]
    else:
        assert text is None


def test_a_chart_the_model_named_is_not_shown_twice(pictures):
    box = Outbox()
    box.generated("s", "desktop", pictures[0])
    assert box.queue("s", f"See MEDIA:{pictures[0]}") is None


def test_no_chart_crosses_into_another_session(pictures):
    box = Outbox()
    box.generated("a", "desktop", pictures[0])
    assert box.queue("b", "Hi") is None
    assert str(pictures[0]) in box.queue("a", "Hi")


def test_a_stopped_turn_leaves_nothing_for_the_next(pictures):
    box = Outbox()
    box.generated("a", "desktop", pictures[0])
    box.forget("a")
    assert box.queue("a", "Hi") is None


def test_a_missing_picture_is_not_promised(tmp_path):
    box = Outbox()
    box.generated("a", "desktop", tmp_path / "gone.png")
    assert box.queue("a", "Hi") is None


def test_a_failed_call_queues_nothing():
    with TestHost(
        plugin, services=FakeServices(session_id="f", surface="desktop")
    ) as host:
        host.call_tool("chart", {"file": "/no/such.csv"})
        assert host.fire_hook(model.output, reply("f")) == [None]
    assert outbox._waiting == {}


def test_only_old_pictures_of_this_plugin_expire(tmp_path):
    old, new, other = (
        new_path(tmp_path, "a"),
        new_path(tmp_path, "a"),
        tmp_path / "photo.png",
    )
    for one in (old, new, other):
        one.touch()
    for one in (old, other):
        os.utime(one, (time.time() - KEEP_S - 60,) * 2)
    expire(tmp_path)
    assert sorted(tmp_path.iterdir()) == sorted([new, other])


def test_names_tell_nothing_of_the_session():
    assert "secret" not in new_path(Path("/x"), "secret").name


def test_terminals_get_the_size_they_can_show():
    assert (size_for("tui").width, size_for("tui").height) == (64, 16)
    assert size_for("desktop").height is None
