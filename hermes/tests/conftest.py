import importlib.util
import os
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).parents[1]
BUILT = ROOT.parent / "trend" / "target" / "release" / "trend"

# Hermes loads the folder under its own name; so do the tests.
spec = importlib.util.spec_from_file_location(
    "trendsetter_hermes", ROOT / "__init__.py", submodule_search_locations=[str(ROOT)]
)
package = importlib.util.module_from_spec(spec)
sys.modules["trendsetter_hermes"] = package
spec.loader.exec_module(package)


@pytest.fixture(autouse=True)
def built(monkeypatch):
    if "TREND_BIN" not in os.environ:
        if not BUILT.is_file():
            pytest.skip("build trend first, or name one in TREND_BIN")
        monkeypatch.setenv("TREND_BIN", str(BUILT))


@pytest.fixture
def fake_trend(tmp_path, monkeypatch):
    """Stands in for the program: `fake_trend('sleep 60')`."""

    def make(script):
        path = tmp_path / "fake-trend"
        path.write_text(f"#!/bin/sh\n{script}\n")
        path.chmod(0o755)
        monkeypatch.setenv("TREND_BIN", str(path))

    return make
