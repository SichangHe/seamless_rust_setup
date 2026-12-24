#!/bin/bash
# Times TeamTypeV's own crate before and after replacing procedural macros by checked-in code, alternating.
# Usage: no_proc_macros.sh WORK, with copies WORK/orig and WORK/new (WORK/new made by
# `gen_impls.py WORK/orig WORK/new` after `cp -a WORK/orig WORK/new`). Needs $R/scripts/env.sh; dependencies may
# be built by this script. Edits are undone at the end. N=repeats, default 5. Prints milliseconds and load.
set -eu
R=${R:-/dev/shm/rcc}
. "$R/scripts/env.sh"
work=$(realpath "$1") n=${N:-5}
export TMPDIR=$work/tmp LIMIT_S=600
mkdir -p "$TMPDIR"
lib=crates/teamtype/src/lib.rs
used=crates/teamtype/src/wormhole.rs # a warning's text in a function that `share` calls
build() { (cd "$work/$1" && CARGO_TARGET_DIR=$work/t_$1 low cargo build --offline -q -p teamtypev >"$work/out/build_$1.log" 2>&1) || { tail -20 "$work/out/build_$1.log"; exit 1; }; }
timed() {
    local load start
    load=$(cut -d' ' -f1 /proc/loadavg) start=$(date +%s%N)
    build "$1"
    echo "$1 $2 $((($(date +%s%N) - start) / 1000000)) $load"
}
mkdir -p "$work/out"
restore() { for v in orig new; do for f in $lib $used; do cp "$TMPDIR/$v.$(basename $f)" "$work/$v/$f"; done; done; }
for v in orig new; do for f in $lib $used; do cp "$work/$v/$f" "$TMPDIR/$v.$(basename $f)"; done; build $v; done
trap restore EXIT
results=$work/out/times.txt
: >"$results"
for i in $(seq "$n"); do
    for v in orig new; do
        (cd "$work/$v" && CARGO_TARGET_DIR=$work/t_$v cargo clean -q --offline -p teamtypev)
        timed $v full | tee -a "$results"
    done
done
for v in orig new; do build $v; done
for i in $(seq "$n"); do
    for v in orig new; do
        echo "#[allow(dead_code)] pub fn build_cost_probe_$i(x: u32) -> u32 { x + $i }" >>"$work/$v/$lib"
        timed $v unused_fn | tee -a "$results"
    done
done
for i in $(seq "$n"); do
    for v in orig new; do
        grep -q 'but it did not work' "$work/$v/$used"
        sed -i "s/but it did not work[ 0-9]*;/but it did not work $i;/" "$work/$v/$used"
        timed $v used_line | tee -a "$results"
    done
done
python3 -I - "$results" <<'PY'
import statistics, sys
rows = [line.split() for line in open(sys.argv[1])]
for kind in ["full", "unused_fn", "used_line"]:
    for v in ["orig", "new"]:
        t = [int(r[2]) for r in rows if r[:2] == [v, kind]]
        print(f"{kind:10} {v:5} median {statistics.median(t):6.0f} ms  range {min(t)}-{max(t)}")
PY
