#!/bin/bash
# Usage: measure.sh ROOT TOOLCHAIN_BIN   (ROOT on tmpfs with src/amh, src/mdbook_ls and a filled ch/ as CARGO_HOME)
# Debug information levels compared: full (Cargo's default), lines (setup/config.toml), none.
# Cold builds run together (sizes are exact, their times are not used); then 3 edit rebuilds each, one at a time.
set -u
R="$1"; export PATH="$2:$PATH" CARGO_HOME="$R/ch" TMPDIR="$R/tmp" CARGO_NET_OFFLINE=true CARGO_TERM_COLOR=never
declare -A flags=(
    [full]=''
    [lines]='--config profile.dev.debug="line-tables-only" --config profile.dev.split-debuginfo="unpacked" --config profile.dev.package."*".debug=false'
    [none]='--config profile.dev.debug=false')
declare -A edit=([amh]=src/main.rs [mdbook_ls]=mdbook_incremental_preview/src/lib.rs)
declare -A bin=([amh]=amh [mdbook_ls]=mdbook-ls)
build() { nice -n 19 timeout 90 cargo build -q -j "$3" --target-dir "$R/t/$1/$2" ${flags[$2]} >"$R/$1.$2.log" 2>&1 || echo "FAILED $1 $2"; }
for p in amh mdbook_ls; do for v in full lines none; do (cd "$R/src/$p" && build $p $v 5) & done; done; wait
for p in amh mdbook_ls; do
    cd "$R/src/$p" || exit 1
    declare -A times=()
    for i in 1 2 3; do
        echo "#[allow(dead_code)] fn debug_info_probe_$i() -> u32 { $i }" >>"${edit[$p]}"
        for v in full lines none; do
            s=$(date +%s%N); build $p $v 8; times[$v]+=" $((($(date +%s%N) - s) / 1000000))"
        done
    done
    for v in full lines none; do
        echo "$p $v: target $(du -sm "$R/t/$p/$v" | cut -f1) MiB, program $(du -m "$R/t/$p/$v/debug/${bin[$p]}" | cut -f1) MiB, edits ms:${times[$v]}"
    done
done
mkdir -p "$R/src/crash/src"; cd "$R/src/crash" || exit 1
printf '[package]\nname = "crash"\nversion = "0.1.0"\nedition = "2021"\n' >Cargo.toml
printf 'fn inner(n: usize) -> u8 {\n    vec![1u8, 2][n]\n}\nfn main() {\n    println!("{}", inner(5));\n}\n' >src/main.rs
for v in lines none; do build crash $v 2; echo "-- crash with $v"; RUST_BACKTRACE=1 "$R/t/crash/$v/debug/crash" 2>&1 | grep -A1 -E 'panicked|crash::'; done
