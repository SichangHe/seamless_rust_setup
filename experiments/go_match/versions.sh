# MORE_PROJECTS: names of further folders in src; the published numbers include 1 that is not public
W=${1:?folder with src/PROJECT}; cd $W; export KACHE_DISABLED=1 CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never
SH=${CARGO_HOME:-$HOME/.cargo}/seamless_rust_setup/shrink
versions(){ C=$1; S=$2; rm -rf $S; cp -r src $S; mkdir -p bd/$S
 for p in amh mdbook_ls TeamTypeV latex_live_preview ${MORE_PROJECTS:-}; do (cd $S/$p; [ $S = now ] || nice cargo update -q 2>&1 | grep '^error'; export CARGO_BUILD_BUILD_DIR=$W/bd/$S/$p CARGO_TARGET_DIR=$W/tg/$S/$p
  /usr/bin/time -f "$S $p %e s" taskset -c $C nice -n19 cargo build --locked 2>&1 | grep -E " s$|^error" | head -4); done
 a=$(du -sm bd/$S | cut -f1); SHRINK_SECONDS=200 nice python3 -I $SH bd/$S/*/ ; echo "$S: before sharing $a MB, after $(du -sm bd/$S | cut -f1) MB"; du -sm bd/$S/* | tr '\n' ' '; echo; }
versions 16-23 now >v1 2>&1 & versions 24-31 updated >v2 2>&1 & wait; cat v1 v2
