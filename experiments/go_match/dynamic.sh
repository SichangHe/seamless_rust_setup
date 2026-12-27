#!/bin/bash
# `dynamic.sh OUT_DIR`, after dynamic.py: first build, own code alone (libraries ready) x3, edits x5; time spent in the linker; size. 8 jobs, one variant at a time.
cd "${1:?}" || exit 1; W=$PWD
export CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never KACHE_DISABLED=1 REAL=${CARGO_HOME:-$HOME/.cargo}/seamless_rust_setup/linker CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$W/timed LINKLOG=$W/linklog
printf '#!/bin/bash\ns=$(date +%%s%%N); "$REAL" "$@"; r=$?; echo $((($(date +%%s%%N) - s) / 1000000)) >>$LINKLOG; exit $r\n' >timed; chmod +x timed
b() { : >$LINKLOG; /usr/bin/time -f %e nice -n19 cargo build "$@" >out 2>&1 || { grep -m5 -A8 ^error out; return 1; }; echo "$(tail -1 out)s(link $(tail -1 $LINKLOG)ms)"; }
for v in ${2:-lean lhttp lhttp_dyn usual usual_dyn amh amh_dyn}; do
    case $v in amh*) f=src/view.rs bin=amh;; *) f=src/m3.rs bin=${v%_dyn};; esac
    case $v in *_dyn) export RUSTFLAGS=-Cprefer-dynamic;; *) unset RUSTFLAGS;; esac
    export CARGO_BUILD_BUILD_DIR=$W/bd-$v CARGO_TARGET_DIR=$W/tg-$v; rm -rf $CARGO_BUILD_BUILD_DIR $CARGO_TARGET_DIR
    cd $W/$v; cargo fetch -q; echo "$v first: $(cd $W/$v; b 2>&1)"; [ -x $CARGO_TARGET_DIR/debug/$bin ] || { echo "$v FAILED"; cat out | tail -20; continue; }
    P=$CARGO_TARGET_DIR/debug/$bin; echo "$v folder $(du -sm $CARGO_BUILD_BUILD_DIR | cut -f1) MB, program $(($(stat -c %s $P) / 1000)) kB, libs $(ls -l $CARGO_TARGET_DIR/debug/*.so $CARGO_TARGET_DIR/debug/deps/*.so 2>/dev/null | awk '{print $5}' | tr '\n' ' ')"
    x=; for i in 1 2 3; do cargo clean -q -p $bin; x="$x $(b)"; done; echo "$v own code:$x"
    x=; for i in 1 2 3 4 5; do echo "#[allow(dead_code)] fn srs_$i(x: u32) -> u32 { x + $i }" >>$f; x="$x $(b)"; done; echo "$v edits:$x"
    export LD_LIBRARY_PATH=$(rustc --print target-libdir):$CARGO_TARGET_DIR/debug:$CARGO_TARGET_DIR/debug/deps:$(dirname "$(find $CARGO_BUILD_BUILD_DIR -name 'libdeps_dylib*.so' | head -1)" 2>/dev/null)
    ldd $P | grep -E 'deps_dylib|libstd|not found'; readelf -p .comment $P | grep -i -E 'wild|gnu ld' | head -2
    case $v in amh*) $P --version || $P --help | head -2;; *) echo "$v output $($P run 50 | sha1sum | cut -c1-10)"
        $P serve 18473 & s=$!; sleep 1; echo "$v http $(curl -s 'http://127.0.0.1:18473/run?n=50' | sha1sum | cut -c1-10)"; kill $s; wait $s 2>/dev/null;; esac
    unset LD_LIBRARY_PATH; cd $W
done; uptime
