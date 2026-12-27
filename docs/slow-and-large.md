# Why our Rust projects compile slowly and fill the disk
(authored by agents unless marked 🧑)

🧑 "Explore what makes our Rust projects compile slow. I've been hinted that. It is dependencies that are large, and things like procedural macros."
🧑 "Another thing is the compilation artifact directory being too large. I would also like to find out why."

Dependencies are the cost of a first build: 87% or more of compile time in all 5 projects.
After a small edit, our own crate's generic code, macros and linking are what is left.
Each project also had its own avoidable waste, and removing that beat any general rule.

## Where a first build goes

Compile seconds summed over crates, from `cargo build --timings`.

| Project | Total | Ours | Macro crates |
|---|---:|---:|---:|
| amh | 90 | 13% | 9% |
| mdbook_ls | 150 | 9% | 13% |
| crawler | 165 | 1% | 11% |
| TeamTypeV | 317 | 5% | 9% |
| superterm | 358 | under 1% | 9% |

- "Macro crates" counts macro crates and parsers such as `syn`, recognized by name
- it misses ordinary crates that are compiled a second time because a macro uses them
    - crawler: 112 crates are compiled twice, 40 of its 165 s
- `crawler` is a private project of ours
- superterm compiled fully but failed to link, because the server's glibc is too old for one of its libraries
    - its own crate is therefore undercounted

## Where our own crate's compile goes

Seconds in compiler passes. Each number is one of two runs that agreed within 6%.

| Crate | Full | Copying generics | Macros |
|---|---:|---:|---:|
| amh | 10.6 | 1.7 | 0.2 |
| mdbook_incremental_preview | 8.2 | 4.1 | 0.1 |
| teamtypev | 10.4 | 1.3 | 0.4 |

| Crate | Small edit | Macros | Linking |
|---|---:|---:|---:|
| amh | 1.9 | 0.2 | 0.4 |
| mdbook_incremental_preview | 1.4 | 0.1 | 0.1 |
| teamtypev | 2.8 | 0.4 | 0.9 |

- "copying generics" is the pass that finds which copies are needed; generating their code costs more on top
- macros rerun in full after every edit, so they weigh more there: 16% of a teamtypev edit
    - most of the code that teamtypev's macros write is `tracing` logging
- 78% of amh's estimated generated code is second and later copies, mostly of standard library code (sorting, `Vec`, `BTreeMap`)

## What we tried

Later, larger trials of vendoring, fewer generics and no procedural macros: [vendor-generics-macros.md](vendor-generics-macros.md).

All on private copies.

### Erase types where a library nests them

- 🧑 "Use dynamic objects, or perhaps just actors, instead of. Monomorphization"
- `warp` gives each route a type that contains all earlier routes; we boxed the 6 routes behind one response type
- full compile 8.2 to 5.8 s, small edit 1.4 to 1.1 s, 13 lines added or changed
- 21 requests over 7 paths returned the same responses, and both websockets still connect
- cost: one heap allocation per route tried, per request
- in mdbook_ls since 2026-12-27, measured again by its maintainer on the newer code: full compile 6.8 to 5.6 s (18%, 3 runs each); after an edit that only adds a comment, no gain (0.70 and 0.72 s)

### Drop macros that pull in a second copy of a library

- 🧑 "get rid of procedural macros"
- crawler's `sqlx::query!` runs inside the compiler, so the Postgres driver and Tokio get compiled twice
- its default build does not use the macro at all; one optional tool does, in 5 places
- turning those 5 into `sqlx::query` compiles, but we did not run it against a database
- cost: the compiler no longer checks those 5 queries against the database

### Stop building unused outputs

- TeamTypeV and its dependencies `iroh` and `iroh-relay` each also build a C-style shared library (`cdylib`)
- nothing in the TeamTypeV repository uses them; outside users are unknown
- without TeamTypeV's own, a small edit compiles in 2.2 s instead of 2.8 s
- TeamTypeV's build script also compiles all of `automerge` to re-check one tracked file; since 2026-12-27 a test does that instead

### Vendoring has a catch

- 🧑 "vendor only the code extracted from dependencies that we need"
- Cargo treats vendored code as ours and keeps incremental caches for it
- `[profile.dev.package.NAME] incremental = false` turns that off; `debug = false` there should drop their debug information too (not tried)

## Cold builds with the fixes

Mean of 2 runs, seconds and MiB of `target/`.

