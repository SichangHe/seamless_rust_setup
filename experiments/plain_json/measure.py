"""Usage: measure.py DIR SECONDS TYPES [VARIANT...]: rounds over the variants in DIR in random order, until the time is up; medians of builds and running speed.
Load: Cargo on 4 fixed processors at low priority, files in DIR (use memory)."""
import json, os, pathlib, random, re, statistics, subprocess, sys, time
root, limit = pathlib.Path(sys.argv[1]), time.time() + float(sys.argv[2])
TYPES = sys.argv[3]
VARIANTS = sys.argv[4:] or ["serde", "miniserde", "nanoserde", "plain", "none"]
def make(v, *field): subprocess.run([sys.executable, "-B", str(pathlib.Path(__file__).parent / "make.py"), v, TYPES, str(root / v), *field], check=True)
CPUS = "40-43"
def cargo(v, *args):
    start = time.time()
    subprocess.run(["taskset", "-c", CPUS, "nice", "cargo", *args, "-q"], cwd=root / v, check=True, env={**os.environ, "CARGO_BUILD_JOBS": "4", "CARGO_TARGET_DIR": str(root / v / "target"), "CARGO_BUILD_BUILD_DIR": str(root / v / "target")})
    return time.time() - start
def size(v):
    return sum(f.stat().st_blocks * 512 for f in (root / v).rglob("*") if f.is_file() and "release" not in f.parts and "src" not in f.parts) / 1e6
got = {v: {} for v in VARIANTS}
def add(v, k, x): got[v].setdefault(k, []).append(x)
for v in VARIANTS: make(v); cargo(v, "build", "--release"); cargo(v, "build")
n = 0
while time.time() < limit or n < 2:
    n += 1
    for v in random.sample(VARIANTS, len(VARIANTS)):
        main = root / v / "src/main.rs"
        cargo(v, "clean", "-p", v); add(v, "own crate from nothing, s", cargo(v, "build"))
        if n == 1: add(v, "folder, MB", size(v))
        for again in range(3):
            text = main.read_text(); main.write_text(re.sub(r"n \+ \d+\n", f"n + {n * 10 + again}\n", text, count=1)); add(v, "edit elsewhere, s", cargo(v, "build"))
        for again in range(2): make(v, f"added_{n}_{again}"); add(v, "new field in 1 type, s", cargo(v, "build"))
        make(v); cargo(v, "build")
        if v != "none":
            for _ in range(3): add(v, "release run, us", float(subprocess.run(["taskset", "-c", "44", str(root / v / "target/release" / v), "300"], capture_output=True, text=True, check=True).stdout))
            add(v, "debug run, us", float(subprocess.run(["taskset", "-c", "44", str(root / v / "target/debug" / v), "20"], capture_output=True, text=True, check=True).stdout))
for v in VARIANTS: add(v, "release program, MB", (root / v / "target/release" / v).stat().st_size / 1e6)
print(f"{n} rounds; median (lowest to highest)")
for k in got[VARIANTS[0]]:
    print(k, *(f"| {v} {statistics.median(x):.2f} ({min(x):.2f}-{max(x):.2f})" for v in VARIANTS if (x := got[v].get(k))))
