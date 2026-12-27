"""Running speed of one offline task per program, chains against loops: `speed.py WORK`.

amh lists 2000 made-up tasks by priority; Cargo prints its own dependency tree offline. Both
binaries run in turn, their order random, and must print the same. Writes WORK/speed.json.
"""

import json, os, random, shutil, subprocess, sys, time
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
RUNS = 30


def amh_task():
    """Made-up task records, and the command and environment that lists them."""
    root = WORK / "records"
    shutil.rmtree(root, ignore_errors=True)
    (root / "tasks").mkdir(parents=True)
    (root / "state").mkdir()
    (root / "config").mkdir()
    names = [f"task_{i:04}.md" for i in range(2000)]
    for i, name in enumerate(names):
        items = "".join(f"  - do thing {j} of task {i}\n" for j in range(i % 7))
        listed = f"pending_task_items:\n{items}" if items else "pending_task_items: []\n"
        (root / "tasks" / name).write_text(
            f"---\nstatus: {('running', 'blocked', 'long_running')[i % 3]}\nrunat: omnigent://s{i}\n"
            f"priority: {i % 11}\n{listed}---\nWork log line.\n" * 1
        )
    (root / "tasks" / "TODO.md").write_text("current:\n" + "\n".join(names) + "\n\nprevious:\n")
    (root / "state" / "env.toml").write_text(f'work_logs = "{root / "tasks"}"\n')
    env = {
        "PATH": "/usr/bin:/bin", "HOME": str(root),
        "AMH_STATE_DIR": str(root / "state"), "AMH_CFG_DIR": str(root / "config"),
    }
    return ["task", "priorities", "--json"], env, root


def cargo_task():
    env = {**os.environ, "CARGO_NET_OFFLINE": "true"}
    return ["tree", "--offline", "-e", "all"], env, WORK / "cargo" / "trees" / "chains"


def timed(binary, args, env, cwd):
    perf = WORK / "speed.perf"
    command = ["perf", "stat", "-x,", "-e", "instructions:u", "-o", str(perf), "--", str(binary), *args]
    counted = shutil.which("perf") is not None
    start = time.monotonic()
    done = subprocess.run(command if counted else command[8:], env=env, cwd=cwd, capture_output=True, text=True)
    wall = time.monotonic() - start
    if done.returncode or len(done.stdout) < 1000:
        sys.exit(f"task failed or printed too little:\n{done.stdout[-2000:]}{done.stderr[-2000:]}")
    result = {"wall": wall}
    if counted:
        line = next(l for l in perf.read_text().splitlines() if "instructions" in l)
        result["instructions"] = int(line.split(",")[0])
    return result, done.stdout


found = {}
for program, task in (("amh", amh_task), ("cargo", cargo_task)):
    args, env, cwd = task()
    found[program] = {}
    for profile, flags in (("release", ["--release"]), ("debug", [])):
        binaries = {}
        for tree in ("chains", "loops"):
            # Both trees at one path, so nothing but the sources differs.
            source, built = WORK / "speed_src", WORK / "speed_target"
            shutil.rmtree(source, ignore_errors=True)
            shutil.copytree(WORK / program / "trees" / tree, source)
            shutil.rmtree(built, ignore_errors=True)
            subprocess.run(["cargo", "build", "-q", *flags], cwd=source, check=True, env={**os.environ, "CARGO_TARGET_DIR": str(built)})
            binaries[tree] = WORK / f"bin_{program}_{profile}_{tree}" / program
            binaries[tree].parent.mkdir(exist_ok=True)
            shutil.copy2(built / profile / program, binaries[tree])
        runs, outputs = {"chains": [], "loops": []}, {}
        for i in range(RUNS + 2):
            for tree in random.sample(["chains", "loops"], 2):
                result, outputs[tree] = timed(binaries[tree], args, env, cwd)
                if i >= 2:
                    runs[tree].append(result)
        if outputs["chains"] != outputs["loops"]:
            sys.exit(f"{program} {profile}: output differs between chains and loops")
        found[program][profile] = runs
        print(program, profile, "done", flush=True)
(WORK / "speed.json").write_text(json.dumps(found))