| Build | Default | With `setup` |
|---|---:|---:|
| amh | 21.5 s, 943 | 18.8 s, 552 |
| mdbook_ls | 27.0 s, 1793 | 25.5 s, 913 |
| crawler | 20.7 s, 1253 | 19.2 s, 837 |
| crawler without sqlx macros | 15.4 s, 986 | 14.3 s, 587 |
| TeamTypeV | 56.3 s, 3926 | 45.2 s, 1633 |
| TeamTypeV without cdylib | 55.2 s, 3799 | 46.2 s, 1765 |
| and without automerge in the build script | 54.5 s, 3623 | 45.2 s, 1688 |

- debug information is the largest single cause of big targets: `setup` removes 33-58%
- removing sqlx macros from crawler saves 26% time and 21% space; with `setup`, 31% and 53%
- the TeamTypeV fixes do not speed up first builds; their gain is the faster small edit
    - with `setup` its target even grows, probably because vendored crates count as ours and keep debug information

`setup` is the debug-information part of [our global settings](../setup/config.toml). It leaves out the
faster linker and the build directory move.

## How much debug information to keep

🧑 "Let's only keep what we actually use or may use."

We use backtraces, and found no debugger use. Sizes in MiB, edits as the median of 3 rebuilds.

| Project | Level | Target | Program | Edit (ms) |
|---|---|---:|---:|---:|
| amh | full | 977 | 140 | 1,505 |
| amh | lines | 566 | 43 | 1,470 |
| amh | none | 527 | 33 | 1,391 |
| mdbook_ls | full | 1,789 | 216 | 1,863 |
| mdbook_ls | lines | 909 | 59 | 1,675 |
| mdbook_ls | none | 862 | 51 | 1,637 |

- "lines" is our setting: file and line numbers for our own crates, nothing for dependencies
- "none" saves only 5 to 7% more, and backtraces then lack file and line numbers
    - the panic message itself keeps its file and line either way
- the edit times differ by less than the runs vary, except full against the others for mdbook_ls
- in a crate's own `Cargo.toml`, leave out `split-debuginfo = "unpacked"`: Windows compilers reject it
- 2026-12-23, idle 32-core server, Rust 1.100.1, default linker; script: [experiments/debug_info](../experiments/debug_info/measure.sh)

## Where a small amh edit goes now

One added unused function, our settings and the wild linker: 1.89 s (3 edits, within 15 ms). Compiler passes of the third edit:

| Part | Seconds |
|---|---:|
| macros, name lookup, type checks, lints | 0.56 |
| finding the needed generic copies and generating code | 0.36 |
| linking | 0.27 |
| saving the compiler's caches for the next edit | 0.19 |
| not labelled by the compiler | 0.34 |
| Cargo and process start | 0.17 |

- the machine code generator itself (`LLVM_passes`) takes 0.01 s, so another backend cannot help here
- most of these passes walk the whole crate, however small the edit; amh is one crate
- 2026-12-23, idle 32-core server, Rust 1.100.1; script: [edit_passes.sh](../experiments/compile_cost/edit_passes.sh)

## Does splitting amh into several crates help edits?

Only a little, unless its modules are untangled first.
We moved the 13 modules that need no others (7,500 of 40,800 lines) into a library crate.

| Edit in | One crate | Split |
|---|---:|---:|
| the large remaining part | 1.78 s | 1.54 s |
| the moved part | 1.78 s | 2.07 s |

- an edit in the moved part is slower because both crates are compiled again
- 39 of the 182 commits since Nov 20 touched the moved part, so the average edit would go from 1.78 to about 1.65 s, 7% (weighted by commits, not by real rebuilds)
- the other 33,000 lines are one group of 36 modules that all need each other, directly or not, so Rust cannot split them as they are
- the most edited modules (`watch`, `actions`, `zulip`, `cli`) are in that group
- inference, not tested: time falls about 0.03 s per 1,000 lines moved out, so a crate holding only `watch`, `actions`, `cli` and `main` (6,600 lines) would rebuild in about 0.7 s; that needs a rewrite of how the modules call each other
- 7% counts, and more needs the modules untangled first; for new projects, keep modules free of circular use so that a split stays possible
- 5 edits per number, all within 75 ms; scripts: [split_crate.sh](../experiments/compile_cost/split_crate.sh), [module_graph.py](../experiments/compile_cost/module_graph.py)

### In amh since 2026-12-27

Its maintainer moved 17 modules into a library crate and sent collecting, extending and sorting through [shared functions](vendor-generics-macros.md). Their measurement on the released code, 8 interleaved rounds, one added unused function:

