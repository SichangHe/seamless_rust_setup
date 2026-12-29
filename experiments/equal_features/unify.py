#!/usr/bin/env python3
"""Give libraries equal features in several projects: `unify.py FOLDER/PROJECT[:PACKAGE]...`.

(authored by agents) Changes the given copies: adds to each a crate `same_features`, on which PACKAGE (a subfolder; default: the project itself)
then depends. It names every crates.io library that the project builds already, with all features any of the projects uses for that version.
With MACROS_ONLY=1, only libraries used by macros and build scripts, which are not part of the program.
Repeats until nothing changes, since a feature can bring in further libraries. Looks at `cargo build` only, not at tests.
"""
import json, os, subprocess, sys
from collections import defaultdict
from pathlib import Path

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index#"

MACROS_ONLY = os.environ.get("MACROS_ONLY") == "1"

def macro_side(units):
    """Indexes of macros, build scripts and everything they are built from."""
    todo = [i for i, u in enumerate(units) if u["mode"] == "build" and {"proc-macro", "custom-build"} & set(u["target"]["kind"])]
    seen = set(todo)
    while todo:
        for d in units[todo.pop()]["dependencies"]:
            if d["index"] not in seen: seen.add(d["index"]); todo.append(d["index"])
    return seen

def used(project):
    """(name, version) of each crates.io library built -> the feature sets it is built with."""
    run = subprocess.run(["cargo", "build", "--unit-graph", "-Zunstable-options"], cwd=project, capture_output=True, text=True,
                         env={**os.environ, "RUSTC_BOOTSTRAP": "1"})
    if run.returncode: sys.exit(f"{project}: {run.stderr[-3000:]}")
    found = defaultdict(set)
    units = json.loads(run.stdout)["units"]
    for i in macro_side(units) if MACROS_ONLY else range(len(units)):
        unit = units[i]
        if unit["pkg_id"].startswith(REGISTRY) and unit["mode"] == "build" and "custom-build" not in unit["target"]["kind"]:
            name, version = unit["pkg_id"][len(REGISTRY):].split("@")
            found[name, version].add(frozenset(unit["features"]))
    return found

def write(project, libraries, wanted):
    lines = [f'd{i} = {{ package = "{name}", version = "={version.split("+")[0]}", default-features = false, features = {json.dumps(sorted(wanted[name, version]))} }}'
             for i, (name, version) in enumerate(sorted(libraries))]
    crate = project / "same_features"
    (crate / "src").mkdir(parents=True, exist_ok=True)
    (crate / "src/lib.rs").write_text("")
    # build scripts and macros get their features apart from the program; without build.rs Cargo leaves build-dependencies out
    (crate / "build.rs").write_text("fn main() {}\n")
    (crate / "Cargo.toml").write_text("\n".join(
        ['[package]', 'name = "same_features"', 'version = "0.0.0"', 'edition = "2021"', '[lints]', '[dependencies]', *([] if MACROS_ONLY else lines), '[build-dependencies]', *lines, '']))

def main():
    projects = []
    for arg in sys.argv[1:]:
        folder, _, package = arg.partition(":")
        project = Path(folder).resolve()
        manifest = project / package / "Cargo.toml"
        path = os.path.relpath(project / "same_features", manifest.parent)
        text = manifest.read_text()
        assert text.count("\n[dependencies]\n") == 1, manifest
        projects.append((project, manifest, text.replace("\n[dependencies]\n", f'\n[dependencies]\nsame_features = {{ path = "{path}" }}\n')))
    uses = {project: used(project) for project, _, _ in projects}
    before = {project: set(libraries) for project, libraries in uses.items()}
    for project, manifest, text in projects: manifest.write_text(text)
    for turn in range(1, 20):
        wanted = defaultdict(set)
        for libraries in uses.values():
            for library, sets in libraries.items(): wanted[library] |= frozenset().union(*sets)
        variants = len({(library, s) for libraries in uses.values() for library, sets in libraries.items() for s in sets})
        print(f"turn {turn}: {len(wanted)} libraries in {variants} feature variants", flush=True)
        for project, _, _ in projects: write(project, uses[project], wanted)
        now = {project: used(project) for project, _, _ in projects}
        if now == uses: break
        uses = now
    for project, _, _ in projects:
        print(f"{project.name}: {len(before[project])} -> {len(uses[project])} libraries; new: {' '.join(sorted(n for n, _ in set(uses[project]) - before[project]))}")

main()
