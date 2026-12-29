"""Random questions with their data: crossing seasons, one of several that got
worse, slumps after a peak, a disk that fills, long tails, less that is better."""
import datetime as D
import math
import random

CITIES = ["Lisbon", "Oslo", "Denver", "Quito", "Perth", "Nairobi"]
SERVICES = ["checkout", "search", "login", "billing", "media", "export-worker"]
PLACES = ["Harbour", "Airport", "Lighthouse", "Marina", "Old Town", "Riverside", "Stadium", "Northgate",
          "University Hospital", "Central Station", "Market Hall", "West End"]


def days(n, start=D.date(2025, 1, 1), step=1):
    return [(start + D.timedelta(days=i * step)).isoformat() for i in range(n)]


def walk(r, n, keep, size):
    out, v = [], 0.0
    for _ in range(n):
        v = v * keep + r.gauss(0, size)
        out.append(v)
    return out


def long(xs, made, head):
    rows = [[x, name, f"{vals[i]:.4g}"] for name, vals in made.items() for i, x in enumerate(xs)]
    return head, rows


def seasons(r):
    """Daily values of a few places that cross, as weather does."""
    n, k = r.choice([45, 90, 150, 240, 365, 730]), r.choice([2, 3, 3, 4])
    made = {}
    for name in r.sample(CITIES, k):
        middle, swing, noise = r.uniform(5, 20), r.uniform(3, 13), r.uniform(1, 4)
        wave = walk(r, n, 0.7, noise)
        turn = r.choice([15, 15, 200])
        made[name] = [middle - swing * math.cos(2 * math.pi * (i - turn) / 365) + wave[i] for i in range(n)]
    head, rows = long(days(n), made, ["date", "city", "temp"])
    return dict(kind="line", head=head, rows=rows, made=made, args=["line", "-x", "date", "-y", "temp", "--by", "city"])


def walks(r):
    """Prices that wander, from one start or not."""
    n, k = r.choice([24, 60, 120, 250, 500]), r.choice([2, 3, 4, 5, 6])
    made = {}
    for name in r.sample(PLACES, k):
        steps = walk(r, n, 1.0, r.choice([0.6, 1.5]))
        start = r.uniform(80, 120)
        made[name] = [max(1, start + s) for s in steps]
    head, rows = long(days(n), made, ["date", "site", "price"])
    return dict(kind="line", head=head, rows=rows, made=made, args=["line", "-x", "date", "-y", "price", "--by", "site"])


