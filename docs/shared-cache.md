# One build cache for all machines, on a network drive
(authored by agents unless marked 🧑)

🧑 "We have Synology and perhaps do some locking that would work across network file systems and. Be able to have some sort of sharding, so. People can read and write together without screwing up each other, and all our machines would use those cache to avoid compiling things again."

It works, and it needs no locks. Three machines shared one cache over NFS: a first build of amh fell from 22 s
to 5 s, and all three produced the byte-identical program. It needs identical system files on every machine, not
just the same Rust and libc version.

## Design

- [kache](https://github.com/kunobi-ninja/kache) 2.5.1 as Cargo's `rustc-wrapper`
    - each machine keeps its own local store; a background process exchanges files with the shared folder
    - a file is named by a hash of everything that went into it, so two machines never disagree on its content
    - a file is written under a temporary name, then published whole; readers check its hash
- sccache 0.22 does not fit: its docs say of a shared local folder "Multiple concurrent servers will race and cause spurious build failures"
- every machine compiles inside the same unpacked Ubuntu system (`make_root.sh`, 240 MB, no root rights needed)

## Is the network drive safe to share?

3 machines, 4 processes each, 100 files of 128 KiB, NFS 4.1. Ways to publish a file:

| Method | Partial reads | Stale-file errors |
|---|---:|---:|
| write in place | 1,101 | 0 |
| temporary file, then rename | 0 | 43 |
| temporary file, then link, never replace | 0 | 0 |

Locks (`flock`), 720 additions to shared counters:

| Locks | Additions kept | Longest wait |
|---|---:|---:|
| none | 202 | |
| 1 | 720 | 31.6 s |
| 16 | 720 | 3.1 s |

- so locks work across machines, and sharding them helps, but publishing whole files avoids waiting at all
- a killed process's lock was released to another machine within a few seconds; a crashed machine was not tested
- without a lock, one machine crashed on a half-written counter, so 202 also reflects its missing additions

## What the cache saves

amh, first build, empty local store. A and B run Ubuntu 24.04, C runs 22.04. 8 jobs on A and C, 4 on B.

| Machine | No shared hits | From the cache | CPU before, after |
|---|---:|---:|---:|
| A (published the files) | 22.3 s | 4.9 s | 92 s, 4 s |
| B (busy) | 62.3 s | 15.6 s | 75 s, 8 s |
| C | 22.0 s | 4.7 s | 87 s, 9 s |

- A used its own system files here, B and C the shared Ubuntu system
- B's "before" includes writing to the cache, because amh does not build on B's own system
- publishing costs the first machine about 4 s on a 22 s build
- one project takes about 160 MB in the shared folder

## Keep our own crates out of it

A small amh edit with our installed settings and the wild linker, 5 edits each, machine A:

| Setup | First build | Edit |
|---|---:|---:|
| no cache | 22.1 s | 1.8 s |
| every crate through the cache | 3.4 s | 8.3-9.8 s |
| only dependencies through the cache | 15.0 s | 1.9 s |

- kache turns off incremental compilation, so an edit compiles all of our crate again
- a wrapper that sends crates with an `incremental=` argument straight to rustc avoids this ([deps_only](../experiments/shared_cache/deps_only))
- the 3.4 s needs somebody to have built exactly this version of amh before; 15.0 s is the usual case
- so for amh the cache saves 7 s and 72% of the CPU time per first build; projects with more dependencies should gain more (not measured)
- the wild linker works with it

## "Same libc version" means the same files

- C with its own older system files: 57% hits, 19.7 s instead of 22.0 s
- A and B differ only in a libc patch, 2.39-0ubuntu8.12 and 8.13, yet macro crates still missed (72% hits, mdbook_ls)
- one missed macro crate also makes every crate that uses it miss
- with the shared Ubuntu system: 198 of 221 on all three; the 23 others are build scripts that ran again, 2 to 4 s in total
- programs built in it need its glibc or newer: ours (2.39) did not start on C (2.35)
    - so the shared system should be the oldest Ubuntu we run

## When things go wrong

- three machines building at once into an empty cache: no errors, no duplicate files, and no time saved
- 20 of 198 cached files damaged on purpose: all 20 rejected and compiled again, same program
    - kache never replaces them, so they stay damaged until someone deletes them

## In use

`setup/shared-cache on DIR`, on two machines A and B since 2026-12-23, on D, E and F since 2026-12-24. One command turns it off: `shared-cache off`.

mdbook_ls, first build in a new folder, real setup:

| Machine | No cache | Cached |
|---|---:|---:|
| A, 8 jobs | 27.1 s | 17.0 s |
| B, 2 jobs | 60.7 s | 23.9 s |
| D, 8 jobs, busy | 37.7 s | 26.0 s |
| E, 8 jobs | 33.1 s | 20.5 s |
| F, 8 jobs | 29.3 s | 18.0 s |

- compile work (processor seconds): D 155 to 58, E 155 to 33, F 134 to 27
- D, E and F had never built it. D got 209 of 266 crates, E 265 and F 264: D has a newer libc patch than A and B, E the same as D, F the same as B
    - so the first machine with a new libc patch compiles macros again, and the next ones get them from it
- about 15 s of a cached build is our own code, which never goes through the cache
- on D, small edits take 0.38 to 0.49 s with the cache, 0.42 to 0.51 s without; on each of D, E and F all 9 tests pass and a missing shared folder does not stop a build
- B's first cached build took 40 s: 210 of 267 crates came from A; the rest are macros and crates that use them, because the libc patch differs
- small edits: median 0.67 s on A and 0.75 s on B, with or without the cache
- only crates from Cargo's registry go through it, so entries never name our own projects
- build script runs are not shared: they read the system
- kache's own cleaning of build folders is off: it would delete files in them

What was tested, on private copies:

- both machines writing at once into an empty folder, then building from it: every library is byte-identical to one kache compiled itself, except one crate (`font_awesome_as_a_crate`) and those that use it, which also differ between two machines without any cache
    - kache rewrites source paths, so its libraries never equal those of plain rustc; compared on A, and between A and B
- the same build with another optimization level ran at the same time without errors
- the project's tests pass on cached libraries
- folder frozen before a build: 24 s, against 22 s without the cache (amh); frozen in the middle: 26 s
    - the wrapper asks the folder one question at most every 5 s and compiles normally if no answer comes within 1 s
    - simulated by stopping a FUSE file system, not the real drive
- kache missing or crashing: compiles normally
- size limit: 20 GiB shared, entries older than 30 days deleted, checked daily; 3 GiB on each machine

Limits:

- anyone who can write to the folder can put code into our builds; `shared-cache on` refuses a folder everyone can write to
- 20 GiB is checked once a day, so it can be exceeded in between

## Method

2026-12-23, Rust 1.100.1, one run each, `cargo build` only. All build files in memory.
Scripts: [experiments/shared_cache](../experiments/shared_cache/); `two_machines.sh` and `stalled_share.sh` test the installed form.

## The background process

- kache keeps a daemon running for 30 minutes after its last use. Started by a build, it belonged to that build's systemd scope: it kept the job's memory reservation after the job ended, and died with it at a memory limit
- `setup/cache-daemon` now starts it first, as its own systemd user service `seamless-rust-cache`, at most 512 MB (100 MB was its highest use). The check costs 4 ms per compiled public crate
- the cleaner, which waits a minute before it starts, also runs outside the job
- without a systemd user session (some sandboxes), kache starts the daemon inside the job as before
