#!/bin/bash
# Usage: build.sh ROOT TOOLCHAIN_DIR PROJECT LABEL [SHARE PREFIX]
# One cold build of ROOT/src/PROJECT with an empty local store; with SHARE, through kache and its shared folder.
# ROOT (tmpfs) holds src/, ch/ (CARGO_HOME) and bin/ (kache). Sandboxed: no network, home folder hidden, only ROOT and
# SHARE writable. SYSTEM_ROOT: use the libc, linker and headers of this unpacked image instead of the machine's own.
# Limits: N_JOBS (default 8) jobs, nice 19, LIMIT_S (default 50) s per build. Prints one summary line.
set -u
root="$1" tc="$2" project="$3" label="$4" share="${5:-}" prefix="${6:-artifacts}"
run="$root/run_$label"; rm -rf "$run"; mkdir -p "$run/tmp"; mkdir -m 700 "$run/rt"
binds=(--bind "$root" "$root"); [ -z "$share" ] || binds+=(--bind "$share" "$share")
printf '[cache]\nlocal_store = "%s/store"\n[cache.remote]\ntype = "filesystem"\npath = "%s"\nprefix = "%s"\n' "$run" "$share" "$prefix" >"$run/kache.toml"
cat >"$run/inner.sh" <<IN
export PATH="$tc/bin:/usr/bin:/bin" CARGO_HOME="$root/ch" CARGO_TARGET_DIR="$run/target" TMPDIR="$run/tmp" CARGO_INCREMENTAL=0
export KACHE_CONFIG="$run/kache.toml" KACHE_CACHE_DIR="$run/store" KACHE_RUNTIME_DIR="$run/rt" XDG_CACHE_HOME="$run/xdg"
cd "$root/src/$project" || exit 1
[ -z "$share" ] || {
    export RUSTC_WRAPPER="$root/bin/kache"; umask 007
    "$root/bin/kache" daemon run >"$run/daemon.log" 2>&1 & sleep 1.5
}
/usr/bin/time -f '%e %U' -o "$run/time" timeout ${LIMIT_S:-50} cargo build --offline --locked -j ${N_JOBS:-8} >"$run/build.log" 2>&1; echo \$? >"$run/exit"
if [ -n "$share" ]; then
    find "$run/target/debug" -maxdepth 1 -type f -perm -u+x ! -name '*.so' -exec {} --version \\; >"$run/runs.txt" 2>&1
    "$root/bin/kache" stats --full >"$run/stats.txt" 2>&1
    s=\$(date +%s.%N); timeout 35 "$root/bin/kache" daemon stop >"$run/stop.log" 2>&1; e=\$(date +%s.%N)
    echo "\$e - \$s" | bc >"$run/drain"
fi
IN
system=(--ro-bind / /)
[ -z "${SYSTEM_ROOT:-}" ] || system=(--ro-bind "$SYSTEM_ROOT/usr" /usr --ro-bind "$SYSTEM_ROOT/etc" /etc --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64)
nice -n 19 bwrap "${system[@]}" --proc /proc --dev /dev --tmpfs /tmp --tmpfs "$HOME" --ro-bind "$tc" "$tc" "${binds[@]}" \
    --unshare-net --unshare-pid --die-with-parent bash "$run/inner.sh"
echo "$(hostname -s) $label: exit $(cat "$run/exit"), $(awk '{print $1 " s wall, " $2 " s user"}' "$run/time" | tail -1), upload drain $(cat "$run/drain" 2>/dev/null || echo -) s"
[ "$(cat "$run/exit")" = 0 ] || tail -15 "$run/build.log"