def slower(r):
    """Did it get slower? One of a few did, the others did not."""
    n, k = r.choice([14, 30, 60, 120]), r.choice([2, 2, 3, 4])
    names = r.sample(SERVICES, k)
    bad, better = r.choice(names), r.choice(["lower", "lower", "higher"])
    way = 1 if better == "lower" else -1
    made, at = {}, r.randrange(n // 4, 3 * n // 4)
    for name in names:
        level = r.uniform(90, 160) if r.random() < 0.7 else r.uniform(60, 300)
        noise = level * r.choice([0.01, 0.03])
        rise = level * r.uniform(0.35, 0.8) * way if name == bad else 0
        slow = r.random() < 0.5
        made[name] = [level + rise * (i / (n - 1) if slow else i >= at) + r.gauss(0, noise) for i in range(n)]
    head, rows = long(days(n), made, ["date", "service", "ms"])
    return dict(kind="line", head=head, rows=rows, made=made, worse=bad,
                args=["line", "-x", "date", "-y", "ms", "--by", "service", "--better", better])


def turns(r):
    """One series that climbs, falls and climbs: a rating, a price."""
    n = r.choice([12, 40, 90, 200, 400])
    knots = [r.uniform(900, 1700) for _ in range(r.choice([3, 4, 5]))]
    noise = r.choice([0, 0, 6, 15])
    vals = []
    for i in range(n):
        t = i / (n - 1) * (len(knots) - 1)
        j = min(int(t), len(knots) - 2)
        f = (1 - math.cos((t - j) * math.pi)) / 2
        vals.append(knots[j] * (1 - f) + knots[j + 1] * f + r.gauss(0, noise))
    numbered = r.random() < 0.5
    xs = [str(i + 1) for i in range(n)] if numbered else days(n)
    x = "game" if numbered else "date"
    vals = [round(v) for v in vals]
    args = ["line", "-x", x, "-y", "rating"] + r.choice([[], [], ["--mark", "max"], ["--mark", "min"], ["--mark", "last"]])
    return dict(kind="line", head=[x, "rating"], rows=[[a, str(b)] for a, b in zip(xs, vals)],
                made={"rating": vals}, args=args)


def disk(r):
    """A disk that fills towards 100, with a clean-up in between."""
    n = r.choice([30, 60, 90, 180])
    start, rate = r.uniform(20, 60), r.uniform(0.2, 0.7)
    cut, size = r.randrange(n // 5, 4 * n // 5), r.choice([0, 15, 30])
    vals, v = [], start
    for i in range(n):
        v = min(99.0, v + rate + r.gauss(0, 0.15))
        v = max(3.0, v - (size if i == cut else 0))
        vals.append(round(v, 1))
    xs = days(n)
    due = (D.date.fromisoformat(xs[-1]) + D.timedelta(days=r.choice([30, 60]))).isoformat()
    args = ["line", "-x", "date", "-y", "used", "--unit", "%", "--target", "100"] + r.choice([[], ["--due", due]])
    return dict(kind="target", head=["date", "used"], rows=[[a, str(b)] for a, b in zip(xs, vals)],
                made={"used": vals}, args=args)


def bars(r):
    """Which is best, where less or more is better."""
    n, base = r.choice([4, 6, 9, 12]), r.choice([5, 80, 4000])
    names = r.sample(PLACES, n)
    vals = {p: round(base * r.uniform(0.3, 2), 1) for p in names}
    better = r.choice(["lower", "lower", "higher"])
    return dict(kind="bar", head=["place", "wait"], rows=[[p, str(v)] for p, v in vals.items()], made=vals, better=better,
                args=["bar", "-x", "place", "-y", "wait", "--better", better])


def rates(r):
    """Which fails most: the count and what it is out of stand side by side."""
    n = r.choice([5, 8, 11])
    rows = []
    for p in r.sample(PLACES, n):
        runs = r.choice([40, 90, 400, 1200])
        rows.append([p, str(round(runs * r.uniform(0.01, 0.3))), str(runs)])
    return dict(kind="rate", head=["test", "failures", "runs"], rows=rows, made={},
                args=["bar", "-x", "test", "-y", "failures", "--better", "lower"])


def spreads(r):
    """How big are they: one or two groups, or a long tail."""
    n, shape = r.choice([60, 250, 900]), r.choice(["long", "long", "normal", "two"])
    draw = {"long": lambda: r.lognormvariate(4, r.choice([1.0, 1.4, 1.8])), "normal": lambda: r.gauss(100, 12),
            "two": lambda: r.gauss(r.choice([40, 160]), 9)}[shape]
    vals = [max(1, round(draw())) for _ in range(n)]
    return dict(kind="hist", head=["lines"], rows=[[str(v)] for v in vals], made={"lines": vals}, args=["hist", "-y", "lines"])


def dots(r):
    """Two measures, a few groups."""
    n, k = r.choice([40, 200, 800]), r.choice([1, 2, 3, 5])
    rows = [[f"{(a := r.uniform(0, 100)):.1f}", f"{50 + r.choice([-1, 1]) * a * (g + 1) / k + r.gauss(0, 12):.1f}", CITIES[g]]
            for g in range(k) for _ in range(n // k)]
    return dict(kind="scatter", head=["income", "years", "place"], rows=rows, made={},
                args=["scatter", "-x", "income", "-y", "years"] + (["--by", "place"] if k > 1 else []))


KINDS = [seasons, walks, slower, turns, disk, bars, rates, spreads, dots, seasons, slower, turns]


def make(seed):
    r = random.Random(f"eye {seed}")
    d = KINDS[seed % len(KINDS)](r)
    d.update(seed=seed, set=KINDS[seed % len(KINDS)].__name__, width=r.randrange(60, 161),
             theme=r.choice(["ember", "ember", "ink", "paper"]))
    return d
