#!/usr/bin/env python3
"""Draw some thousand charts in colour and count what a careful reader would
hold against each: read from the finished cells and worked out from the rows by
code that shares nothing with `trend`. usage: count.py TREND [SETS [FIRST]] [-v]"""
import collections
import csv
import io
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from statistics import median

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "truth")]
import sets  # noqa: E402  the sets of this folder
sys.modules.setdefault("sets", sets)
import check  # noqa: E402

PANEL = {"ember": "#262626", "ink": "#303030", "paper": "#e4e4e4"}
SUMMARY = {"ember": "#bcbcbc", "ink": "#bcbcbc", "paper": "#444444"}
N, X = check.N, check.X


def light(c):
    part = [int(c[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    r, g, b = (v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in part)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    a, b = sorted((light(a), light(b)))
    return (b + 0.05) / (a + 0.05)


def draw(trend, seed):
    d = sets.make(seed)
    if d["args"][0] == "line":
        d["args"].insert(1, "--auto")
    out = io.StringIO()
    csv.writer(out, lineterminator="\n").writerows([d["head"]] + d["rows"])
    run = subprocess.run([trend, d["args"][0], "-", *d["args"][1:], "--format", "runs", "-w", str(d["width"]), "--theme", d["theme"]],
                         input=out.getvalue(), capture_output=True, text=True)
    d["error"] = run.stderr if run.returncode else ""
    d["grid"] = []
    if not run.returncode:
        for line in json.loads(run.stdout)["lines"]:
            d["grid"].append([(ch, s.get("fg"), s.get("bg")) for s in line for ch in s["t"]])
    read(d)
    return d


def text(cells):
    return "".join(c[0] for c in cells)


def read(d):
    """The parts of a picture: headline, notes, plot, names at the ends."""
    grid, panel = d["grid"], PANEL[d["theme"]]
    d["lines"] = [text(row) for row in grid]
    blank = next((i for i, s in enumerate(d["lines"]) if i > 1 and not s.strip()), len(grid))
    said = [text(c for c in row) .strip() for row in grid[2:blank] if any(c[1] == SUMMARY[d["theme"]] and c[0] != " " for c in row)]
    d["said"] = " ".join(said)
    held = [i for i, row in enumerate(grid) if any(c[2] == panel for c in row)]
    d["plot"] = held
    d["notes"] = " ".join(s.strip() for s in d["lines"][held[-1] + 1:] if s.strip()) if held else ""
    # The names at the ends of lines: their colour is the line's.
    d["ends"] = {}
    for i in held:
        row = grid[i]
        last = max(k for k, c in enumerate(row) if c[2] == panel)
        tail = row[last + 1:]
        for name in d["made"]:
            if d["kind"] == "line" and text(tail).strip().startswith(name[:6]) and len(d["made"]) > 1:
                d["ends"][name] = next(c[1] for c in tail if c[0] != " ")


def columns(d):
    """For each named line the rows it covers in each column of the plot."""
    panel, out = PANEL[d["theme"]], {n: {} for n in d["ends"]}
    by = {colour: n for n, colour in d["ends"].items()}
    for i in d["plot"]:
        for k, (ch, fg, bg) in enumerate(d["grid"][i]):
            if bg == panel and ch != " " and fg in by:
                out[by[fg]].setdefault(k, []).append(i)
    return out


def smooth(v, k):
    return [median(v[max(0, i - k):i + k + 1]) for i in range(len(v))]


# ---- what is held against a picture ------------------------------------------

def dim(d):
    """A name or its line that the eye must hunt for."""
    panel = PANEL[d["theme"]]
    if any(contrast(c, panel) < 3 for c in d["ends"].values()):
        return True
    return any(ch.isalnum() and fg and bg and contrast(fg, bg) < 3 for row in d["grid"] for ch, fg, bg in row)


def cut(d):
    return any("…" in s for s in d["lines"])


def thicket(d):
    """Lines that go up and down through one another over a part of the plot:
    within five columns two of them each cover three rows or more, turn back, and
    share most of those rows."""
    cols = columns(d)
    if len(cols) < 2:
        return False
    all_ = sorted({k for c in cols.values() for k in c})
    tangled = 0
    for at in all_[2:-2]:
        spans = []
        for c in cols.values():
            near = [c[k] for k in range(at - 2, at + 3) if k in c]
            if len(near) < 3:
                continue
            low, high = min(map(min, near)), max(map(max, near))
            walked = sum(abs(sum(a) / len(a) - sum(b) / len(b)) for a, b in zip(near, near[1:])) + sum(len(a) - 1 for a in near)
            if high - low >= 2 and walked > 1.5 * (high - low):
                spans.append((low, high))
        if any(min(a[1], b[1]) - max(a[0], b[0]) >= 0.5 * min(a[1] - a[0], b[1] - b[0]) for i, a in enumerate(spans) for b in spans[:i]):
            tangled += 1
    return tangled > 0.25 * len(all_)


def hidden(d):
    """A named line that is behind others for more than a third of its way."""
    for c in columns(d).values():
        if c and 1 - len(c) / (max(c) - min(c) + 1) > 1 / 3:
            return True
        if not c:
            return True
    return False


def false(d):
    """The headline worked out again from the rows, where its shape is known."""
    if d["kind"] not in ("line", "bar") or not d["said"]:
        return False
    if d["kind"] == "bar":
        held = dict(d, args=["bar", "-x", "place", "-y", "wait"] + (["--better", d["better"]]))
        got = check.bar(held, d["said"])
    elif m := re.match(rf"(.+?) (rose|fell) {N}, from {N} in the first (\d+) \w+ to {N} in the last (\d+)(?:; (.+) did not)?$", d["said"]):
        vals = {n: [float(f"{q:.4g}") for q in v] for n, v in d["made"].items()}
        ends = lambda v: (check.mean(v[:int(m[5])]), check.mean(v[-int(m[7]):]))
        a, b = ends(vals[m[1]])
        moved = lambda v: abs(ends(v)[1] - ends(v)[0]) / ends(v)[0]
        still = not m[8] or all(moved(v) < 0.1 for n, v in vals.items() if n != m[1])
        got = check.near(m[4], a) and check.near(m[6], b) and (b > a) == (m[2] == "rose") and check.near(m[3], abs(b - a) / a * 100) and still
    else:
        names, xs = list(d["made"]), list(dict.fromkeys(r[0] for r in d["rows"]))
        if len(names) > 1:
            head = [d["head"][0]] + names
            rows = [[x] + [f"{d['made'][n][i]:.4g}" for n in names] for i, x in enumerate(xs)]
        else:
            head, rows = d["head"], d["rows"]
        held = dict(d, head=head, rows=rows, args=["line", "-x", head[0], "-y", ",".join(head[1:])])
        got = None
        for s in (d["said"], *d["said"].split("; ")):
            got = got or check.line(held, s)
    d["unknown"] = got is None
    return got is False


def path(d):
    """The turns a headline names, as places in the values."""
    if d["kind"] != "line" or len(d["made"]) > 1:
        return None
    vals = next(iter(d["made"].values()))
    xs = [r[0] for r in d["rows"]]
    found = []
    for value, x in re.findall(rf"{N} {check.AT}(?:game )?{X}", d["said"]):
        spot = [i for i, raw in enumerate(xs) if x in check.when(raw) and check.near(value, vals[i])]
        if len(spot) == 1:
            found.append(spot[0])
    # A sentence that follows the line starts where the line does.
    if re.search(rf"^(?:rating )?(?:from|rose|fell) ", d["said"]) and "about" not in d["said"] and " first " not in d["said"]:
        found = sorted({0, *found})
    return vals, found


def skips(d):
    """`from A up to B` over a peak that lies between them, or after the last."""
    # What starts with the highest value follows no line.
    if d["said"].startswith("high ") or not (p := path(d)) or len(p[1]) < 1:
        return False
    vals, spots = p
    calm = smooth(vals, 1 if len(vals) < 60 else 3)
    room = max(calm) - min(calm)
    legs = list(zip(spots, spots[1:]))
    if spots[-1] < len(vals) - 1:
        legs.append((spots[-1], len(vals) - 1))
    for a, b in legs:
        if a < b and room:
            part = calm[a:b + 1]
            ends = (vals[a], vals[b])
            if max(part) - max(ends) > 0.25 * room or min(ends) - min(part) > 0.25 * room:
                return True
    return False


def last(d):
    """One last value told as where a line stands, when its last tenth says otherwise."""
    if d["kind"] != "line" or " end" not in d["said"] or "mean" in d["said"]:
        return False
    every = [q for v in d["made"].values() for q in v]
    jumps = max(median(abs(b - a) for a, b in zip(v, v[1:])) for v in d["made"].values())
    if jumps < 0.03 * (max(every) - min(every)):
        return False  # a calm line stands where it ends
    tail = {n: median(v[-max(3, len(v) // 10):]) for n, v in d["made"].items()}
    room = {n: max(v) - min(v) for n, v in d["made"].items()}
    names = "(" + "|".join(sorted(map(re.escape, d["made"]), key=len, reverse=True)) + ")"
    if m := re.search(rf"{names} ends .*?above {names}", d["said"]):
        return tail[m[1]] <= tail[m[2]]
    if m := re.search(rf"{names} ends (highest|lowest)", d["said"]):
        best = (max if m[2] == "highest" else min)(tail, key=tail.get)
        return best != m[1]
    if len(tail) == 1 and (m := re.search(rf"ends at {N}", d["said"])):
        n = next(iter(tail))
        return bool(room[n]) and abs(check.num(m[1])[0] - tail[n]) > 0.25 * room[n]
    return False


def unlit(d):
    """The line that got worse is not the one that stands out."""
    if "worse" not in d or d["worse"] not in d["ends"]:
        return False
    panel = PANEL[d["theme"]]
    order = {n: contrast(c, panel) for n, c in d["ends"].items()}
    return order[d["worse"]] < 0.9 * max(order.values())


def unnamed(d):
    """Asked which way it went, the headline leaves out the line that got worse."""
    return "worse" in d and bool(d["said"]) and d["worse"] not in d["said"]


def upside(d):
    """The best is not first."""
    if d["kind"] != "bar":
        return False
    best = (min if d["better"] == "lower" else max)(d["made"].values())
    names = [n for s in d["lines"][2:] for n in d["made"] if s.strip().startswith(n)]
    return bool(names) and d["made"][names[0]] != best


def bins(d):
    """Nearly every value in one bar, and a plot of nothing beside it."""
    if d["kind"] != "hist" or not d["plot"]:
        return False
    panel = PANEL[d["theme"]]
    held = collections.Counter()
    width = 0
    for i in d["plot"]:
        for k, c in enumerate(d["grid"][i]):
            width = max(width, k) if c[2] == panel else width
            if c[2] != panel and c[2] == c[1] and c[2] is not None or c[2] == panel and c[0] in "▁▂▃▄▅▆▇█":
                held[k] += 1
    if not held:
        return False
    start = min(held)
    empty = sum(held[k] <= 1 for k in range(start, width + 1))
    return empty > 0.5 * (width + 1 - start)


def stuck(d):
    """Said to have stood still, of what climbs all the while but for one drop, or a share
    of a hundred percent said twice."""
    if d["kind"] != "target":
        return False
    vals = next(iter(d["made"].values()))
    climbs = sum(b > a for a, b in zip(vals[-30:], vals[-29:])) >= 20
    return climbs and "not moved" in d["said"] or bool(re.search(r"([\d.]+%) of 100% \(\)", d["said"]))


def rate(d):
    """Ranked by a count, though the share it is of ranks another first."""
    if d["kind"] != "rate":
        return False
    by = {p: int(a) / int(b) for p, a, b in d["rows"]}
    # `--better lower` asks for the one with the least.
    top, least = min(by, key=by.get), min(int(r[1]) for r in d["rows"])
    return top not in [r[0] for r in d["rows"] if int(r[1]) == least] and not re.search(rf"{top}[^;]*%", d["said"] + d["notes"])


def twice(d):
    """A thing said twice, or a sentence cut short or badly joined."""
    parts = [p.strip() for p in re.split(r" · ", d["notes"]) if p.strip()]
    if len(parts) != len(set(parts)) or any(p and p in d["said"] for p in parts):
        return True
    s = d["said"]
    clauses = s.split("; ")
    return bool(re.search(r"\b(\w+) \1\b|  | ,|,$|;$|_|\(\)", s)) or s.count("(") != s.count(")") or len(clauses) != len(set(clauses))


def bare(d):
    """More than a third of the rows of a plot of lines hold nothing."""
    if d["kind"] not in ("line",) or len(d["plot"]) < 6 or not d["ends"] and len(d["made"]) > 1:
        return False
    panel = PANEL[d["theme"]]
    inked = [any(c[2] == panel and c[0] not in " ─▁┄┈╌" for c in d["grid"][i]) for i in d["plot"]]
    top = next((i for i, v in enumerate(inked) if v), len(inked))
    end = next((i for i, v in enumerate(reversed(inked)) if v), 0)
    return max(top, end) > len(inked) / 3


FAULTS = [dim, cut, thicket, hidden, false, skips, last, unlit, unnamed, upside, bins, stuck, rate, twice, bare]


def main():
    args = [a for a in sys.argv[1:] if a != "-v"]
    trend, n, first = args[0], int((args + [1200])[1]), int((args + [0, 0])[2])
    with ThreadPoolExecutor(6) as pool:
        drawn = list(pool.map(lambda s: draw(trend, s), range(first, first + n)))
    count, unknown, some, silent = collections.Counter(), collections.Counter(), 0, 0
    for d in drawn:
        if d["error"]:
            print(f"set {d['seed']} failed: {d['error'].strip()}")
            count["failed"] += 1
            continue
        got = [f.__name__ for f in FAULTS if f(d)]
        count.update(got)
        some += bool(got)
        silent += not d["said"]
        if d.get("unknown"):
            unknown[re.sub(r"[\d.,]+", "#", d["said"])[:70]] += 1
        if got and "-v" in sys.argv:
            print(f"{d['seed']} {d['set']} w{d['width']} {d['theme']} {' '.join(d['args'][1:])}: {' '.join(got)}\n    {d['said']}")
    print(f"{n} charts, {some} with a fault, {silent} with no headline")
    print("  ".join(f"{f.__name__} {count[f.__name__]}" for f in FAULTS), f" failed {count['failed']}")
    print("headlines of a shape not known:", sum(unknown.values()), unknown.most_common(6) if "-v" in sys.argv else "")
    return some


if __name__ == "__main__":
    main()
