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

## Not done

- programs and macro libraries (`.so`): about 3 GB of equal copies, but written in place
- Rust 1.101 instead of 1.100.1: mdbook_ls 833 instead of 925 MB, one build
