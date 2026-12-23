#!/bin/bash
# amh dev builds with fewer dependencies, on private copies in $R (tmpfs; toolchain in $R/tc, our linker): cold build ×2, then 3 small edits.
# base | tls: ureq uses the native-tls that mail already needs, instead of rustls+ring | slim: also imap without its one regular expression
R=/dev/shm/srs_dep; export PATH=$R/tc/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH CARGO_HOME=$R/ch TMPDIR=$R/tmp CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$R/seamless_rust_setup/linker
if [ ! -d $R/slim ]; then
    cp -r $R/src $R/base; cp -r $R/src $R/tls
    sed -i 's/^ureq = .*/ureq = { version = "3", default-features = false, features = ["json", "native-tls", "gzip"] }/' $R/tls/Cargo.toml
    cp -r $R/tls $R/slim; mkdir $R/slim/vendor; cp -r $R/ch/registry/src/*/imap-2.4.1 $R/slim/vendor/imap; cd $R/slim/vendor/imap
    python3 - <<'P'
import re
t=open('src/parse.rs').read()
t=t.replace('use regex::Regex;\n','')
t=re.sub(r'lazy_static::lazy_static! \{.*?\n\}\n|lazy_static! \{.*?\n\}\n','',t,count=1,flags=re.S)
t=t.replace('use lazy_static::lazy_static;\n','')
t=re.sub(r'    if let Some\(cap\) = AUTH_RESP_REGEX.*?\n    \}\n','    if let Some((data, _)) = line.strip_prefix("+ ").and_then(|rest| rest.split_once("\\\\r\\\\n")) {\n        return Ok(data);\n    }\n',t,count=1,flags=re.S)
open('src/parse.rs','w').write(t)
P
    sed -i '/^\[dependencies.regex\]/,+1d; /^\[dependencies.lazy_static\]/,+1d' Cargo.toml
    printf '\n[patch.crates-io]\nimap = { path = "vendor/imap" }\n' >> $R/slim/Cargo.toml
fi
[ "${1:-}" = prep ] && exit
for v in base tls slim; do
    cd $R/$v; export CARGO_TARGET_DIR=$R/t_$v; cargo fetch -q
    for i in 1 2; do rm -rf $R/t_$v; /usr/bin/time -f "$v cold %e s, %U cpu-s" cargo build -q -j 8 2>&1 | tail -20; done
    echo "$v $(du -sm $R/t_$v | cut -f1) MiB, $(cargo tree --prefix none -e normal,build | sort -u | wc -l) crates"
    for i in 1 2 3; do echo "pub fn srs_$i(x: u32) -> u32 { x + $i }" >> src/work.rs; s=$(date +%s%N); cargo build -q -j 8 2>/dev/null; printf '%s ' $((($(date +%s%N)-s)/1000000)); done; echo "ms: $v edit"
done
