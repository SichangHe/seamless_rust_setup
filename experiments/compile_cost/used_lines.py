"""Print `FILE:LINE` of every function in the programs of a build, for files under VENDOR_DIR.

Usage: used_lines.py TARGET_DIR VENDOR_DIR   (all code built with line tables, `split-debuginfo = "off"`)
Reads the program, test programs, build scripts and procedural macros: all of them run code from the vendored crates.
`-i` matters: a function that begins with inlined code is otherwise reported only at the inlined line.
"""

import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def lines(program: Path) -> set[str]:
    out = subprocess.run(["nm", "--defined-only", program], capture_output=True, text=True).stdout
    addresses = "\n".join(r[0] for r in map(str.split, out.splitlines()) if len(r) == 3 and r[1] in "tTwW")
    found = subprocess.run(["addr2line", "-i", "-e", program], input=addresses, capture_output=True, text=True).stdout
    return {line.split(" (")[0] for line in found.splitlines()}


def main() -> None:
    target, vendor = Path(sys.argv[1]), Path(sys.argv[2]).resolve()
    programs = {}
    for path in target.glob("debug/**/*"):
        if "incremental" not in path.parts and path.is_file() and (path.suffix == ".so" or not path.suffix):
            with path.open("rb") as file:
                if file.read(4) == b"\x7fELF":
                    programs[path.stat().st_ino] = path
    print(f"{len(programs)} programs", file=sys.stderr)
    with ThreadPoolExecutor(8) as pool:
        found = set().union(*pool.map(lines, programs.values()))
    prefix = f"{vendor}/"
    used = {Path(f.rsplit(":", 1)[0]).resolve().as_posix() + ":" + f.rsplit(":", 1)[1] for f in found if f.startswith(prefix)}
    print("\n".join(sorted(f.removeprefix(prefix) for f in used if f.rsplit(":", 1)[1].isdigit())))


if __name__ == "__main__":
    main()
