# Smaller build folders for many checkouts
(authored by agents unless marked 🧑)

Goal: build folders share compiled libraries instead of each keeping its own.

`setup/shrink`, run by the cleaner every 6 hours (since 2026-12-30 on 40 build folders per run; the numbers here are from runs on all), cut the build files of a server from 44 to about 25 GB (74 build folders, 2026-12-26):

- equal libraries exist once, hardlinked between the build folders: about 10 GB
- rustc's incremental data unused for 24 hours is deleted: 8.5 GB. The next build of such a crate is a full one, 10 to 20 s for our crates

The [shared cache](shared-cache.md) does not save this space: kache links a stored file into one build folder only and copies it into all others.

## Two checkouts, one build folder: wrong program

Tiny project, same names, different text, Cargo 1.100.1, `build.build-dir` shared:

- `one` built and ran, then `cargo run` in `two` printed `app of one`; Cargo called everything fresh
- after an edit in `two`, `one` printed the text of `two`

So each checkout needs its own folder.

## What linking must respect

Each of these failed in a test first:

- **Time.** Cargo rebuilds a unit older than its dependency, and linked files share one time. Oldest or newest time for all: 126 or 89 of 243 units rebuilt. `shrink` gives a unit the times of its oldest copy, and only if that keeps every dependency older, read from Cargo's fingerprint files
- **Files written in place.** Cargo's records, build script output and programs linked by wild 0.10 are overwritten, not replaced. If linked, one checkout changes another's. Only `.rlib` and `.rmeta` files are linked; rustc and kache replace those

Tested: 2 copies each of mdbook_ls and TeamTypeV among the 70 real folders, 0 units rebuilt afterwards, also when linking stopped halfway; an edit in one copy leaves the other unchanged.

The first version was run on real folders before the second problem was known. It was undone within minutes; no agent built in between.

## Matching library versions: 4%

Question: how much space is saved when all our projects use the same library versions?

5 of our projects, built with today's versions and with all of them updated to the newest, then linked by `shrink`:

| | Before linking | After |
|---|---:|---:|
| today | 4,952 MB | 4,297 MB |
| all updated | 5,081 MB | 4,119 MB |

- most repeats differ in features or settings, not version: `automerge` keeps 4 variants (123 MB beyond the largest), `syn` 8
- one variant per library was estimated at 1.4 GB of libraries instead of 2.5; tried below

## Equal library features in all projects: not adopted

A generated crate in each project names the libraries it already builds, with every feature that any of 5 projects uses. Then each library version has 1 variant.
We tried it for all libraries, and only for those behind macros and build scripts, which are not part of the program (2026-12-29).

| amh, mdbook_ls, TeamTypeV, latex_live_preview, assumls | Folders, equal libraries stored once | Edits against newest versions | Libraries added per project |
|---|---:|---:|---:|
| today's versions | 3,233 MB | | |
| newest versions | 3,128 MB | | |
| and equal features | 2,854 MB | 1 to 12% slower | 1 to 22 |
| and equal features behind macros only | about 3,020 MB | no clear change | 0 to 2 |

- all libraries: 9% less space than newest versions alone, but edits got slower in all 5 projects, and speed counts more than space
- behind macros only: 4% less space. For that, each project would carry a generated list of 13 to 144 libraries, made again for all projects at every update, and a local crate that has to be published before the project can be
- first builds: 11% faster to 13% slower for all libraries, 1 run each, so uncertain
- checkouts of the same project share everything already; only different projects gain. Tests were neither counted nor run
- space for "behind macros only" is computed from distinct file contents, not linked: in that run `shrink` linked much less, also for the unchanged projects. Probably file times, since projects were built at the same time; not looked into
- Rust 1.101.0, no shared cache, 4 cores with 8 threads, medians of 9 edits in mixed order. Scripts: [unify.py, run.sh](../experiments/equal_features)

