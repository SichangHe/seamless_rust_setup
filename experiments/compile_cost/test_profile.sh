#!/bin/bash
# Usage: test_profile.sh dev|release   Change code that amh uses, then rebuild and run its tests: 3 edits after one cold build.
# $R (tmpfs) holds src/ (amh), ch/ (CARGO_HOME, fetched), tc/ (toolchain) and seamless_rust_setup/. Sandboxed: no network, only $R writable.
# An added unused function is not a fair edit here: with incremental release builds it took 1.7 s, a real change over 25 s.
R=${R:-/dev/shm/srs_kc}; p=$1; flag=; [ "$p" = release ] && flag=--release
export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$R/ch CARGO_TARGET_DIR=$R/tp_$p HOME=$R/home_$p CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$R/seamless_rust_setup/linker
mkdir -p "$HOME"; rm -rf "$R/ps_$p"; cp -r $R/src $R/ps_$p
run() { timeout 80 bwrap --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp --bind $R $R --chdir $R/ps_$p --unshare-net --unshare-pid --die-with-parent cargo test $flag --offline -j ${N_JOBS:-12} 2>&1 | grep -E '^test result|Finished|^error' | sed "s/^/$p $1: /"; }
run cold
for i in 1 2 3; do
    python3 -I - $i $R/ps_$p <<'P'
import re, sys
i, root = int(sys.argv[1]), sys.argv[2]
for name in ("work", "store"):
    path = f"{root}/src/{name}.rs"; text = open(path).read()
    fn = [m for m in re.finditer(r"\n(?:pub )?fn \w+\([^{;]*\{\n", text)][i * 3]
    open(path, "w").write(text[:fn.end()] + f'    if std::env::args().count() == {1000 + i} {{ println!("{i}"); }}\n' + text[fn.end():])
P
    run "edit $i"
done
