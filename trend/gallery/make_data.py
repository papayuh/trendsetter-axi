#!/usr/bin/python3
"""Write the gallery datasets into ./data next to this file. Deterministic."""
import csv
import json
import math
import random
import shutil
from datetime import date, datetime, timedelta
from pathlib import Path

HERE = Path(__file__).resolve().parent
DATA = HERE / "data"
R = random.Random(20261223)


def table(name, header, rows, delim=","):
    with open(DATA / name, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, delimiter=delim, lineterminator="\n")
        w.writerow(header)
        w.writerows(rows)


def text(name, s):
    (DATA / name).write_text(s, encoding="utf-8")


def jsonl(name, records):
    text(name, "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in records))


def months(y, m, n):
    for i in range(n):
        k = m - 1 + i
        yield date(y + k // 12, k % 12 + 1, 1)


def requests():
    rows = []
    for i in range(90):
        d = date(2026, 8, 1) + timedelta(i)
        week = 0.55 if d.weekday() >= 5 else 1.0
        api = (9200 + 28 * i) * week * R.gauss(1, 0.04)
        web = (6100 + 9 * i) * (0.7 if d.weekday() >= 5 else 1) * R.gauss(1, 0.05)
        batch = 1400 * R.gauss(1, 0.08)
        if i in (52, 53):  # retry storm
            api *= 2.6 if i == 52 else 1.7
            batch *= 0.35
        rows.append([d.isoformat(), round(api), round(web), round(batch)])
    table("requests.csv", ["date", "api", "web", "batch"], rows)


def cpu():
    out, t0, v = [], datetime(2026, 12, 22, 8, 0), 28.0
    for i in range(360):
        v += (28 - v) * 0.12 + R.gauss(0, 3.2)
        x = v + 4 * math.sin(i / 37)
        if 131 <= i < 152:
            x += 62 * math.exp(-abs(i - 138) / 6)
        x = None if 228 <= i < 248 else round(min(100, max(1, x)), 1)
        out.append({"timestamp": (t0 + timedelta(minutes=i)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "host": "ip-10-0-3-17", "cpu_percent": x})
    jsonl("cpu.jsonl", out)


def stock():
    rows, d, p = [], date(2021, 12, 23), 142.0
    while d <= date(2026, 12, 22):
        if d.weekday() < 5:
            drift = -0.0016 if d.year == 2022 else 0.0008
            p *= math.exp(drift + R.gauss(0, 0.016))
            if d in (date(2024, 2, 22), date(2025, 4, 3)):
                p *= 1.14 if d.year == 2024 else 0.88
            rows.append([d.isoformat(), f"{p:.2f}", int(R.lognormvariate(15, 0.4))])
        d += timedelta(1)
    table("stock.csv", ["date", "close", "volume"], rows)


def revenue():
    rows = []
    for i, d in enumerate(months(2024, 1, 36)):
        season = 1 + 0.07 * math.sin((d.month - 3) / 12 * 2 * math.pi) + (0.12 if d.month == 12 else 0)
        rev = (82000 + 2700 * i) * season * R.gauss(1, 0.02)
        # cost starts above revenue, drops below, then overtakes again late in year three
        gap = 14000 - 2200 * i if i < 14 else (-16000 if i < 28 else -16000 + 4300 * (i - 27))
        cost = rev + gap + R.gauss(0, 900)
        rows.append([d.strftime("%Y-%m"), f"${rev:.0f}", f"${cost:.0f}"])
    table("revenue.tsv", ["month", "revenue", "cost"], rows, "\t")


def temperature():
    rows, t0 = [], datetime(2026, 1, 18)
    base = [3, 1, -2, -7, -9, -6, -3, 0, 4, 6]
    for i in range(240):
        t = t0 + timedelta(hours=i)
        c = base[i // 24] + 4.5 * math.sin((t.hour - 9) / 24 * 2 * math.pi) + R.gauss(0, 0.5)
        rows.append([t.strftime("%Y-%m-%dT%H:%M:%S-06:00"), "KDWH", f"{c:.1f}"])
    table("temperature.csv", ["time", "station", "temp_c"], rows)


def latency():
    rows, t0 = [], datetime(2026, 12, 14)
    for i in range(168):
        t = t0 + timedelta(hours=i)
        load = 1 + 0.6 * max(0, math.sin((t.hour - 7) / 24 * 2 * math.pi)) * (0.5 if t.weekday() >= 5 else 1)
        bad = 4.5 if 80 <= i < 84 else 1
        p50 = 18 * load * R.gauss(1, 0.06) * (1.4 if bad > 1 else 1)
        p95 = 95 * load ** 1.5 * R.gauss(1, 0.1) * bad
        p99 = 310 * load ** 2 * R.lognormvariate(0, 0.22) * bad
        rows.append([t.strftime("%Y-%m-%dT%H:00:00Z"), f"{p50:.1f}", f"{p95:.1f}", f"{p99:.1f}"])
    table("latency.csv", ["hour", "p50_ms", "p95_ms", "p99_ms"], rows)


def users():
    years = list(range(2015, 2027))
    vals = [int(1800 * 1.82 ** i * R.gauss(1, 0.08)) for i in range(len(years))]
    text("users.json", json.dumps({"year": years, "users": vals}, indent=2) + "\n")


def regions():
    names = ["Northeast", "Mid-Atlantic", "Southeast", "Great Lakes", "Plains", "Texas",
             "Mountain", "Southwest", "California", "Northwest", "Canada", "Mexico"]
    rows = []
    for k, d in enumerate(months(2024, 1, 36)):
        for j, n in enumerate(names):
            level = 210000 / (1 + 0.28 * j)
            trend = 1 + k * (0.018 - 0.002 * j)
            season = 1 + (0.22 if d.month in (11, 12) else 0) + 0.08 * math.sin((d.month + j) / 12 * 6.283)
            rows.append([d.strftime("%Y-%m"), n, round(level * trend * season * R.gauss(1, 0.05))])
    table("regions.csv", ["month", "region", "sales"], rows)


def small_series():
    table("one_point.csv", ["date", "signups"], [["2026-12-22", 418]])
    table("flat.csv", ["date", "licensed_seats"],
          [[(date(2026, 11, 1) + timedelta(i)).isoformat(), 250] for i in range(30)])
    rows = []
    start = {"United States": (16.2e12, 0.044), "China": (8.5e12, 0.064),
             "Germany": (3.5e12, 0.017), "India": (1.8e12, 0.069)}
    cur = {k: v[0] for k, v in start.items()}
    for y in range(2012, 2027):
        row = [y]
        for k, (_, g) in start.items():
            cur[k] *= 1 + g + R.gauss(0, 0.015) - (0.055 if y == 2020 else 0)
            row.append(f"{cur[k]:.4e}")
        rows.append(row)
    table("gdp.csv", ["year", *start], rows)
    rows, t = [], 0.0
    for i in range(500):
        v = 3.0e-9 + 8e-13 * i + 1.2e-10 * math.sin(i / 60) + R.gauss(0, 6e-11)
        if i == 317:
            v += 7e-10
        rows.append([f"{t:.2f}", f"{v:.5e}"])
        t += R.uniform(1.8, 2.2)
    table("sensor.csv", ["elapsed_s", "current_a"], rows)


def bars():
    eps = [("GET /v1/users", 84), ("GET /v1/users/{id}", 61), ("POST /v1/sessions", 143),
           ("GET /v1/search", 912), ("POST /v1/orders", 388), ("GET /v1/orders/{id}", 107),
           ("GET /v1/products", 96), ("PUT /v1/cart", 74), ("POST /v1/payments", 1240),
           ("GET /healthz", 3), ("POST /v1/reports/export", 2875), ("DELETE /v1/sessions", 39)]
    table("endpoints.csv", ["endpoint", "p95_ms", "requests"],
          [[e, v, R.randint(900, 90000)] for e, v in eps])
    langs = [("Python", 25.7), ("JavaScript", 18.2), ("TypeScript", 14.9), ("Java", 10.4), ("C#", 8.1),
             ("C++", 7.6), ("Go", 6.3), ("Rust", 4.2), ("PHP", 3.1), ("Swift", 1.5)]
    text("languages.json", json.dumps([{"language": a, "share_pct": b} for a, b in langs], indent=1) + "\n")
    table("profit.csv", ["division", "profit"],
          [["Cloud", 4820000], ["Devices", -1310000], ["Ads", 3275000], ["Retail", -420000],
           ["Services", 1980000], ["Logistics", -2240000], ["Media", 610000],
           ["Labs", -3050000], ["Licensing", 890000]])
    table("cities.csv", ["city", "population"],
          [["東京", 37115000], ["Delhi", 33807000], ["São Paulo", 22807000], ["القاهرة", 22623000],
           ["México", 22505000], ["Москва", 12737000], ["서울", 9972000], ["กรุงเทพ", 11233000],
           ["Zürich", 1448000], ["Reykjavík", 249000]])
    errs = [("ConnectionResetError: upstream closed the socket before headers", 1843),
            ("TimeoutError: query exceeded 30000 ms on replica db-read-3", 962),
            ("KeyError: 'customer_id' missing in webhook payload from billing", 517),
            ("ValueError: cannot convert float NaN to integer in rollup job", 288),
            ("PermissionDenied: role reporting-ro lacks SELECT on invoices", 164),
            ("429 Too Many Requests from payments provider, retry budget spent", 131),
            ("OSError: [Errno 28] No space left on device /var/lib/worker", 47),
            ("AssertionError: ledger totals differ after reconciliation run", 9)]
    table("errors.tsv", ["message", "count"], errs, "\t")


def distributions():
    jsonl("response_ms.jsonl",
          ({"response_ms": round(R.lognormvariate(4.6, 0.65), 1)} for _ in range(20000)))
    table("scores.csv", ["student_id", "score"],
          [[f"S{1000 + i}", 0 if i in (37, 291) else max(0, min(100, round(R.gauss(73, 13))))]
           for i in range(400)])
    rows = []
    for i in range(3000):
        if R.random() < 0.58:
            v, mode = R.gauss(18, 5), "drive"
        else:
            v, mode = R.gauss(52, 9), "transit"
        rows.append([i + 1, mode, f"{max(2, v):.1f}"])
    table("commute.csv", ["respondent", "mode", "minutes"], rows)


def scatters():
    rows = []
    groups = [("USA", 245, 1530, 260), ("Europe", 70, 1100, 180), ("Japan", 79, 1010, 140)]
    for origin, n, mu, sd in groups:
        for _ in range(n):
            w = max(730, R.gauss(mu, sd))
            mpg = 33500 / w * R.gauss(1, 0.09) + {"USA": 0, "Europe": 1.0, "Japan": 2.5}[origin]
            rows.append([round(w), f"{mpg:.1f}", origin])
    R.shuffle(rows)
    table("cars.csv", ["weight_kg", "mpg", "origin"], rows)
    rows = []
    for i in range(120):
        spend = R.uniform(200, 9000)
        rev = spend * 3.1 * R.gauss(1, 0.17) + R.gauss(900, 700)
        if i == 73:
            spend, rev = 8650, 148000
        rows.append([f"c-{i + 1:03d}", f"{spend:.2f}", f"{max(0, rev):.2f}"])
    table("ads.csv", ["campaign", "spend", "revenue"], rows)
    rows = []
    for _ in range(5000):
        if R.random() < 0.6:
            a = R.gauss(0, 1)
            rows.append([f"{4 + 1.1 * a:.3f}", f"{6 + 0.7 * a + R.gauss(0, 0.8):.3f}"])
        else:
            rows.append([f"{9.5 + R.gauss(0, 0.8):.3f}", f"{2.5 + R.gauss(0, 0.6):.3f}"])
    table("clusters.csv", ["x", "y"], rows)


def heats():
    rows = []
    for di, day in enumerate(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]):
        for h in range(24):
            work = math.exp(-((h - 11) / 2.4) ** 2) + 0.9 * math.exp(-((h - 15.5) / 2.4) ** 2)
            eve = 0.35 * math.exp(-((h - 21.5) / 1.8) ** 2)
            k = 1.0 if di < 4 else (0.7 if di == 4 else 0.12)
            v = 46 * work * k + 46 * eve * (1.6 if di >= 5 else 1) + R.random() * 2
            rows.append([day, h, int(v)])
    table("commits.csv", ["weekday", "hour", "commits"], rows)
    names = ["price", "sqft", "beds", "baths", "age", "dist_km", "crime", "schools", "tax", "lot"]
    # two latent factors give a matrix with both signs
    load = [(.9, -.2), (.85, .2), (.6, .4), (.7, .2), (-.3, .3), (-.5, .6), (-.6, -.3), (.6, -.3),
            (.8, -.1), (.2, .8)]
    r = {}
    for i in range(10):
        for j in range(i, 10):
            v = 1.0 if i == j else sum(a * b for a, b in zip(load[i], load[j])) + R.gauss(0, 0.06)
            r[i, j] = r[j, i] = max(-1, min(1, v))
    table("corr.csv", ["a", "b", "r"],
          [[names[i], names[j], f"{r[i, j]:.2f}"] for i in range(10) for j in range(10)])
    cities = {"Reykjavik": (5, 6), "Moscow": (6, 13), "London": (11.5, 7), "Chicago": (10.5, 14),
              "Tokyo": (16.5, 11), "Cairo": (22.5, 7.5), "Singapore": (27.8, 0.8), "Sydney": (18.5, -5)}
    rows = []
    for c, (mean, amp) in cities.items():
        for m, name in enumerate("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()):
            t = mean - amp * math.cos((m - 0.5) / 12 * 2 * math.pi) + R.gauss(0, 0.4)
            rows.append([c, name, f"{t:.1f}"])
    table("climate.csv", ["city", "month", "temp_c"], rows)


def metrics():
    rows, c, m, d, n = [], 35.0, 61.0, 12.0, 80.0
    for i in range(60):
        c = max(2, min(99, c + (35 - c) * 0.2 + R.gauss(0, 6) + (25 if i == 41 else 0)))
        m += R.gauss(0.18, 0.35) - (7 if i == 46 else 0)
        d = max(0, d + (12 - d) * 0.4 + R.gauss(0, 5) + (48 if i in (22, 23) else 0))
        n = max(1, n + (80 - n) * 0.15 + R.gauss(0, 11))
        rows.append([f"2026-12-22T14:{i:02d}:00Z", f"{c:.1f}", f"{m:.1f}", f"{d:.1f}", f"{n:.1f}"])
    table("metrics.csv", ["time", "cpu", "mem", "disk_io", "net_mbps"], rows)


def main():
    DATA.mkdir(exist_ok=True)
    shutil.copyfile(HERE.parent.parent / "examples" / "data" / "gas.csv", DATA / "gas.csv")
    for make in (requests, cpu, stock, revenue, temperature, latency, users, regions,
                 small_series, bars, distributions, scatters, heats, metrics):
        make()
    total = 0
    for p in sorted(DATA.iterdir()):
        s = p.read_text(encoding="utf-8")
        if p.suffix == ".jsonl":
            n = len(s.splitlines())
        elif p.suffix == ".json":
            j = json.loads(s)
            n = len(j) if isinstance(j, list) else len(next(iter(j.values())))
        else:
            n = len(s.splitlines()) - 1
        total += p.stat().st_size
        print(f"{p.name}\t{n} rows\t{p.stat().st_size} bytes")
    print(f"total {total} bytes, {len(list(DATA.iterdir()))} files")


if __name__ == "__main__":
    main()
