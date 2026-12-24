#!/bin/bash
# Usage: first_test.sh PROJECT_DIR FILE MODE TEST...   Edit FILE 3 times; time from the edit to the result of the named tests.
# MODE: native, cranelift, miri (Rust's interpreter), or check (compiler front end only, the floor for any interpreter; runs nothing).
# Needs $CARGO_HOME, $RUSTUP_HOME, $OUT and the nightly toolchain $TC with miri and cranelift. Works on its own copy of PROJECT_DIR.
set -u
name=$(basename "$1") file=$2 mode=$3; src=$(realpath "$1"); shift 3; mkdir -p "$OUT/w"; cd "$OUT/w" || exit 1
rm -rf "$name.$mode"; cp -r "$src" "$name.$mode"; cd "$name.$mode" || exit 1
export RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= CARGO_BUILD_JOBS=8 CARGO_TERM_COLOR=never CARGO_BUILD_BUILD_DIR=$OUT/b_$name.$mode CARGO_TARGET_DIR=$OUT/t_$name.$mode
export MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-disable-stacked-borrows -Zmiri-disable-validation"
export HOME=$OUT/w/home; mkdir -p "$HOME"
cmd=(cargo "+$TC")
case $mode in
    native) cmd+=(test --offline ${PKG:-} -- "$@") ;;
    cranelift) cmd+=(test --offline ${PKG:-} -Zcodegen-backend --config 'profile.dev.codegen-backend="cranelift"' --config 'profile.test.codegen-backend="cranelift"' -- "$@") ;;
    miri) cmd+=(miri test --offline ${PKG:-} -- "$@") ;;
    check) cmd+=(check --offline ${PKG:-} --profile test) ;;
esac
run() {
    local s=$(date +%s%N) r; nice -n 19 timeout 200 "${cmd[@]}" > log 2>&1; r=$?
    echo "$name $mode $1: $((($(date +%s%N) - s) / 1000000)) ms, exit $r $(grep -m1 -E '^error|unsupported operation' log | cut -c1-120) $(grep 'test result' log | grep -v ' 0 passed' | grep -oE 'ok\. .* passed|FAILED.*failed|finished in.*' | tr '\n' ' ')"
}
run first
for i in 1 2 3; do
    python3 -I - $i "$file" <<'P'
import re, sys
i, path = int(sys.argv[1]), sys.argv[2]
text = open(path).read()
fns = [m for m in re.finditer(r"\n(?:    )?(?:pub(?:\([a-z]+\))? )?fn \w+\([^{;]*\{\n", text)]
m = fns[(i * 2 + 8) % len(fns)]
open(path, "w").write(text[:m.end()] + f'        if std::env::args().count() == {6000 + i} {{ println!("{i}"); }}\n' + text[m.end():])
P
    run "edit $i"
done
