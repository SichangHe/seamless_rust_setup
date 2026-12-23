#!/bin/bash
# Copies of amh in $R: `src` = one crate; `split` = the 13 modules that depend on no other module group (7,500 lines) moved to a library crate.
# Times a small edit in each place: 5 edits, one unused function each. Same setup as edit_passes.sh.
R=/dev/shm/srs_edit; export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$R/ch TMPDIR=$R/tmp CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$R/seamless_rust_setup/linker
M="settings agent_history quota_apikey quota_core quota_pace taskfile quota request history guest_files agent_files flagged guest_history"
if [ ! -d $R/split ]; then
    cp -r $R/src $R/split; cd $R/split || exit 1; mkdir -p leaf/src
    { echo '#[macro_export]'; sed -n '/^macro_rules! eprintln/,/^}/p' src/main.rs; for m in $M; do echo "pub mod $m;"; mv src/$m.rs leaf/src/; done; } > leaf/src/lib.rs
    sed -i '/^macro_rules! eprintln/,/^}/d' src/main.rs
    for m in $M; do sed -i "s/^mod $m;/use leaf::$m;/" src/main.rs; done
    sed -i '0,/^mod /s//#[macro_use(eprintln)]\nextern crate leaf;\nmod /' src/main.rs
    { sed '/^\[profile/,$d; s/^name = "amh"/name = "leaf"/' Cargo.toml; } > leaf/Cargo.toml
    sed -i 's/^\[dependencies\]/&\nleaf = { path = "leaf" }/' Cargo.toml
fi
edits() { # name dir file
    cd $R/$2; export CARGO_TARGET_DIR=$R/t_$2
    cargo build -q -j 16 2>$R/tmp/$2.log || { grep -A6 '^error' $R/tmp/$2.log | head -60; return; }
    for i in 1 2 3 4 5; do echo "pub fn srs_${1}_$i(x: u32) -> u32 { x + $i }" >> $3; s=$(date +%s%N); cargo build -q -j 16 2>/dev/null; printf '%s ' $((($(date +%s%N)-s)/1000000)); done; echo "ms: $1"
}
edits one_leaf src src/quota_pace.rs
edits one_big src src/work.rs
edits split_leaf split leaf/src/quota_pace.rs
edits split_big split src/work.rs
