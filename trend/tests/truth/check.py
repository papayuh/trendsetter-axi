#!/usr/bin/env python3
"""Draw a few hundred random data sets and work out every headline again from
the raw rows, by arithmetic of its own. A headline of a shape that is not known
here is a fault too. usage: check.py TREND [SETS [FIRST]]"""
import csv
import datetime as D
import io
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from statistics import median

import sets

MOST = 90
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
N = r"(<?[−-]?[$€]?[−-]?\d[\d,]*(?:\.\d+)?[kMB]?%?)"
X = r"((?:wk )?(?:\d{4}-\d\d-\d\d|[A-Z][a-z]{2} \d{1,2} \d{4}|[A-Z][a-z]{2} \d{1,2}, \d{4}|[A-Z][a-z]{2} \d{1,2}|[A-Z][a-z]{2} \d{4}|[A-Z][a-z]{2}|Q\d(?: \d{4})?|(?:step )?(?:\d{1,3}(?:,\d{3})+|\d+))(?![\d]))"
AT = r"(?:on|in|at) "


def draw(trend, seed):
    """One set, its chart, and the headline: the rows that --no-summary leaves out."""
    d = sets.make(seed)
    d["seed"] = seed
    # Every second line chart is the one trend picks: both have sentences.
    if d["args"][0] == "line" and seed % 2:
        d["args"].insert(1, "--auto")
    out = io.StringIO()
    csv.writer(out, lineterminator="\n").writerows([d["head"]] + d["rows"])
    run = lambda *more: subprocess.run(
        [trend, d["args"][0], "-", *d["args"][1:], "--title", "TITLE", "--color", "never", "-w", "110", *more],
        input=out.getvalue(), capture_output=True, text=True)
    with_, without = run(), run("--no-summary")
    d["error"] = with_.stderr if with_.returncode else ""
    head = lambda out: out.split("\n\n")[0].split("\n")[1:]
    plain = head(without.stdout)
    d["chart"] = with_.stdout
    d["said"] = [row.strip() for row in head(with_.stdout) if row not in plain]
    return d


def num(text):
    """The number a text writes, and half of its last place."""
    t = re.sub(r"<| points?$", "", text.replace("−", "-"))
    t = t.replace(",", "").strip("%").replace("$", "").replace("€", "")
    size = {"k": 1e3, "M": 1e6, "B": 1e9}.get(t[-1], 1)
    t = t.rstrip("kMB")
    places = len(t.split(".")[1]) if "." in t else 0
    return float(t) * size, 0.5 * 10 ** -places * size


def near(text, value, slack=0.0):
    v, half = num(text)
    return abs(v - value) <= half * 1.0001 + abs(value) * 1e-9 + slack


def when(raw):
    """Every way a chart may write the x `raw`."""
    if not real(raw):
        return {raw}
    if re.fullmatch(r"\d+", raw):
        return {raw, f"{int(raw):,}", f"step {raw}", f"step {int(raw):,}"}
    parts = raw.split("-")
    y, m = parts[0], int(parts[1])
    said = {y, MONTHS[m - 1], f"{MONTHS[m - 1]} {y}", f"Q{(m + 2) // 3} {y}", f"Q{(m + 2) // 3}"}
    if len(parts) == 3:
        d = int(parts[2])
        said |= {f"{MONTHS[m - 1]} {d}", f"{MONTHS[m - 1]} {d}, {y}"}
        day = D.date(int(y), m, d)
        first = day - D.timedelta(days=day.weekday())
        said |= {f"wk {MONTHS[first.month - 1]} {first.day}", f"wk {MONTHS[first.month - 1]} {first.day} {first.year}", raw}
    return said


def value(cell):
    """The number of a cell: `12` or `$1,200`."""
    try:
        return float(re.sub(r"[$,]", "", cell))
    except ValueError:
        return None


def real(x):
    if re.fullmatch(r"\d+|\d{4}-\d\d", x):
        return True
    try:
        D.date.fromisoformat(x)
        return True
    except ValueError:
        return False


def mean(v):
    return sum(v) / len(v)


def column(d, c, pool=True):
    """The points of one column in the order of x; rows that share an x as their
    mean, or each by itself."""
    held = {}
    for row in d["rows"]:
        if real(row[0]) and value(row[c]) is not None:
            held.setdefault(row[0], []).append(value(row[c]))
    if not pool:
        return [(x, v) for x in sorted(held, key=order(held)) for v in held[x]]
    return [(x, mean(held[x])) for x in sorted(held, key=order(held))]


def order(held):
    return (lambda x: int(x)) if all(re.fullmatch(r"\d+", x) for x in held) else (lambda x: x)


def at(points, x):
    return [v for raw, v in points if x in when(raw)]


