W=${1:?folder with src/PROJECT}; cd $W; rm -rf bd tg updated now; export KACHE_DISABLED=1 CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never
RUSTUP_HOME=$W/rustup rustup toolchain install 1.101.0 --profile minimal --no-self-update 2>&1 | tail -1
one(){ C=$1; S=$2; shift 2; mkdir -p s_$S; cp -r src/{amh,mdbook_ls,TeamTypeV} s_$S/
 for x in "amh src/view.rs" "mdbook_ls mdbook_incremental_preview/src/lib.rs" "TeamTypeV crates/teamtype/src/daemon.rs"; do set -- $x "$@"; p=$1; f=$2; shift 2; (cd s_$S/$p; B=$W/bd/$S/$p; export CARGO_BUILD_BUILD_DIR=$B CARGO_TARGET_DIR=$W/tg/$S/$p
  b(){ /usr/bin/time -f "%e" taskset -c $C nice -n19 cargo build --locked "$@" 2>&1 | grep -E '^[0-9.]+$|^error' | tail -1; }
  a=$(b "$@"); m=$(du -sm $B | cut -f1); l=$(find $B \( -name '*.rlib' -o -name '*.rmeta' \) -printf '%s\n' | awk '{s+=$1}END{printf "%d",s/1e6}'); e=
  for i in 1 2 3 4; do echo "#[allow(dead_code)] fn srs_$i(x: u32) -> u32 { x + $i }" >>$f; e="$e $(b "$@")"; done
  echo "$S $p: first $a s, folder $m MB, libraries $l MB, programs $(find $B -path '*/out/*' -type f -perm -u+x ! -name '*build_script*' ! -name '*.so' -size +1M -printf '%s\n' | awk '{s+=$1}END{printf "%d",s/1e6}') MB, edits$e"); done; }
A=16-23; Z=24-31; D='profile.dev.package."*".opt-level'
(one $A base; one $A opt1 --config "$D=1"; one $A optz --config "$D=\"z\"") >s1 2>&1 &
(export RUSTUP_HOME=$W/rustup RUSTUP_TOOLCHAIN=1.101.0; one $Z r101; RUSTC_BOOTSTRAP=1 one $Z noembed -Zembed-metadata=no; one $Z r101opt1 --config "$D=1") >s2 2>&1 & wait; cat s1 s2; uptime
