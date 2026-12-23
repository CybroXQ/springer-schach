"""Summarises match logs (JSON lines from maia_match.mjs): python elo_table.py <log> [<log> ...]"""
import json
import math
import sys
from collections import defaultdict

rows = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path, encoding="utf-8-sig"):
        r = json.loads(line)
        rows[(r["a"], r["b"])].append(r["score"])


def elo(s):
    s = min(max(s, 0.005), 0.995)
    return -400 * math.log10(1 / s - 1)


for (a, b), scores in rows.items():
    n = len(scores)
    s = sum(scores) / n
    se = math.sqrt(sum((x - s) ** 2 for x in scores) / n / n)
    w, d = scores.count(1), scores.count(0.5)
    print(f"{a} vs {b}: n={n} W-D-L {w}-{d}-{n - w - d} score {s:.1%} elo {elo(s):+.0f} [{elo(s - 1.96 * se):+.0f}..{elo(s + 1.96 * se):+.0f}]")
