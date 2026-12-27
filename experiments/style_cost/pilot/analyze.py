"""Noise and the main run's size from `measure.py`'s results: `analyze.py results.jsonl`.

Works on logarithms, so spreads and differences are in percent. A variant's edit value is the
mean over the edits. Spreads: `round` is what is left after variant and round effects; `pick`
`placebo` (moved functions and original) and `unmoved` (renamed, reordered, original) are
between variants of that kind, less the rounds' share.
"""

import json, math, sys
from statistics import mean, variance

rows = [json.loads(line) for line in open(sys.argv[1])]
rounds = [r for r in sorted({x["round"] for x in rows})]
names = sorted({x["variant"] for x in rows})
complete = [r for r in rounds if sum(x["round"] == r for x in rows) == len(names)]
rows = [x for x in rows if x["round"] in complete]
R = len(complete)
KINDS = {"pick": lambda n: n.startswith("pick"),
         "placebo": lambda n: n.startswith(("moved", "original")),
         "unmoved": lambda n: n.startswith(("rename", "reorder", "original"))}
SIZES = ("programs", "objects", "libraries", "incremental", "other")


def measures():
    yield "size total", lambda x: sum(x["size"].values())
    for part in SIZES:
        yield f"size {part}", lambda x, part=part: x["size"][part]
    times = [t for t in ("wall", "cpu", "instructions") if t in rows[0]["first"]["build"]]
    for command in ("build", "test"):
        for time in times:
            yield f"edit {command} {time}", lambda x, c=command, t=time: mean(e[c][t] for e in x["edits"].values())
    for command in ("build", "test"):
        for time in times:
            yield f"first {command} {time}", lambda x, c=command, t=time: x["first"][c][t]


def t975(df):
    table = [12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23]
    return table[df - 1] if df <= 10 else 1.96 + 2.4 / df


def mde(k, r, between, within):
    """Smallest difference in percent found 80% of the time by `k` copies a side, `r` rounds each."""
    return (t975(2 * k - 2) + 0.84) * math.sqrt(2 * (between + within / r) / k)


per_variant = 0.0
if len(sys.argv) > 2:
    per_variant = float(sys.argv[2])
print(f"{len(complete)} complete rounds of {len(names)} variants; {per_variant} s per variant and round")
for label, get in measures():
    y = {(x["variant"], x["round"]): 100 * math.log(get(x)) for x in rows}
    by_name = {n: mean(y[n, r] for r in complete) for n in names}
    by_round = {r: mean(y[n, r] for n in names) for r in complete}
    grand = mean(by_name.values())
    within = sum((y[n, r] - by_name[n] - by_round[r] + grand) ** 2 for n in names for r in complete)
    within /= max(1, (len(names) - 1) * (R - 1))
    spread = {k: variance(v for n, v in by_name.items() if f(n)) for k, f in KINDS.items()}
    between = {k: max(0.0, v - within / R) for k, v in spread.items()}
    is_control = lambda n: not (n == "all" or KINDS["pick"](n))
    placebo = mean(v for n, v in by_name.items() if is_control(n))
    effect = {n: 100 * math.expm1((by_name[n] - placebo) / 100) for n in names}
    round_sd = math.sqrt(variance(by_round.values())) if R > 1 else float("nan")
    value = math.exp(placebo / 100)
    print(f"\n## {label}: {value:.4g}")
    print(f"sd %: residual {math.sqrt(within):.3f}, round {round_sd:.3f}, pick {math.sqrt(between['pick']):.3f}, placebo {math.sqrt(between['placebo']):.3f}, unmoved {math.sqrt(between['unmoved']):.3f}")
    print("vs placebo mean %: " + ", ".join(f"{n} {effect[n]:+.2f}" for n in names))
    print(f"all places vs placebos: {effect['all']:+.2f} ± {t975(4) * math.sqrt(between['placebo'] * (1 + 1 / 7) + within / R * (1 + 1 / 7)):.2f}")
    v = between["placebo"] + between["pick"] / 2
    if per_variant:
        options = [(2 * k * r * per_variant / 3600, k, r) for k in range(2, 61) for r in range(1, 61)]
        enough = [o for o in options if mde(o[1], o[2], v, within) <= 1]
        if enough:
            hours, k, r = min(enough)
            print(f"1%: {k} copies a side x {r} rounds, {hours:.1f} h")
        best = min((mde(k, r, v, within), k, r) for h, k, r in options if h <= 24)
        print(f"best in 24 h: {best[0]:.3f}% with {best[1]} copies a side x {best[2]} rounds")
