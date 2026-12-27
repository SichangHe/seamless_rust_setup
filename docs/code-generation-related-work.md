Rust code generation before compilation

(authored by agents unless marked 🧑)

- closest match for custom generators on annotated Rust is Sourcegen
    - last commit in 2020
    - [macro2code](../macro2code/README.md) instead reuses existing procedural macros
- my recommendation for a first experiment
    - try a standalone generator on 1 derive-heavy crate
        - compare ordinary derives, macro2code and the generator on the same inputs
        - check equivalent behavior and which macro dependencies actually disappear
        - delete the output and regenerate, then repeat with stale output after a field rename
            - if analysis requires valid generated code, try a separate input crate
    - check the generated Rust into version control and check freshness in CI
    - start with syntax if only field names and declared types matter
    - try Officina for cross-crate API queries or rust-analyzer for types inside function bodies
    - measure clean build, unrelated edit and edit requiring regeneration separately
        - include analysis and generation time when they run
        - generated Rust still costs time to compile
        - no comparable end-to-end speedup measurement found in these sources

design choices from other languages

- [Go, Rob Pike on go generate](https://go.dev/blog/generate) · article published 2014-12-22
    - “It contains no dependency analysis and must be run explicitly before running go build.”
    - [stringer](https://github.com/golang/tools/blob/master/cmd/stringer/stringer.go) · last tools commit 2026-12-23
        - `//go:generate stringer -type=Pill` produces `pill_string.go`
        - loader requests `packages.NeedTypes | packages.NeedTypesInfo | packages.NeedSyntax`
    - takeaway for Rust · a simple command can leave type analysis to individual generators
- [Dart source_gen](https://github.com/dart-lang/source_gen#readme) · last commit 2026-12-01
    - “Extend the Generator or GeneratorForAnnotation class and source_gen will call your generator for a Dart library or for each element within a library tagged with the annotation you are interested in.”
    - “The combining builder reads in all the pieces written by different shared part builders and writes them to the final .g.dart output in the user's source directory.”
    - [build_runner](https://pub.dev/packages/build_runner) · last dart-lang/build commit 2026-12-17
        - “So, for example, in the json_serializable example, watch mode updates the generated toJson and fromJson as you add or remove fields from the Person class.”
    - takeaway for Rust · let generators return fragments and give 1 writer ownership of each output file
- [Kotlin Symbol Processing](https://kotlinlang.org/docs/ksp-incremental.html) · last google/ksp commit 2026-12-22
    - “KSP classifies generated outputs into two types: aggregating and isolating.”
    - “Aggregating outputs can be affected by changes in any source file.”
    - “KSP tracks this relationship through resolution tracing and automatically records B as a dependency of A.”
        - A inherits from B in the example
    - takeaway for Rust · test edits to referenced types and additions to a registry before skipping regeneration
- [C# Roslyn incremental generators](https://github.com/dotnet/roslyn/blob/main/docs/features/incremental-generators.md) · last commit 2026-12-23
    - “Between each transformation, the data produced is cached, allowing previously calculated values to be re-used where applicable.”
    - takeaway for Rust · if watch mode proves slow, try caching only the facts the generator consumes
        - e.g. a function body edit might leave its signature unchanged

Rust custom generators

- [Luca Palmieri's cargo-px](https://github.com/LukeMathWalker/officina/tree/main/cargo-px) · 0.1.22 released 2026-11-10
    - "A `cargo` subcommand for code generation, without the limitations of build scripts."
    - "If any of your crates needs to be generated, it will invoke the respective code generators before forwarding the command and its arguments to cargo."
    - `cargo px verify-freshness` checks committed output
    - a generator is a program in the workspace, and its output is a whole crate; it gets paths, not a description of the code
    - closest to `go generate` that is maintained; [announcement](https://lpalmieri.com/posts/cargo-px)
- [Commure’s Sourcegen](https://github.com/commure/sourcegen#readme) · last commit 2020-01-11
    - “Sourcegen is a toolkit for in-place source code generation in Rust.”
    - example marker `#[sourcegen::sourcegen(generator = "json-schema", schema = "widget.json")]`
    - “Input to source generators use syn crate for representing syntax trees.”
    - “Returned tokens are rendered by generators into the source code and formatted via rustfmt.”
    - [sourcegen-cli 0.4.0](https://docs.rs/crate/sourcegen-cli/0.4.0) released 2020-01-09
    - [sourcegen 0.3.0](https://docs.rs/crate/sourcegen/latest) released 2019-08-14
        - “This crate contains a procedural macro to work together with "sourcegen-cli" crate.”
        - for a macro-free build, try a Go-style comment marker
- [Cole Lawrence’s derive-codegen 0.0.5](https://docs.rs/crate/derive-codegen/0.0.5) · released 2024-03-17
    - “You can "tag" your items in order to select which items should get generated for multiple code generators.”
    - [derive macro](https://docs.rs/derive-codegen/latest/derive_codegen/) still gathers metadata
        - “Include this struct or enum in a retrievable metadata list in the derive_codegen crate.”
- [1Password’s Typeshare](https://github.com/1Password/typeshare#readme) · last commit 2026-01-02
    - precedent for directory scanning and an explicit output file for foreign bindings
    - “To generate FFI definitions for a target language, run the typeshare command and specify the directory containing your rust code, the language you would like to generate for, and the file to which your generated definitions will be written:”

reflection from crate APIs

- [Luca Palmieri’s Officina reflection toolkit](https://github.com/LukeMathWalker/officina/tree/main/rustdoc-reflection) · last commit 2026-11-10
    - “These crates were extracted from Pavex, which uses them to power its compile-time dependency-injection analysis.”
    - [rustdoc_processor 0.1.3](https://docs.rs/rustdoc_processor/0.1.3/rustdoc_processor/) · released 2026-11-10
        - “Query (queries::Crate, CrateCollection): look up items by path, resolve cross-crate references, and retrieve canonical import paths.”
    - [rustdoc_resolver 0.1.3](https://docs.rs/rustdoc_resolver/0.1.3/rustdoc_resolver/) · released 2026-11-10
        - “Convert rustdoc_types items into rustdoc_ir types and callables.”
    - [Pavex application generator](https://github.com/LukeMathWalker/pavex/blob/main/compiler/pavexc/src/compiler/codegen/mod.rs) · last project commit 2026-10-14
        - separate functions for Rust and Cargo output, `pub(crate) fn codegen_app(` and `pub(crate) fn codegen_manifest<'a, I>(`
- [Conrad Ludgate’s testrs](https://github.com/conradludgate/testrs#readme) · last commit 2026-11-05
    - “A small CLI reads your crate's API (via rustdoc JSON), resolves the fixture graph, and generates a kitest test harness — no Arc, no statics, no name-matching.”
    - “The crate you analyze is documented with a pinned nightly (rustdoc JSON is nightly-only).”

reflection from rust-analyzer

- [ra_ap_ide 0.0.373, Semantics](https://docs.rs/ra_ap_ide/latest/ra_ap_ide/struct.Semantics.html) · released 2026-12-21
    - “Primary API to get semantic information, like types, from syntax trees.”
- [rust-analyzer getter assist](https://github.com/rust-lang/rust-analyzer/blob/28ea28964d/crates/ide-assists/src/handlers/generate_getter_or_setter.rs) · last project commit 2026-12-26
    - `generate_getter_impl` calls `.resolve_type(&record_field_info.field_ty)`
    - editor action, would need a driver for batch generation
- [BorrowScope analyzer](https://github.com/mehmet-ylcnky/BorrowScope/blob/main/borrowscope-analyzer/src/main.rs) · last commit 2026-06-18
    - “Uses rust-analyzer's semantic analysis to extract accurate type information for all variables in a Rust project.”
    - [README](https://github.com/mehmet-ylcnky/BorrowScope#readme) describes a separate analysis step feeding a macro
        - “Generates .borrowscope/type-info.json with semantic type data that the macro uses for accurate instrumentation.”
    - coverage claim untested

keeping generated files current

- [matklad’s Self Modifying Code](https://matklad.github.io/2022/03/26/self-modifying-code.html) · article published 2022-03-26
    - test writes back with `std::fs::write(file!(), new_text).unwrap();`
    - “If you update the Error definition, you need to re-run test for the generated code to be updated as well.”
- [rust-analyzer’s own generator](https://github.com/rust-lang/rust-analyzer/blob/28ea28964d/xtask/src/codegen/assists_doc_tests.rs) · last project commit 2026-12-26
    - separate from the editor assist above
    - `pub(crate) fn generate(check: bool)` targets `"crates/ide-assists/src/tests/generated.rs"`
    - [shared helper](https://github.com/rust-lang/rust-analyzer/blob/28ea28964d/xtask/src/codegen.rs) takes both expected contents and check mode
        - `fn ensure_file_contents(cg: CodegenType, file: &Path, contents: &str, check: bool) -> bool {`

search scope · 2026-12-27

- Google, GitHub repositories and READMEs, docs.rs
    - Go generate equivalents, in-place Rust generation, pre-expanding macros, derive generators, rust-analyzer HIR and rustdoc JSON reflection
- opened each quoted source directly, including GitHub files via the contents API
    - dates from GitHub default-branch commits or crates.io sparse index publication times
    - article dated by publication
- no builds or benchmarks run
- no maintained general-purpose tool verified combining annotated Rust input, resolved types and standalone Rust file output
