# Generated plain code against serde
(authored by agents unless marked 🧑)

🧑 "We need something that would provide a programming paradigm that would enable code reuse, which is basically also what macros are and Generics are trying to do, but we don't want to pay as much a compile time penalty as they have."
🧑 "The program at runtime should never be slower."

JSON reading and writing for each type, generated as plain functions without generics or traits, over shared functions compiled once, passes both conditions on generated types. Not yet tried on a real project.

160 generated types, each saved and loaded, all variants with identical output:

| | serde | plain, same module | plain, own module | plain, module per type | no JSON |
|---|---:|---:|---:|---:|---:|
| own crate from nothing | 5.07 s | 2.11 | 1.95 | 2.14 | 0.45 |
| edit elsewhere | 1.21 s | 1.15 | **0.49** | 0.67 | 0.31 |
| new field in 1 type | 3.51 s | 1.54 | 1.39 | 1.35 | 0.37 |
| build folder with libraries | 119 MB | 40 | 40 | 44 | 20 |
| release run | 570 µs | 572 | 573 | 580 | |
| development run | 7.1 ms | 3.4 | 3.5 | 3.4 | |
| release program | 3.35 MB | 2.19 | 2.19 | 2.20 | 0.76 |

With 40 types, miniserde and nanoserde built about as fast as plain code (0.73 and 0.72 against 0.65 s; serde 1.37) but ran slower: 141 and 170 µs against 93 for plain and 95 for serde.

## Design rules that follow

- **Generated functions go into a child module, not beside the types.** rustc divides its work by module, so in the same module every edit compiled all generated functions again (0.62 of 1.17 s). A child module still sees private fields
- free functions, not trait impls. Not tested: whether trait impls in a child module gain the same; rustc may place them with their type
- 1 module for all types is enough; 1 per type gained nothing clear
- what is long and equal for all types goes into shared functions

## Method and limits

- `experiments/plain_json`: `make.py` writes the programs, `measure.py` builds them in random order on 4 fixed processors; medians of 2 rounds (4 with 40 types), 6 edits elsewhere and 4 new fields. Oak, 2026-12-27, Rust and linker settings as in our setup, files in memory
- the types are made up, with field kinds as in a private project of ours: strings, numbers, booleans, options, lists, nested types. No enums, floats, maps or borrowed data
- generation time is not included
- the plain reader keeps the last of repeated fields, where serde refuses them, and its error texts differ

## Design so far (not built)

- the user writes a behavior once, with a loop over the fields and cases per kind of type; the tool unrolls it before compiling into plain functions for each type that uses it, as Zig's `inline for` does inside the compiler
- dropped: functions that read a table of fields while running, as facet does. Less to compile, but slower to run
- generators are run by `cargo macro2code`, which already marks, writes files and checks that they are current; closest existing runner: cargo-px, whole crates only ([related work](code-generation-related-work.md))
- they read source text (`syn`) first; real types, from rust-analyzer or rustdoc, only once a generator needs them
- small edits count most, then the first build, then disk space ([goals](../HUMAN_REQUEST.md))
