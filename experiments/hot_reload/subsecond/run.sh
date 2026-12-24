#!/bin/bash
# Usage: run.sh   Measure hot patching: 3 edits of a function body, then a new field in the state struct (known to be unsafe).
# $DX: the Dioxus command-line tool 0.7.12. Runs without network (fetch the libraries first), in a copy under $OUT.
set -u
W=$OUT/hot; rm -rf "$W"; mkdir -p "$W/home"; cp -r "$(dirname "$(realpath "$0")")"/. "$W/app"; cd "$W/app" || exit 1
export RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=$W/t CARGO_BUILD_BUILD_DIR=$W/t RUSTUP_TOOLCHAIN=${TC:-1.100.1}
cargo fetch -q || exit 1
# a Cargo home without our config: its linker and wrapper settings would replace those of `dx`
mkdir -p "$W/ch"; ln -s "$CARGO_HOME/registry" "$W/ch/registry"; export CARGO_HOME=$W/ch
put() { sed "$1" src/main.rs > "$W/new" && cat "$W/new" > src/main.rs; } # in place: the watcher would also see the temporary file of `sed -i`
bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent --setenv HOME "$W/home" --setenv CARGO_NET_OFFLINE true \
    nice -n 19 "$DX" serve --hotpatch --interactive false --open false --platform desktop > "$W/log" 2>&1 &
job=$!
wait_for() { local i; for i in $(seq "$2"); do grep -q "$1" "$W/log" && return 0; kill -0 $job 2>/dev/null || return 1; sleep 0.02; done; return 1; }
now() { date +%s%3N; }
s=$(now); wait_for '"version":"v1"' 4500 || { echo "did not start"; tail -30 "$W/log"; kill $job; exit 1; }; echo "first build to first output: $(($(now) - s)) ms"; sleep 2
for i in 2 3 4; do
    s=$(now); put "s/\"version\": \"v[0-9]*\"/\"version\": \"v$i\"/"
    if wait_for "\"version\":\"v$i\"" 400; then echo "edit $i: new code ran after $(($(grep -m1 "\"version\":\"v$i\"" "$W/log" | grep -oE '1[0-9]{12}' | head -1) - s)) ms"; else echo "edit $i: no new output in 8 s"; fi
    grep -B1 -m1 "\"version\":\"v$i\"" "$W/log" | grep -o '{.*'; sleep 1
done
echo "times the program started: $(grep -c 'start pid' "$W/log")"
put 's/^    count: u64,/    count: u64,\n    extra: [u64; 4],/; s/"version": "v4"/"version": "v5", "extra": state.extra/'
wait_for '"version":"v5"' 600; sleep 1; echo "after a new field in State:"; grep -m2 '"v5"' "$W/log" | cut -c1-300; tail -4 "$W/log" | cut -c1-300; echo "times the program started: $(grep -c 'start pid' "$W/log")"
kill $job; wait 2>/dev/null
