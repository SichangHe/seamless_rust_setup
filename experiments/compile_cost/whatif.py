"""First-build time if some crates did not exist, from one measured build.

Usage: whatif.py UNIT_GRAPH_JSON TIMING_HTML N_JOBS [CRATE...]
UNIT_GRAPH_JSON: `cargo build --unit-graph -Zunstable-options`. Replays the build with the measured durations on N_JOBS jobs:
as it was, without procedural macros and all that only they need, and without CRATE and all that only it needs.
A dependent starts when the metadata of its library is ready, as in Cargo. Assumes one unit keeps one job busy.
"""

import heapq
import json
import sys
from collections import defaultdict
from pathlib import Path

from timings import units


def reachable(graph: dict, removed: set[int]) -> set[int]:
    seen, todo = set(), [r for r in graph["roots"] if r not in removed]
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d["index"] for d in graph["units"][i]["dependencies"] if d["index"] not in removed]
    return seen


def replay(graph: dict, kept: set[int], times: dict[int, tuple[float, float]], n_jobs: int) -> tuple[float, float]:
    """Return elapsed and summed seconds."""
    us = graph["units"]
    deps = {i: {d["index"] for d in us[i]["dependencies"]} & kept for i in kept}
    users: dict[int, set[int]] = defaultdict(set)
    for i, ds in deps.items():
        for d in ds:
            users[d].add(i)
    # Cargo starts first what most others wait for.
    order = {i: -len(users[i]) for i in kept}
    ready = [(order[i], i) for i in kept if not deps[i]]
    heapq.heapify(ready)
    events: list[tuple[float, int, str]] = []
    now, n_free = 0.0, n_jobs
    is_lib = {i: us[i]["mode"] == "build" and set(us[i]["target"]["crate_types"]) <= {"lib", "rlib"} for i in kept}

    def finish(i: int) -> None:
        for user in users[i]:
            if i in deps[user]:
                deps[user].discard(i)
                if not deps[user]:
                    heapq.heappush(ready, (order[user], user))

    while ready or events:
        while ready and n_free:
            _, i = heapq.heappop(ready)
            n_free -= 1
            total_s, rmeta_s = times[i]
            if is_lib[i] and rmeta_s < total_s:
                heapq.heappush(events, (now + rmeta_s, i, "metadata"))
            heapq.heappush(events, (now + total_s, i, "done"))
        now, i, what = heapq.heappop(events)
        n_free += what == "done"
        finish(i)
    return now, sum(times[i][0] for i in kept)


def main() -> None:
    graph = json.loads(Path(sys.argv[1]).read_text())
    rows, n_jobs, crates = units(Path(sys.argv[2])), int(sys.argv[3]), sys.argv[4:]
    key2rows = defaultdict(list)
    for row in rows:
        kind = "run" if "run" in row["mode"] else "script" if "build" in row["target"] and "script" in row["target"] else "code"
        key2rows[row["name"], row["version"], kind].append(row)
    times, n_missing = {}, 0
    for i, u in enumerate(graph["units"]):
        name, version = u["pkg_id"].rsplit("#", 1)[-1].rsplit("@", 1) if "@" in u["pkg_id"] else (None, None)
        if name is None:
            path, version = u["pkg_id"].rsplit("#", 1)
            name = path.rsplit("/", 1)[-1]
        kind = "run" if u["mode"] == "run-custom-build" else "script" if u["target"]["kind"] == ["custom-build"] else "code"
        found = key2rows.get((name, version, kind)) or []
        same = [r for r in found if sorted(r.get("features") or []) == sorted(u["features"])] or found
        n_missing += not same
        mean = lambda f: sum(map(f, same)) / max(len(same), 1)
        times[i] = (mean(lambda r: r["duration"]), mean(lambda r: r.get("rmeta_time") or r["duration"]))
    macros = {i for i, u in enumerate(graph["units"]) if u["target"]["kind"] == ["proc-macro"]}
    measured_s = max(r["start"] + r["duration"] for r in rows)
    print(f"measured {measured_s:.1f} s; {len(rows)} timed units, {len(times)} in the graph, {n_missing} without a time")
    cases = [("as it was", set()), ("no procedural macros", macros)]
    names = [u["target"]["name"].replace("_", "-") for u in graph["units"]]
    cases += [(f"no {c}", {i for i, n in enumerate(names) if n == c.replace("_", "-")}) for c in crates]
    for label, removed in cases:
        kept = reachable(graph, removed)
        elapsed_s, cpu_s = replay(graph, kept, times, n_jobs)
        print(f"{label:24} {len(kept):4} units {elapsed_s:6.1f} s elapsed {cpu_s:6.1f} s summed")


if __name__ == "__main__":
    main()
