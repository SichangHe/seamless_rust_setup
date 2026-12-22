#!/bin/bash
# Usage: measure.sh ROOT PROJECT...
# Cold dev build of each ROOT/src/PROJECT, one at a time; all writes stay under ROOT, which must be tmpfs.
# Output per project in ROOT/out/PROJECT: timings.html, build.log, time.txt, size.txt.
# Limits: N_JOBS jobs, nice 19, 15 min per build; refuses to start a build when ROOT holds over 40 GiB.
set -u
root="$1"; shift
[ "$(stat -f -c %T "$root")" = tmpfs ] || { echo "error: $root is not tmpfs" >&2; exit 1; }
export CARGO_HOME="$root/cargo_home" CARGO_BUILD_JOBS="${N_JOBS:-8}" CARGO_INCREMENTAL=1 TMPDIR="$root/tmp"
mkdir -p "$CARGO_HOME" "$TMPDIR"
for p in "$@"; do
    [ "$(du -sm "$root" | cut -f1)" -lt 40960 ] || { echo "error: $root is over 40 GiB" >&2; exit 1; }
    out="$root/out/$p"; mkdir -p "$out"
    cd "$root/src/$p" || exit 1
    timeout 300 cargo fetch >"$out/fetch.log" 2>&1 || { echo "$p: fetch failed"; tail -5 "$out/fetch.log"; continue; }
    export CARGO_TARGET_DIR="$root/target/$p"
    /usr/bin/time -f '%e s wall, %U s user, %S s sys, %M KiB peak' -o "$out/time.txt" \
        nice -n 19 timeout 900 cargo build --offline --timings >"$out/build.log" 2>&1
    status=$?
    cp "$CARGO_TARGET_DIR"/cargo-timings/cargo-timing.html "$out/timings.html" 2>/dev/null
    du -sm "$CARGO_TARGET_DIR" | cut -f1 >"$out/size.txt"
    echo "$p: exit $status; $(tail -1 "$out/time.txt"); target $(cat "$out/size.txt") MiB"
    [ $status = 0 ] || grep -m5 -A6 '^error' "$out/build.log"
done
