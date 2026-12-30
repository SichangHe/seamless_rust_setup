# Resource usage check

(authored by agents unless marked 🧑)

2026-12-30, `setup/shrink`: 40 build folders per run instead of all. On a server with 1,098 (measured there by
another agent, idle priority, `SHRINK_SECONDS=2`): 20 s in all, of which 0.5 s to list the package folders of all; 9,131 units
in the 40 folders, 556 MB freed. With the normal 20 s for comparing, a run can take longer.

2026-12-26, `setup/shrink` and `experiments/go_match` on an idle 32-core server. `shrink` reads build folders once
(25 GB the first time, then only new files), lowest priority, 36 s for 74 folders, at most every 6 hours; builds wait
meanwhile. `go_match`: 2 builds at once, 8 jobs each, about 2 GB of files on disk, 4 minutes, deleted afterwards.

2026-12-24, ded6237, `stub_unused.sh`, `fewer_generics.sh`, `no_proc_macros.sh` on a shared 56-core server:
at most 24 jobs in total, lowest priority, waits while the load is above 40-45, 15 GB of files
in memory, no disk writes; 1 to 2 minutes per project and step, TeamTypeV up to 5. The emptied
libraries can make the compiler hang if a needed function is missing: every build has a time limit.

2026-12-23, e1a1730, `experiments/debug_info` on an idle 32-core server, all files in tmpfs:
6 cold builds together at 5 jobs each, then single edits at 8 jobs, `nice 19`, 90 s limit,
about 7 GB of memory, deleted afterwards. Under a minute in total.

2026-12-23, ea9f3e3, `experiments/shared_cache`, on three machines. Network drive: at
most 150 MB per machine and probe, 1.3 GB of cache files in total, a few seconds at a time.
Builds: 8 jobs (4 on the busy machine), `nice 19`, 50-100 s limit, all files in tmpfs, no
network. kache 2.5.1 (third party): its daemon and store ran only inside the sandbox.
Lesson: tmpfs is memory. 7 GB of test files on a 62 GB machine that was already full made
it swap. Check free memory first and delete each run's folder before the next.

2026-12-22, 7cad153, `experiments/compile_cost`. Bounded plan, run on a shared server:
5 projects, cold dev builds, at most 2 rounds per configuration. All sources,
registry and targets in tmpfs (peak seen 28 GB, new builds refused above
40 GiB), so no build I/O reaches the disks. 8 Cargo jobs, `nice 19`, 15 min
limit per build. Dependencies' build scripts compile C (libgit2, OpenSSL
probes, ring); that is included in the job limit. Usually one build at a time,
briefly up to three (24 jobs of 128 cores). Everything deleted afterwards.

2026-12-21, 2de01ea, unpublished copy of amh on a shared server. Checked
`build.rs` (Git queries), locked dependency tree, registry build scripts
and system SQLite/OpenSSL availability. Expect compiler probes, native
ring compilation and linking. No application or test execution. Four
configurations in sequence, one cold and one edited test compilation
each. Offline after fetching locked sources into private tmpfs. Two
CPUs, two Cargo jobs, idle I/O priority, 8 GiB cgroup including newly
allocated tmpfs pages, no swap, 180 s per compilation. Check size at
each step and stop above 4 GiB per target. Remove each target before
the next configuration. This is a bounded exception to the pause below.

2026-12-21, 59bd0fe. The compile cost study inspected existing logs and
its (50c6805) artifacts read-only. One target tree, about 17k
distinct files, low-priority metadata scans capped at 8 seconds, ELF
section headers for one binary. No builds or artifact writes.

Check date: 2026-12-18. Commit checked: bcfd188. Method: static reading only; nothing was run, so actual CPU, memory, disk and I/O figures are unknown.

## setup/ (installer)

- `get.sh`, `install.sh`: download one tarball (and optionally the Wild linker) into a `mktemp -d` dir removed on exit; copy a few small files. Light.
- `rustc-wrapper` starts `gc` in the background under `nice -n 19 ionice -c 3`, at most once per 10 minutes (lock + timestamp).
- `gc`: `rm -rf` of build dirs unused for 14 days (configurable). Deletion of large target dirs can cause a burst of disk I/O, at idle priority.
- `uninstall.sh --purge`: `rm -rf` of the shared build dir; same I/O note.
- Builds themselves use normal rustc/linker parallelism (multi-core); this setup does not add load beyond that.

