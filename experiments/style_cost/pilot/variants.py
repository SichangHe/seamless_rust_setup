"""Make the variants of a subject: `variants.py SUBJECT PLACES_JSON STYLE_COST OUT`.

SUBJECT is a Git checkout at the commit PLACES_JSON was found on. Writes OUT/variants/NAME/
(sources without `.git`, so the build stamp is fixed) and OUT/edits.json, the functions every
variant gets the same edit in. Placebos change no meaning: `rename`, `reorder` of top-level
functions, which leave the codegen units as they were (see `mono.sh`), and `moved`, functions
wrapped each in a child module, which changes what shares a unit.
"""

import json, random, re, shutil, subprocess, sys
from pathlib import Path

SUBJECT, PLACES, TOOL, OUT = (Path(a).resolve() for a in sys.argv[1:])
N_PICKS, PICK_SIZE, N_MOVINGS, N_EDITS, N_RENAMED, N_MOVED = 5, 100, 4, 20, 150, 40
FN = re.compile(r"^(pub(?:\([a-z]+\))? )?(async )?fn (\w+)", re.M)
places = json.loads(PLACES.read_text())


def sources(root):
    return sorted((root / "src").rglob("*.rs"))


def blocks(text):
    """Top-level functions as (start, end, match), with the comments and attributes above."""
    found = []
    for m in FN.finditer(text):
        start = m.start()
        while start:
            above = text.rfind("\n", 0, start - 1) + 1
            if not text[above:start].startswith(("//", "#[")):
                break
            start = above
        line_end = text.index("\n", m.start())
        if text[m.start() : line_end].rstrip().endswith("}"):
            end = line_end + 1
        else:
            close = text.find("\n}\n", m.start())
            if close < 0:
                continue
            end = close + 3
        found.append((start, end, m))
    return found


def copy(name):
    to = OUT / "variants" / name
    shutil.rmtree(to, ignore_errors=True)
    shutil.copytree(SUBJECT, to, ignore=shutil.ignore_patterns(".git", "target"))
    return to


def edit_targets():
    """Half functions with a convertible place inside, half without, none in test modules."""
    with_habit, without = [], []
    for path in sources(SUBJECT):
        text, file = path.read_text(), str(path.relative_to(SUBJECT))
        if path.name == "tests.rs":
            continue
        cut = text.find("#[cfg(test)]\nmod ")
        names = [m[3] for _, _, m in blocks(text)]
        for start, end, m in blocks(text):
            if (cut >= 0 and start > cut) or names.count(m[3]) > 1 or m[3] == "main":
                continue
            lo, hi = (len(text[:i].encode()) for i in (m.start(), end))
            inside = any(
                p["file"] == file and "Ok" in p["rewrite"] and lo <= p["lo"] < hi
                for p in places
            )
            (with_habit if inside else without).append((file, m[3]))
    rng = random.Random(1)
    half = N_EDITS // 2
    return rng.sample(with_habit, half) + rng.sample(without, half)


def builds(root):
    target = OUT / "check_target"
    done = subprocess.run(
        ["cargo", "+1.101.0", "check", "-q", "--all-targets", "--message-format=json"],
        cwd=root, env={**__import__("os").environ, "CARGO_TARGET_DIR": str(target)},
        capture_output=True, text=True,
    )
    broken = []
    for line in done.stdout.splitlines():
        message = json.loads(line).get("message")
        if message and message["level"] == "error":
            broken.append(message["rendered"])
    if done.returncode and not broken:
        sys.exit(done.stderr)
    return broken


def rename(root, seed, keep):
    """Change the first letter of private functions, keeping their lengths."""
    texts = {p: p.read_text() for p in sources(root)}
    whole = "\n".join(texts.values())
    defined = re.findall(r"\bfn (\w+)", whole)
    names = sorted(
        {
            m[3]
            for t in texts.values()
            for _, _, m in blocks(t)
            if "_" in m[3] and defined.count(m[3]) == 1 and m[3] not in keep
            and "q" + m[3][1:] not in whole
            # Only used as a call or definition: not also a field, variable or string.
            and len(re.findall(rf"\b{m[3]}\b", whole))
            == len(re.findall(rf"(?<![.\"]){'\\b'}{m[3]}\(", whole))
        }
    )
    chosen = random.Random(seed).sample(names, min(N_RENAMED, len(names)))
    pattern = re.compile(rf"\b({'|'.join(chosen)})\b")
    for path, text in texts.items():
        path.write_text(pattern.sub(lambda m: "q" + m[1][1:], text))
    return len(chosen)


def reorder(root, seed):
    rng, n = random.Random(seed), 0
    for path in sources(root):
        text = path.read_text()
        spans = blocks(text)
        order = [text[a:b] for a, b, _ in spans]
        rng.shuffle(order)
        for (a, b, _), block in reversed(list(zip(spans, order))):
            text = text[:a] + block + text[b:]
        path.write_text(text)
        n += len(spans)
    return n


def move(root, seed):
    """Wrap functions each in a child module; drop those that then fail to compile."""
    every = [
        (p.relative_to(root), m[3])
        for p in sources(root)
        for _, _, m in blocks(p.read_text())
        if m[3] != "main" and p.name != "tests.rs"
    ]
    chosen = random.Random(seed).sample(every, 3 * N_MOVED)
    originals = {p: p.read_text() for p in sources(root)}

    def write(selected):
        for path, text in originals.items():
            for a, b, m in reversed(blocks(text)):
                key = (path.relative_to(root), m[3])
                if key not in selected:
                    continue
                name, vis = m[3], m[1] or ""
                body = text[a:b]
                if not vis:
                    at = m.start() - a
                    body = body[:at] + "pub(super) " + body[at:]
                text = (
                    text[:a] + f"mod sc_moved_{name} {{\nuse super::*;\n{body}}}\n"
                    f"{vis}use sc_moved_{name}::{name};\n" + text[b:]
                )
            path.write_text(text)

    selected = chosen[:]
    for _ in range(8):
        write(set(selected[:N_MOVED]))
        errors = builds(root)
        if not errors:
            return len(selected[:N_MOVED])
        text = "".join(errors)
        bad = [k for k in selected[:N_MOVED] if re.search(rf"\b{k[1]}\b", text)]
        if not bad:
            sys.exit(text[:4000])
        selected = [k for k in selected if k not in bad]
    sys.exit("moved placebo still fails:\n" + "".join(errors)[:4000])


def apply(root, *choice):
    done = subprocess.run(
        [TOOL, "apply", PLACES, root, *choice], check=True, capture_output=True, text=True
    )
    return len(done.stdout.split())


OUT.mkdir(parents=True, exist_ok=True)
edits = edit_targets()
(OUT / "edits.json").write_text(json.dumps(edits))
keep = {name for _, name in edits}
n_places = sum("Ok" in p["rewrite"] for p in places)
shutil.rmtree(OUT / "variants", ignore_errors=True)
made = {"original": 0}
copy("original")
made["all"] = apply(copy("all"), "all")
for seed in range(1, N_PICKS + 1):
    made[f"pick{seed}"] = apply(copy(f"pick{seed}"), "fraction", str(PICK_SIZE / n_places), str(seed))
made["rename1"] = rename(copy("rename1"), 1, keep)
made["reorder1"] = reorder(copy("reorder1"), 1)
for seed in range(1, N_MOVINGS + 1):
    made[f"moved{seed}"] = move(copy(f"moved{seed}"), seed)
for name, n in made.items():
    errors = builds(OUT / "variants" / name)
    print(name, n, "FAILS" if errors else "compiles")
    if errors:
        print("".join(errors)[:3000])
