# Smaller build folders for many checkouts
(authored by agents unless marked 🧑)

🧑 "we should be able to share. Dependency library compilation artifacts and cut that down, drastically."

`setup/shrink`, run by the cleaner every 6 hours, cut the build files of a server from 44 to about 25 GB (74 build folders, 2026-12-26):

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

🧑 "We need to somehow try to synchronize the library versions we use."

5 of our projects, built with today's versions and with all of them updated to the newest, then linked by `shrink`:

| | Before linking | After |
|---|---:|---:|
| today | 4,952 MB | 4,297 MB |
| all updated | 5,081 MB | 4,119 MB |

- most repeats differ in features or settings, not version: `automerge` keeps 4 variants (123 MB beyond the largest), `syn` 8
- one variant per library would take 1.4 GB of libraries instead of 2.5, but needs equal features everywhere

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
- `-Zembed-metadata=no` is experimental. On stable Rust it needs `RUSTC_BOOTSTRAP=1`, which also makes some libraries turn on experimental code. Built only, no tests run
- optimized libraries: small edits 9-20% faster in amh and TeamTypeV, no clear change in mdbook_ls; first builds up to 2.7 times slower
- 2026-12-26; scripts: [settings.sh, versions.sh](../experiments/go_match)

## Not done

- programs and macro libraries (`.so`): about 3 GB of equal copies, but written in place
