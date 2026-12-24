#!/bin/bash
# Vendor only the code we use, approximated: empty all functions of the dependencies that no program of the build contains.
# Usage: stub_unused.sh prep PROJECT   make $R/v/PROJECT (sources), vendor_all (as published) and vendor_used (emptied)
#        stub_unused.sh stub PROJECT   only redo vendor_used
#        stub_unused.sh time PROJECT   first builds with both, alternating, 2 rounds
#        stub_unused.sh test PROJECT vendor_all|vendor_used [ARG...]   run the tests
. "$(dirname "$0")/env.sh"
s=$(dirname "$(realpath "$0")") what=$1 p=$2 d=$R/v/$2; shift 2
use() { # Cargo's own replacement of registries and Git sources, pointing at the chosen folder
    sed "s|^directory = .*|directory = \"$d/$1\"|" "$d/vendor.toml" | cat "$d/own.toml" - >"$d/src/.cargo/config.toml"
}
case $what in
prep)
    rm -rf "$d"; mkdir -p "$d"; cp -r "$R/src/$p" "$d/src"; mkdir -p "$d/src/.cargo"; touch "$d/src/.cargo/config.toml"; cp "$d/src/.cargo/config.toml" "$d/own.toml"
    cd "$d/src" && low cargo vendor "$d/vendor_all" >"$d/vendor.toml" 2>"$d/vendor.log" || exit
    # Cargo compares files with these checksums; an empty list switches that off.
    for f in "$d"/vendor_all/*/.cargo-checksum.json; do sed -i 's/"files":{[^}]*}/"files":{}/' "$f"; done
    use vendor_all; export CARGO_TARGET_DIR=$d/t
    lines=(--config 'profile.dev.package."*".debug="line-tables-only"' --config 'profile.dev.split-debuginfo="off"' --config 'profile.dev.build-override.debug="line-tables-only"'
        --config 'profile.test.debug="line-tables-only"' --config 'profile.test.opt-level=0')
    low cargo build -q --offline --workspace --bins --tests "${lines[@]}" || exit
    python3 "$s/used_lines.py" "$d/t" "$d/vendor_all" >"$d/used" || exit
    [ -s "$d/vendor.toml" ] && [ "$(wc -l <"$d/used")" -gt 99 ] || { echo "no used functions found"; exit 1; }; rm -rf "$d/t"
    ;&
stub)
    (cd "$s/stub_unused" && CARGO_TARGET_DIR=$R/t_stub low cargo build -q --release) || exit
    rm -rf "$d/vendor_used"; cp -r "$d/vendor_all" "$d/vendor_used"; "$R/t_stub/release/stub-unused" "$d/vendor_used" "$d/used"
    ;;
time)
    cd "$d/src" || exit
    for round in 1 2; do for v in vendor_all vendor_used; do
        use $v; export CARGO_TARGET_DIR=$d/t; rm -rf "$d/t"
        /usr/bin/time -f "$p $v first build %e s, %U cpu-s" nice -n 19 ionice -c3 timeout 300 cargo build -q --offline --timings 2>&1 | tail -20
        echo "$p $v $(du -sm "$d/t" | cut -f1) MiB, load $(cut -d' ' -f1 /proc/loadavg)"
        cp "$d/t/cargo-timings/cargo-timing.html" "$R/out/${p}_${v}_$round.html"
    done; done
    rm -rf "$d/t"
    ;;
test)
    v=$1; shift; mkdir -p "$d/home"; cd "$d/src" && use "$v" && HOME=$d/home CARGO_TARGET_DIR=$d/t_$v low cargo test --offline "$@" 2>&1 | grep -E '^test result|FAILED|panicked|^error' | head -30
    ;;
esac
