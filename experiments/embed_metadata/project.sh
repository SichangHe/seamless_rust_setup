#!/bin/bash
# project.sh SETUP_FOLDER SOURCE_COPY CORES [EDIT_FILE]: build one project with metadata in libraries (off) and without (on); compare; run its tests with it on.
# Needs a setup folder with wrapper.patch applied (withdrawn, see docs/build-dir-size.md).
# (authored by agents) SOURCE_COPY gets edited; build dirs go beside it. EDIT_FILE: Rust file that gets a new function per edit; without it, src/lib.rs or src/main.rs.
# Resources: the given cores at lowest priority, 1 to 3 minutes, up to 6 GB beside SOURCE_COPY. No shared cache.
set -uo pipefail
setup=$(cd "$1" && pwd); src=$(cd "$2" && pwd); cores=$3; edit=${4:-}
taskset -cp "$cores" $$ >/dev/null; renice -n 19 $$ >/dev/null
w=$src.work; mkdir -p "$w/home"
cp "$setup/rustc-wrapper" "$setup/rustdoc" "$w/home/"; printf '#!/bin/sh\n' >"$w/home/gc"; chmod +x "$w/home/gc"
cd "$src"
if [ -z "$edit" ]; then for f in src/lib.rs src/main.rs; do [ -f $f ] && { edit=$f; break; }; done; fi
export KACHE_DISABLED=1 CARGO_TERM_COLOR=never CARGO_BUILD_JOBS=8 CARGO_BUILD_RUSTC_WRAPPER=$w/home/rustc-wrapper CARGO_BUILD_RUSTDOC=$w/home/rustdoc
name=$(basename "$src")
use() { # off|on
    export CARGO_BUILD_BUILD_DIR=$w/$1 CARGO_TARGET_DIR=$w/target_$1
    if [ "$1" = off ]; then export SEAMLESS_RUST_EMBED_METADATA=1; else unset SEAMLESS_RUST_EMBED_METADATA; fi
}
now() { date +%s%N; }
cargo fetch -q # a project without lock file gets one here, the same for both
for v in off on; do
    use $v; s=$(now)
    cargo build >"$w/$v.log" 2>&1 || { echo "$name FAIL build $v"; grep -m5 -A8 '^error' "$w/$v.log"; }
    echo "$name $v first $((($(now) - s) / 1000000)) ms, $(du -sm "$w/$v" | cut -f1) MB"
done
# 1 unmeasured edit, then 9 pairs, alternating which goes first
for i in 0 1 2 3 4 5 6 7 8 9; do
    order="off on"; [ $((i % 2)) = 0 ] || order="on off"
    echo "pub fn embed_edit_$i() -> u32 { $i }" >>"$edit"
    for v in $order; do
        use $v; s=$(now); cargo build >"$w/$v.log" 2>&1 || echo "$name FAIL edit $v"
        [ $i = 0 ] || echo "$((($(now) - s) / 1000000))" >>"$w/edits_$v"
    done
done
for v in off on; do echo "$name $v edit ms: $(sort -n "$w/edits_$v" | tr '\n' ' ') median $(sort -n "$w/edits_$v" | sed -n 5p)"; done
git checkout -q -- "$edit" 2>/dev/null
for v in on off; do
    use $v; s=$(now); timeout 400 cargo test --no-fail-fast >"$w/test_$v.log" 2>&1; e=$?
    echo "$name $v tests exit=$e $((($(now) - s) / 1000000)) ms: $(grep '^test result' "$w/test_$v.log" | awk '{p+=$4; f+=$6} END {print p" passed, "f" failed"}'), build dir $(du -sm "$w/$v" | cut -f1) MB"
    grep -E '^test .* FAILED$' "$w/test_$v.log" | sort >"$w/failed_$v"; [ $e = 0 ] || { grep -m3 -A6 '^error' "$w/test_$v.log"; head -5 "$w/failed_$v"; }
done
cmp -s "$w/failed_on" "$w/failed_off" && echo "$name same failures on and off: $(wc -l <"$w/failed_on")"
