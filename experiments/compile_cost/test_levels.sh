#!/bin/bash
# Usage: test_levels.sh DIR now|light|deps   Edit TeamTypeV's daemon 3 times and time the test compile, then time part and all of its tests.
# DIR is a private copy of TeamTypeV, on a local disk; it gets edited. Tests run without network, with a home folder inside DIR.
D=$(realpath "$1") v=$2; cd "$D" || exit 1; mkdir -p h
export CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never
deps=(--config 'profile.test.package."*".opt-level=3')
case $v in
    now) flags=() ;;
    light) flags=(--config profile.test.opt-level=1 --config 'profile.test.lto="off"' "${deps[@]}") ;;
    deps) flags=(--config profile.test.opt-level=0 "${deps[@]}") ;;
    *) exit 2 ;;
esac
build() { nice -n 19 timeout 400 cargo test "${flags[@]}" --no-run --locked -p teamtypev > h/log 2>&1 || { cat h/log; exit 1; }; }
timed() { local s=$(date +%s%N) out; out=$("${@:2}"); echo "$v $1: $((($(date +%s%N) - s) / 1000000)) ms $out"; }
run() {
    timeout 300 nice -n 19 bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --tmpfs /tmp --bind "$D" "$D" --chdir "$D/crates/teamtype" \
        --setenv HOME "$D/h" --setenv CARGO_MANIFEST_DIR "$D/crates/teamtype" --die-with-parent "$bin" --test-threads=6 "$@" 2>&1 | grep 'test result' | tail -1
}
build
for i in 1 2 3; do
    python3 -I - $i crates/teamtype/src/daemon.rs <<'P'
import re, sys
i, path = int(sys.argv[1]), sys.argv[2]
text = open(path).read()
fn = [m for m in re.finditer(r"\n(?:    )?(?:pub(?:\([a-z]+\))? )?fn \w+\([^{;]*\{\n", text)][i * 2 + 8]
open(path, "w").write(text[:fn.end()] + f'        if std::env::args().count() == {1000 + i} {{ println!("{i}"); }}\n' + text[fn.end():])
P
    timed "edit $i" build
done
bin=$(grep -oE '/[^()]*/teamtypev-[0-9a-f]+' h/log | head -1)
timed "one test" run agent_keep
timed "daemon tests" run daemon::
timed "all tests" run
