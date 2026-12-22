"""Attribute a cold build's compile time to unit kinds and packages.

Usage: timings.py PROJECT_OUT_DIR... (each holds `timings.html` from `cargo build --timings`).
Times are summed unit durations, not elapsed time: units run in parallel.
`macro` = proc-macro crates, the crates only they need by name (`syn` etc.), and derive helpers.
"""

import json
import re
import sys
from collections import defaultdict
from pathlib import Path

MACRO_ONLY = re.compile(
    r"^(syn|quote|proc-macro2|proc-macro-crate|proc-macro-error.*|proc-macro2-diagnostics|"
    r"unicode-ident|darling.*|heck|synstructure|prettyplease|.*[-_](derive|macros?|macro_impl|impl)|"
    r"serde_derive.*|macros)$"
)


def units(html: Path) -> list[dict]:
    match = re.search(r"const UNIT_DATA = (\[.*?\]);\n", html.read_text(), re.S)
    if match is None:
        raise SystemExit(f"no UNIT_DATA in {html}")
    return json.loads(match[1])


def main() -> None:
    for out in map(Path, sys.argv[1:]):
        rows = units(out / "timings.html")
        kind2s: dict[str, float] = defaultdict(float)
        name2s: dict[str, float] = defaultdict(float)
        name2versions: dict[str, set[str]] = defaultdict(set)
        for unit in rows:
            name, duration_s = unit["name"], unit["duration"]
            if "run" in unit["mode"]:
                kind = "build script run"
            elif "build-script" in unit["target"] or "build script" in unit["target"]:
                kind = "build script compile"
            elif MACRO_ONLY.match(name):
                kind = "macro"
            else:
                kind = "other"
            kind2s[kind] += duration_s
            name2s[f"{name} ({kind})"] += duration_s
            name2versions[name].add(unit["version"])
        total_s = sum(kind2s.values())
        end_s = max(unit["start"] + unit["duration"] for unit in rows)
        print(f"== {out.name}: {len(rows)} units, {total_s:.0f} unit-s, {end_s:.0f} s elapsed")
        for kind, duration_s in sorted(kind2s.items(), key=lambda kv: -kv[1]):
            print(f"  {kind}: {duration_s:.0f} s ({duration_s / total_s:.0%})")
        for name, duration_s in sorted(name2s.items(), key=lambda kv: -kv[1])[:12]:
            print(f"    {duration_s:6.1f} s  {name}")
        duplicated = {n: sorted(v) for n, v in name2versions.items() if len(v) > 1}
        print(f"  crates built in >1 version: {len(duplicated)}")


if __name__ == "__main__":
    main()
