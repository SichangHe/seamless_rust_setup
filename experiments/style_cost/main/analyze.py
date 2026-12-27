"""Change from chains to loops with 95% intervals: `analyze.py results.jsonl [speed.json]`."""

import json, math, sys
from statistics import mean, stdev

from run import T975, differences

PLACES = {"amh": 925, "cargo": 581}
results = [json.loads(line) for line in open(sys.argv[1])]


def interval(d):
    """Mean change and its bounds in percent, from differences of logarithms times 100."""
    m, half = mean(d), T975[len(d) - 2] * stdev(d) / math.sqrt(len(d))
    change = lambda v: 100 * math.expm1(v / 100)
    return change(m), change(m - half), change(m + half)


def verdict(low, high):
    if low > 0 or high < 0:
        return ""
    return "below 1%" if -1 < low and high < 1 else "unknown"


def measures():
    yield "folder size", lambda x: sum(x["size"].values())
    for part in ("programs", "incremental", "objects", "libraries"):
        yield f"folder {part}", lambda x, p=part: x["size"][p]
    for kind in ("wall", "cpu", "instructions"):
        name = {"wall": "elapsed", "cpu": "processor time"}.get(kind, kind)
        for command in ("build", "test"):
            for group, edits in (("", range(20)), (" with places", range(10)), (" without places", range(10, 20))):
                yield (
                    f"edit {command} {name}{group}",
                    lambda x, c=command, k=kind, e=edits: sum(x["edits"][str(i)][c][k] for i in e),
                )
        for command in ("build", "test"):
            yield f"first {command} {name}", lambda x, c=command, k=kind: x["first"][c][k]


for program, n_places in PLACES.items():
    rows = [r for r in results if r["program"] == program]
    paired = [r for r in rows if r["tree"] in ("chains", "loops")]
    pairs = len(differences(paired, lambda x: 1))
    print(f"\n## {program}: {pairs} pairs, {n_places} places\n")
    print("| measure | change % | 95% interval | per 100 places | verdict |\n|---|---|---|---|---|")
    for name, get in measures():
        if name.startswith("edit") and not all(r["edits"] for r in paired):
            continue
        m, low, high = interval(differences(paired, get))
        print(f"| {name} | {m:+.2f} | {low:+.2f} to {high:+.2f} | {m * 100 / n_places:+.3f} | {verdict(low, high)} |")
    print("\nfolder size by share of places rewritten, against the chains copy of the same division:")
    by = {(r["pair"], r["tree"]): sum(r["size"].values()) for r in rows}
    for share in (25, 50):
        d = [100 * math.log(by[j, f"pick{share}_{j}"] / by[j, "chains"]) for j in range(1, 7) if (j, f"pick{share}_{j}") in by]
        print("{}%: {:+.2f} ({:+.2f} to {:+.2f}), {} picks".format(share, *interval(d), len(d)))
    d = differences(paired, lambda x: sum(x["size"].values()))
    print("100%: {:+.2f} ({:+.2f} to {:+.2f})".format(*interval(d)))

if len(sys.argv) > 2:
    print("\n## running speed")
    for program, builds in json.loads(open(sys.argv[2]).read()).items():
        for profile, runs in builds.items():
            for kind in runs["chains"][0]:
                d = [100 * math.log(b[kind] / a[kind]) for a, b in zip(runs["chains"], runs["loops"])]
                m, low, high = interval(d)
                base = mean(r[kind] for r in runs["chains"])
                print(f"{program} {profile} {kind}: chains {base:.4g}; change {m:+.2f}% ({low:+.2f} to {high:+.2f})")
