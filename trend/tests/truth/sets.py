"""Random data sets with the faults real files have: gaps, bad dates, doubled
rows, zeros, ties, units in the cells, names with underscores."""
import datetime as D
import random

NAMES = ["shop_count", "total_cost_usd", "build_minutes", "riders", "p95_ms", "level",
         "open_tickets", "avg_wait", "power_kw", "Revenue", "error_rate_pct"]
PLACES = ["Southwest", "American", "United", "Spirit", "Frontier", "JetBlue", "Delta", "Alaska",
          "Hawaiian", "Breeze", "Sun Country", "Air North", "Pacific Sky", "Canyon", "Lakeside"]


def shape(r, n):
    """One series of n values and a word for how it was made."""
    kind = r.choice(["up", "down", "peak", "dip", "step", "flat", "noise", "spike", "growth", "equal", "zeros"])
    base = r.choice([3, 40, 900, 25000])
    size = base * r.choice([0.1, 0.5, 1.5])
    jitter = size * r.choice([0, 0.03, 0.15])
    at = r.randrange(n // 4, max(n // 4 + 1, 3 * n // 4)) if n > 3 else n // 2
    out = []
    for i in range(n):
        t = i / max(1, n - 1)
        v = {"up": size * t, "down": -size * t * 0.6,
             "peak": size * (i / max(1, at) if i <= at else 1 - 0.6 * (i - at) / max(1, n - 1 - at)),
             "dip": -0.6 * size * (i / max(1, at) if i <= at else 1 - 0.7 * (i - at) / max(1, n - 1 - at)),
             "step": size * (i >= at), "flat": 0, "noise": r.gauss(0, size / 3),
             "spike": size * 4 * (i == at), "growth": base * (1.12 ** min(i, 40) - 1),
             "equal": 0, "zeros": -base if r.random() < 0.4 else 0}[kind]
        out.append(base + v + (0 if kind in ("equal", "zeros") else r.gauss(0, jitter) if jitter else 0))
    places = r.choice([0, 1, 2])
    return [round(v, places) if places else int(round(v)) for v in out], kind


def dates(r, n):
    step = r.choice(["day", "day", "week", "month", "year", "number"])
    start = D.date(r.randrange(2005, 2024), r.randrange(1, 13), 1)
    if step == "year":
        return "year", [str(start.year + i) for i in range(n)]
    if step == "number":
        return "step", [str(i * 10) for i in range(n)]
    if step == "month":
        months = [(start.year * 12 + start.month - 1 + i) for i in range(n)]
        return "month", [f"{m // 12}-{m % 12 + 1:02}" for m in months]
    return "date", [(start + D.timedelta(days=i * (7 if step == "week" else 1))).isoformat() for i in range(n)]


def line(r):
    n = r.choice([2, 5, 9, 13, 21, 30, 60, 120, 365])
    x, xs = dates(r, n)
    k = r.choice([1, 1, 1, 2, 2, 3, 4])
    names = r.sample(NAMES, k)
    made = [shape(r, n) for _ in range(k)]
    if k > 1 and r.random() < 0.6:  # of one size, as the columns of one measure are
        made = [([round(v * made[0][0][0] / (m[0][0] or 1), 2) for v in m[0]], m[1]) for m in made]
    rows = [[xs[i]] + [str(m[0][i]) for m in made] for i in range(n)]
    faults = []
    if n > 8 and r.random() < 0.35:
        for _ in range(r.randrange(1, 4)):
            r.choice(rows)[r.randrange(1, k + 1)] = r.choice(["", "NA", "n/a"])
        faults.append("blank")
    if n > 8 and r.random() < 0.3:
        del rows[r.randrange(2, n - 2)]
        faults.append("gap")
    if n > 8 and x == "date" and r.random() < 0.2:
        r.choice(rows)[0] = r.choice(["2024-02-30", "2024-13-05", "unknown"])
        faults.append("bad date")
    if n > 8 and r.random() < 0.15:
        rows.append(list(r.choice(rows)))
        faults.append("double")
    if r.random() < 0.1:
        r.shuffle(rows)
        faults.append("shuffled")
    args = []
    if r.random() < 0.3:
        args += ["--unit", r.choice(["ms", "$", "shops", "kWh", "m"])]
    if k == 1 and n > 6 and r.random() < 0.25:
        good = [row for row in rows if row[1] not in ("", "NA", "n/a") and row[0] in xs]
        ys = [float(row[1]) for row in good]
        peak = good[ys.index(max(ys))][0]
        args += ["--mark", r.choice([f"{peak}=peak", f"{good[len(good) // 3][0]}=peak", "last", "max", f"{good[len(good) // 2][0]}=deploy"])]
    # Units and thousands in the cells, in some rows and not in others.
    if k == 1 and "--unit" not in args and r.random() < 0.15:
        for row in rows:
            if row[1] not in ("", "NA", "n/a") and r.random() < 0.8:
                row[1] = f"${float(row[1]):,}"
        faults.append("mixed units")
    return [x] + names, rows, ["line", "-x", x, "-y", ",".join(names)] + args, faults


def bar(r):
    n = r.choice([2, 3, 5, 8, 12, 15])
    kind = r.choice(["spread", "close", "ties", "negative", "zeros", "long tail"])
    base = r.choice([4, 60, 3000])
    vals = {"spread": lambda i: base * r.uniform(0.2, 2), "close": lambda i: base * r.uniform(0.96, 1.04),
            "ties": lambda i: base * r.choice([1, 1, 2, 3]), "negative": lambda i: base * r.uniform(-1, 1.5),
            "zeros": lambda i: r.choice([0, 0, base * r.random()]), "long tail": lambda i: base / (i + 1) ** 1.3}[kind]
    y = r.choice(NAMES)
    rows = [[p, str(round(vals(i), 2))] for i, p in enumerate(r.sample(PLACES, n))]
    faults = [kind]
    if r.random() < 0.15 and n > 3:
        rows[1][1] = ""
        faults.append("blank")
    args = []
    if r.random() < 0.4:
        args += ["--better", r.choice(["higher", "lower"])]
    if r.random() < 0.3:
        args += ["--lead", r.choice(["highest", "lowest"])]
    if r.random() < 0.3:
        args += ["--unit", r.choice(["ms", "%", "$", "lost per 1,000 bags"])]
    return ["carrier", y], rows, ["bar", "-x", "carrier", "-y", y] + args, faults


def periods(r):
    x, xs = dates(r, r.choice([4, 7, 12, 24]))
    vals, kind = shape(r, len(xs))
    return [x, "spread"], [[a, str(b)] for a, b in zip(xs, vals)], ["bar", "-x", x, "-y", "spread"], [kind]


def change(r):
    n = r.choice([1, 2, 2, 3, 6, 12])
    kind = r.choice(["all up", "all down", "mixed", "still", "zeros"])
    base = r.choice([5, 80, 4000])
    rows = []
    for p in r.sample(PLACES, n):
        a = base * r.uniform(0.6, 1.6)
        f = {"all up": r.uniform(1.02, 2), "all down": r.uniform(0.3, 0.97), "mixed": r.uniform(0.7, 1.35),
             "still": 1, "zeros": r.choice([0, 1, 1.5])}[kind]
        rows.append([p, str(round(a, 1)), str(round(a * f, 1))])
    args = []
    if r.random() < 0.6:
        args += ["--better", r.choice(["higher", "lower"])]
    if r.random() < 0.4:
        args += ["--unit", r.choice(["min", "ms", "$", "clicks per second"])]
    return ["part", "March", "May"], rows, ["change", "-x", "part", "-y", "March,May"] + args, [kind]


def hist(r):
    n = r.choice([3, 20, 200, 800])
    kind = r.choice(["normal", "skewed", "two", "same", "whole"])
    draw = {"normal": lambda: r.gauss(50, 9), "skewed": lambda: r.lognormvariate(4, 0.8),
            "two": lambda: r.gauss(r.choice([20, 80]), 5), "same": lambda: 7,
            "whole": lambda: r.randrange(1, 7)}[kind]
    y = r.choice(NAMES)
    rows = [[r.choice(["hit", "miss"]), str(round(draw(), 1))] for _ in range(n)]
    args = ["--by", "cache_state"] if r.random() < 0.3 else []
    return ["cache_state", y], rows, ["hist", "-y", y] + args, [kind]


def scatter(r):
    n = r.choice([2, 12, 60, 300])
    slope, noise = r.choice([-1, 0, 1, 2]), r.choice([1, 10, 60])
    x, y = r.sample(NAMES, 2)
    pts = [(a := r.uniform(0, 100), 200 + slope * a + r.gauss(0, noise)) for _ in range(n)]
    return [x, y], [[f"{a:.1f}", f"{b:.1f}"] for a, b in pts], ["scatter", "-x", x, "-y", y], [f"slope {slope}"]


def heat(r):
    days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    hours = r.sample(range(24), r.choice([2, 6, 24]))
    top = r.choice([1, 5, 400])
    rows = [[str(h), d, str(r.randrange(0, top + 1))] for h in sorted(hours) for d in days]
    return ["hour", "week_day", "order_count"], rows, ["heat", "-x", "hour", "-y", "week_day", "-z", "order_count"], []


KINDS = [line, line, line, bar, bar, periods, change, hist, scatter, heat]


def make(seed):
    r = random.Random(seed)
    kind = KINDS[seed % len(KINDS)]
    head, rows, args, faults = kind(r)
    return {"kind": kind.__name__, "head": head, "rows": rows, "args": args, "faults": faults}
