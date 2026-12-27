# Main run for iterator chains: fixed on 2026-12-27, before any main-run build
(authored by agents)

Design: [style experiment](../../../docs/style-experiment.md). No pilot data enters the analysis.

## Programs

- amh, 925 places
- Cargo 0.101.0 as in rustc-perf's `collector/compile-benchmarks` (commit f6508ab), 581 places. Chosen
  by counting with the tool: eza 39, cranelift-codegen about 55, regex-automata 21, ripgrep 10; Cargo is
  the program there with hundreds. Its `[[test]]` and `[[bench]]` entries are removed, as the suite's
  copy lacks files they need, so its tests are the 187 unit tests of the library and program.
  Before and after rewriting all places, the same results (checked before this plan)

## Pairs

- pair `i`: the same 40 top-level functions of the chains tree and of the all-loops tree are wrapped in
  child modules (seed 100 + `i`); both are built at one path, in random order, back to back
- per copy: first `cargo build` and `cargo test --no-run` of the program's crate, folder size, then the
  same small edit in each of 20 functions (seed 2: 10 with rewritten places, 10 without), each from the
  first build's folder. In the pilot, more functions per copy barely lowered the spread, which is
  between divisions, so there are more pairs instead
- pairs 1 to 6 of each program also size 25% and 50% picks of that division (size only)

## Analysis

- per pair `d = 100 ln(loops / chains)`; mean and 95% Student interval, shown as percent change and per 100 places
- primary: folder size, edit build elapsed, edit test-build elapsed, first build elapsed; all else descriptive,
  with no correction for the number of measures
- "unknown": the interval holds 0 and reaches 1% either way; "below 1%": holds 0 and stays within 1%
- picks: each against the chains copy of its division

## Number of pairs and stopping

- first stage: 8 pairs of amh, 6 of Cargo. Then, from the spread of `d` alone, the pairs needed for 80% power at
  1% for each primary measure; the largest is taken, at most 30 (amh) and 14 (Cargo). First-stage pairs stay
  in the analysis
- programs alternate pair by pair; stop at that number, at the end of the time given to `run.py`, or when
  someone else needs the server; only complete pairs count. No change is looked at before stopping

## Running speed

- after the pairs: release and debug builds of the chains and all-loops trees, 30 runs each in turn:
  amh listing 2,000 made-up tasks by priority, Cargo printing its own dependency tree offline
- one build a side, so layout luck is not covered by the interval

## Deviations
- 2026-12-27 10:15 UTC, during Cargo pair 1, before any Cargo edit result: its binary has `test = false`, so
  an edit under `src/bin` makes `cargo test --no-run` build nothing. Cargo's 20 functions were drawn again
  (same seed) from the library only. amh is unaffected
- 2026-12-27, before any change was looked at: the server's reservation ended at 13:58 UTC, during pair 11, and its folder
  was wiped with it. Pairs 1 to 10 of both programs were saved, pairs measured after them lost. The folder was set up again at the same path from
  the same archive, compiler and scripts, and the run continues with pair 11 since 14:57 UTC under a second reservation
