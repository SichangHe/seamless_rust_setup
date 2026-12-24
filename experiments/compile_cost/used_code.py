"""How much of each dependency's machine code reaches the program?

Usage: used_code.py TARGET_DIR PROGRAM UNIT_GRAPH_JSON   (dev build made with `cargo build --timings`)
Counts only libraries the program itself depends on, not those that only macros and build scripts use.
Per library: code bytes in its `.rlib`, share of them whose function also exists in PROGRAM (the linker drops the rest), compile seconds.
Generic functions count only where they were compiled, so a library that is mostly generic looks small here.
"""

import json
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from timings import units


def functions(path: Path) -> dict[str, int]:
    out = subprocess.run(["nm", "-S", "--defined-only", path], capture_output=True, text=True).stdout
    rows = (line.split() for line in out.splitlines())
    return {r[3]: int(r[1], 16) for r in rows if len(r) == 4 and r[2] in "tTwW"}


def program_crates(graph: dict) -> set[str]:
    """Libraries reachable from the program without passing a procedural macro or build script."""
    us, seen, todo = graph["units"], set(), list(graph["roots"])
    while todo:
        i = todo.pop()
        if i not in seen and us[i]["target"]["kind"][0] not in ("proc-macro", "custom-build"):
            seen.add(i)
            todo += [d["index"] for d in us[i]["dependencies"]]
    return {us[i]["target"]["name"].replace("-", "_") for i in seen}


def main() -> None:
    target, program = Path(sys.argv[1]), Path(sys.argv[2])
    linked = functions(program).keys()
    rows = units(target / "cargo-timings/cargo-timing.html")
    rlibs = sorted(target.glob("debug/build/*/*/out/*.rlib"))
    with ThreadPoolExecutor(8) as pool:
        rlib2functions = dict(zip(rlibs, pool.map(functions, rlibs)))
    wanted = program_crates(json.loads(Path(sys.argv[3]).read_text()))
    crate2sizes: dict[str, list[int]] = {}
    copies: dict[str, list[tuple[int, int]]] = {}
    for rlib, name2size in rlib2functions.items():
        crate = re.sub(r"^lib|-[0-9a-f]+$", "", rlib.stem)
        if crate not in wanted:
            continue
        size = sum(name2size.values())
        used = sum(size for name, size in name2size.items() if name in linked)
        # A second build of the same library with nothing linked is the macros' own copy.
        copies.setdefault(crate, []).append((size, used))
    for crate, sizes in copies.items():
        kept = [s for s in sizes if s[1]] or sizes[:1]
        crate2sizes[crate] = [sum(s[i] for s in kept) for i in (0, 1)]
    crate2s = {c: sum(u["duration"] for u in rows if u["name"].replace("-", "_") == c) for c in crate2sizes}
    all_b, used_b = (sum(s[i] for s in crate2sizes.values()) for i in (0, 1))
    print(f"== {program.name}: {len(crate2sizes)} libraries, {all_b / 1e6:.1f} MB code, {used_b / all_b:.0%} used")
    print(f"{'library':28} {'KB':>7} {'used':>5} {'s':>5}")
    for crate, (total, used) in sorted(crate2sizes.items(), key=lambda kv: -crate2s[kv[0]])[:35]:
        print(f"{crate:28} {total / 1e3:7.0f} {used / max(total, 1):5.0%} {crate2s[crate]:5.1f}")


if __name__ == "__main__":
    main()
