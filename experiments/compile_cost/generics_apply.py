"""Usage: apply.py CRATE_DIR: route `collect`, `extend` and slice sorting through `src/shared.rs`."""
import re
import sys
from pathlib import Path

NAMES = {"GatherExt as _": r"\.gather\b", "AddAll as _": r"\.add_all\(", "SortShared as _": r"\.shared_sort"}
MODULE = re.compile(r"^(?:#\[cfg\(test\)\]\n)?mod \w+ \{\n.*?^\}", re.M | re.S)


def needed(code: str) -> list[str]:
    return [n for n, p in NAMES.items() if re.search(p, code)]


def use(found: list[str], indent: str) -> str:
    return f"{indent}use crate::shared::{{{', '.join(found)}}};\n" if found else ""


def in_module(m: re.Match, top: list[str]) -> str:
    head, body = m[0].split("{\n", 1)
    have = top if "use super::*;" in body else []
    return head + "{\n" + use([n for n in needed(body) if n not in have], "    ") + body


for f in sorted((Path(sys.argv[1]) / "src").rglob("*.rs")):
    if f.name == "shared.rs":
        continue
    s = f.read_text()
    s = re.sub(r"\.collect\b(?=\s*(::<|\())", ".gather", s)
    s = s.replace(".extend(", ".add_all(")
    s = re.sub(r"\.sort(_by|_by_key|_unstable|_unstable_by_key)?\(", lambda m: ".shared_sort" + (m[1] or "").replace("_unstable", "") + "(", s)
    names = needed(MODULE.sub("", s))
    s = MODULE.sub(lambda m: in_module(m, names), s)
    if names:
        lines = s.split("\n")
        at = next(i for i, line in enumerate(lines) if line.strip() and not line.startswith("//") and not line.startswith("#!"))
        lines.insert(at, use(names, "").rstrip("\n"))
        s = "\n".join(lines)
    if f.name == "main.rs":
        s = s.replace("mod settings_check;\n", "mod settings_check;\nmod shared;\n")
    f.write_text(s)
