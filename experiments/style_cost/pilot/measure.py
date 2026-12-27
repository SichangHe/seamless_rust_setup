"""Time and size every variant in rounds: `measure.py WORK SECONDS`.

WORK holds `variants/` and `edits.json` from `variants.py`, ideally in memory. Every variant is
built at WORK/w into WORK/target, from the saved build folder of compiled libraries, and every
edit from the saved build folder of that variant's first build. Run under `taskset` with
`CARGO_HOME` set to a folder whose settings have no shared cache. Appends to WORK/results.jsonl.
"""

import ctypes, json, os, random, re, resource, shutil, subprocess, sys, time
from pathlib import Path

COMMANDS = {"build": ["cargo", "build"], "test": ["cargo", "test", "--no-run"]}


def configure(work, package="amh"):
    """Set where to build and which package every timed command must compile."""
    global WORK, W, TARGET, LIBS, SAVED, ENV, PACKAGE
    WORK, PACKAGE = Path(work).resolve(), package
    W, TARGET, LIBS, SAVED = (WORK / n for n in ("w", "target", "libs", "saved"))
    ENV = {**os.environ, "CARGO_TARGET_DIR": str(TARGET)}


COUNTS = shutil.which("perf") is not None and not subprocess.run(
    ["perf", "stat", "-e", "instructions:u", "true"], capture_output=True
).returncode
EDIT = "\n    std::hint::black_box(0u8);"
# Reap what outlives Cargo, such as a linker's background half, so its processor time counts.
ctypes.CDLL(None).prctl(36, 1)


def sync(source, to):
    subprocess.run(["rsync", "-aH", "--delete", f"{source}/", f"{to}/"], check=True)


def cpu():
    used = resource.getrusage(resource.RUSAGE_CHILDREN)
    return used.ru_utime + used.ru_stime


def cargo(kind):
    """Elapsed and processor seconds, and user instructions where `perf` may count them, of one
    command; a failed or skipped build ends the run."""
    before, start = cpu(), time.monotonic()
    counted = ["perf", "stat", "-x,", "-e", "instructions:u", "-o", str(WORK / "perf.csv"), "--"]
    command = (counted if COUNTS else []) + COMMANDS[kind]
    done = subprocess.run(command, cwd=W, env=ENV, capture_output=True, text=True)
    wall = time.monotonic() - start
    try:
        while True:
            os.wait()
    except ChildProcessError:
        pass
    if done.returncode or f"Compiling {PACKAGE} " not in done.stderr:
        sys.exit(f"{kind} failed or built nothing:\n{done.stderr[-4000:]}")
    result = {"wall": wall, "cpu": cpu() - before}
    if COUNTS:
        line = next(l for l in (WORK / "perf.csv").read_text().splitlines() if "instructions" in l)
        result["instructions"] = int(line.split(",")[0])
    return result


def sizes():
    """Bytes on disk by what they are, counting hard links once."""
    found, seen = dict.fromkeys(("programs", "objects", "libraries", "incremental", "other"), 0), set()
    for path in sorted(TARGET.rglob("*")):
        at = path.lstat()
        if path.is_dir() or at.st_ino in seen:
            continue
        seen.add(at.st_ino)
        parts = path.relative_to(TARGET).parts
        if "incremental" in parts:
            kind = "incremental"
        elif path.suffix in (".rlib", ".rmeta", ".so", ".a"):
            kind = "libraries"
        elif path.suffix in (".o", ".dwo"):
            kind = "objects"
        elif at.st_mode & 0o111 and not path.name.startswith("build"):
            kind = "programs"
        else:
            kind = "other"
        found[kind] += at.st_blocks * 512
    return found


def edited(text, name):
    start = re.search(rf"^(pub(\([a-z]+\))? )?(async )?fn {name}\b", text, re.M).end()
    depth = 0
    for i in range(start, len(text)):
        depth += text[i] in "([<"
        depth -= text[i] in ")]>" and text[i - 1] != "-"
        if text[i] == "{" and depth == 0:
            return text[: i + 1] + EDIT + text[i + 1 :]
    sys.exit(f"no body for {name}")


def libraries(source):
    """Save the build folder with only the libraries compiled."""
    sync(source, W)
    shutil.rmtree(TARGET, ignore_errors=True)
    for command in (*COMMANDS.values(), ["cargo", "clean", "-p", PACKAGE]):
        subprocess.run(command, cwd=W, env=ENV, check=True, capture_output=True)
    sync(TARGET, LIBS)


def measure(source, edits):
    """First build and size of the tree at `source`, then every edit of `edits`."""
    sync(source, W)
    sync(LIBS, TARGET)
    first = {kind: cargo(kind) for kind in COMMANDS}
    size = sizes()
    sync(TARGET, SAVED)
    after = {}
    for i in random.sample(range(len(edits)), len(edits)):
        file, name = edits[i]
        sync(SAVED, TARGET)
        path = W / file
        path.write_text(edited(path.read_text(), name))
        after[i] = {kind: cargo(kind) for kind in COMMANDS}
        shutil.copy2(source / file, path)
    return {"first": first, "size": size, "edits": after}


def main():
    configure(sys.argv[1])
    seconds = float(sys.argv[2])
    start = time.monotonic()
    libraries(WORK / "variants" / "original")
    edits = json.loads((WORK / "edits.json").read_text())
    variants = sorted(p.name for p in (WORK / "variants").iterdir())
    longest, round_ = 0.0, 0
    with (WORK / "results.jsonl").open("a") as results:
        while True:
            round_ += 1
            for variant in random.sample(variants, len(variants)):
                if seconds - (time.monotonic() - start) < 1.1 * longest:
                    return
                began = time.monotonic()
                row = measure(WORK / "variants" / variant, edits)
                results.write(json.dumps({"variant": variant, "round": round_, **row}) + "\n")
                results.flush()
                longest = max(longest, time.monotonic() - began)
                print(f"round {round_} {variant} {time.monotonic() - began:.0f} s", flush=True)


if __name__ == "__main__":
    main()
