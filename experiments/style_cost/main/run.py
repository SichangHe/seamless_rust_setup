"""The paired main run: `run.py WORK SECONDS`, fixed beforehand in `plan.md`.

WORK/PROGRAM/ holds `trees/chains`, `trees/loops`, `trees/pick25_J` and `trees/pick50_J` (J from
1 to 6), `edits.json` and `limits.json` (`package`, `first` and `most` pairs). Appends to
WORK/results.jsonl; rerunning continues with the pairs not yet complete.
"""

import json, math, random, shutil, sys, time
from pathlib import Path
from statistics import stdev

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "pilot")]
import measure, variants

N_PICK_PAIRS, TARGET_PERCENT, SEED0 = 6, 1.0, 100
# Two-sided 95% and one-sided 80% Student quantiles for 1 to 30 degrees of freedom.
T975 = [12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160, 2.145, 2.131,
        2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056, 2.052, 2.048, 2.045, 2.042]
T80 = [1.376, 1.061, 0.978, 0.941, 0.920, 0.906, 0.896, 0.889, 0.883, 0.879, 0.876, 0.873, 0.870, 0.868, 0.866,
       0.865, 0.863, 0.862, 0.861, 0.860, 0.859, 0.858, 0.858, 0.857, 0.856, 0.856, 0.855, 0.855, 0.854, 0.854]
# The measures that set the number of pairs, in the order of their importance.
PRIMARY = {
    "folder size": lambda x: sum(x["size"].values()),
    "edit build elapsed": lambda x: sum(e["build"]["wall"] for e in x["edits"].values()),
    "edit test elapsed": lambda x: sum(e["test"]["wall"] for e in x["edits"].values()),
    "first build elapsed": lambda x: x["first"]["build"]["wall"],
}


def differences(rows, get):
    """Per complete pair, 100 ln(loops / chains)."""
    by = {(r["pair"], r["tree"]): r for r in rows}
    return [
        100 * math.log(get(by[pair, "loops"]) / get(by[pair, "chains"]))
        for pair, tree in sorted(by)
        if tree == "loops" and (pair, "chains") in by
    ]


def needed(d):
    """Pairs for 80% power at TARGET_PERCENT, from the spread of the differences alone."""
    s = stdev(d)
    return next((n for n in range(2, 31) if (T975[n - 2] + T80[n - 2]) * s / math.sqrt(n) <= TARGET_PERCENT), 31)


def pairs_wanted(rows, limits):
    if len(differences(rows, PRIMARY["folder size"])) < limits["first"]:
        return limits["first"]
    first = [r for r in rows if r["pair"] <= limits["first"]]
    n = max(needed(differences(first, get)) for get in PRIMARY.values())
    return min(limits["most"], max(limits["first"], n))


class Program:
    def __init__(self, work, results):
        self.name, self.work, self.results = work.name, work, results
        self.limits = json.loads((work / "limits.json").read_text())
        self.edits = json.loads((work / "edits.json").read_text())

    def rows(self):
        if not self.results.exists():
            return []
        rows = map(json.loads, self.results.read_text().splitlines())
        return [r for r in rows if r["program"] == self.name]

    def record(self, row):
        with self.results.open("a") as out:
            out.write(json.dumps({"program": self.name, **row}) + "\n")

    def configure(self):
        measure.configure(self.work, self.limits["package"])
        if not measure.LIBS.exists():
            measure.libraries(self.work / "trees" / "chains")

    def pair(self, pair):
        """Divide chains and loops alike, then measure both in random order."""
        self.configure()
        divided = self.work / "divided"
        shutil.rmtree(divided, ignore_errors=True)
        trees = ["chains", "loops"]
        if pair <= N_PICK_PAIRS:
            trees += [f"pick25_{pair}", f"pick50_{pair}"]
        for tree in trees:
            shutil.copytree(self.work / "trees" / tree, divided / tree)
        moved = variants.move(SEED0 + pair, self.work / "check_target", divided / "chains", divided / "loops")
        for tree in trees[2:]:
            root = divided / tree
            texts = {p: p.read_text() for p in variants.sources(root)}
            keys = set(moved)
            variants.wrap(root, texts, keys)
        for tree in random.sample(trees, len(trees)):
            edits = self.edits if tree in ("chains", "loops") else []
            row = measure.measure(divided / tree, edits)
            self.record({"pair": pair, "tree": tree, "moved": len(moved), **row})


def main():
    work, seconds = Path(sys.argv[1]).resolve(), float(sys.argv[2])
    start, longest = time.monotonic(), {}
    programs = [Program(work / name, work / "results.jsonl") for name in ("amh", "cargo")]
    for pair in range(1, 31):
        for program in programs:
            rows = program.rows()
            done = {(r["pair"], r["tree"]) for r in rows}
            if pair > pairs_wanted(rows, program.limits) or {(pair, "chains"), (pair, "loops")} <= done:
                continue
            if seconds - (time.monotonic() - start) < 1.2 * longest.get(program.name, 0):
                continue
            began = time.monotonic()
            program.pair(pair)
            longest[program.name] = max(longest.get(program.name, 0), time.monotonic() - began)
            print(f"{program.name} pair {pair} {time.monotonic() - began:.0f} s", flush=True)
    print("done", flush=True)


if __name__ == "__main__":
    main()
