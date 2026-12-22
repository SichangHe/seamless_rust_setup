#!/bin/bash
# Usage: fixes.sh ROOT [variants]   (`variants`: after make_variants.sh, build only its copies; after measure.sh; same limits, one build at a time, targets deleted after each)
# Cold dev builds, two rounds: `default` profile vs `setup` (the profile from setup/config.toml), and for
# teamtypev also `nocdylib` / `setup_nocdylib` (shared-library outputs removed from teamtypev, iroh, iroh-relay).
# Appends "project variant seconds user_seconds target_MiB" lines to ROOT/out/fixes.tsv.
set -u
root="$1"
export CARGO_HOME="$root/cargo_home" CARGO_BUILD_JOBS="${N_JOBS:-8}" CARGO_INCREMENTAL=1 TMPDIR="$root/tmp" RUSTUP_TOOLCHAIN=1.100.1
setup=(--config 'profile.dev.debug="line-tables-only"' --config 'profile.dev.split-debuginfo="unpacked"' --config 'profile.dev.package."*".debug=false')
nocdylib="$root/src/teamtypev_nocdylib"
if [ ! -d "$nocdylib" ]; then
    cp -r "$root/src/teamtypev" "$nocdylib"; mkdir "$nocdylib/vendored"
    sed -i 's/^crate-type = \["rlib", "cdylib"\]/crate-type = ["rlib"]/' "$nocdylib/crates/teamtype/Cargo.toml"
    printf '\n[patch.crates-io]\n' >>"$nocdylib/Cargo.toml"
    for c in iroh iroh-relay; do
        v="$(awk -v c="$c" '$0=="name = \""c"\""{getline; gsub(/version = |"/,""); print}' "$nocdylib/Cargo.lock")"
        cp -r "$CARGO_HOME"/registry/src/*/"$c-$v" "$nocdylib/vendored/$c"
        sed -i '/^    "cdylib",$/d' "$nocdylib/vendored/$c/Cargo.toml"
        printf '%s = { path = "vendored/%s" }\n' "$c" "$c" >>"$nocdylib/Cargo.toml"
    done
fi
run() {
    dir="$1" variant="$2"; shift 2
    cd "$root/src/$dir" || exit 1
    export CARGO_TARGET_DIR="$root/target/fix"; rm -rf "$CARGO_TARGET_DIR"
    if /usr/bin/time -f '%e %U' -o "$root/tmp/t" nice -n 19 timeout 600 cargo build --offline "$@" >"$root/out/fix_${dir}_$variant.log" 2>&1; then
        echo "${dir%_nocdylib} $variant $(cat "$root/tmp/t") $(du -sm "$CARGO_TARGET_DIR" | cut -f1)" >>"$root/out/fixes.tsv"
    else echo "$dir $variant FAILED" >>"$root/out/fixes.tsv"; fi
}
if [ "${2:-}" = variants ]; then
    for round in 1 2; do
        run crawler_nosqlxmacros nosqlxmacros; run crawler_nosqlxmacros setup_nosqlxmacros "${setup[@]}"
        run teamtypev_slim slim; run teamtypev_slim setup_slim "${setup[@]}"
    done
    rm -rf "$root/target/fix"; exit
fi
for round in 1 2; do
    for p in amh mdbook_ls crawler teamtypev; do run $p default; run $p setup "${setup[@]}"; done
    run teamtypev_nocdylib nocdylib; run teamtypev_nocdylib setup_nocdylib "${setup[@]}"
done
rm -rf "$root/target/fix"
