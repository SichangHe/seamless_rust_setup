#!/bin/bash
# Test the scripts in this folder with the real Cargo, each test in its own temporary Cargo home; all run at once. Prints failures only.
# Usage: test.sh [TEST...]. Every test stands for a fault we had, and was seen to fail on it.
# Resources: about 10 s, up to 8 processors, 300 MB below $TMPDIR (default /tmp), deleted at the end. Downloads wild (10 MB) if this machine has none.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
all="env_names caller_lock install_update gc_keeps shrink_links shrink_many remote_copies"
T="$(mktemp -d)"; trap 'chmod -R u+rwx "$T"; rm -rf "$T"' EXIT
real_wild="${CARGO_HOME:-$HOME/.cargo}/seamless_rust_setup/bin/ld"
fail() { echo "FAIL: $*"; exit 1; }
# A Cargo home in the test's folder with the setup installed and cleanup off, unless the test turns it on
fresh_home() {
    unset "${!CARGO_@}" "${!KACHE_@}"
    export CARGO_HOME="$PWD/cargo" CARGO_TERM_COLOR=never CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2
    home="$CARGO_HOME/seamless_rust_setup"
    mkdir -p stubs; [ ! -x "$real_wild" ] || cp "$real_wild" stubs/wild
    PATH="$PWD/stubs:$PATH"
    "$here/install.sh" >install.log 2>&1 || fail "install: $(cat install.log)"
    touch "$home/gc.last" "$home/shrink.last"
}
package() { # NAME [DEPENDENCY LINE]
    mkdir -p "$1/src"; printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n%s\n' "$1" "${2:-}" >"$1/Cargo.toml"
}

# Integration tests find a program whose name has a hyphen.
env_names() {
    fresh_home; package my-tool; mkdir my-tool/tests
    echo 'fn main() {}' >my-tool/src/main.rs
    echo '#[test] fn t() { assert!(std::path::Path::new(env!("CARGO_BIN_EXE_my-tool")).exists()); }' >my-tool/tests/t.rs
    (cd my-tool && cargo test) >log 2>&1 || fail "program name with a hyphen: $(tail -5 log)"
}

# A lock held around Cargo is free once Cargo ends, though the cleanup it started still runs.
caller_lock() {
    fresh_home; package one; echo 'fn main() {}' >one/src/main.rs
    printf '#!/bin/sh\necho $$ >>"%s/gc.pids"; exec sleep 20\n' "$PWD" >"$home/gc"
    (cd one && flock ../lock cargo check) >log 2>&1 || fail "check: $(tail -5 log)"
    for _ in $(seq 50); do [ ! -s gc.pids ] || break; sleep 0.1; done
    [ -s gc.pids ] || fail "the cleanup never started"
    flock -n lock true; free=$?
    xargs kill <gc.pids 2>/dev/null
    [ $free = 0 ] || fail "the background cleanup keeps the caller's lock"
}

# Installing again keeps state and the user's own settings, and builds never miss a file.
install_update() {
    fresh_home; cfg="$CARGO_HOME/config.toml"
    mkdir -p "$home/used" "$home/cache"; touch "$home/used/aa_1" "$home/cache/entry"
    { printf '[net]\nretry = 7\n\n'; cat "$cfg"; } >new && cat new >"$cfg" && chmod 600 "$cfg"
    echo '# old' >>"$home/gc"
    while [ ! -e stop ]; do [ -x "$home/rustc-wrapper" ] && [ -x "$home/gc" ] && grep -q rustc-wrapper "$cfg" || touch missed; done & watcher=$!
    for _ in 1 2 3 4 5; do echo '# old' >>"$home/rustc-wrapper"; "$here/install.sh" >log 2>&1 || { touch stop; fail "install again: $(cat log)"; }; done
    touch stop; wait $watcher
    [ ! -e missed ] || fail "a file was missing while installing again"
    [ -e "$home/used/aa_1" ] && [ -e "$home/cache/entry" ] || fail "installing again deleted usage times or the cache"
    cmp "$here/gc" "$home/gc" && cmp "$here/rustc-wrapper" "$home/rustc-wrapper" || fail "installing again left an old script"
    cmp new "$cfg" && [ "$(stat -c %a "$cfg")" = 600 ] || fail "installing again changed the config"
}

# Cleanup deletes the build folder of a deleted checkout, but none that a build holds, or whose age it cannot tell.
gc_keeps() {
    fresh_home; b="$CARGO_HOME/build/aa"; mkdir -p "$home/used" "$b"/{gone/debug,locked/debug,locked_target/x86/debug,unknown/closed,recent/debug}
    for d in gone locked locked_target; do echo "$PWD/no_such_checkout" >"$home/used/aa_$d"; done
    touch "$b"/{gone,locked,locked_target/x86}/debug/.cargo-build-lock
    find "$b" "$home/used" ! -path '*recent*' -exec touch -d '-20 days' {} +
    chmod 000 "$b/unknown/closed"; touch "$home/shrink.last"
    exec 7>>"$b/locked/debug/.cargo-build-lock" 8>>"$b/locked_target/x86/debug/.cargo-build-lock"; flock 7; flock 8
    # a build with another CARGO_HOME can use this setup too, through ~/.cargo/config.toml above its project
    CARGO_HOME="$PWD/other" "$home/gc" --now 7>&- 8>&-
    left="$(ls "$b" | tr '\n' ' ')"
    [ "$left" = "locked locked_target recent unknown " ] || fail "cleanup kept: $left; expected: locked locked_target recent unknown"
}

