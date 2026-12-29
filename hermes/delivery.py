"""Where a drawn chart goes next.

Terminals show `image_path` under the call. Web, desktop and messaging clients show a file whole only
from a reply, so the plugin, never the model, adds one MEDIA line per chart to it. A chart is
`generated` once its file exists and `queued` once it stands in a reply. Hermes gives no receipt for
what a person saw, so nothing here says `delivered`.
"""

from __future__ import annotations

import hashlib
import time
import uuid
from dataclasses import dataclass, field
from pathlib import Path
from threading import Lock

from .trend_adapter import Size

# Clients that print a MEDIA line as text, or have no chat to put a picture in.
_TEXT_ONLY = frozenset({"", "cli", "tui", "acp", "api_server"})
KEEP_S = 30 * 24 * 3600
_PREFIX = "trendsetter-"


def in_reply(surface: str) -> bool:
    return surface not in _TEXT_ONLY


def size_for(surface: str) -> Size:
    """Terminal clients squeeze a tool picture into 64 by 16 cells: a wider or taller chart only gets
    smaller letters there. Elsewhere a chart has the height it needs."""
    return Size(76) if in_reply(surface) else Size(64, 16)


def new_path(folder: Path, session_id: str) -> Path:
    owner = hashlib.sha256(session_id.encode()).hexdigest()[:8]
    return folder / f"{_PREFIX}{owner}-{uuid.uuid4().hex[:12]}.png"


def expire(folder: Path, now: float | None = None) -> None:
    """Deletes this plugin's own old pictures. A chat reopened before then still shows them."""
    before = (time.time() if now is None else now) - KEEP_S
    for path in folder.glob(f"{_PREFIX}*.p*"):
        try:
            if path.stat().st_mtime < before:
                path.unlink()
        except OSError:
            continue


@dataclass
class Outbox:
    """Charts generated in a session's running turn that no reply holds yet."""

    _waiting: dict[str, list[str]] = field(default_factory=dict)
    _lock: Lock = field(default_factory=Lock)

    def generated(self, session_id: str, surface: str, path: Path) -> None:
        if session_id and in_reply(surface):
            with self._lock:
                self._waiting.setdefault(session_id, []).append(str(path))

    def forget(self, session_id: str) -> None:
        """A new turn began: a stopped turn's charts do not belong in its reply."""
        with self._lock:
            self._waiting.pop(session_id, None)

    def queue(self, session_id: str, reply: str) -> str | None:
        """The reply with this session's charts in it, or None when there is nothing to add."""
        with self._lock:
            paths = self._waiting.pop(session_id, [])
        lines = [
            f"MEDIA:{path}"
            for path in paths
            if path not in reply and Path(path).is_file()
        ]
        return "\n\n".join([reply.rstrip(), *lines]).lstrip() if lines else None
