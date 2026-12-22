"""Summarize `-Zdump-mono-stats` JSON: which crates' generic code gets copied into ours.

Usage: mono.py MONO_JSON...
`cost` is rustc's own size estimate (MIR statements x copies), a proxy for LLVM work, not time.
Shared code would remove at most the cost of copies beyond the first.
"""

import json
import re
import sys
from collections import defaultdict
from pathlib import Path


def main() -> None:
    for path in map(Path, sys.argv[1:]):
        items = json.loads(path.read_text())
        total = sum(i["total_estimate"] for i in items)
        extra = sum(i["total_estimate"] - i["size_estimate"] for i in items)
        crate2cost: dict[str, int] = defaultdict(int)
        for i in items:
            match = re.search(r"[A-Za-z_]\w*", i["name"].removeprefix("<"))
            crate2cost[match[0] if match else "?"] += i["total_estimate"]
        n_copies = sum(i["instantiation_count"] for i in items)
        print(f"== {path.stem}: {len(items)} functions, {n_copies} copies, cost {total}, "
              f"{extra / total:.0%} of it in copies beyond the first")
        for crate, cost in sorted(crate2cost.items(), key=lambda kv: -kv[1])[:8]:
            print(f"  {cost / total:5.1%} {crate}")
        for i in sorted(items, key=lambda i: -i["total_estimate"])[:8]:
            print(f"    {i['total_estimate'] / total:5.1%} x{i['instantiation_count']:<5} {i['name'][:110]}")


if __name__ == "__main__":
    main()
