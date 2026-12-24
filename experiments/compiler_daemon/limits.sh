#!/bin/bash
# Usage: limits.sh PROJECT_DIR FILE CARGO_RUSTC_ARGS...   How long does a rebuild after an edit take, and what does rustc spend it on?
# $RC: a nightly toolchain's bin folder; $OUT: folder for build files and profiles. PROJECT_DIR is a private copy; FILE gets edited 6 times.
# Edits 1-3 are timed without the profiler, 4-6 with it (its overhead must not count as compile time).
set -u
cd "$1" || exit 1; file=$2; shift 2; name=$(basename "$PWD")${TAG:-}
export PATH=$RC:$PATH RUSTC=$RC/rustc CARGO_BUILD_BUILD_DIR=$OUT/b_$name CARGO_TARGET_DIR=$OUT/t_$name RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= CARGO_TERM_COLOR=never CARGO_BUILD_JOBS=8
prof=$OUT/prof_$name; rm -rf "$prof"; mkdir -p "$prof"
edit() {
    python3 -I - "$1" "$file" <<'P'
import re, sys
i, path = int(sys.argv[1]), sys.argv[2]
text = open(path).read()
fns = [m for m in re.finditer(r"\n(?:    )?(?:pub(?:\([a-z]+\))? )?fn \w+\([^{;]*\{\n", text)]
m = fns[(i * 2 + 8) % len(fns)]
open(path, "w").write(text[:m.end()] + f'        if std::env::args().count() == {5000 + i} {{ println!("{i}"); }}\n' + text[m.end():])
P
}
run() { local s=$(date +%s%N); nice -n 19 cargo rustc --offline "$@" > "$OUT/log_$name" 2>&1 || { echo "$name FAILED"; grep -A8 '^error' "$OUT/log_$name" | head -20; exit 1; }; echo $((($(date +%s%N) - s) / 1000000)); }
echo "$name first build $(run "$@") ms, load $(cut -d' ' -f1 /proc/loadavg)"
for i in 1 2 3; do edit $i; echo "$name edit $i: $(run "$@") ms"; done
echo "$name nothing changed: $(run "$@") ms"
# The same arguments every time: Cargo starts a new incremental cache when they change. The first of these builds fills it.
for i in 4 5 6 7; do
    edit $i
    echo "$name edit $i with profiler: $(run "$@" -- -Zself-profile="$prof" -Zself-profile-events=default) ms"
    [ $i = 4 ] && rm -f "$prof"/*
done
