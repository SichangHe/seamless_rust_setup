# Compile cost experiments
(authored by agents unless marked 🧑)

Findings: [docs/slow-and-large.md](../../docs/slow-and-large.md).

ROOT must be a tmpfs directory with project sources (`git archive`) in `ROOT/src/PROJECT`

- `measure.sh`: cold build with Cargo's per-crate timings
- `timings.py`: attribute that time to crates, macros and build scripts
- `sizes.sh`: target size by file type
- `own_crate.sh`: compiler passes for our own crate, in full and after a small edit
- `mono.py`: which generic code is copied into our crate
- `box_routes.py`: erase warp route types in a private copy
- `compare_routes.sh`: check that the boxed server still answers the same
- `fixes.sh`, `make_variants.sh`: cold builds of each project with and without the fixes
- `split_crate.sh`: edit times before and after moving amh's independent modules into a library crate
- `fewer_deps.sh`: amh with one TLS library, and with `imap` changed to need no `regex`
- `test_profile.sh`: rebuild and run amh's tests after an edit, with and without `--release`
- `test_levels.sh`: the same for TeamTypeV at three optimization levels, with part of the tests and all of them
- `env.sh`: toolchain and folders for the scripts below, findings in [vendor-generics-macros.md](../../docs/vendor-generics-macros.md)
- `stub_unused.sh`, `used_lines.py`, `stub_unused/`: empty all dependency functions that no program of the build contains, then time and test
- `analyze.sh`, `used_code.py`, `whatif.py`: share of each library's code that reaches the program; a measured build replayed without macros or named crates
- `fewer_generics.sh`, `generics_apply.py`, `generics_shared.rs` (goes to `src/shared.rs`): amh with shared collecting and sorting
- `no_proc_macros.sh`, `gen_impls.py`, `macro_times.py`: TeamTypeV with generated code instead of procedural macros; time per macro
- `module_graph.py`: run in a crate's root; prints groups of modules that need each other

Limits: 8 jobs, `nice 19`, one timed build at a time, a time limit per build, no disk writes outside tmpfs
