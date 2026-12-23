#!/bin/bash
# Usage: stalled_share.sh before|during     What a build does when the shared folder freezes. $R (tmpfs): src/ (amh), ch/ (CARGO_HOME, fetched),
# tc/ (toolchain), repo/ (this repo's setup/), bin/rclone. The folder is an rclone FUSE mount of a tmpfs folder; SIGSTOP on rclone makes every
# access hang, as a "hard" NFS mount does when its server is gone. No real mount is touched.
R=${R:-/dev/shm/srs_kc}; m=$1; D=$R/stall_$m
rm -rf $D; mkdir -p $D/{back,mnt,tmp,home}; cp -r $R/ch $D/ch; cp -r $R/src $D/src; chmod 2770 $D/back
export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$D/ch TMPDIR=$D/tmp HOME=$D/home; S=$CARGO_HOME/seamless_rust_setup
$R/bin/rclone mount $D/back $D/mnt --vfs-cache-mode writes --cache-dir $D/rcc --dir-perms 0770 --file-perms 0660 >$D/rclone.log 2>&1 & rp=$!
trap 'kill -CONT $rp; $S/shared-cache off >/dev/null 2>&1; fusermount3 -uz $D/mnt; kill $rp' EXIT
sleep 1.5; mountpoint -q $D/mnt || { cat $D/rclone.log; exit 1; }
$R/repo/setup/install.sh >/dev/null; $S/shared-cache on $D/mnt
b() { rm -rf $CARGO_HOME/build $D/src/target; s=$(date +%s%N); timeout -k 2 70 cargo build -q --offline --locked -j 8 --manifest-path $D/src/Cargo.toml >$D/log 2>&1; r=$?
    echo "$m, $1: exit $r, $((($(date +%s%N)-s)/1000000)) ms, share $(cat $S/cache/verdict), entries $(find $D/back -name '*.zst' | wc -l), program $(sha256sum $D/src/target/debug/amh | cut -c1-8)"; }
b "share fine, empty cache"
forget() { timeout 25 env KACHE_CONFIG=$S/cache/config.toml $S/cache/bin/kache daemon stop >/dev/null 2>&1; rm -rf $S/cache/store $S/cache/verdict; }
sleep 2; forget
if [ $m = before ]; then kill -STOP $rp; b "frozen before the build"; kill -CONT $rp
else (sleep 1.5; kill -STOP $rp) & b "frozen after 1.5 s"; kill -CONT $rp; sleep 1; forget; b "share back"; fi
