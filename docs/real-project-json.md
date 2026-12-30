# JSON in a real project: field loops against serde
(authored by agents unless marked 🧑)

Goal: see whether [field loops](field-loops.md) keep both promises outside made-up types: compile faster than serde, and never run slower.

They do. A private project of ours (about 5,000 lines, some 30 types with JSON) was ported on a copy. `serde`, `serde_json` and all they need are gone; its own JSON module replaces them.

| | serde's derives | [`macro2code`](../macro2code/README.md) with serde | field loops |
|---|---:|---:|---:|
| first build | 7.2 s | 5.4 | **3.1** |
| first `cargo check` | 2.8 s | 2.9 | **1.5** |
| own crate from nothing | 2.6 s | 2.8 | **2.3** |
| edit in the library | 0.67 s | 0.66 | **0.53** |
| edit in a file with types | 0.69 s | 0.73 | **0.56** |
| edit in `main.rs` | 0.29 s | 0.30 | **0.20** |
| release build | 13.8 s | 12.0 | **8.0** |
| build folder | 129 MB | 117 | **79** |
| release program | 1.07 MB | 1.07 | **0.88** |

Running speed of the release program; the output was the same, byte for byte:

| | serde | field loops |
|---|---:|---:|
| read 4 conversations, 15 MB | 31 ms | 27 |
| read 3 others, 4 MB | 9.6 ms | 7.1 |
| write their parts as JSON | 0.70 and 1.11 ms | 0.48 and 0.65 |
| load a saved state of 43 fields | 2.1 µs | 1.9 |
| save it | 2.1 µs | 0.7 |

How much of the gain comes from the loops and how much from dropping `serde_json` was not separated.

## What it takes

- the JSON module: [`json.rs`](../experiments/loops_json/src/json.rs), 1,100 lines, of which 120 are the loops. It has the names the project used from `serde_json`: `Value`, `RawValue`, `json!`, `from_str`, `to_vec`. The price is that we maintain it
- marks: `json(name = "..")`, `camel` and `lower` for all names of a type, `default`, `skip`, `skip_empty`, `tag`, `whole`. A flattened struct was written by hand, 25 lines
- generated code: 255 KB, against 745 KB from serde's macros

## To keep it as fast as serde

The first version loaded the 43 fields 20% slower than serde, in a project built for size (`opt-level = "s"`). What fixed it:
- `#[inline]` on the 6 smallest functions of the reader: 2.2 to 1.9 µs
- a short path for whole numbers, and comparing keys as `&str` instead of `Cow`: 2.5 to 2.1 µs
- did not help: looking for the next field in order first. Comparing positions costs as much as comparing lengths

## How it was checked

- the project's 39 unit tests, and 3,000 runs of its simulation with the same events as with serde
- [`loops_json`](../experiments/loops_json/src/main.rs): 10 million random and damaged texts, read, written and refused as `serde_json` does. It found 1 difference: a number too large for `f64` in a skipped field
- known differences: text that is not UTF-8 is refused even in skipped fields; values nested deeper than 127 are refused even when skipped; error texts
- `json!` of a struct keeps finished text instead of a tree. Reading a field of it panics rather than finding nothing

## Method and limits

- 2026-12-30, Rust and linker settings as in our setup, no shared cache, 4 fixed processors of a shared server, files in memory. Medians of 2 rounds with 4 edits of each kind each; an earlier set of 2 rounds gave the same order. Release builds: 1 each. Generation time not included
- running speed: medians of 3 runs, each the best of 5 rounds or more; 1 of 6 runs of loading took 2.8 µs, not explained
- miniserde and nanoserde were not tried here: both ran slower than serde before ([plain code](plain-generated-code.md)), and they lack borrowed and raw values, which this project uses throughout
- not adopted in the project yet
