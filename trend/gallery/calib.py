#!/usr/bin/python3
"""Calibration page for a terminal, and the atlas cut from a capture of it.

    calib.py page > page.ansi          print the page (needs a window of 122 columns by 62 rows)
    calib.py build CAPTURE.png DIR     cut a window capture of that page into DIR/atlas.json and DIR/glyphs.png

The atlas holds every glyph's bitmap and three colour tables measured from the capture:
ink on the default background, ink on a painted background, and painted backgrounds.
Cell size and grid origin are for Apple Terminal with SF Mono 11 on a 2x display."""
import json, sys
E = '\x1b['
COLS, PER = 120, 58
def glyphs():
    cps = list(range(0x21, 0x7F)) + list(range(0xA1, 0x100))
    cps += [0x2013,0x2014,0x2018,0x2019,0x201C,0x201D,0x2022,0x2026,0x2032,0x2033,0x2030,0x20AC,
            0x2190,0x2191,0x2192,0x2193,0x2197,0x2198,0x2212,0x2248,0x2260,0x2264,0x2265,0x221E,0x0394,0x03A3,
            0x03B1,0x03B2,0x03BC,0x03C3,0x2219,0x22C5,0x22EE,0x22EF,0x2713,0x2717,
            0x2070,0x00B9,0x00B2,0x00B3,0x2074,0x2075,0x2076,0x2077,0x2078,0x2079,0x207B,
            0x25A0,0x25A1,0x25AA,0x25AB,0x25B2,0x25B3,0x25BC,0x25BD,0x25C6,0x25C7,0x25CB,0x25CF,0x25E6,0x2605,0x2606,
            0x25B6,0x25C0,0x25B8,0x25C2,0x25B4,0x25BE,0x23AF,0x23BA,0x23BB,0x23BC,0x23BD,0x2E31,0x2218,0x2059,0x205A,0x2056,0x2058]
    cps += list(range(0x2500, 0x25A0)) + list(range(0x2800, 0x2900))
    seen = []
    for c in cps:
        if c not in seen: seen.append(c)
    # anything Terminal may draw two cells wide goes last, so it cannot shift the others
    risky = [c for c in seen if c in (0x2713,0x2717,0x2605,0x2606,0x25B6,0x25C0,0x2197,0x2198)]
    return [c for c in seen if c not in risky] + risky
BOLD = list(range(0x21, 0x7F)) + list(range(0xA1, 0x100)) + [0x2013,0x2014,0x2026,0x00B7]
PAIR_FG = [16, 52, 58, 94, 130, 136, 172, 214, 222, 232, 234, 236, 238, 240, 244, 250, 231, 24, 61, 75]
PAIR_BG = [None, 16, 233, 235, 237, 58, 94, 136, 172, 214, 24, 75, 231]

def layout():
    """rows: list of (kind, payload). Returns rows of text and a map."""
    rows = []; amap = {'glyph': {}, 'bold': {}, 'fg': {}, 'fg_on_bg': {}, 'bg': {}, 'pair': {}}
    def add(line): rows.append(line); return len(rows)-1
    add(f'{E}38;5;231m█{E}0m' + ' '*(COLS-2) + f'{E}38;5;231m█{E}0m')
    g = glyphs()
    for i in range(0, len(g), PER):
        chunk = g[i:i+PER]
        add('')
        r = add(' ' + ''.join(chr(c)+' ' for c in chunk))
        for k, c in enumerate(chunk): amap['glyph'][c] = (1+2*k, r)
    for i in range(0, len(BOLD), PER):
        chunk = BOLD[i:i+PER]
        add('')
        r = add(' ' + E+'1m' + ''.join(chr(c)+' ' for c in chunk) + E+'0m')
        for k, c in enumerate(chunk): amap['bold'][c] = (1+2*k, r)
    add('')
    for i in range(0, 256, 64):
        r = add(' ' + ''.join(f'{E}38;5;{c}m█' for c in range(i, i+64)) + E+'0m')
        for c in range(i, i+64): amap['fg'][c] = (1+c-i, r)
    for i in range(0, 256, 64):     # the same ink on a painted background: Terminal does not lift it there
        r = add(' ' + ''.join(f'{E}48;5;16;38;5;{c}m█' for c in range(i, i+64)) + E+'0m')
        for c in range(i, i+64): amap['fg_on_bg'][c] = (1+c-i, r)
    for i in range(0, 256, 64):
        r = add(' ' + ''.join(f'{E}48;5;{c}m ' for c in range(i, i+64)) + E+'0m')
        for c in range(i, i+64): amap['bg'][c] = (1+c-i, r)
    for bg in PAIR_BG:
        line = ' '
        r = len(rows)
        for k, fg in enumerate(PAIR_FG):
            line += f'{E}0;38;5;{fg}' + (f';48;5;{bg}' if bg is not None else '') + 'm▄▄' + E+'0m '
            amap['pair'][f'{fg},{bg}'] = (1+3*k, r)
        add(line)
    add(f'{E}38;5;231m█{E}0m' + ' '*(COLS-2) + f'{E}38;5;231m█{E}0m')
    return rows, amap

