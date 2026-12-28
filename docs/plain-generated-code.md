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
- the code goes into free functions, not trait methods. **A trait is fine as long as its generated methods only call those functions**: then users can write ordinary traits, and rustc finds the implementation for each field (table below). In trait methods directly, the gain is lost; likely rustc places them with their type
- 1 module for all types is enough; 1 per type gained nothing clear
- what is long and equal for all types goes into shared functions

160 types, 2026-12-28, 5 rounds, medians, all in 1 child module, identical output:

| | functions only | trait calls functions | code in trait methods | no JSON |
|---|---:|---:|---:|---:|
| own crate from nothing | 1.94 s | 2.11 | 2.23 | 0.47 |
| edit elsewhere | 0.48 s | **0.51** | 1.15 | 0.31 |
| new field in 1 type | 1.39 s | 1.51 | 1.65 | 0.37 |
| build folder | 40 MB | 45 | 43 | 20 |
| release run | 575 µs | 579 | 569 | |
| development run | 3.5 ms | 3.5 | 3.5 | |

## Method and limits

- `experiments/plain_json`: `make.py` writes the programs, `measure.py` builds them in random order on 4 fixed processors; medians of 2 rounds (4 with 40 types), 6 edits elsewhere and 4 new fields. Oak, 2026-12-27, Rust and linker settings as in our setup, files in memory
- the types are made up, with field kinds as in a private project of ours: strings, numbers, booleans, options, lists, nested types. No enums, floats, maps or borrowed data
- generation time is not included
- to repeat: `measure.py EMPTY_FOLDER_IN_MEMORY 200 160 plain_mod plain_trait plain_forward none`, about 3.5 minutes; needs `~/.cargo/bin` on `PATH`, which agent shells on Oak may lack
- the plain reader keeps the last of repeated fields, where serde refuses them, and its error texts differ

## Design so far (not built)

- [field loops](field-loops.md): how a user writes a behavior once, as an ordinary trait with a loop over the fields
- dropped: functions that read a table of fields while running, as facet does. Less to compile, but slower to run
- generators are run by `cargo macro2code`, which already marks, writes files and checks that they are current; closest existing runner: cargo-px, whole crates only ([related work](code-generation-related-work.md))
- they read source text (`syn`) only; rustc resolves the types through the trait
- small edits count most, then the first build, then disk space ([goals](../HUMAN_REQUEST.md))
