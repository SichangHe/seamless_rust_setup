#!/bin/bash
# Usage: compare_routes.sh ROOT   Serve one small book with the original and the boxed preview server
# (targets mdbook_ls and mdbook_boxed) and compare 21 responses, ignoring dates and the book's own folder name.
cd "$1" || exit 1
port=38481
for v in mdbook_ls mdbook_boxed; do
    b="$PWD/book_$v"; rm -rf "$b"; mkdir -p "$b/src"; printf '[book]\ntitle="t"\n' >"$b/book.toml"
    printf '# S\n\n- [A](a.md)\n- [B](b.md)\n' >"$b/src/SUMMARY.md"; echo '# A' >"$b/src/a.md"; echo '# B' >"$b/src/b.md"; echo asset >"$b/src/x.txt"
    timeout 40 "target/$v/debug/mdbook-incremental-preview" "$b" -p $port >/dev/null 2>&1 &
    port=$((port + 1))
done
sleep 4
n_same=0
for u in / /a.html /b.html /x.txt /a.md /missing /__mdbook_incremental_preview/websocket_live_patch.js; do
    for m in "-X GET" -I "-X POST"; do
        for q in 38481 38482; do
            curl -s -i -m 3 $m "http://127.0.0.1:$q$u" | sed -E 's/book_mdbook_(ls|boxed)/BOOK/g' | grep -viE '^(date|last-modified|content-length):' >"tmp/resp$q"
        done
        if [ -s tmp/resp38481 ] && cmp -s tmp/resp38481 tmp/resp38482; then n_same=$((n_same + 1)); else echo "DIFF $m $u"; fi
    done
done
echo "$n_same of 21 the same"
kill %1 %2