| Edit in | Before | Split | Split and shared functions |
|---|---:|---:|---:|
| the large remaining part | 1.92 s | 1.70 s | 1.60 s |
| the moved part | 1.89 s | 2.27 s | 2.19 s |

- average edit about 10% faster, weighted by the commits above; edits in the moved part 16% slower
- shared functions alone: 2-5% faster, less than the 9% of our trial, and 2 rounds disagreed even on the direction. Running speed unchanged
- `split_crate.sh` fits the older code only

## Do fewer dependencies help amh?

First builds yes, edits no. We tried two cuts on a private copy.

| amh dev build | Crates | First build | CPU | Folder | Edit |
|---|---:|---:|---:|---:|---:|
| as it is | 167 | 21.6 s | 81 s | 579 MiB | 1.8 s |
| one TLS library | 161 | 20.2 s | 72 s | 545 MiB | 1.8 s |
| and `imap` without its regular expression | 155 | 18.4 s | 66 s | 519 MiB | 1.8 s |

- one TLS library: `ureq` brings its own (`rustls`, `ring`), while mail already uses `native-tls`; its `native-tls` feature drops the second one
    - catch: every `ureq` agent must then also be set to `TlsProvider::NativeTls`, or its first HTTPS call panics; amh has 6 such places
    - with that set, a test program fetched a normal site and refused an expired and a self-signed certificate
- `imap` pulls in the whole `regex` engine for one line that removes a leading `+ `; a copy with that line rewritten drops 6 crates
- in amh since 2026-12-27, 167 to 155 crates; its maintainer's own timing was too noisy to confirm the gain
- for new projects: choose one TLS library at the start, and look at what a dependency pulls in (`cargo tree`)
- 2 first builds and 3 edits per row, 8 jobs, idle 32-core server, 2026-12-23; the changed amh was only built, not run; script: [fewer_deps.sh](../experiments/compile_cost/fewer_deps.sh)

## Test without `--release`

amh after a change to code in use: rebuild, then run all 331 tests. 12 jobs, 3 edits.

| Command | First build | Rebuild | Tests run |
|---|---:|---:|---:|
| `cargo test` | 21 s | 3 s | 3 s |
| `cargo test --release` | 41 s | 22-25 s | 3 s |

- same tests, same results; optimizing the tests saved no time
- with 2 jobs a release rebuild took over 80 s, the plain one about 4 s
- incremental release builds do not fix it: over 25 s with 2 jobs
- keep `--release` for benchmarks and for tests that compute for long
- script: [test_profile.sh](../experiments/compile_cost/test_profile.sh)

## When tests compute a lot: optimize them lightly

TeamTypeV fully optimizes its tests, because they are slow otherwise. Seconds after an edit in its daemon:

| Test setting | Compile | 95 daemon tests | All 341 tests |
|---|---:|---:|---:|
| own code and libraries at 3 (now) | 29 | 50 | 73 |
| own code at 1, `lto = "off"`, libraries at 3 | 14-17 | 53 | 87 |
| own code at 3, `lto = "off"` | 19 | 55 | 88 |
| own code at 1, libraries at 3 | 28 | | 85 |
| own code at 0, libraries at 3 | 6 | 166 | 128 |
| everything at 0 | 6 | | over 300 |

- the second row was best on that day: a full run took as long as now, a partial one 10 to 15 s less
- `lto = "off"` matters most: by default, optimized builds also optimize across the pieces of our own crate, again after every edit
- do not judge by the compile time alone: unoptimized own code compiles fastest but makes the daemon tests 3 times slower
- not applied: a day later, with many more heavy tests, the second row was no longer better. Library tests only: compile 16 to 10 s, all 367 tests 150 to 181 s
    - so measure again when the tests change; light optimization pays only while compiling takes longer than testing
- one run per test number, 3 edits per compile number, 8 jobs, 32-core server at load 4 to 13, 2026-12-23; script: [test_levels.sh](../experiments/compile_cost/test_levels.sh)

## How we measured

- 2026-12-22, shared server at load 25-45 of 128 cores, 8 Cargo jobs, all files in RAM
- first-build shares: Rust 1.92.0, except TeamTypeV and superterm on 1.100.1; cold builds with fixes: 1.100.1
- time differences under about 10% are within what the shared machine could cause; sizes repeat exactly
- `cargo build` only, except where a section says otherwise
- scripts: [experiments/compile_cost](../experiments/compile_cost/README.md)
- earlier study of amh alone: [compile-cost.md](compile-cost.md)
