#!/bin/bash
# Usage: fewer_generics.sh ORIGINAL_COPY CHANGED_COPY [REPEATS]
# Times `cargo build` and `cargo check` of amh's own crate (dependencies already built): in full, after adding an
# unused function, and after changing one line of a used one. Alternates the copies; prints median, min and max.
# Source edits are undone at exit. Targets go to CHANGED_COPY/../t_time (deleted at exit). Needs $R/scripts/env.sh.
set -eu
. "${R:-/dev/shm/rcc}/scripts/env.sh"
orig=$(realpath "$1") new=$(realpath "$2") n=${3:-5}
work=$(dirname "$new")/t_time
mkdir -p "$work"
for c in "$orig" "$new"; do cp "$c/src/view.rs" "$work/view.$(basename "$c")"; cp "$c/src/quota_pace.rs" "$work/pace.$(basename "$c")"; done
restore() {
    for c in "$orig" "$new"; do cp "$work/view.$(basename "$c")" "$c/src/view.rs"; cp "$work/pace.$(basename "$c")" "$c/src/quota_pace.rs"; done
    rm -rf "$work"
}
trap restore EXIT
export LIMIT_S=60
cargo_in() { (cd "$1" && CARGO_TARGET_DIR="$work/$2_$(basename "$1")" low cargo "$2" --offline -q); }
timed() { # COPY build|check LABEL
    local TIMEFORMAT='%R %U %S' t
    t=$({ time cargo_in "$1" "$2" >"$work/log" 2>&1; } 2>&1) || { cat "$work/log"; exit 1; }
    echo "$(basename "$1") $2 $3 $t" >>"$work/times"
}
full() { rm -rf "$work/$2_$(basename "$1")/debug/incremental"; touch "$1/src/main.rs"; timed "$1" "$2" full; }
for c in "$orig" "$new"; do
    sed -i '/^fn agent_id(who: &str).*{$/a\    std::hint::black_box(0u32);' "$c/src/view.rs"
    grep -q 'black_box(0u32)' "$c/src/view.rs"
    cargo_in "$c" build; cargo_in "$c" check
done
for i in $(seq "$n"); do
    pair=("$orig" "$new"); ((i % 2)) || pair=("$new" "$orig")
    for c in "${pair[@]}"; do
        while awk '{exit !($1 > 45)}' /proc/loadavg; do sleep 20; done
        full "$c" build; full "$c" check
        echo "#[allow(dead_code)] fn build_cost_probe_$i(x: u32) -> u32 { x + $i }" >>"$c/src/quota_pace.rs"
        timed "$c" build unused_fn; timed "$c" check unused_fn
        sed -i "s/black_box([0-9]*u32)/black_box(${i}u32)/" "$c/src/view.rs"
        timed "$c" build used_line; timed "$c" check used_line
    done
done
echo "load: $(cut -d' ' -f1-3 /proc/loadavg)"
python3 -I - "$work/times" <<'PY'
import statistics, sys
rows = {}
for line in open(sys.argv[1]):
    copy, cmd, what, wall, user, system = line.split()
    rows.setdefault((cmd, what, copy), []).append((float(wall), float(user) + float(system)))
for key, values in sorted(rows.items()):
    wall, cpu = zip(*values)
    print(*key, f"wall {statistics.median(wall):.2f} s [{min(wall):.2f}-{max(wall):.2f}]",
          f"cpu {statistics.median(cpu):.2f} s [{min(cpu):.2f}-{max(cpu):.2f}]", sep="  ")
PY
for c in "$orig" "$new"; do
    bin="$work/build_$(basename "$c")/debug/amh"
    cp "$bin" "$work/stripped"; strip "$work/stripped"
    echo "$(basename "$c") binary $(stat -c %s "$bin") bytes, stripped $(stat -c %s "$work/stripped") bytes"
done
