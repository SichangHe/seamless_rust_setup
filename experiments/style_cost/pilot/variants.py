"""Make the variants of a subject: `variants.py SUBJECT PLACES_JSON STYLE_COST OUT`.

SUBJECT is a Git checkout at the commit PLACES_JSON was found on. Writes OUT/variants/NAME/
(sources without `.git`, so the build stamp is fixed) and OUT/edits.json, the functions every
variant gets the same edit in. Placebos change no meaning: `rename`, `reorder` of top-level
functions, which leave the codegen units as they were (see `mono.sh`), and `moved`, functions
wrapped each in a child module, which changes what shares a unit.
"""

import json, random, re, shutil, subprocess, sys
from pathlib import Path

N_PICKS, PICK_SIZE, N_MOVINGS, N_EDITS, N_RENAMED, N_MOVED = 5, 100, 4, 20, 150, 40
FN = re.compile(r"^(pub(?:\([a-z]+\))? )?(async )?fn (\w+)", re.M)


def sources(root):
    return sorted((root / "src").rglob("*.rs"))


# Comments, string and character literals, whose braces do not count, and braces.
BRACES = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\bb?r(#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\[^']+|\\'|[^\\'])'|[{}]""", re.S
)


def closing(text, at):
    """The end of the line that closes the first brace after `at`."""
    depth = 0
    for token in BRACES.finditer(text, at):
        depth += {"{": 1, "}": -1}.get(token[0], 0)
        if token[0] == "}" and depth == 0:
            return text.index("\n", token.start()) + 1
    sys.exit(f"unclosed function: {text[at:at + 80]}")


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
        end = closing(text, m.start())
        found.append((start, end, m))
    return found


def copy(subject, out, name):
    to = out / "variants" / name
    shutil.rmtree(to, ignore_errors=True)
    shutil.copytree(subject, to, ignore=shutil.ignore_patterns(".git", "target"))
    return to


def edit_targets(subject, places, n=N_EDITS, seed=1):
    """Half functions with a convertible place inside, half without, none in test modules."""
    with_habit, without = [], []
    for path in sources(subject):
        text, file = path.read_text(), str(path.relative_to(subject))
        # A binary's own file is not built by `test` when the program has `test = false`.
        if path.name == "tests.rs" or "bin" in path.parts[len(subject.parts) :]:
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
    rng = random.Random(seed)
    half = n // 2
    return rng.sample(with_habit, half) + rng.sample(without, half)


def builds(root, target):
    done = subprocess.run(
        ["cargo", "check", "-q", "--all-targets", "--message-format=json"],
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


def wrap(root, originals, selected):
    """Rewrite `originals`, the sources of `root`, with each `selected` function in a child module."""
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


def enclosing(root, path, line):
    """The wrapped function whose child module holds `line` of `path`, if any."""
    if not (root / path).is_file():
        return None
    above = "\n".join((root / path).read_text().split("\n")[:line])
    opened = re.findall(r"^mod sc_moved_(\w+) \{", above, re.M)
    if opened and f"use sc_moved_{opened[-1]}::" not in above:
        return Path(path), opened[-1]
    return None


def move(seed, target, *roots):
    """Wrap the same functions of every tree in child modules; return them. Functions that then
    fail to compile in some tree are dropped from all."""
    originals = [{p: p.read_text() for p in sources(root)} for root in roots]
    every = [
        (p.relative_to(roots[0]), m[3])
        for p, text in originals[0].items()
        for a, b, m in blocks(text)
        # A path relative to the module would name something else from the child module.
        if m[3] != "main" and p.name != "tests.rs" and not re.search(r"\b(super|self)::", text[a:b])
    ]
    selected = random.Random(seed).sample(every, min(3 * N_MOVED, len(every)))
    for _ in range(12):
        chosen = selected[:N_MOVED]
        errors = []
        for root, texts in zip(roots, originals):
            wrap(root, texts, set(chosen))
            errors = builds(root, target)
            if errors:
                break
        if not errors:
            return chosen
        text = "".join(errors)
        inside = {enclosing(root, path, int(line)) for path, line in re.findall(r"--> ([^:]+):(\d+):", text)}
        bad = [k for k in chosen if k in inside or re.search(rf"\b{k[1]}\b", text)]
        if not bad:
            sys.exit(text[:4000])
        selected = [k for k in selected if k not in bad]
    sys.exit("moved functions still fail:\n" + "".join(errors)[:4000])


def apply(tool, places, root, *choice):
    done = subprocess.run(
        [tool, "apply", places, root, *choice], check=True, capture_output=True, text=True
    )
    return len(done.stdout.split())


def main():
    subject, places_json, tool, out = (Path(a).resolve() for a in sys.argv[1:])
    places = json.loads(places_json.read_text())
    out.mkdir(parents=True, exist_ok=True)
    edits = edit_targets(subject, places)
    (out / "edits.json").write_text(json.dumps(edits))
    keep = {name for _, name in edits}
    n_places = sum("Ok" in p["rewrite"] for p in places)
    shutil.rmtree(out / "variants", ignore_errors=True)
    check = out / "check_target"
    made = {"original": 0}
    copy(subject, out, "original")
    made["all"] = apply(tool, places_json, copy(subject, out, "all"), "all")
    for seed in range(1, N_PICKS + 1):
        root = copy(subject, out, f"pick{seed}")
        made[f"pick{seed}"] = apply(tool, places_json, root, "fraction", str(PICK_SIZE / n_places), str(seed))
    made["rename1"] = rename(copy(subject, out, "rename1"), 1, keep)
    made["reorder1"] = reorder(copy(subject, out, "reorder1"), 1)
    for seed in range(1, N_MOVINGS + 1):
        made[f"moved{seed}"] = len(move(seed, check, copy(subject, out, f"moved{seed}")))
    for name, n in made.items():
        errors = builds(out / "variants" / name, check)
        print(name, n, "FAILS" if errors else "compiles")
        if errors:
            print("".join(errors)[:3000])


if __name__ == "__main__":
    main()
