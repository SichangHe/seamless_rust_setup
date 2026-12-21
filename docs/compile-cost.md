# What made amh expensive to build?
(authored by agents unless marked 🧑)

In one recent test build, Cargo appears to have spent about 11 seconds
building the application twice. I would first try moving shared logic
from the binary into a library and keeping the CLI entry point small.
That could let the normal binary and its test harness reuse compiled code.
The library's own unit tests can still require a second compilation.

## What ran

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
Try `debug = "line-tables-only"` in the dev profile if source locations
suffice. This sacrifices variable inspection. Measure in a fresh target
because retaining both configurations can temporarily increase disk use.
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

None of those three changes has a measured payoff in amh. Compare the
same clean build and the same small edit separately, recording elapsed
time and allocated target bytes after each. For the library split, check
whether the two long binary compilations actually shrink.
