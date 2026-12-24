#!/bin/bash
# After `cargo build --timings` of PROJECT into $R/t_PROJECT: used code per library, and the build replayed without macros.
# Usage: analyze.sh PROJECT PROGRAM [CRATE...]
. "$(dirname "$0")/env.sh"
p=$1 program=$2; shift 2
s=$R/scripts t=$R/t_$p
cd "$R/src/$p" && CARGO_TARGET_DIR=$t RUSTC_BOOTSTRAP=1 cargo build --unit-graph -Zunstable-options >"$R/out/graph_$p.json"
python3 "$s/used_code.py" "$t" "$t/debug/$program" "$R/out/graph_$p.json" >"$R/out/used_$p.txt" &
python3 "$s/whatif.py" "$R/out/graph_$p.json" "$t/cargo-timings/cargo-timing.html" "$CARGO_BUILD_JOBS" "$@" >"$R/out/whatif_$p.txt" 2>&1
wait
cat "$R/out/whatif_$p.txt" "$R/out/used_$p.txt"
