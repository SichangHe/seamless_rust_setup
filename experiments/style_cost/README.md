# `style_cost`: rewrite iterator chains into `for` loops
(authored by agents unless marked 🧑)

Rewriting tool and pilot scripts for [the style experiment](../../docs/style-experiment.md).

```sh
cargo build
CARGO_TARGET_DIR=NEW_DIR target/debug/style_cost find PROJECT OUT    # OUT/places.json and counts
target/debug/style_cost apply OUT/places.json PROJECT fraction 0.5 1 # or `all`, or `ids FILE`
```

`apply` rewrites a clean copy of the sources `find` saw, in place, and prints the chosen IDs (`file:line:column`).

## How

- `find` runs `cargo check --all-targets` on a pinned nightly with itself as `RUSTC_WORKSPACE_WRAPPER`, and reads the type-checked HIR; only methods resolving to the `Iterator` trait count, so `Option`/`Result` `map` cannot match
- place: one whole chain that passes a closure or function to any `Iterator` method; `test`: seen only with `cfg(test)`
- `places.json` holds each replacement as new text and byte ranges of the original; `apply` renders ranges recursively, so any subset of nested places composes
- choice by fraction: the lowest `n` hashes of seed and ID, so picks for one seed are nested across fractions

## Shapes

- last method: `collect` (`Vec`, `VecDeque`, `HashMap`, `HashSet`, `BTreeMap`, `BTreeSet`, `String`, `serde_json::Map`, `()`, also inside `Result`/`Option`), `any`, `all`, `find`, `find_map`, `position`, `count`, `sum` of numbers, `for_each`
- adapters inlined before it: `map`, `filter`, `filter_map`, `cloned`, `copied`; anything earlier stays as the loop's source
- closure bodies are inlined as blocks; function paths are called
- `match SOURCE { sc_iter => .. }` keeps the source's temporaries alive as long as the chain did

## Left as written

Unlisted last method, `?`/`return` in a closure, `move` or async closure, function held in a local, auto-dereferenced receiver, other collection, written by a macro.

## Known differences from the chain

- capacity: `collect` from `vec::IntoIter` may reuse the source's buffer; the loop allocates anew
- `BTreeSet`/`BTreeMap` are filled by `insert`, not built in bulk; equal but distinguishable set elements would keep the first, not the last
- `String` from `String`s does not reuse the first one's buffer

## Pilot (`pilot/`)

```sh
python3 pilot/variants.py SUBJECT places.json target/debug/style_cost OUT  # original, all, 5 picks of 100, placebos, 20 edited functions
sh pilot/mono.sh OUT                                    # which variants change the codegen units
taskset -c CPUS python3 pilot/measure.py OUT SECONDS    # on a reserved server, OUT in memory
python3 pilot/analyze.py OUT/results.jsonl SECONDS_PER_VARIANT_AND_ROUND
```

- `measure.py` needs `CARGO_HOME` with our profile and linker settings but no shared cache; elapsed, processor time, and instructions where `perf` may count them; a failed or skipped build stops it
- in amh, renaming or reordering functions leaves every codegen unit's size unchanged (units follow modules, merged to 256), so only the `moved` placebos, wrapping functions in child modules, test layout luck
