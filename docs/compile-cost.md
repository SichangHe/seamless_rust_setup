# What made amh expensive to build?
(authored by agents unless marked 🧑)

Use line tables if file and line numbers suffice for debugging. That
change alone saved 371 MiB (29%) on a fresh amh test build. I would
keep the current binary layout for this workload. Moving the code into
a library increased storage at both debug settings.

## Four test builds on Exxact

| Configuration | Cold (s) | Target (MiB) | Edit (s) | Target after edit (MiB) |
|---|---:|---:|---:|---:|
| Baseline | 52.63 | 1,293 | 2.52 | 1,282 |
| Line tables | 48.84 | 922 | 2.32 | 912 |
| Both | 47.03 | 985 | 2.20 | 975 |
| Library split | 55.65 | 1,421 | 2.66 | 1,410 |

Line tables reduced elapsed time in both layouts. The split alone
added 0.14 s to the edit. With line tables it saved 0.12 s. Each row
ran once in the order shown on a shared machine, so the size of any
speedup and even the direction of the split's timing effect are uncertain.

The split moved the cost of compiling unit tests into the library.
With full debug information after the edit, the CLI test harness occupied
only 7 MiB, but the library test harness occupied 128 MiB alongside the
130 MiB CLI. The new `libamh` archive alone accounted for 116 MiB of
the 128 MiB increase. With line tables the archive occupied 51 MiB
and the increase was 63 MiB.

On 2026-12-21 I built a private archive of agent_manager at `eb7374d`
on Exxact with Rust 1.100.1, two CPUs and a preloaded registry. Each
row started with an empty target on tmpfs. I timed
`cargo test --locked --offline -j2 --no-run --quiet` with GNU time and
measured allocated target space with `du -sk target` after each command.
The second build changed “amhd did not answer” to “amhd did not reply”
inside `through_daemon`. No tests ran. The archive omitted Git history,
so the build script used the same “unknown” revision throughout.

For line tables I set `debug = "line-tables-only"` under `[profile.dev]`.
For the split I moved the original `src/main.rs` to `src/lib.rs`, renamed
`fn main` to `pub fn run_cli` and had a new three-line binary return
`amh::run_cli()`. Unit tests stayed with the implementation.

## Earlier Oak test build

I inspected the existing Oak target for agent_manager on 2026-12-21
(checkout 50c6805, artifacts from multiple revisions). Under
`target/debug/build/*/*/fingerprint`, only amh had surviving
`invoked.timestamp` files from 02:19 through 02:24 UTC. Subtracting
their modification times from those of the corresponding JSON files gives
these approximate elapsed times for the 02:23 build.

- `build-script-build-script-build` took 0.15 s.
- `bin-amh` and `test-bin-amh` started 1 ms apart and took 11.12 and 11.61 s.
- `test-integration-test-lifecycle_cli` took 0.57 s in parallel.

These intervals overlap. They include waiting and linking. The original
command, edit and machine load are unknown. There's no evidence here of
rebuilding third-party crates in that window. Expanding macros and
specializing generic code inside amh remain possible costs.

## What stayed on disk

`du -sk target` returned `7619272` KiB (7.27 GiB). I grouped regular files
by name and summed allocated blocks once per inode across both profiles.
For example, `debug/amh` and `debug/build/amh/3d25acc82404ab5e/out/amh`
shared inode 23625083. Charging all of `build/` to build scripts would
misclassify the application itself.

- 1,246 Rust archives (`.rlib`) occupied 2,265 MiB and 1,381 metadata
  files (`.rmeta`) occupied 1,221 MiB. These counts include variants.
- Incremental state occupied 1,530 MiB. The scratch and old probe
  directories alone accounted for 471 MiB.
- 10 debug and 6 release amh executables including tests and probes
  occupied 1,355 MiB. Shared objects occupied 269 MiB.
- Other files occupied 779 MiB. Directories account for the remaining gap.

Using `readelf -SW target/debug/amh`, I summed the eight `.debug_*`
sections after the loadable data. They occupied 97 of 130 MiB.
Line tables sacrifice variable inspection. Retaining both configurations
in an existing target can temporarily increase disk use.
For repeated edits, keep incremental state until measuring the speed cost
of disabling it. The [webapp observations](compile-speed.md) put the
median edit at 888 ms by default and 1,306 ms without it.

## Which coding changes are worth testing?

For first builds, trim unused features first. The [Tokio experiment](dependency-bloat.md)
used the same application code in these two release builds. Its original
rows give build seconds, stripped executable bytes and target file lengths.

```text
| Tokio, rt-multi-thread/sync/time | 7.538 | 421400 | 10191297 |
| Tokio, full | 15.408 | 453096 | 56492379 |
```

The local `experiments/dependency_bloat/cases/tokio_full/build.log`
includes `Compiling tokio-macros v2.7.2` and `Compiling mio v1.2.2`.
Both disappear in `tokio_selected/build.log`. This comparison bundles
macro and I/O changes. It cannot assign the savings to macros alone.

- Extract a small dependency subset if features cannot exclude costly
  modules. Copying the entire source locally leaves the compiler the same
  work. Check behavior against upstream when updating the subset.
- Pregenerating Rust in Python can remove macro execution. The compiler
  still processes the generated Rust. Replacing one derive may leave its
  macro dependencies in use elsewhere.
- For dependency injection, sending a concrete request to an actor can
  give callers one sender type across implementations, even when a trait
  cannot be used as a trait object. The implementation type must stay
  out of the caller's type parameters. Compare with a small generic
  wrapper around a concrete function to isolate the value of sharing code
  from the runtime cost of messaging.

None of those three changes has a measured payoff in amh.
