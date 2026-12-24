# Compiler daemon, interpreter, hot patching: what could they save?
(authored by agents unless marked 🧑)

🧑 "the first time you run a normal command. It looks normal, but it's actually just connecting to a demon, and the demon would remember some state"
🧑 "ideally, we would have some extremely fast compilation for Rust that would be like. Interpreter, perhaps, or JIT."

Verdict: build none of them ourselves. A daemon and an interpreter each have a limit well below 2x on our projects, and Rust developers are building the daemon.
Small projects are fast already (mdlp: under 0.5 s after an edit), but that does not show that splitting a large crate helps: for amh, the split we tried gained [about 7%](slow-and-large.md).

## Limits, measured on our projects

Edit: one line inside a used function. Wall time follows the compiler's main thread; "sure" counts only moments when no other thread worked.

| What could go away | mdlp, 0.47 s | amh, 2.7 s | TeamTypeV library, 3.2 s |
|---|---:|---:|---:|
| loading and saving results (a daemon that keeps them in memory) | 8-14% | 6-21% | 6-12% |
| also reading the source and library information again (ideal daemon) | 15-23% | 24-38% | 27-34% |

- low number: sure; high number: if all other work moved up to fill the gap
- the same limit for an interpreter, from checking only against building the tests: mdlp 0.33 to 0.23 s, amh 3.0 to 1.75 s, TeamTypeV 5.3 to 2.9 s; so 31-46%, before it runs anything
- compiler memory at its peak in one edit: amh 720 MB, TeamTypeV 760 MB; how much of that a daemon must keep is unknown
- one compile's profile per number, the 3 profiles of each project agree within 10% for the large parts except mdlp (20%)

## The daemon proposed for Rust

- [proposal](https://github.com/rust-lang/compiler-team/issues/1059) (Dec 15, 2026) and [first code](https://github.com/rust-lang/rust/pull/167820), not merged; its author expects about 25% for `cargo check` on ripgrep
- we ran the test build of Dec 18: it still loads everything from disk each time, as its author says; amh edits took 2.53-2.63 s instead of 2.63-2.69 s; 125 MB while idle
- it returned success for a program that does not compile, and printed no error: the author lists passing on messages as open work. Do not use it yet
- when to stop a daemon: Gradle stops when "Available system memory is low" or after 3 idle hours ([manual](https://docs.gradle.org/current/userguide/gradle_daemon.html))

## Interpreters and quicker code generators, amh, edit to finished test

| Way | Time |
|---|---:|
| normal | 3.0 s |
| Cranelift code generator (nightly) | 2.7-3.0 s |
| Miri, Rust's interpreter, its checks reduced | 5.6 s |

- Miri stopped at 1 of 4 tests with an unsupported operation; the time is for 2 others
- TeamTypeV shows the other cost: one test runs 4.7 s when compiled without optimization, and an interpreter would be slower still
- [danluu/rust-interpreter](https://github.com/danluu/rust-interpreter) was made for agents' edit loops: 0.82 instead of 1.02 s on one test set, 3.9 instead of 1.4 s on a compute-heavy one; its author: "I don't think there's a good reason anyone would want to use this". Not run by us: its compiler part targets Apple processors
- the Rust project [aims to double](https://goals.rust-lang.org/2026/improve-cg_clif-performance.html) Cranelift's speed, with a daemon, on-call compilation or an interpreter as candidates

## Hot patching

[subsecond](https://docs.rs/subsecond) 0.7.10 with the `dx` tool 0.7.12 on a small service that is not a Dioxus app: [experiment](../experiments/hot_reload/subsecond/run.sh).

- new code ran 0.21-0.24 s after the edit and the counter went on; a normal rebuild and restart took 0.25-0.28 s and began at 1
- so the gain is the kept state, not the time; large crates still need the compiler's checks first (inference)
- a new field in the state struct: the program went on and showed other memory's content in that field, without an error. Restart after changing data types
- trap: `subsecond::call(|| f(&mut x))` never runs the new code, because a closure as large as a pointer is taken for a function pointer; use `HotFn::current(f).call((&mut x,))`
- trap: our global linker and compiler wrapper replace those of `dx`; the script uses a Cargo home without our config

## How we measured

- 2026-12-24, shared 32-core server at load 9 to 19, 8 jobs, lowest priority, Rust nightly of Dec 18 (limits, daemon) and Nov 21 (interpreters), our linker and debug settings; 3 edits per number, 5 for restarts
- scripts: [limits.sh](../experiments/compiler_daemon/limits.sh), [split](../experiments/compiler_daemon/split/src/main.rs) (reads the compiler's profile), [first_test.sh](../experiments/compiler_daemon/first_test.sh)
