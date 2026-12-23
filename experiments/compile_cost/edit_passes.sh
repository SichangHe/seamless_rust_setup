#!/bin/bash
# Pass times of a small amh edit with our settings. Needs a copy of amh in $R/src, a toolchain in $R/tc and our linker; $R on tmpfs.
R=/dev/shm/srs_edit; export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$R/ch CARGO_TARGET_DIR=$R/t TMPDIR=$R/tmp RUSTC_BOOTSTRAP=1 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$R/seamless_rust_setup/linker
cd $R/src && timeout 70 cargo rustc -q -j 16 -- -Ztime-passes >/dev/null 2>&1
f=$(ls src/quota_pace.rs)
for i in 1 2 3; do echo "pub fn srs_probe_$i(x: u32) -> u32 { x + $i }" >> $f; s=$(date +%s%N); cargo rustc -q -j 16 -- -Ztime-passes > $R/p$i 2>&1; echo "edit $i: $((($(date +%s%N)-s)/1000000)) ms"; done
grep '^time:' $R/p3 | awk '{print $2, $NF}' | tr -d ';' | sort -rn | head -40
s=$(date +%s%N); cargo rustc -q -j 16 -- -Ztime-passes; echo "no change: $((($(date +%s%N)-s)/1000000)) ms"
readelf -p .comment t/debug/amh | grep -i linker