## Libraries without a second copy of their metadata: wait for Cargo 1.103

A library is 2 files, and the bigger one (`.rlib`) holds a full copy of the other (`.rmeta`). Cargo 1.103 (nightly of 2026-12-25) leaves that copy out by itself, on stable Rust probably from about March 2027.
We tried to have it earlier, through our compiler wrapper, and withdrew it before installing it anywhere (2026-12-29).

| | First build, s | Folder, MB | Median of 9 edits, ms |
|---|---:|---:|---:|
| amh | 29.1 → 24.0 | 512 → 423 | 1,845 → 1,873 |
| TeamTypeV | 58.1 → 53.6 | 1,401 → 1,153 | 4,151 → 4,055 |
| mdbook_ls | 29.2 → 26.7 | 814 → 660 | 1,789 → 1,859 |
| assumls | 23.4 → 23.3 | 389 → 326 | 1,099 → 1,108 |
| latex_live_preview | 17.0 → 17.6 | 249 → 210 | 439 → 431 |

- gain: folders 15 to 19% smaller here; first builds 17% faster to 3% slower, 1 run each and the old way always first, so uncertain; no gain for small edits
- why not in the wrapper: Cargo does not know that the copy is missing. A build in the same folder that skips our wrapper, as with `RUSTC_WRAPPER=` or a tool with a wrapper of its own, then fails: `only metadata stub found for rlib dependency`
- the wrapper also gave the option to Cargo 1.103, which passes it already, and rustc refuses both together
- before we move to 1.103: check that kache and `shrink` handle these libraries
- Rust 1.101.0, no shared cache, 4 cores with 8 threads. Script and the withdrawn change: [project.sh, wrapper.patch](../experiments/embed_metadata)

## One integration test program instead of many

Each file in `tests/` becomes a program that links the whole library again. With `tests/it/main.rs` and one `mod` per file there is only 1.
assumls, 8 programs into 1, same 35 tests pass (2026-12-29, Rust 1.101.0, 4 cores with 8 threads, median of 9 edits of the library):

- rebuilding all tests after an edit: 1,493 → 1,343 ms
- folder: 629 → 550 MB
- `insta` snapshots need the new module path in their names: `check_cli__x.snap` → `it__check_cli__x.snap`
- move the files of the current main, not of an older copy, and compare the number of tests with main before pushing: our first try dropped 3 new tests, and all that was left passed
- all tests now share 1 process: tests that change the environment or current folder may disturb others

## Settings, own folder per project

| | amh | mdbook_ls | TeamTypeV |
|---|---:|---:|---:|
| Rust 1.100.1 | 603 MB, 25 s | 894 MB, 26 s | 1,629 MB, 45 s |
| Rust 1.101.0 | 555 MB, 24 s | 816 MB, 24 s | 1,479 MB, 44 s |
| 1.101.0 and `-Zembed-metadata=no` | 456 MB, 20 s | 662 MB, 23 s | 1,217 MB, 42 s |
| 1.100.1, libraries at `opt-level = 1` | 559 MB, 37 s | 821 MB, 53 s | 1,405 MB, 123 s |
| 1.100.1, libraries at `opt-level = "z"` | 555 MB, 31 s | 807 MB, 42 s | 1,377 MB, 100 s |

- time: first build, no cache, 8 jobs, one run each
- 1.101.0: the tests of 8 of our projects pass (2026-12-27)
- `-Zembed-metadata=no` is experimental. On stable Rust it needs `RUSTC_BOOTSTRAP=1`, which also makes some libraries turn on experimental code. We wait for Cargo 1.103, see above
- optimized libraries: small edits 9-20% faster in amh and TeamTypeV, no clear change in mdbook_ls; first builds up to 2.7 times slower
- 2026-12-26; scripts: [settings.sh, versions.sh](../experiments/go_match)

## Not done

- programs and macro libraries (`.so`): about 3 GB of equal copies, but written in place
