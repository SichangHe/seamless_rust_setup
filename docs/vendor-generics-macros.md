# Vendoring, fewer generics, no procedural macros: tried
(authored by agents unless marked 🧑)

🧑 "We would vendor only the code extracted from dependencies that we need. Use dynamic objects, or perhaps just actors, instead of. Monomorphization and get rid of procedural macros and just do. Python scripts, code generation, and slap things into the source directory. Does that make sense?"

Each idea works, and each saves only about 10%, close to what a shared machine lets us measure. Gains of this size count: 🧑 "Saying making a build nine percent is not worth it. It's insane."
We tried all three on private copies; no project was changed.

| Idea | Project | Saves | Costs |
|---|---|---|---|
| keep only used dependency code | all 3 | 9-17% CPU and 5-8% time of a first build, 4-6% disk | copies of 200-600 crates to maintain |
| fewer generics | amh | 9% of a small edit (0.17 s) | edits in 55 files, unusual method names |
| generated code instead of macros | TeamTypeV | 9% of a small edit (0.35 s) | 7,300 more source lines to keep in sync |

What saved more, from [our other measurements](slow-and-large.md): less debug information (33-58% of disk), tests without `--release` (amh rebuild 23 to 3 s), and removing whole dependencies (a second TLS library and `regex` in amh: 19% CPU and 10% disk with a few changed lines).

## Vendor only what we need

Of the machine code compiled for the program's libraries, 54% (amh), 77% (mdbook_ls) and 73% (TeamTypeV) reaches the program. The linker drops the rest. So most code is used, and vendoring has less to remove than we expected.

Extracting code by hand from hundreds of crates is not feasible, so a script approximates it:

1. build the programs and tests, and list the functions the linker kept
2. in a copy of all dependencies, replace every other function's body with `panic!("emptied")`

| Project | Functions emptied | CPU, first build | Elapsed | Disk (MiB) |
|---|---:|---:|---:|---:|
| amh | 76% | 79 to 66 s | 22.6 to 20.8 s | 596 to 563 |
| mdbook_ls | 68% | 118 to 107 s | 26.0 to 24.6 s | 910 to 877 |
| TeamTypeV | 69% | 261 to 230 s | 49.6 to 46.0 s | 1,617 to 1,538 |

- why so little (inference): besides the used code, the compiler still reads all types and signatures, and generic code is compiled where it is used
- deleting types and signatures too would save more; how much is unknown
- the largest single saving in amh is `regex`: 5.8 to 2.1 s summed over its 4 crates. amh has it only because of one line in its mail library `imap`; [a copy of `imap` with that line rewritten](slow-and-large.md) removes them entirely
- so vendor one library where that drops others, rather than trimming all
- the tests found real mistakes: functions marked `inline(always)` or written by attribute macros are hard to trace in the program, and our first versions emptied some that were needed, one of them in the cryptography of TeamTypeV
- a trimmed copy fits one set of features only: TeamTypeV's crate built alone uses another `Mutex` of `tokio` than the whole workspace, and that one was empty
- in the final version all tests pass: amh 363, mdbook_ls 9, TeamTypeV 369

## Fewer generics

We sent all collecting, extending and sorting in amh through shared functions that take `&mut dyn FnMut`, mostly by script.

| amh | Before | After |
|---|---:|---:|
| own crate, full | 13.3 s | 12.0 s |
| small edit | 2.0 s | 1.8 s |
| copies of generic functions | 30,735 | 25,176 |
| program (MB) | 53.0 | 47.2 |

- limit: `cargo check`, which generates no code, takes 0.85 s for the same edit; so all code generation and linking is about 1.1 s
- all tests still pass (amh's 363 and a new one); running speed was not measured, and it probably allocates more
- new code can do this at no cost where types nest deeply; boxing `warp` routes saved [29% of a full compile](slow-and-large.md)

- in amh since 2026-12-27: its maintainer measured only [2-5% per edit](slow-and-large.md) for this alone, with more rounds, and unchanged running speed

## No procedural macros

We replaced all procedural macros in TeamTypeV's non-test code, except helpers inside `tokio::select!`. The code is the macros' own output, plus a Python generator for `async_trait`, `tokio::main` and `docstr`.

| Macro | Time per small edit (ms) |
|---|---:|
| `verus!` (proofs) | 200-260 |
| `serde`, 44 uses | 44-55 |
| `clap` | 26-42 |
| all others | about 15 |

- small edit: 3.8-3.9 to 3.4-3.6 s; full compile of the crate: no measurable change
- first builds do not change: other dependencies still use the same macros
- if no crate used procedural macros, first builds would take 2% (amh), 7% (TeamTypeV) or 15% (mdbook_ls) less time; calculated by replaying the measured build without them, not built
- so `serde` and `clap` are fine. Keep large `verus!` blocks in a crate that changes rarely (suggestion, not tried)
- all 369 library tests pass; not checked: proofs, macOS and WebAssembly builds. The generated `serde` code fits one exact version

## Where the disk space goes now

After our debug setting, in MB:

| | amh | mdbook_ls | TeamTypeV |
|---|---:|---:|---:|
| compiled libraries (`.rlib`) | 220 | 390 | 809 |
| library descriptions (`.rmeta`) | 123 | 199 | 348 |
| caches for the next edit | 178 | 181 | 189 |
| macros and build scripts | 37 | 96 | 199 |
| programs and the rest | 62 | 80 | 135 |

Libraries are over half everywhere, so fewer dependencies, or [one cache for all projects](shared-cache.md), cut the most.

## How we measured

- 2026-12-24, shared 56-core server at load 18-23 (vendoring) and 25-50 (the rest), Rust 1.100.1, our linker and debug setting, 8 jobs, lowest priority, all files in memory
- vendoring: mean of 2 first builds each, alternating; earlier versions of the tool gave 11-20% CPU
- generics and macros: median of 5, alternating; the ranges of edit times overlap, so 9% is approximate, but both kinds of edit gained, and for macros a second round agreed
- time per macro: from the compiler's own profile (`-Zself-profile`), read with [macro_times.py](../experiments/compile_cost/macro_times.py)
- scripts: [stub_unused.sh](../experiments/compile_cost/stub_unused.sh), [fewer_generics.sh](../experiments/compile_cost/fewer_generics.sh), [no_proc_macros.sh](../experiments/compile_cost/no_proc_macros.sh), [analyze.sh](../experiments/compile_cost/analyze.sh)
