#!/bin/bash
# Usage: own_crate.sh ROOT PROJECT FILE CARGO_ARGS...   (run measure.sh on PROJECT first)
# Compiles only PROJECT's own crate, dependencies reused: twice in full, then twice after appending a
# used-nowhere function to FILE. Prints compiler passes; writes macro-stats and mono-stats to ROOT/out/PROJECT.
# RUSTC_BOOTSTRAP allows the -Z reporting flags on a release compiler.
set -u
root="$1" p="$2" file="$3"; shift 3
export CARGO_HOME="$root/cargo_home" CARGO_BUILD_JOBS="${N_JOBS:-8}" CARGO_INCREMENTAL=1 TMPDIR="$root/tmp"
export CARGO_TARGET_DIR="$root/target/$p" RUSTC_BOOTSTRAP=1
out="$root/out/$p"; mkdir -p "$out"; cd "$root/src/$p" || exit 1
cp "$file" "$TMPDIR/$p.orig"; trap 'cp "$TMPDIR/$p.orig" "$file"' EXIT
build() { nice -n 19 timeout 300 cargo rustc --offline "$@" >"$out/passes.log" 2>&1 || { echo "failed"; grep -m3 -A5 '^error' "$out/passes.log"; exit 1; }; }
passes() {
    echo "-- $p $1"
    grep -E '	(macro_expand_crate|type_check_crate|MIR_borrow_checking|codegen_crate|LLVM_passes|link|link_binary|total)$|	(monomorphization_collector_graph_walk|finish_ongoing_codegen|generate_crate_metadata)$' "$out/passes.log" |
        awk '{print "   " $2, $NF}' | tr -s ' '
}
for run in 1 2; do
    rm -rf "$CARGO_TARGET_DIR"/debug/incremental
    build "$@" -- -Ztime-passes --cfg "full$run"; passes "full compile $run"
done
for run in 1 2; do
    echo "#[allow(dead_code)] pub fn build_cost_probe_$run(x: u32) -> u32 { x + $run }" >>"$file"
    build "$@" -- -Ztime-passes --cfg "full2"; passes "small edit $run"
done
build "$@" -- -Zmacro-stats --cfg macrostats; cp "$out/passes.log" "$out/macro_stats.txt"
mkdir -p "$out/mono"; build "$@" -- -Zdump-mono-stats="$out/mono" -Zdump-mono-stats-format=json --cfg monostats
