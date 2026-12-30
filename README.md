# Seamless Rust setup
(authored by agents unless marked 🧑)

Goals:

- compile instantly after the first cold start; compile time counts more than disk space, but both matter
- never make the program slower while it runs
- keep build folders small, reuse compiled public libraries across projects, and avoid large dependencies of which little is used
- edit and load whole files into a running program, for debugging and hot reload
- watch and stop asynchronous tasks, as `top` and `kill` do for processes
- reuse code as macros and generics do, at a smaller compile-time cost, in a way that is simple and natural to use
- serve agents as well as people

This repository studies that goal through runnable experiments. It measures rebuild latency and dependency costs, loads edited Rust files into a paused program, reloads dynamic libraries, and inspects or cancels registered asynchronous tasks. These are research prototypes, not a complete replacement Rust environment.

Start with the [practical guide and script template](docs/start-here.md) to use this work in a new task. When a build misbehaves, and before you change `setup/`, measure builds, or push, read the [problems we had](docs/problems.md). For measurements and prototypes, read the [findings and setup](docs/index.md). Each study separates measurements, source evidence, limitations, and proposed work:

- [compilation speed](docs/compile-speed.md)
- [shared compilation artifacts](docs/artifact-pool.md)
- [file-based interactive debugging](docs/interactive.md)
- [hot reload](docs/hot-reload.md)
- [asynchronous task monitoring](docs/task-monitor.md)
- [integrated file and task control](docs/agent-dev.md)
- [dependency and binary size](docs/dependency-bloat.md)

## Install the build settings

`setup/install.sh` adds smaller debug info and moves build intermediates out of each repository into `~/.cargo/build/`, by appending a marked block to Cargo's user config. On Linux x86_64/aarch64 it also installs the [wild](https://github.com/davidlattimore/wild) linker (pinned 0.10.0, SHA-256 checked, or a `wild` of that version already on `PATH`) into `~/.cargo/seamless_rust_setup/`; `setup/linker` then links dev builds (output under `debug/`, including build scripts and proc macros) with wild. Release builds, a missing or failing wild, other platforms, and an existing `[target.<triple>]` table in your config all keep the default linker. `setup/uninstall.sh` removes the block and that directory. Re-running `install.sh` updates in place and keeps caches. Measured effect on four real workspaces: build output 1.7-2.5x smaller, edit rebuilds 9-34% faster (wild alone: 12-34% faster edit rebuilds; its test-suite check is in rust_build_eval); panics keep file and line, but debuggers lose local variables. Requires Cargo 1.91 or newer. Measurements: [rust_build_eval](https://github.com/SichangHe/rust_build_eval).

```sh
curl -fsSL https://raw.githubusercontent.com/SichangHe/seamless_rust_setup/main/setup/get.sh | sh
# undo:                         ... | sh -s uninstall
# undo and delete build caches: ... | sh -s uninstall --purge
```

Optional, Linux x86_64: share compiled public crates between machines over a network folder, with [kache](https://github.com/kunobi-ninja/kache). First builds got 1.6-2.5x faster and small edits stayed the same ([measurements and limits](docs/shared-cache.md)). Whoever can write to the folder can put code into your builds.

```sh
~/.cargo/seamless_rust_setup/shared-cache on DIR   # also: status, clean, off
```

Optional: build on another machine's disk and processors, for a full or slow local disk. Put [`setup/remote-cargo`](setup/remote-cargo) on your `PATH` and use it like `cargo`; its first lines say how to set it up ([measurements](docs/where-to-build.md)).

From a checkout: `setup/install.sh`; undo: `setup/uninstall.sh [--purge]`.

Separately, [`cargo macro2code`](macro2code/README.md) commits what procedural macros generate, so builds never run them.

The experiments target Linux. Each study gives its own prerequisites and commands. Toolchains, dependency features, and linkers affect the results; a warm build does not imply that arbitrary changes compile instantly.

## Layout

`experiments/` contains runnable code and benchmark drivers. `docs/` contains evidence and design notes. Build products and downloaded workloads stay outside version control.
