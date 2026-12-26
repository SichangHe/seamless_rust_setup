#!/bin/bash
# `run.sh OUT_DIR`: build each variant in an empty folder, then 5 edits each. One variant at a time, 8 jobs. Needs Go, Rust, GNU time.
set -u
cd "$1" || exit 1
export CARGO_BUILD_JOBS=8 GOMAXPROCS=8 GOFLAGS=-p=8 CARGO_TERM_COLOR=never GOPATH=$PWD/gopath
t() { local l=$1; shift; /usr/bin/time -f "$l %e s wall %U+%S cpu" "$@" 2>&1 | grep -E ' wall |error' ; }
size() { du -sm "$@" | tail -1 | cut -f1; }
edit() { sed -i -E "0,/(return s \+ |else \{ s \+ )[0-9]+/s//\1$((1000 + $2))/" "$1"; }
one() { # name, build folder, program, edited file, command
    local n=$1 d=$2 p=$3 f=$4; shift 4
    (cd $n; t "$n first" "$@"; echo "$n folder $(size $d) MB, program $(($(stat -c %s $p) / 1000)) kB, output $($p run 50 | sha1sum | cut -c1-10)"
    for i in 1 2 3 4 5; do edit $f $i; t "$n edit" "$@"; done; echo "$n folder after edits $(size $d) MB, output $($p run 50 | sha1sum | cut -c1-10)")
}
for v in ${2:-go go-std usual lean split usual-release lean-release}; do
    r=${v%-release}; [ $r = $v ] && o=debug a= || o=release a=--release
    case $v in
        go) export GOCACHE=$PWD/gocache; rm -rf $GOCACHE; one go $GOCACHE ./app p3/m3.go go build -o app . ;;
        go-std) export GOCACHE=$PWD/gocache2; rm -rf $GOCACHE; (cd go; sed -i 's/s + 100[0-9]/s + 77/' p3/m3.go; go build std); echo "std alone $(size $GOCACHE) MB"; one go $GOCACHE ./app p3/m3.go go build -o app . ;;
        *) m=src/m3.rs; [ $r = split ] && m=p3/src/m3.rs; export CARGO_BUILD_BUILD_DIR=$PWD/bd-$v; rm -rf $CARGO_BUILD_BUILD_DIR $r/target; (cd $r; cargo fetch -q)
           one $r $CARGO_BUILD_BUILD_DIR target/$o/$r $m cargo build --offline $a ;;
    esac
done