## experiments/ (benchmarks; paused until a bounded plan exists)

- `compile_speed/bench.py`: 5 timed edits x 10 runs per config, `rm -rf` of the Cargo target before each rebuild; cold builds, linking and dependency downloads can saturate disk and all cores. Optional `-Zthreads=8`.
- `artifact_pool/pool_bench.py`, `portability.py`, `isolated.py`: `shutil.rmtree` of output trees, Cargo fetch and builds; separate/shared target dirs multiply files and cache writes.
- `hot_reload/run.sh`, `interactive/smoke.sh`, `agent_dev/smoke.sh`, `task_monitor/demo.sh`: single `cargo build`s (some release, with Tokio); moderate CPU and disk.
- `experiments/compile_cost/split_crate.sh`, `edit_passes.sh` (checked 2026-12-23): two dev builds of amh and about 20 small rebuilds, 16 jobs, about 80 s on an idle 32-core server, all files in RAM (under 3 GB).
- `experiments/compile_cost/fewer_deps.sh` (checked 2026-12-23): 6 first builds and 9 small rebuilds of amh, 8 jobs, about 150 s on an idle 32-core server, all files in RAM (under 4 GB), downloads crates once.
- `experiments/shared_cache/edit_cached.sh`, `experiments/compile_cost/test_profile.sh` (checked 2026-12-23): amh builds with 8-12 jobs, at most 24 at once on an idle 32-core server, about 2 minutes each; build files in RAM, 141 MB written to the network drive.
- `setup/shared-cache` (checked 2026-12-23, kache 2.5.1 docs and parts of its source): a background process per machine, stops after 30 idle minutes; about 150 MB written per project to the shared folder; daily listing of that folder at idle priority; local store up to 3 GiB.
- `experiments/shared_cache/two_machines.sh`, `stalled_share.sh` (checked 2026-12-23): 3-5 cold builds with 6-8 jobs, files in RAM (about 4 GB per machine).
- `experiments/go_match/dynamic.sh` (checked 2026-12-27): 7 first builds and 56 small rebuilds, 8 jobs at lowest priority, about 6 minutes on an idle server; about 3 GB of build files in RAM.
- `setup/remote-cargo` (checked 2026-12-23): up to 8 jobs at lowest priority on the other machine, not started when it is busy; small rsync per call; build files there are cleaned like local ones.
- `experiments/style_cost/pilot`, `main` (checked 2026-12-27): amh and Cargo rebuilt for hours on 16 processors of a reserved server, never on a shared one; all files in memory. A pair of copies takes about 5 minutes for amh, 13 for Cargo.
- `experiments/plain_json/measure.py` (checked 2026-12-27): 4 processors for 1 to 5 minutes, about 300 MB of files in memory.
- `experiments/equal_features/run.sh` (checked 2026-12-29): 5 projects, 2 variants, 3 at a time on 4 cores each, lowest priority: 5 minutes, about 15 GB of files in memory; load up to 14.
- `macro2code` (checked 2026-12-27): its tests build small projects in the temporary folder, 4 processors, under a minute. The tool itself builds the listed macro crates once into a cache, then takes about 2 s.

Before running any experiment: one project and config, limit Cargo jobs, no automated target deletion or repeated trials, set byte and I/O limits, stop on unexpected growth.

Third-party review covers only behavior visible in these scripts, not dependency internals or installed binaries.

2026-12-30, `setup/test.sh`: about 3 s and at most 12 small compilations at once, below 300 MB in `$TMPDIR`, deleted at the end.

2026-12-30, `cargo macro2code` tests: all at once 50 s, about 8 processors, 400 MB in `~/.cache/cargo-macro2code`, temporary projects in `$TMPDIR` deleted at the end.

2026-12-30, `experiments/loops_json`: 1 processor for the seconds you give, little memory, no disk. The builds measured for `docs/real-project-json.md`: 4 processors for 2 minutes, 1 GB of files in memory.