if __name__ == '__main__':
    rows, amap = layout()
    if sys.argv[1] == 'page':
        sys.stdout.write('\n'.join(rows) + '\n')
        sys.stderr.write(f'{len(rows)} rows\n')
    elif sys.argv[1] == 'build':
        from PIL import Image
        import numpy as np
        src, outdir = sys.argv[2], sys.argv[3]
        im = np.asarray(Image.open(src).convert('RGB')).astype(float)
        CW, CH = 14, 28
        VS = 6   # vertical spill kept around each glyph
        # find the grid origin from the top-left marker block: first bright pixel run
        bright = (im.sum(axis=2) > 600)
        ys, xs = np.where(bright[56:92, 0:40])
        x0 = int(xs.min()); yb = int(ys.max()) + 56 + 1      # marker glyph bottom = cell bottom
        y0 = yb - CH
        print('origin', x0, y0)
        bgc = im[y0+CH*1+4:y0+CH*1+24, x0+CW*4:x0+CW*30].reshape(-1, 3).mean(axis=0)   # blank row 1
        def cell(col, row): return im[y0+row*CH:y0+(row+1)*CH, x0+col*CW:x0+(col+1)*CW]
        # default fg: brightest pixel of 'M' ... use the '█' box char U+2588 in the glyph map
        c, r = amap['glyph'][0x2588]; fgc = cell(c, r)[CH-8:CH-2, 3:11].reshape(-1, 3).mean(axis=0)
        print('default bg', bgc, 'default fg', fgc)
        atlas = {}
        def mask(col, row, fgcol):
            # the glyph may spill a little: take the cell plus half a cell on each side
            y1 = y0+row*CH; x1 = x0+col*CW
            box = im[y1-VS:y1+CH+VS, x1-CW//2:x1+CW+CW//2]
            a = ((box - bgc) / (fgcol - bgc)).mean(axis=2).clip(0, 1)
            return (a*255).round().astype('uint8')
        gl = sorted(amap['glyph']); bl = sorted(amap['bold'])
        GH = CH+2*VS
        sheet = np.zeros((GH*2, 2*CW*max(len(gl), len(bl))), dtype='uint8')
        index = {'regular': {}, 'bold': {}}
        for k, cp in enumerate(gl):
            c, r = amap['glyph'][cp]; sheet[0:GH, 2*CW*k:2*CW*(k+1)] = mask(c, r, fgc); index['regular'][cp] = k
        c, r = amap['bold'][ord('M')]
        bfg = cell(c, r).reshape(-1, 3).max(axis=0)
        for k, cp in enumerate(bl):
            c, r = amap['bold'][cp]; sheet[GH:2*GH, 2*CW*k:2*CW*(k+1)] = mask(c, r, bfg); index['bold'][cp] = k
        Image.fromarray(sheet).save(outdir + '/glyphs.png')
        fg = {i: [int(round(v)) for v in cell(*amap['fg'][i])[CH-10:CH-3, 3:11].reshape(-1, 3).mean(axis=0)] for i in range(256)}
        fg_on_bg = {i: [int(round(v)) for v in cell(*amap['fg_on_bg'][i])[CH-10:CH-3, 3:11].reshape(-1, 3).mean(axis=0)] for i in range(256)}
        bg = {i: [int(round(v)) for v in cell(*amap['bg'][i])[4:24, 3:11].reshape(-1, 3).mean(axis=0)] for i in range(256)}
        pair = {}
        for key, (c, r) in amap['pair'].items():
            lowr = cell(c, r)[CH-8:CH-2, 3:11].reshape(-1, 3).mean(axis=0)
            top = cell(c, r)[1:5, 3:11].reshape(-1, 3).mean(axis=0)
            pair[key] = ([int(round(v)) for v in lowr], [int(round(v)) for v in top])
        json.dump({'cell': [CW, CH], 'vspill': VS, 'default_bg': [int(round(v)) for v in bgc], 'default_fg': [int(round(v)) for v in fgc],
                   'bold_fg': [int(round(v)) for v in bfg], 'index': index, 'fg': fg, 'fg_on_bg': fg_on_bg, 'bg': bg, 'pair': pair},
                  open(outdir + '/atlas.json', 'w'))
        print('glyphs', len(gl), 'bold', len(bl))
        for key in ['94,None', '94,214', '94,16', '236,None', '236,16', '236,214', '214,None', '214,94', '58,None', '58,16', '238,None','238,16','16,None','232,None','234,None']:
            print(key, pair[key])
        print('fg tbl', {i: fg[i] for i in (16, 52, 58, 94, 214, 232, 235, 238, 240, 245)})
        print('bg tbl', {i: bg[i] for i in (16, 52, 58, 94, 214, 232, 235, 238, 240, 245)})