# Linking equal files between 2 checkouts: only libraries, nothing compiles again, and a change in one leaves the other alone.
shrink_links() {
    fresh_home; export CARGO_INCREMENTAL=0 # as for crates from the registry
    package base; package a 'base = { path = "../base" }'
    echo 'pub fn word() -> &'"'static str"' { env!("WORD") }' >base/src/lib.rs
    echo 'fn main() { println!("cargo:rustc-env=WORD=one"); }' >base/build.rs
    echo 'fn main() { println!("{}", base::word()); }' >a/src/main.rs
    cp -r a b
    for c in a b; do (cd $c && cargo build) >log 2>&1 || fail "build $c: $(tail -5 log)"; done
    python3 -I "$home/shrink" "$CARGO_HOME"/build/*/*/ >log 2>&1 || fail "shrink: $(tail -5 log)"
    find "$CARGO_HOME/build" b/target -type f -links +1 >linked
    # Cargo itself links a program into ./target
    shared="$(xargs stat -c '%i %n' <linked | grep "$CARGO_HOME" | sort | awk '{ split($2, p, "/build/"); split(p[2], h, "/"); k = h[1] h[2]; if ($1 in seen && seen[$1] != k) print $2; seen[$1] = k }')"
    grep -q '\.rlib$' <<<"$shared" || fail "shrink linked no library"
    ! grep -vE '\.(rlib|rmeta)$' <<<"$shared" || fail "shrink linked files that are written in place"
    for c in a b; do (cd $c && cargo build) >log 2>&1; ! grep Compiling log || fail "shrink made $c compile again"; done
    sums() { find b/target "$(cat b.dir)" -type f -exec sha256sum {} + | sort; }
    grep -lx "$PWD/b" "$home"/used/* | head -1 | sed "s|.*/\(..\)_|$CARGO_HOME/build/\1/|" >b.dir; [ -d "$(cat b.dir)" ] || fail "no build folder of b"
    sums >before
    sed -i s/one/two/ base/build.rs; (cd a && cargo build) >log 2>&1 || fail "rebuild a: $(tail -5 log)"
    sums | cmp -s before - || fail "a change in one checkout changed files of the other"
    [ "$(a/target/debug/a) $(b/target/debug/a)" = "two one" ] || fail "wrong programs after a change"
}

# A run handles only some build folders. More locks than files a systemd service may open at first; and old incremental data goes in small parts, recent data stays.
shrink_many() {
    fresh_home; b="$CARGO_HOME/build/aa"
    for i in $(seq 100); do mkdir -p "$b/$i/debug/incremental/old"; touch "$b/$i/debug/.cargo-build-lock"; done
    find "$b" -exec touch -d '-2 days' {} +; mkdir "$b/1/debug/incremental/recent"
    left() { find "$b" -name old | wc -l; }
    (ulimit -Sn 64; SHRINK_DIRS=100 SHRINK_DELETIONS=30 python3 -I "$home/shrink" "$b"/*/) >log 2>&1 || fail "shrink: $(tail -5 log)"
    [ "$(left)" = 70 ] || fail "shrink left $(left) of 100 old folders, expected 70"
    find "$b" -name old -exec rmdir {} +; for i in $(seq 100); do mkdir "$b/$i/debug/incremental/old"; done; find "$b" -name old -exec touch -d '-2 days' {} +
    python3 -I "$home/shrink" "$b"/*/ >log 2>&1; [ "$(left)" = 60 ] || fail "shrink handled $((100 - $(left))) of 100 build folders in one run, expected 40"
    SHRINK_DIRS=100 python3 -I "$home/shrink" "$b"/*/ >log 2>&1; [ "$(left)" = 0 ] || fail "shrink left $(left) old folders in the next run"
    [ -d "$b/1/debug/incremental/recent" ] || fail "shrink deleted recent incremental data"
}

# remote-cargo builds elsewhere without sending private files. Here `elsewhere` is a folder, reached through a stand-in for ssh.
remote_copies() {
    fresh_home; mkdir -p config far repo/notes; far="$PWD/far"
    printf 'host\n%s\n' "$far" >config/remote_cargo; export XDG_CONFIG_HOME="$PWD/config"
    printf '#!/bin/sh\nwhile [ "$1" != host ]; do shift; done; shift\nexec sh -c "$*"\n' >stubs/ssh
    printf '#!/bin/sh\necho 100000\n' >stubs/nproc # never too busy
    chmod +x stubs/*
    cd repo; git init -q; package tool; echo 'fn main() { println!("built {}", env!("CARGO_MANIFEST_DIR")); }' >tool/src/main.rs
    echo .env >.gitignore; git add -A; echo secret | tee notes/private.md tool/.env >/dev/null; echo '// new' >tool/src/new.rs
    (cd tool && "$here/remote-cargo" run) >../log 2>&1; grep -q "^built $far" ../log || fail "remote-cargo run: $(tail -5 ../log)"
    [ -n "$(find "$far" -name new.rs)" ] || fail "remote-cargo left out a new source file"
    [ -z "$(grep -rl '^secret$' "$far")" ] || fail "remote-cargo sent private files"
    (cd tool && "$here/remote-cargo" fmt) >/dev/null 2>&1; [ $? = 2 ] || fail "remote-cargo fmt is not refused"
}

pids=()
for t in ${*:-$all}; do mkdir "$T/$t"; (cd "$T/$t" && "$t") >"$T/$t.out" 2>&1 & pids+=($!); done
bad=0; i=0
for t in ${*:-$all}; do wait "${pids[i]}" || { bad=1; echo "$t: $(cat "$T/$t.out")"; }; i=$((i + 1)); done
exit $bad
