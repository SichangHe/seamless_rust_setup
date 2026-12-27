#!/bin/sh
# How the compiler divides each variant into codegen units: `mono.sh OUT`, OUT from `variants.py`.
# Prints, per variant: codegen units, items placed, and units whose item count `original` has no match for.
set -eu
for name in original all pick1 rename1 reorder1 moved1 moved2 moved3 moved4; do
    CARGO_TARGET_DIR="$1/mono_target" cargo +1.101.0 clean -q -p amh --manifest-path "$1/variants/$name/Cargo.toml" 2>/dev/null || :
    (cd "$1/variants/$name" && RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$1/mono_target" cargo +1.101.0 rustc -q --bin amh -- -Zprint-mono-items=yes -Awarnings) |
        awk '/^MONO_ITEM/ { at = index($0, "@@ "); n = split(substr($0, at + 3), units, " "); for (i = 1; i <= n; i++) { sub(/\[.*/, "", units[i]); print units[i] } }' |
        sort | uniq -c | awk '{ print $1 }' | sort -n >"$1/mono_$name"
    echo "$name units $(wc -l <"$1/mono_$name") items $(awk '{ s += $1 } END { print s }' "$1/mono_$name") unmatched $(diff "$1/mono_original" "$1/mono_$name" | grep -c '^>')"
done
