"""Trendsetter for Hermes: one tool, `chart`. The person gets a picture, the model gets the numbers."""

from __future__ import annotations

from pathlib import Path

from hermes_sdk import HookContext, ModelOutput, Plugin, ToolCall, ToolError, model
from hermes_sdk.hooks import TurnInput, turn

from .delivery import Outbox, expire, new_path, size_for
from .render import save
from .trend_adapter import ChartError, ChartParams, draw, numbers, program

plugin = Plugin()
outbox = Outbox()

SHOWN = "Chart drawn and shown as a picture."


@plugin.tool(
    emoji="📈", summary="Draw a chart", available=lambda: program() is not None
)
def chart(ctx: ToolCall, params: ChartParams) -> dict[str, object] | ToolError:
    """Draw a coloured chart from a data file or worked-out rows. The person sees it as a picture; you
    get its exact numbers. Use it, not the trend program in a shell, once you know what the chart must
    show. One call per chart. Give unit and title. In your reply do not copy the chart, link it or list
    its numbers again: say what it shows."""
    session, services = ctx.session, ctx.services
    path: Path | None = None
    try:
        drawn = draw(
            params,
            size_for(session.surface),
            session.cwd,
            services.policy.check_read,
            lambda: ctx.interrupted,
        )
        folder = services.media_dir("images")
        expire(folder)
        path = new_path(folder, ctx.session_id)
        save(drawn, path)
    except ChartError as error:
        return ToolError(f"No chart: {error}")
    except OSError as error:
        return ToolError(f"No chart: the picture could not be saved ({error.strerror})")
    outbox.generated(ctx.session_id, session.surface, path)
    result: dict[str, object] = {
        "result": SHOWN,
        "numbers": numbers(drawn.stats),
        "image_path": str(path),
    }
    if drawn.left_out:
        result["left_out"] = (
            f"This kind of chart has no place for: {', '.join(drawn.left_out)}"
        )
    return result


@plugin.on(turn.before_start)
def begin(ctx: HookContext, event: TurnInput) -> None:
    if event.session_id:
        outbox.forget(event.session_id)


@plugin.on(model.output)
def attach(ctx: HookContext, event: ModelOutput) -> str | None:
    return outbox.queue(event.session_id, event.response_text)
