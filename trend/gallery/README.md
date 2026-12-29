# trend gallery

Data: `/usr/bin/python3 -I make_data.py` writes `data/`. The files for `change`, `range`, `timeline` and `checks`, and
`pnl`, `cache`, `req`, `cloud`, `homes` and `drives`, are
made up and kept as they are. Charts: `charts.tsv`
(`id<TAB>args`). Paths below are from the repository root.

## Pictures as Apple Terminal draws them

The atlas of glyph bitmaps and colours is fixed: it was cut once and is not captured again. Pictures
are made headless, with no window, by composing charts from it with `compose.py`.

The scripts run as:

```sh
uv run --with pillow --with numpy python trend/gallery/<script>.py ...
```

1. Contact sheet of the charts in `charts.tsv`:

   ```sh
   uv run --with pillow --with numpy python trend/gallery/sheet.py BIN OUT.png --atlas ATLAS_DIR --gallery trend/gallery
   ```

   Options: `--theme T`, `--plain`, `--only a,b`, `--behind N` (grey level 0 to 255
   behind the translucent window), `--cols N` (columns of the sheet, 3),
   `--width W` (chart width, 72), `--extra 'args'`, `--strips DIR` (one PNG per
   chart).

2. One picture from any ANSI text:

   ```sh
   uv run --with pillow --with numpy python trend/gallery/compose.py ATLAS_DIR FILE.ansi OUT.png
   ```

   Options: `--cols N`, `--pad P`.

The atlas holds Apple's font bitmaps, so it stays out of the repository. A
composed picture was checked against real captures: mean difference 0.6 to 1.0
of 255.

## `shots.py`: the old headless Chrome harness

**Not faithful to Apple Terminal.** Blocks fill the cell in Chrome and do not in
Terminal, so seams that show on screen do not show in these pictures. Use it for
layout only.

```sh
/usr/bin/python3 -I trend/gallery/shots.py --bin trend/target/release/trend --round 1 --note "what changed" --out DIR
```

A round writes strips, `sheet.png`, text captures and one line in `rounds.md`.
Options: `--only id,id`, `--widths 60,80,120`, `--light`. Without `--out` it
writes to a folder fixed in the script.

One picture:

```sh
/usr/bin/python3 -I trend/gallery/shots.py --bin trend/target/release/trend --single gas --width 80 --theme dark --png gas.png
```

Compare captured output of other tools (`<label>.ansi` files; writes
`<dir>/compare.png`, or `--png`):

```sh
/usr/bin/python3 -I trend/gallery/shots.py --compare <dir>
```

Cells are 7x14 CSS px (wide: 14x14), SF Mono 11px, captured at 2x. Needs
`chrome-devtools-axi` (session `trend-shots`, port 9537).
