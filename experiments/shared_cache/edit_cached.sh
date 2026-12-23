#!/bin/bash
# Usage: edit_cached.sh SHARE   Small edits of amh with our installed settings, with and without the shared cache (kache) in front of rustc.
# $R on tmpfs holds src/ (amh), ch/ (CARGO_HOME, fetched), tc/ (toolchain), bin/ (kache, kache-engine), seamless_rust_setup/. SHARE: folder on the network drive.
# plain | cache_fill (empty cache, publishes) | cache_hit (new empty local store, reads SHARE; repeats the same edits, so they hit too)
# | deps_cached (only crates without incremental compilation go through the cache). Each: cold build, 5 edits, one no-op.
R=${R:-/dev/shm/srs_kc}; share="$1"; W=$R/seamless_rust_setup
export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$R/ch TMPDIR=$R/tmp CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$W/linker
export CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=unpacked HOME=$R/home; mkdir -p $HOME
export R
for v in ${2:-plain cache_fill cache_hit deps_cached}; do
    run=$R/run_$v; rm -rf $run; mkdir -p $run/rt; chmod 700 $run/rt; cp -r $R/src $run/src; cd $run/src || exit 1
    export CARGO_TARGET_DIR=$run/target; rm -rf $CARGO_TARGET_DIR; unset RUSTC_WRAPPER
    if [ $v != plain ]; then
        printf '[cache]\nlocal_store = "%s/store"\n[cache.remote]\ntype = "filesystem"\npath = "%s"\nprefix = "artifacts"\n' $run "$share" >$run/kache.toml
        export KACHE_CONFIG=$run/kache.toml KACHE_CACHE_DIR=$run/store KACHE_RUNTIME_DIR=$run/rt XDG_CACHE_HOME=$run/xdg RUSTC_WRAPPER=$R/bin/kache
        [ $v != deps_cached ] || RUSTC_WRAPPER=$R/bin/deps_only
        $R/bin/kache daemon run >$run/daemon.log 2>&1 & sleep 1.5
    fi
    /usr/bin/time -f "$v cold %e s, %U cpu-s" cargo build -q --offline -j 8 2>&1 | tail -3
    printf '%s edits ms:' $v
    for i in 1 2 3 4 5; do echo "pub fn srs_$i(x: u32) -> u32 { x + $i }" >>src/work.rs; s=$(date +%s%N); cargo build -q --offline -j 8 2>/dev/null; printf ' %s' $((($(date +%s%N)-s)/1000000)); done
    s=$(date +%s%N); cargo build -q --offline 2>/dev/null; echo " | no change $((($(date +%s%N)-s)/1000000)) | target $(du -sm $CARGO_TARGET_DIR | cut -f1) MiB, incremental $(du -sm $CARGO_TARGET_DIR/debug/incremental 2>/dev/null | cut -f1)"
    readelf -p .comment $CARGO_TARGET_DIR/debug/amh | grep -io 'linker: wild[^ ]* [0-9.]*' | head -1
    if [ $v != plain ]; then $R/bin/kache stats 2>&1 | grep 'Hit rate'; timeout 30 $R/bin/kache daemon stop >/dev/null 2>&1; echo "local store $(du -sm $run/store | cut -f1) MiB, share $(du -sm "$share" | cut -f1) MiB"; fi
done
