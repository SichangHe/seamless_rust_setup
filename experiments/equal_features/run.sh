#!/bin/bash
# run.sh FOLDER CORES...: 5 projects with today's library versions (now), the newest (updated), equal features on top (equal),
# and equal features only for what macros and build scripts use (macros). VARIANTS picks some of them.
# (authored by agents) FOLDER, best in memory, holds src/PROJECT and unify.py. See docs/build-dir-size.md.
# Resources: 1 project at a time on each CORES (such as 16-19,48-51) at lowest priority; with 3 of them and 2 variants about 5 minutes,
# up to 5 GB in FOLDER per variant; downloads libraries from crates.io. No shared cache.
set -uo pipefail
cd "$1"; W=$PWD; shift
renice -n 19 $$ >/dev/null
export KACHE_DISABLED=1 CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never CARGO_BUILD_RUSTC_WRAPPER=
variants=${VARIANTS:-now updated equal macros}
# project, file that gets a new function per edit; the slowest first
projects="TeamTypeV:crates/teamtype/src/daemon.rs mdbook_ls:mdbook_incremental_preview/src/lib.rs amh:src/view.rs assumls:src/main.rs latex_live_preview:ltxp_core/src/lib.rs"
use() { cd "$W/$1/$2" || exit; export CARGO_BUILD_BUILD_DIR=$W/bd/$1/$2 CARGO_TARGET_DIR=$W/tg/$1/$2; }
now() { date +%s%N; }
build() { cargo build >"$W/log_$p" 2>&1 || { echo "FAIL $v $p"; grep -m5 -A12 '^error' "$W/log_$p"; }; }
measure() { # PROJECT:FILE CORES
    taskset -cp "$2" $BASHPID >/dev/null; p=${1%%:*}; f=${1#*:}
    for v in $variants; do
        use "$v" "$p"; s=$(now); build
        echo "$v $p: first build $((($(now) - s) / 1000000)) ms, folder $(du -sm "$W/bd/$v/$p" | cut -f1) MB"
    done
    for v in $variants; do mkdir -p "$W/first/$v"; cp -r --preserve=all "$W/bd/$v/$p" "$W/first/$v/"; done
    for i in 0 1 2 3 4 5 6 7 8 9; do for v in $(shuf -e $variants); do
        use "$v" "$p"; echo "#[allow(dead_code)] fn srs_$i(x: u32) -> u32 { x + $i }" >>"$f"
        s=$(now); build; [ $i = 0 ] || echo $((($(now) - s) / 1000000)) >>"$W/edits_${p}_$v"
    done; done
    for v in $variants; do echo "$p $v edits, sorted: $(sort -n "$W/edits_${p}_$v" | tr '\n' ' ')ms"; done
}

rm -rf bd tg first now updated equal macros edits_*
cp -r src now; cp -r src updated
for x in $projects; do p=${x%%:*}; for v in now updated; do use $v "$p"; [ $v = now ] || cargo update -q; cargo fetch -q; done; done
cd "$W"
for v in equal macros; do [[ " $variants " = *" $v "* ]] || continue
    cp -r updated $v
    (cd $v && MACROS_ONLY=$([ $v = macros ] && echo 1) python3 -I "$W/unify.py" amh mdbook_ls TeamTypeV:crates/teamtype latex_live_preview:ltxp assumls) || exit
    for x in $projects; do use $v "${x%%:*}"; cargo fetch -q; done
done
cd "$W"; mkfifo free; exec 9<>free; rm free; printf '%s\n' "$@" >&9
for x in $projects; do read -r c <&9; (measure "$x" "$c"; echo "$c" >&9) & done; wait
cd "$W"
# distinct contents: what is left when equal files exist once. `shrink` reaches it only if the file times allow
for v in $variants; do
    echo "$v: together $(du -sm "first/$v" | cut -f1) MB, libraries $(find "first/$v" \( -name '*.rlib' -o -name '*.rmeta' \) -print0 | xargs -0 -n50 -P4 python3 -I -c '
import hashlib, os, sys
for f in sys.argv[1:]: print(hashlib.blake2b(open(f, "rb").read()).hexdigest(), os.path.getsize(f))' | awk '{a+=$2} !($1 in seen){seen[$1]; d+=$2} END{printf "%d MB, distinct %d MB", a/1e6, d/1e6}')"
done
echo done
