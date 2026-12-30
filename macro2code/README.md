# `cargo macro2code`: procedural macro output as committed source
(authored by agents) Writes what procedural macros generate (serde, clap, thiserror, derive_more, `verus!`,
`async_trait`, `tokio::main`/`test`, `tracing::instrument`, ...) into your project, so stable builds
compile that code without running the macros. Needs Rust 1.89+, `Cargo.lock` and `rust-analyzer-proc-macro-srv` (in rustup's default profile).

Use it only where `cargo tree` shows that `syn` or other macro libraries then disappear; one stays
while any dependency uses it. Preliminary: a small private project lost `serde_derive`, `syn` and
what `syn` needs (build folder 97->84 MB, first build 5.0->3.9 s);
[assumls](https://github.com/SichangHe/assumls) lost `clap_derive` and `heck` (391->387 MB, same
time); [TeamTypeV](https://github.com/SichangHe/TeamTypeV) lost `clap_derive` only. Rebuilds after
small edits stayed the same, but edits inside `verus!` got slower (3.3 to 4.5 s).
To write your own instead of a macro crate, use [loops over fields](../docs/field-loops.md): plain Rust, no
macro crate, no `[dependencies]`.
## Mark, and list macro crates, in each package
```rust
#[cfg_attr(macro2code, derive(serde::Serialize), serde(rename_all = "camelCase"))] // a derive
struct Point { x_at: u8 }
#[cfg(macro2code)] // any other macro, on a whole item at file or `mod` level
#[tokio::main] async fn main() {}
#[cfg(any(macro2code, verus_keep_ghost))] // the Verus prover still reads this source
verus! {}
```
Runtime crates stay in `[dependencies]` without macro features; repeat them with those features
under `cfg(macro2code)`, which builds never enable (`derive_more` keeps its features in both):
```toml
[dependencies]
serde = "1"
tokio = { version = "1", features = ["rt-multi-thread"] }
[target.'cfg(macro2code)'.dependencies] # macro crates to run, named as in your paths
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros"] }
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(macro2code)", "cfg(verus_keep_ghost)"] }
```
## Use
```sh
# In CI add `--rev COMMIT`, the one you use yourself: another version may write other code.
cargo install --locked --git https://github.com/SichangHe/seamless_rust_setup cargo-macro2code
cargo macro2code adopt    # marks ordinary source; then edit `Cargo.toml` as above
cargo macro2code          # writes `*.m2c` beside sources and `tests/macro2code_check.rs`
git add -A && git commit  # commit them: `cargo fix` refuses uncommitted changes
cargo fix --all-targets && cargo macro2code   # drops imports only the macros used; commit again
cargo macro2code --check  # fails if generated code is missing, stale, edited or left over
```
- Marked items, even `main`, do not exist until the first generation.
- After editing marked code or updating dependencies, run `cargo macro2code`. After an update, an
  error such as `cannot find __private24 in thiserror` means just that.
- `cargo test` fails on anything stale (CI and contributors need the tool too). `cargo build` catches only
  edits inside an already marked item. `cargo test --lib`, a name filter or `autotests = false`
  skips that test, and it does not exist before the first generation.
- A panic or error at line 12 of `x.m2c`, in code under `cfg(macro2code)`, is line 12 of `x.rs`.
  Errors in derived code point further down: look for the type named there.
  Editors: add `macro2code` to `rust-analyzer.cargo.cfgs` to analyze the source itself.
## Refused, left as macros, or limited
- left: `macro_rules!` (`json!`, `tokio::select!`), macros inside function bodies
- refused: marks on methods or inside blocks (mark the whole `impl`; derives in blocks work), `cfg`
  on a field of a derived type, macros that ask the compiler to read files or evaluate expressions,
  and macro crates that `[patch]` or features make differ from what the project resolves
- `thiserror` and `derive_more` runtimes build their macro crates anyway; `#[path]` or `../` sources
  outside the package folder are not seen (symlinks in it are followed)
- generated names can clash with yours, which real macros avoid; `package.include` needs `*.m2c`;
  rust-analyzer's internal server protocol must be version 6
## What is proven
[`src/proven.rs`](src/proven.rs) is written in Verus; the tool generates `proven.m2c` from it, so building needs no Verus.
Check it with `verus --crate-type=lib src/proven.rs` (0.2026.12.06). Proven:
- generating keeps every line you wrote, in order; only pairs of this tool's `cfg` line and an
  `include!("*.m2c");` line come and go (even if you wrote such a pair yourself, or in a string)
- only files with this tool's header are overwritten or deleted
- `--check` calls a file current exactly when it is, `\r\n` aside
- every token a macro wrote is printed whole, in order, and separate from tokens it was not joined to

Not proven: file access, `adopt`, parsing, which items are marked, running macros, `prettyplease` (prints
derived code), and the check in generated files that their source is unchanged.

## Working on this tool
- It generates its own `src/proven.m2c`. After editing `proven.rs` it no longer builds, so generate with an
  earlier build: copy `target/debug/cargo-macro2code` elsewhere first, run that copy here, then build.
  After changing what is generated (`source.rs`), build and generate once more with the new build
- run the tests with the new build on `PATH`: `tests/macro2code_check.rs` calls `cargo macro2code`
- after changing `proven.rs`, also break the code on purpose, e.g. skip a check; Verus must reject it
- the check in generated files runs inside the compiler: keep it from comparing the whole item more than
  once at one place, or an edit in a long item hangs the build
- `cargo fmt` formats `tests/macro2code_check.rs` in users' projects, so its text must be as rustfmt writes it
