# trendsetter for Hermes

One tool, `chart`. Hermes calls it with a data file or with rows it worked out. You see a coloured chart, the model gets a few lines of exact numbers. The chart is drawn on your machine, by no outside service.

```bash
hermes plugins install <owner>/<plugin repo> --enable
```

The package holds the `trend` program and a font, so there is nothing else to install. Hermes warns that the source is not in its catalog. Start a new chat afterwards.

## Where you see the chart

| Client | What you see |
|---|---|
| `hermes chat`, classic or `--tui`, in kitty or Ghostty (classic also iTerm2, WezTerm, Konsole) | the whole chart under the call, as soon as it is drawn |
| the same in any other terminal, or inside tmux | a coarse preview: Hermes has 64 by 32 dots for it there, too few for letters |
| Webapp and Desktop | the chart in the reply, when the reply is done; before that, a small one in the opened `Chart` row |
| Telegram and other messaging | a picture with the reply (not yet tried against a real account) |

`display.inline_images: off` in Hermes turns the pictures in a terminal off. In the classic terminal, so does turning tool progress off.

On the very first start of a new Hermes, a chart may be refused as "not a known tool" while Hermes installs its own plugins. Ask again.

The model reads the picture's path along with the numbers, never the picture. Pictures are kept for 30 days in the Hermes image cache.

## For developers

```bash
hermes plugins manifest ./hermes --check
hermes plugins validate ./hermes --require-sdk
python -m pytest hermes/tests                    # with Hermes and pytest importable, and trend built
node packaging/hermes.mjs <built> <out>          # the folder to publish
```

`trend_adapter.py` runs the program, `render.py` paints its answer, `delivery.py` puts pictures into replies.

The font is DejaVu Sans Mono; its licence is in `fonts/LICENSE_DEJAVU`.
