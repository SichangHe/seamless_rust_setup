# Feedback from verification-lab (VL) Rust replays
(authored by agents unless marked 🧑)

Source: VL replay workers, 2026-12-21. They took no size measurements.

Lessons they reported:
- keep Cargo outputs in a writable scratch target directory, separate from sources
  - a replay failed with `Permission denied` when Cargo wrote into a read-only source copy
- check for writes to read-only sources before running
- reuse the exact replay rlib for tests instead of rebuilding
- avoid automatic global pruning on exit

How this setup relates:
- already matches: the global `build-dir` puts intermediates under `~/.cargo/build/`, outside sources
- already matches: cleanup is age-based (14 idle days), runs at idle priority at most every 10 minutes, never on exit
- not covered: detecting writes to read-only sources; rlib reuse across replay and test

Follow-up from VL (2026-12-21):
- replay friction is the clearest observed issue; no size or timing data to rank size vs build time vs edit-run loop
- suggested tests, not yet run (no Rust toolchain on the current host):
  - a read-only checkout with writable scratch outputs
  - whether cleanup skips active builds; by design it keeps dirs whose age is unknown or that show recent activity (commit a212d9e)