def tau(v):
    v = v[::-(-len(v) // 400)]
    n = len(v)
    return sum((b > a) - (b < a) for i, a in enumerate(v) for b in v[i + 1:]) / max(1, n * (n - 1) / 2)


def moved(a, b, how, slack=True):
    """Whether `how`, `40%` or `2.3×` or `3 points`, is what lies between a and b
    as they are printed."""
    (va, ha), (vb, hb) = num(a), num(b)
    how = how.strip()
    if how.endswith("points") or how.endswith("point"):
        return near(how.split()[0], abs(vb - va), ha + hb)
    if va == 0:
        return False
    ends = [(p, q) for p in (va - ha, va, va + ha) for q in (vb - hb, vb, vb + hb) if p]
    if how.endswith("×"):
        got = [q / p for p, q in ends]
        v = num(how[:-1])[0]
        off = 0.501 if v >= 10 else 0.0501
        return min(got) - off <= v <= max(got) + off
    got = [abs(q - p) / abs(p) * 100 for p, q in ends]
    n, half = num(how.lstrip("<"))
    if how.startswith("<"):
        return min(got) <= n
    v = n
    return min(got) - half * 1.01 <= v <= max(got) + half * 1.01


# ---- one series -----------------------------------------------------------

def ends(p, a, b):
    return near(a, p[0][1]) and near(b, p[-1][1])


def way(verb, a, b):
    return (num(b)[0] > num(a)[0]) == (verb in ("rose", "jumped", "up to"))


ONE = []


def one(pattern):
    def keep(f):
        ONE.append((re.compile(pattern), f))
        return f
    return keep


@one(rf"(?:is )?flat at {N}")
def _(p, v, m):
    return all(near(m[1], q) for q in v)


@one(rf"one value, {N} {AT}{X}")
def _(p, v, m):
    return len(v) == 1 and near(m[1], v[0])


@one(rf"(rose|fell)(?: ({N}(?: points?|×)?))? from {N} to {N}")
def _(p, v, m):
    return ends(p, m[4], m[5]) and way(m[1], m[4], m[5]) and (m[2] is None or moved(m[4], m[5], m[2]))


@one(rf"(rose|fell)(?: (?:to )?({N}(?: points?|×)?)(?: its start)?,)? from {N} to {N}(?:; (?:high {N} {AT}{X})?(?:, )?(?:low {N} {AT}{X})?)?")
def _(p, v, m):
    """The change first, then the ends that lie between, where there is room:
    both, or the one that is not the first or the last value."""
    high = near(m[6], max(v)) and max(v) in at(p, m[7]) if m[6] else not m[8] or max(v) in (v[0], v[-1])
    low = near(m[8], min(v)) and min(v) in at(p, m[9]) if m[8] else not m[6] or min(v) in (v[0], v[-1])
    return ends(p, m[4], m[5]) and way(m[1], m[4], m[5]) and (m[2] is None or moved(m[4], m[5], m[2])) and high and low


@one(rf"(?:ran ({N}) times|fell to a (half|third|quarter|\d+th) of) its usual {N} from {X} to {X}")
def _(p, v, m):
    usual = median(v)
    part = {"half": 2, "third": 3, "quarter": 4}.get(m[3]) or (int(m[3][:-2]) if m[3] else 0)
    for a in place(p, m[5]):
        for b in place(p, m[6]):
            held = median(v[a:b + 1]) if a < b else 0
            if held and (near(m[1], held / usual) if m[1] else round(usual / held) == part):
                return near(m[4], usual)
    return False


@one(rf"was lowest, {N}, {AT}{X}, and has risen to {N} since")
def _(p, v, m):
    return near(m[1], min(v)) and min(v) in at(p, m[2]) and near(m[3], v[-1]) and v[-1] > min(v)


@one(rf"(rose|fell) from {N} to {N} {AT}{X}, then (rose|fell) to {N}(?: by {X})?")
def _(p, v, m):
    turn = max(v) if m[1] == "rose" else min(v)
    return (ends(p, m[2], m[6]) and near(m[3], turn) and near(m[3], at(p, m[4])[0] if len(at(p, m[4])) == 1 else turn)
            and any(near(m[3], q) for q in at(p, m[4])) and m[1] != m[5] and v.count(turn) == 1)


@one(rf"ranged from {N} to {N}(, with no clear trend)?")
def _(p, v, m):
    return near(m[1], min(v)) and near(m[2], max(v)) and (not m[3] or abs(tau(v)) < 0.26)


@one(rf"ranged from {N} {AT}{X}(?: \(down from {N}\))? to {N} {AT}{X}")
def _(p, v, m):
    if m[3] and not near(m[3], v[v.index(min(v)) - 1]):
        return False
    return (near(m[1], min(v)) and near(m[4], max(v)) and min(v) in at(p, m[2]) and max(v) in at(p, m[5])
            and v.index(min(v)) <= v.index(max(v)))


@one(rf"peaked at {N} {AT}{X}, with a low of {N} {AT}{X}(?: \(down from {N}\))?")
def _(p, v, m):
    return near(m[1], max(v)) and near(m[3], min(v)) and max(v) in at(p, m[2]) and min(v) in at(p, m[4])


@one(rf"is {N} in {N} of {N} values and {N} in the rest")
def _(p, v, m):
    a, b = [q for q in set(v) if near(m[1], q)], [q for q in set(v) if near(m[4], q)]
    return len(set(v)) == 2 and a and b and a != b and v.count(a[0]) == num(m[2])[0] and len(v) == num(m[3])[0]


def place(p, x):
    return [i for i, (raw, _) in enumerate(p) if x in when(raw)]


@one(rf"averages? {N} before {X} and {N} from then on")
def _(p, v, m):
    return any(k and near(m[1], mean(v[:k])) and near(m[3], mean(v[k:])) for k in place(p, m[2]))


@one(rf"averaged {N} before {X}(?: \((.*)\))? and {N} from then on: (.*?) ?(higher|lower|more|less|as much)")
def _(p, v, m):
    up = num(m[4])[0] > num(m[1])[0]
    return (any(k and near(m[1], mean(v[:k])) and near(m[4], mean(v[k:])) for k in place(p, m[2]))
            and (m[6] == "as much" or (m[6] in ("higher", "more")) == up) and (not m[5] or moved(m[1], m[4], m[5]))
            and not (m[3] or "").startswith("peak"))


@one(rf"averaged {N} both before and after {X}(?: \((.*)\))?")
def _(p, v, m):
    return any(k and near(m[1], mean(v[:k])) and near(m[1], mean(v[k:])) for k in place(p, m[2]))


@one(rf"averages {N} up to {X} and {N} from {X} on")
def _(p, v, m):
    return any(near(m[1], mean(v[:k + 1])) for k in place(p, m[2])) and any(near(m[3], mean(v[k:])) for k in place(p, m[4]))


@one(rf"(jumped|fell) ({N}(?: points?)?) {AT}{X}, from {N} to {N}")
def _(p, v, m):
    if way(m[1], m[5], m[6]) and any(k and near(m[5], v[k - 1]) and near(m[6], v[k]) for k in place(p, m[4])):
        return near(m[2], abs(num(m[6])[0] - num(m[5])[0]), num(m[5])[1] + num(m[6])[1]) or moved(m[5], m[6], m[2])
    return False


@one(rf"((?:(?:, | and )?(?:jumped|fell) {N}(?: points?)? {AT}{X})+)")
def _(p, v, m):
    # Several lasting steps: each between the values around its date.
    for w, n, x in re.findall(rf"(jumped|fell) {N}(?: points?)? {AT}{X}", m[1]):
        if not any(k and near(n, abs(v[k] - v[k - 1])) and (v[k] > v[k - 1]) == (w == "jumped") for k in place(p, x)):
            return False
    return True


def both_ends(p, v, first, a, last, b, word):
    """Whether two means are those of the first a and the last b: values, or of
    dates the days of the calendar, a blank one among them or not."""
    a, b = int(num(a)[0]), int(num(b)[0])
    if rounded(first, mean(v[:a])) and rounded(last, mean(v[-b:])):
        return True
    day = [D.date.fromisoformat(x).toordinal() for x, _ in p if len(x) == 10]
    size = {"day": 1, "week": 7}.get(word.rstrip("s"), 0)
    head = [q for t, q in zip(day, v) if t < day[0] + a * size]
    tail = [q for t, q in zip(day, v) if t > day[-1] - b * size]
    return bool(head and tail) and rounded(first, mean(head)) and rounded(last, mean(tail))


@one(rf"(rose|fell) {N}(?: points?)?(?: \((.+?)\))?, from (?:mean )?{N} in the first (\d+) (\w+) to {N} in the last (\d+)")
def _(p, v, m):
    if not both_ends(p, v, m[4], m[5], m[7], m[8], m[6]):
        return False
    return way(m[1], m[4], m[7]) and near(m[2], abs(num(m[7])[0] - num(m[4])[0]), 0.11) and (not m[3] or moved(m[4], m[7], m[3]))


@one(rf"no clear change: (?:mean )?{N} in the first (\d+) (\w+), {N} in the last (\d+)")
def _(p, v, m):
    return both_ends(p, v, m[1], m[2], m[4], m[5], m[3])


@one(rf"(rose|fell|dropped) from about {N}( a day| a week| a month)? to about {N} {AT}{X}(?:, {N}(%|×| points) (higher|lower))?(?:: (?:better|worse))?")
def _(p, v, m):
    if m[6]:
        a, b = num(m[2])[0], num(m[4])[0]
        size = {"%": abs(b - a) / abs(a or 1) * 100, " points": abs(b - a), "×": b / (a or 1)}[m[7]]
        if (m[8] == "higher") != (b > a) or not near(m[6], size, max(size * 0.02, 0.11)):
            return False
    return way(m[1], m[2], m[4]) and any(
        near(m[2], mean(v[:k]), num(m[2])[1]) and near(m[4], mean(v[k:]), num(m[4])[1]) for k in place(p, m[5]) if k)


@one(rf"(fell|dropped) ({N}) {AT}{X}, from {N} to {N}, and is (?:back )?at {N} {AT}{X}(?: \(high {N} {AT}{X}\))?")
def _(p, v, m):
    return (any(k and near(m[5], v[k - 1]) and near(m[6], v[k]) for k in place(p, m[4])) and moved(m[5], m[6], m[2])
            and near(m[7], v[-1]))


@one(rf"((?:rose|fell) from {N} {AT}{X} to {N} {AT}{X}(?:, (?:rose|fell) to {N} {AT}{X})*) and ended at {N}(?: [a-z]+)?")
def _(p, v, m):
    start = re.match(rf"(rose|fell) from {N} {AT}{X} to ", m[1])
    ok, before, i = near(start[2], v[0]) and near(m[8], v[-1]), num(start[2])[0], 0
    legs = [(start[1], *re.match(rf"{N} {AT}{X}", m[1][start.end():]).groups())]
    for w, n, x in legs + re.findall(rf", (rose|fell) to {N} {AT}{X}", m[1]):
        held = [k for k in place(p, x) if near(n, v[k]) and k > i]
        # The furthest of its leg: nothing on the way there lies beyond it.
        ends = [k for k in held if v[k] == (max if w == "rose" else min)(v[i:k + 1])]
        ok = ok and bool(ends) and (num(n)[0] > before) == (w == "rose")
        before, i = num(n)[0], ends[0] if ends else i
    return ok


@one(rf"(rose|fell) {N}(?: points|×)? from {N} {AT}{X} to {N} {AT}{X}(?:, then (?:rose|fell) to {N}(?: by {X})?)?")
def _(p, v, m):
    return (any(near(m[3], q) for q in at(p, m[4])) and any(near(m[5], q) for q in at(p, m[6]))
            and way(m[1], m[3], m[5]) and (not m[7] or any(near(m[7], q) for q in at(p, m[8]))))


@one(rf"(rose|fell) ({N}(?: points?|×)?), from (?:mean )?{N} in {X} to {N} in {X}")
def _(p, v, m):
    a, b = at(p, m[5]), at(p, m[7])
    return bool(a and b) and rounded(m[4], mean(a)) and rounded(m[6], mean(b)) and moved(m[4], m[6], m[2]) and way(m[1], m[4], m[6])


@one(rf"no clear change: (?:mean )?{N} in {X}, {N} in {X}")
def _(p, v, m):
    a, b = at(p, m[2]), at(p, m[4])
    return bool(a and b) and rounded(m[1], mean(a)) and rounded(m[3], mean(b))


@one(rf"no clear change at {X}(?: \((.*)\))?: averaged {N} before, {N} after")
def _(p, v, m):
    return any(k and near(m[3], mean(v[:k])) and near(m[4], mean(v[k:])) for k in place(p, m[1]))


@one(rf"high {N} {AT}{X}, low {N} {AT}{X}(?:; ends at {N})?")
def _(p, v, m):
    return (near(m[1], max(v)) and max(v) in at(p, m[2]) and near(m[3], min(v)) and min(v) in at(p, m[4])
            and (not m[5] or near(m[5], v[-1])))


@one(r"no clear change")
def _(p, v, m):
    return True


@one(rf"(rose|fell) from about {N}(?: a \w+)? to about {N} {AT}{X}, ({N}) (higher|lower)")
def _(p, v, m):
    return (way(m[1], m[2], m[3]) and moved(m[2], m[3], m[5])
            and any(near(m[2], mean(v[:k]), num(m[2])[1]) and near(m[3], mean(v[k:]), num(m[3])[1]) for k in place(p, m[4]) if k))


@one(rf"(rose|fell) to {N} {AT}{X}(?:, from {X} to {X})?")
def _(p, v, m):
    return near(m[2], max(v) if m[1] == "rose" else min(v)) and any(near(m[2], q) for q in at(p, m[3]))


@one(rf"(peaked at|dropped to) {N} {AT}{X}(?:; otherwise {N} to {N}(, no clear trend)?)?")
def _(p, v, m):
    top = max(v) if m[1] == "peaked at" else min(v)
    if not m[4]:
        return near(m[2], top) and any(near(m[2], q) for q in at(p, m[3]))
    # One spike is up to eight readings.
    for k in range(len(v)):
        for a, b in ((a, b) for a in range(max(0, k - 7), k + 1) for b in range(k, min(len(v), a + 8))):
            rest = v[:a] + v[b + 1:]
            third = len(rest) // 3
            still = third and abs(mean(rest[:third]) - mean(rest[-third:])) * 4 < max(rest) - min(rest)
            if v[k] == top and near(m[2], top) and near(m[4], min(rest)) and near(m[5], max(rest)) and (still or not m[6]):
                return any(near(m[2], q) for q in at(p, m[3]))
    return False


@one(rf"averages {N} from {X} to {X} and {N} (?:before and after|before, {N} after)")
def _(p, v, m):
    for a in place(p, m[2]):
        for b in place(p, m[3]):
            if a <= b and near(m[1], mean(v[a:b + 1])):
                return near(m[4], mean(v[:a] + v[b + 1:])) if not m[5] else near(m[4], mean(v[:a])) and near(m[5], mean(v[b + 1:]))
    return False


# ---- several series ---------------------------------------------------------

def several(d, cols, s):
    """`cols` maps the name a chart writes to the points of that column."""
    name = "(" + "|".join(sorted(map(re.escape, cols), key=len, reverse=True)) + ")"
    last = {n: p[-1][1] for n, p in cols.items() if p}
    vals = {n: [q for _, q in p] for n, p in cols.items()}
    count = len(cols)

    def m(pattern):
        return re.fullmatch(pattern, s)
    if t := m(rf"{name} (rose|fell) from {N} to {N}(,| while) {name}(?: (rose|fell))? from {N} to {N}"):
        return (t[5] == ",") == (t[7] is None) and ends(cols[t[1]], t[3], t[4]) and ends(cols[t[6]], t[8], t[9]) \
            and way(t[2], t[3], t[4]) and way(t[7] or t[2], t[8], t[9])
    # Columns of unlike units, one by one.
    if m(rf"{name} went from {N} to {N}(?:, {name} from {N} to {N})*"):
        told = re.findall(rf"{name} (?:went )?from {N} to {N}", s)
        size = lambda n: abs(last[n] - vals[n][0]) / (max(abs(last[n]), abs(vals[n][0])) or 1)
        return all(ends(cols[n], a, b) for n, a, b in told) and size(told[0][0]) >= max(map(size, cols)) - 1e-9
    if t := m(rf"all (\d+) (rose|fell)(?:, {name} most, from {N} to {N})?"):
        all_ = all((p[-1][1] > p[0][1]) == (t[2] == "rose") and p[-1][1] != p[0][1] for p in cols.values())
        far = max(cols, key=lambda n: abs(cols[n][-1][1] - cols[n][0][1]))
        return all_ and int(t[1]) == count and (not t[3] or t[3] == far and ends(cols[far], t[4], t[5]))
    if t := m(rf"{name} ends {N}(?: points?)? above {name}: {N} against {N}"):
        return near(t[4], last[t[1]]) and near(t[5], last[t[3]]) and last[t[1]] > last[t[3]] \
            and near(t[2], num(t[4])[0] - num(t[5])[0], num(t[4])[1] + num(t[5])[1])
    if t := m(rf"highest single \w+ {N} \({name}\) {AT}{X}"):
        e = max(q for v in vals.values() for q in v)
        return near(t[1], e) and e in at(cols[t[2]], t[3])
    if t := m(rf"lowest single \w+ of {name}: {N} {AT}{X}"):
        e = min(vals[t[1]])
        return near(t[2], e) and e in at(cols[t[1]], t[3]) and vals[t[1]].count(e) == 1
    if t := m(rf"{name} averages higher than {name}: {N} against {N}"):
        return near(t[3], mean(vals[t[1]])) and near(t[4], mean(vals[t[2]])) and mean(vals[t[1]]) > mean(vals[t[2]])
    if t := m(rf"{name} averages lowest at {N}, {name} highest at {N}"):
        by = {n: mean(v) for n, v in vals.items()}
        return min(by, key=by.get) == t[1] and max(by, key=by.get) == t[3] and near(t[2], by[t[1]]) and near(t[4], by[t[3]])
    if t := m(rf"{name} (rose|fell) {N}( points?)?, from {N} in the first (\d+) \w+ to {N} in the last (\d+)(; .+ did not)?"):
        ends_ = {n: (mean(v[:int(t[6])]), mean(v[-int(t[8]):])) for n, v in vals.items()}
        a, b = ends_[t[1]]
        still = not t[9] or all(abs(y - x) < 0.1 * abs(x) for n, (x, y) in ends_.items() if n != t[1])
        return near(t[5], a) and near(t[7], b) and way(t[2], t[5], t[7]) and still \
            and near(t[3], abs(num(t[7])[0] - num(t[5])[0]) if t[4] else abs(b - a) / a * 100, 0.11)
    if t := m(rf"{name} averages highest at {N}, {name} lowest at {N}"):
        by = {n: mean(v) for n, v in vals.items()}
        return max(by, key=by.get) == t[1] and min(by, key=by.get) == t[3] and near(t[2], by[t[1]]) and near(t[4], by[t[3]])
    if t := m(rf"{name} ends highest at {N}, {name} lowest at {N}(?: \(.*means.*\))?"):
        if "means" in s:
            return t[1] in cols and t[3] in cols
        return max(last.values()) == last[t[1]] and min(last.values()) == last[t[3]] and near(t[2], last[t[1]]) and near(t[4], last[t[3]])
    if t := m(rf"(?:all (\d+) series|{name} and {name} both) end at {N}"):
        return all(near(t[4], last[n]) for n in (t[2], t[3]) if n) if t[2] else all(near(t[4], v) for v in last.values())
    if t := m(rf"{name} ends first at {N}, {N} ahead of {name}"):
        by = sorted(last.values(), reverse=True)
        return near(t[2], last[t[1]]) and last[t[1]] == by[0] and last[t[4]] == by[1] and near(t[3], by[0] - by[1])
    if t := m(rf"widest apart at {X}: {name} {N}, {name} {N}"):
        by = {n: dict(p) for n, p in cols.items()}
        shared = [x for x, _ in next(iter(cols.values())) if all(x in p for p in by.values())]
        gap = lambda x: max(p[x] for p in by.values()) - min(p[x] for p in by.values())
        far = [x for x in shared if t[1] in when(x) and abs(gap(x) - max(map(gap, shared))) < 1e-9 * max(1, gap(x))]
        return any(near(t[3], by[t[2]][x]) and near(t[5], by[t[4]][x]) and abs(by[t[2]][x] - by[t[4]][x] - gap(x)) < 1e-9 * max(1, gap(x))
                   for x in far) and gap(shared[-1]) < gap(far[0]) / 2
    if t := m(rf"{name} averages {N}(?: points?)? above {name} to {X}, {N}(?: points?)?( below)? from {X} on"):
        a, b = cols[t[1]], cols[t[3]]
        cut = [i for i, (x, _) in enumerate(a) if i and t[7] in when(x) and t[4] in when(a[i - 1][0])]
        gaps = [p[1] - q[1] for p, q in zip(a, b)]
        return [x for x, _ in a] == [x for x, _ in b] and any(
            min(gaps[:i]) > 0 and near(t[2], mean(gaps[:i])) and near(t[5], abs(mean(gaps[i:]))) and bool(t[6]) <= (mean(gaps[i:]) < 0) for i in cut)
    if t := m(rf"{name} was above {name} (?:in|on|at) (?:all )?{N}(?: of {N})? \w+(?:, most {AT}{X}(?: \({N} against {N}\))?)?"):
        a, b = dict(cols[t[1]]), dict(cols[t[2]])
        both = [x for x in a if x in b]
        gap = max(a[x] - b[x] for x in both)
        there = [x for x in both if t[5] in when(x) and abs(a[x] - b[x] - gap) < 1e-9 * max(1, abs(gap))]
        rows = [x for x, _ in cols[t[1]] if x in b]
        return sum(a[x] > b[x] for x in rows) == num(t[3])[0] and (not t[4] or len(rows) == num(t[4])[0]) \
            and (not t[5] or len(there) == 1 and (not t[6] or near(t[6], a[there[0]]) and near(t[7], b[there[0]])))
    if t := m(rf"{name} was {N} of {name} over the \d+ \w+: {N} against {N}"):
        a, b = sum(vals[t[1]]), sum(vals[t[3]])
        return near(t[2], a / b * 100) and rounded(t[4], a) and rounded(t[5], b)
    if t := m(rf"{name} (peaked at|dropped to) {N}(?: \((\d+) times\))?(?: {AT}{X})?, (?:no other series went (?:above|below)|{name} stayed at or (?:under|over)) {N}"):
        up = t[2] == "peaked at"
        pick = max if up else min
        rest = pick(pick(v) for n, v in vals.items() if n != t[1])
        return near(t[3], pick(vals[t[1]])) and near(t[7], rest) and (not t[5] or pick(vals[t[1]]) in at(cols[t[1]], t[5]))
    if re.search(r" means\)$|is above .* from .* on|stays above", s):
        return means(cols, s, name)
    return None


def means(cols, s, name):
    """A sentence from period means: who ends above whom, by the last tenth."""
    t = re.fullmatch(rf"{name} (?:stays above {name}|is above {name} from .* on)(?: and ends {N}.* above it:|, ends at) {N} against {N}(?: \(.*\))?", s)
    if not t:
        return None
    high, low = t[1], t[2] or t[3]
    a, b = cols[high], cols[low]
    # The last period is of some size: one tail of the rows has both means.
    fits = any(near(t[5], mean([v for _, v in a[-k:]])) and near(t[6], mean([v for _, v in b[-k:]])) for k in range(1, len(a) + 1))
    return fits and num(t[5])[0] > num(t[6])[0]


def spoken(name, unit):
    words = name.split("_")
    said = {" ".join(words)}
    if len(words) > 1:
        said.add(" ".join(words[:-1]))
    return said


def rounded(text, v):
    """A mean told in three digits: `25,100`."""
    n, half = num(text)
    return abs(n - v) <= max(half, abs(n) * 0.005) * 1.0001


def line(d, s):
    """True of the rows as they are, or with those that share an x made one."""
    got = [line_of(d, s, pool) for pool in (True, False)]
    return True if True in got else False if False in got else None


def line_of(d, s, pool):
    unit = d["args"][d["args"].index("--unit") + 1] if "--unit" in d["args"] else None
    if unit and unit != "$":
        s = re.sub(rf"(?<=\d) {re.escape(unit)}(?= |,|;|$)", "", s)
    s = re.sub(r"; [\d,]+ of [\d,]+ rows? ha(s|ve) no value(, .*)?$", "", s)
    given = d["args"][d["args"].index("-y") + 1].split(",")
    cols = {n: column(d, d["head"].index(c), pool) for c in given for n in spoken(c, unit)}
    if len(given) > 1:
        bare = {c: next(n for n in sorted(spoken(c, unit), key=len, reverse=True)
                        if n in s or n == sorted(spoken(c, unit), key=len)[0]) for c in given}
        got = several(d, {bare[c]: cols[bare[c]] for c in given}, s)
        if got is not None:
            return got
    names = [n for n in sorted(cols, key=len, reverse=True) if s.startswith(n)]
    if names:
        rest = s[len(names[0]):].lstrip(": ")
    elif len(given) == 1:
        rest = s
    else:
        return None
    p = cols[names[0]] if names else next(iter(cols.values()))
    known = False
    for pattern, test in ONE:
        if m := pattern.fullmatch(rest):
            known = True
            if test(p, [v for _, v in p], m):
                return True
    return False if known else None


# ---- bars, changes, grids, spreads -------------------------------------------

def option(d, name):
    return d["args"][d["args"].index(name) + 1] if name in d["args"] else None


def names_in(text):
    return re.split(r", | and ", text)


def bar(d, s):
    rows = {r[0]: value(r[1]) for r in d["rows"] if value(r[1]) is not None}
    unit = option(d, "--unit")
    if unit and unit not in ("$", "%"):
        s = s.replace(" " + unit, "")
    better, v = option(d, "--better"), list(rows.values())
    lead = option(d, "--lead") or ("lowest" if better == "lower" else "highest")
    end = {"highest": max(v), "lowest": min(v)}
    good = {None: None, "higher": "highest", "lower": "lowest"}[better]
    if good:
        end["best"], end["worst"] = end[good], end["lowest" if good == "highest" else "highest"]
    who = r"([A-Z][A-Za-z ]+?)"
    word = r"(highest|lowest|best|worst)"
    if m := re.fullmatch(rf"{who} is {word} at {N}", s):
        others = sorted((q for n, q in rows.items() if n != m[1]), key=lambda q: abs(q - end[m[2]]))
        # Told alone only where it leads by more than next to nothing.
        clear = min(v) <= 0 or abs(others[0] - end[m[2]]) > 0.0299 * max(abs(others[0]), abs(end[m[2]])) or others.count(others[0]) > 1
        return m[2] in end and rows[m[1]] == end[m[2]] and v.count(end[m[2]]) == 1 and near(m[3], end[m[2]]) and end[m[2]] == end[lead] and clear
    if m := re.fullmatch(rf"{who} is {word} at {N}, just ahead of {who} at {N}", s):
        next_ = min((q for q in v if q != end[m[2]]), key=lambda q: abs(q - end[m[2]]))
        return rows[m[1]] == end[m[2]] and rows[m[4]] == next_ and near(m[3], rows[m[1]]) and near(m[5], next_) and abs(next_ - end[m[2]]) <= 0.031 * max(v)
    if m := re.fullmatch(rf"(\d+) of (\d+) share the {word}, {N}", s):
        return v.count(end[m[3]]) == int(m[1]) and len(v) == int(m[2]) and near(m[4], end[m[3]])
    if m := re.fullmatch(rf"(.+) are {word} at {N}", s):
        return set(names_in(m[1])) == {n for n, q in rows.items() if q == end[m[2]]} and near(m[3], end[m[2]])
    if m := re.fullmatch(rf"{who} is (higher|lower|better|worse): {N} against {N} for {who}", s):
        a, b = rows[m[1]], rows[m[5]]
        up = {"higher": True, "lower": False, "better": better == "higher", "worse": better == "lower"}[m[2]]
        return near(m[3], a) and near(m[4], b) and (a > b) == up
    if m := re.fullmatch(rf"(?:all (\d+)|the (top|lowest) (\d+) of (\d+)) are close: {N} to {N}", s):
        k = int(m[1] or m[3])
        near_ = sorted(v, reverse=lead == "highest")[:k]
        return (int(m[1] or m[4]) == len(v) and near(m[5], min(near_)) and near(m[6], max(near_))
                and (max(near_) - min(near_)) <= 0.1501 * max(near_) and (m[2] != "top" or lead == "highest"))
    if m := re.fullmatch(rf"every (?:bar|value) is {N}", s):
        return all(near(m[1], q) for q in v)
    # Where every bar is below zero, by its size.
    if m := re.fullmatch(rf"{who} is (largest|smallest) at {N}", s):
        size = (min if (m[2] == "largest") else max)(v)
        return max(v) < 0 and rows[m[1]] == size and near(m[3], size)
    return None


def periods(d, s):
    p = [(r[0], value(r[1])) for r in d["rows"]]
    v = [q for _, q in p]
    ended = " is not over" not in s
    s = re.sub(rf"; {X} is not over$", "", s)
    if m := re.fullmatch(rf"every (?:bar|value) is {N}", s):
        return all(near(m[1], q) for q in v)
    if m := re.fullmatch(rf"(?:(\d+) of (\d+) above zero(?:; |$))?(?:{X} is (?:highest|lowest) at {N}(?:, {X} lowest at {N})?)?", s):
        ok = not m[1] or (sum(q > 0 for q in v) == int(m[1]) and len(v) == int(m[2]))
        ok = ok and (not m[3] or max(v) in at(p, m[3]) and near(m[4], max(v)) and v.count(max(v)) == 1)
        over = v if ended else v[:-1]  # a period that is not over is not called the lowest
        return ok and (not m[5] or min(over) in at(p, m[5]) and near(m[6], min(over)))
    if m := re.fullmatch(rf"(rose|fell) at every step, from {N} {AT}{X} to {N} {AT}{X}", s):
        return all((b > a) == (m[1] == "rose") and a != b for a, b in zip(v, v[1:])) and near(m[2], v[0]) and near(m[4], v[-1])
    if m := re.fullmatch(rf"(\d+) of (\d+) share the (highest|lowest), {N}", s):
        e = max(v) if m[3] == "highest" else min(v)
        return v.count(e) == int(m[1]) and len(v) == int(m[2]) and near(m[4], e)
    if m := re.fullmatch(rf"(.+) are (highest|lowest) at {N}", s):
        e = max(v) if m[2] == "highest" else min(v)
        return v.count(e) == len(re.findall(X, m[1])) and all(e in at(p, n) for n in re.findall(X, m[1])) and near(m[3], e)
    return None


def change(d, s):
    rows = {r[0]: (float(r[1]), float(r[2])) for r in d["rows"]}
    unit = option(d, "--unit")
    if unit and unit != "$":
        s = s.replace(" " + unit, "")
    by = {n: round(b - a, 9) for n, (a, b) in rows.items()}
    up = {"rose": True, "fell": False}
    if better := option(d, "--better"):
        up = {"improved": better == "higher", "worsened": better == "lower"}
    went = lambda verb: {n: q for n, q in by.items() if q and (q > 0) == up[verb]}
    verb = "(" + "|".join(up) + ")"
    if s == "nothing changed":
        return not any(by.values())
    if m := re.fullmatch(rf"(\d+) {verb}, (\d+) {verb}(?:, (.+) moved most( by percent)? \({N} to {N}\))?", s):
        if m[5]:
            size = lambda x: abs(by[x]) / (rows[x][0] if m[6] else 1)
            if max(rows, key=size) != m[5] or not (near(m[7], rows[m[5]][0]) and near(m[8], rows[m[5]][1])):
                return False
        return len(went(m[2])) == int(m[1]) and len(went(m[4])) == int(m[3]) and min(int(m[1]), int(m[3])) > 0
    if m := re.fullmatch(rf"(all (\d+)|both|(\d+) of (\d+)) {verb}, (.+?) most( by percent)? \((?:{N} to {N}|(.*) each)\)", s):
        side = went(m[5])
        k, n = (int(m[3]), int(m[4])) if m[3] else (int(m[2] or 2),) * 2
        size = (lambda x: abs(by[x]) / rows[x][0]) if m[7] else (lambda x: abs(by[x]))
        far = max(map(size, side))
        relative = lambda x: abs(by[x]) / rows[x][0]
        ok = len(side) == k and len(rows) == n
        if m[10]:
            return ok and len([x for x in side if abs(size(x) - far) < 1e-9 or abs(relative(x) - max(map(relative, side))) < 1e-9]) >= 2
        # Without "by percent" it is furthest by amount.
        return ok and abs(size(m[6]) - far) < 1e-9 and near(m[8], rows[m[6]][0]) and near(m[9], rows[m[6]][1])
    if m := re.fullmatch(rf"(.+) {verb}, {N} to {N} \((.*?) ?(more|less|as much)\)", s):
        a, b = rows[m[1]]
        size = near(m[5], abs(b - a), num(m[3])[1] + num(m[4])[1]) if not m[5].endswith(("%", "×")) else moved(m[3], m[4], m[5])
        return len(rows) == 1 and near(m[3], a) and near(m[4], b) and m[1] in went(m[2]) and size
    return None


def hist(d, s):
    v = sorted(value(r[1]) for r in d["rows"])
    by = {k: median(value(r[1]) for r in d["rows"] if r[0] == k) for k in {r[0] for r in d["rows"]}}
    if m := re.fullmatch(rf"(at least )?half are between {N} and {N}", s):
        (a, ha), (b, hb) = num(m[2]), num(m[3])
        part = lambda lo, hi: sum(lo <= q <= hi for q in v) / len(v)
        return part(a - ha, b + hb) >= 0.499 and (bool(m[1]) or part(a + ha, b - hb) <= 0.56)
    if m := re.fullmatch(rf"{N} values from {N} to {N}", s):
        return num(m[1])[0] == len(v) and near(m[2], v[0]) and near(m[3], v[-1])
    if m := re.fullmatch(rf"every value is {N}", s):
        return v[0] == v[-1] and near(m[1], v[0])
    if m := re.fullmatch(rf"the median is {N} for (hit|miss) and {N} for (hit|miss)", s):
        return near(m[1], by[m[2]]) and near(m[3], by[m[4]]) and m[2] != m[4]
    if m := re.fullmatch(rf"the medians are equal at {N}", s):
        return len(set(by.values())) == 1 and near(m[1], by["hit"])
    if m := re.fullmatch(rf"two groups: {N} values under {N}, {N} from {N} up(?:, {N} between)?", s):
        low, high = num(m[2])[0], num(m[4])[0]
        a, b = sum(q < low for q in v), sum(q >= high for q in v)
        return a == num(m[1])[0] and b == num(m[3])[0] and (a + b == len(v) or bool(m[5]) or len(v) - a - b < 0.02 * len(v))
    if m := re.fullmatch(rf"two groups: {N} values around {N} and {N} around {N}", s):
        a, b = int(num(m[1])[0]), int(num(m[3])[0])
        return a + b == len(v) and near(m[2], median(v[:a])) and near(m[4], median(v[a:]))
    return None


def scatter(d, s):
    p = sorted((float(a), float(b)) for a, b in d["rows"])
    xs, ys = zip(*p)
    mx, my = mean(xs), mean(ys)
    var = lambda v, m: sum((q - m) ** 2 for q in v)
    r = sum((a - mx) * (b - my) for a, b in p) / (var(xs, mx) * var(ys, my)) ** 0.5
    if re.fullmatch(r"no linear relation between .+ and .+", s):
        return abs(r) < 0.1
    if m := re.fullmatch(r"(only a weak link: )?(.+) (rises|falls)( a little)? as (.+) rises", s):
        return (r > 0) == (m[3] == "rises") and bool(m[1]) == (abs(r) < 0.3)
    if m := re.fullmatch(rf"(.+) averages {N} where (.+) is ()?{N}(?: or less)?, {N} (?:where it is|at) ()?{N}( or more)?", s):
        low = [b for a, b in p if a <= num(m[5])[0]]
        high = [b for a, b in p if a >= num(m[8])[0]]
        return near(m[2], mean(low)) and near(m[6], mean(high)) and len(low) >= 3 and len(high) >= 3 and max(len(low), len(high)) * 2 <= len(p)
    return None


def heat(d, s):
    v = [int(r[2]) for r in d["rows"]]
    if m := re.fullmatch(rf"(\w+), (\d\d):00 and (\w+), (\d\d):00 are highest at {N}", s):
        return near(m[5], max(v)) and v.count(max(v)) == 2 and all([str(int(m[k + 1])), m[k], str(max(v))] in d["rows"] for k in (1, 3))
    if m := re.fullmatch(rf"(\w+), (\d\d):00 is highest at {N}", s):
        return v.count(max(v)) == 1 and near(m[3], max(v)) and [str(int(m[2])), m[1], str(max(v))] in d["rows"]
    if m := re.fullmatch(rf"every cell is {N}", s):
        return set(map(float, v)) == {num(m[1])[0]}
    return None


def faults(d):
    out = [f"failed: {d['error'].strip()}"] if d["error"] else []
    for s in d["said"]:
        if len(s) > MOST:
            out.append(f"{len(s)} characters")
        if "_" in s:
            out.append("an underscore")
        try:
            got = globals()[d["kind"]](d, s)
        except (ValueError, IndexError, KeyError, ZeroDivisionError) as e:
            got = f"{type(e).__name__} {e}"
        if got is None:
            out.append("unknown shape")
        elif got is not True and not got or isinstance(got, str):
            out.append(f"FALSE {got or ''}".strip())
    # `(peak)` only of the highest point there is.
    for mark in (a for a in d["args"] if a.endswith("=peak")):
        held = column(d, 1)
        tops = [x for x, v in held if v == max(v for _, v in held)]
        if mark[:-5] not in tops and any("peak" in line for line in d["chart"].split("\n")):
            out.append("called the peak and is not")
    if "_" in d["chart"].split("\n\n")[0]:
        out.append("an underscore in the header")
    return out


def main():
    trend, n, first = sys.argv[1], int((sys.argv + [400])[2]), int((sys.argv + [0, 0])[3])
    with ThreadPoolExecutor(6) as pool:
        drawn = list(pool.map(lambda s: draw(trend, s), range(first, first + n)))
    bad = [(d, f) for d in drawn if (f := faults(d))]
    for d, f in bad:
        print(f"set {d['seed']} {' '.join(d['args'])} {d['faults']}\n    {' / '.join(d['said'])}\n    {', '.join(f)}")
    told = sum(len(d["said"]) for d in drawn)
    print(f"{told} headlines of {n} sets worked out again, {len(bad)} sets with a fault")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
