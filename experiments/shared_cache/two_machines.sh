#!/bin/bash
# Usage: two_machines.sh SHARE NAME OTHER     Run on two machines at once, with the same $R path. Compares every library that cached builds
# produce with an uncached build. $R (tmpfs): src/ (project), ch/ (CARGO_HOME, fetched), tc/ (toolchain), repo/setup. SHARE: empty folder both can write.
cd /; R=${R:-/dev/shm/srs_kc}; share=$1 me=$2 other=$3; D=$R/two; rm -rf $D; mkdir -p $D/tmp; cp -r $R/ch $D/ch; cp -r $R/src $D/src
export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$D/ch TMPDIR=$D/tmp HOME=$D; S=$CARGO_HOME/seamless_rust_setup
$R/repo/setup/install.sh >/dev/null
meet() { umask 007; touch $share/$1.$me; for _ in $(seq 400); do ls $share >/dev/null; [ -e $share/$1.$other ] && return; sleep 0.25; done; echo "$me: other machine missing at $1"; exit 1; }
b() { out=$1; shift; rm -rf $CARGO_HOME/build $D/src/target; s=$(date +%s%N); env "$@" nice -n 10 cargo build -q --offline --locked -j ${N_JOBS:-6} --manifest-path $D/src/Cargo.toml >$D/log.$out 2>&1; r=$?
    ms=$((($(date +%s%N)-s)/1000000)); (cd $CARGO_HOME/build; find . -type f \( -name '*.rlib' -o -name '*.rmeta' -o -name '*.so' \) | sort | xargs sha256sum) >$D/h.$out
    echo "$me $out: exit $r, $ms ms"; }
cmp_() { echo "$me $1 against $2: $(comm -12 <(sort $D/h.$1) <(sort $D/h.$2) | wc -l) of $(wc -l <$D/h.$2) libraries identical; different: $(comm -13 <(sort $D/h.$1) <(sort $D/h.$2) | sed 's|.*/||' | head -5 | tr '\n' ' ')"; }
b plain X=1
b plain_o1 CARGO_PROFILE_DEV_OPT_LEVEL=1
$S/shared-cache on $share >/dev/null || exit 1
meet start; b both_writing X=1; cmp_ both_writing plain
b other_settings CARGO_PROFILE_DEV_OPT_LEVEL=1; cmp_ other_settings plain_o1
sleep 3; timeout 25 env KACHE_CONFIG=$S/cache/config.toml $S/cache/bin/kache daemon stop >/dev/null 2>&1; rm -rf $S/cache/store; meet wiped
b from_share X=1; cmp_ from_share plain; $S/shared-cache status
s=$(date +%s%N); echo '// edit' >>$(ls $D/src/src/main.rs $D/src/src/lib.rs 2>/dev/null | head -1); (cd $D/src; cargo build -q --offline --locked 2>/dev/null); echo "$me edit: $((($(date +%s%N)-s)/1000000)) ms"
meet end; $S/shared-cache off >/dev/null; [ -e $S/cache ] && echo "leftovers"; echo "$me done"
