#!/bin/bash
# `more.sh OUT_DIR LANE`, after run.sh on 2 copies: repeated first builds, "styled" (usual code, but lean's main: serde and anyhow only), running speed.
cd "$1" || exit 1
export CARGO_BUILD_JOBS=8 GOMAXPROCS=8 GOFLAGS=-p=8 CARGO_TERM_COLOR=never GOPATH=$PWD/gopath
t() { local l=$1; shift; /usr/bin/time -f "$l %e s" "$@" 2>&1 | grep -E " s$|^error" | grep -v Compiling; }
if [ "$2" = 1 ]; then
    for i in 1 2 3; do
        export GOCACHE=$PWD/gc3; rm -rf $GOCACHE; (cd go; t "go first, empty" go build -o app .; rm -rf $GOCACHE; go build std; t "go first, std ready" go build -o app .)
        for r in lean split; do rm -rf $PWD/bd3; (export CARGO_BUILD_BUILD_DIR=$PWD/bd3; cd $r; rm -rf target; t "$r first" cargo build --offline); done
    done
else
    rm -rf styled; cp -r usual styled; cd styled; sed -i 's/name = "usual"/name = "styled"/; /^axum\|^clap\|^tokio/d' Cargo.toml
    { sed -n '/^mod m/p' ../usual/src/main.rs; sed 's/^mod .*//; s/&\[fn(i64) -> Result<String, String>\]/\&[fn(i64) -> anyhow::Result<String>]/; s/f(n)?/f(n).map_err(|e| e.to_string())?/' ../lean/src/main.rs; } >src/main.rs
    export CARGO_BUILD_BUILD_DIR=$PWD/bd; t "styled first" cargo build
    echo "styled folder $(du -sm bd | cut -f1) MB, program $(($(stat -c %s target/debug/styled) / 1000)) kB, output $(./target/debug/styled run 50 | sha1sum | cut -c1-10), libraries $(grep -c '^name' Cargo.lock)"
    for i in 1 2 3 4 5; do sed -i -E "0,/(else \{ s \+ )[0-9]+/s//\1$((1000 + i))/" src/m3.rs; t "styled edit" cargo build; done
    cd ..; export CARGO_BUILD_BUILD_DIR=$PWD/bdr; (cd usual; t "usual-release first" cargo build --release; for i in 7 8; do sed -i -E "0,/(else \{ s \+ )[0-9]+/s//\1$((1000 + i))/" src/m3.rs; t "usual-release edit" cargo build --release; done
      echo "usual-release folder $(du -sm $CARGO_BUILD_BUILD_DIR | cut -f1) MB, program $(($(stat -c %s target/release/usual) / 1000)) kB"; grep -c '^name' Cargo.lock)
fi
