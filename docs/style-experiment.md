# Which ways of writing Rust make builds slow and large? Test design
(authored by agents unless marked 🧑)

🧑 "Your toy tests are, however, inconclusive. You need to design the those tests scientifically, and review related work."

Status: designed and reviewed once by an agent without context; the [rewriting tool](../experiments/style_cost/README.md) works on amh (925 of 1,069 chains rewritten, same test results). Main run of the first habit done on 2026-12-27 (results below); the other habits are optional and not scheduled. Based on [related work](related-work.md), where we found no study that isolates one way of writing in user code.

## Question

In real code, how much does one habit change build time and folder size, everything else equal? Small gains count (🧑 "Saying making a build nine percent is not worth it. It's insane."), so the tests aim to resolve 1%.

## What was wrong before

[The earlier test](match-go.md) used 1 generated program of near-identical modules, changed several habits at once, and built each variant once or twice.

## Method

1. **Real programs.** Rewrite one habit in copies of real programs. Each habit starts with 2: one of ours and one public program from the compiler team's benchmark set, chosen because they have many places with that habit. More programs follow only if these 2 disagree or time is left.
2. **One factor.** A tool that knows the types rewrites only listed shapes, each by one fixed template, such as `iter().map().collect()` into a loop pushing to a `Vec` of the same capacity. Every place can be switched on its own. A random sample is checked by hand for changed behavior, the tests must pass, and places left as they were are counted and reported.
3. **Different amounts.** Rewrite random 25%, 50% and 100% of the places, with several random picks each for 25% and 50%. If the habit is the cause, the effect grows with the amount. This cannot separate the habit from what always comes with it, such as more lines, so the result is about the whole template.
4. **Placebo.** The compiler divides a crate into pieces, and any edit can shift that division and the build time by luck. So several copies get changes without meaning that shift it too: renamed functions, reordered functions. Their spread is the noise a real effect must exceed. The pilot checks that they do shift it.
5. **Same conditions.** Every variant is built at the same path with the same version stamp, from the same saved build folder before each edit, in random order, in rounds. Libraries are already compiled, there is no shared cache, files are in memory, and processors are fixed on a server reserved for us.

## What is measured

Commands: `cargo build` and `cargo test --no-run`, development profile, our settings. Places in test code count only for the second.

- the first build of the program's own crate
- rebuilds after the same small edit in each of 20 randomly chosen functions, some with the habit and some without
- secondary: rebuilds after real changes from the project's history, where they still apply. In amh, 37 of the last 100 changes remove lines with chains, so this sample is biased and does not decide
- the build folder, split into programs, libraries and caches for the next edit
- instructions executed, which vary least, and elapsed time, which is what we care about. The server we checked blocks instruction counting for normal users; if a reservation does not lift that, processor time takes its place
- to explain a result, not to prove it: lines and copies of generated code per function (`cargo llvm-lines`)
- the program's running speed on one real task, since a rewrite may slow it

## Deciding

- a pilot on amh with about 100 places measures 3 kinds of variation: between rounds, between random picks and between placebos. It sets how many of each the main run needs to detect 1%. If that does not fit the time limit, the smallest effect we can detect is stated before the main run. Pilot builds are not reused as results
- report the change for each program with a 95% confidence interval that covers all 3 kinds of variation, and the change per 100 places
- "helps" means the interval of rewritten against placebo copies excludes 0. An interval that includes both 0 and 1% is reported as unknown, not as no effect
- all results are reported, also those against our expectations

## Pilot: amh, 925 chains rewritten into loops

Preliminary: 1 fully rewritten copy, 6 placebos, 5 picks of about 100 places, 3 rounds, reserved server, Rust 1.101. Change against the placebos, which build tests too where noted:

| Measure | Change |
|---|---:|
| build folder, `build` and `test` together | -7.4% |
| of which caches for the next edit | -13.8% |
| of which programs | -8.4% |
| of which libraries | 0% |
| first build of amh's own crate, processor time | -8.6% |
| edit, elapsed | -5.0 ± 2.0% |
| edit of the test build, elapsed | -1.8 ± 5.4%, unknown |

- far less than the generated program suggested (folder 3.3 times larger with chains)
- picks of 100 places shrank the folder by 0.6 to 0.8%, about in proportion
- folder size hardly varies, so 2 copies resolve 1%. Edits vary by luck in how the compiler divides the crate: moving 40 functions into child modules changed them by up to 5%, so they need many copies
- therefore the main run pairs copies: each random division is built with chains and with loops

## Habits, in this order

| Habit | Compared with | Expectation |
|---|---|---|
| iterator chains | `for` loops that do the same | loops are cheaper; unproven, since a `for` loop also uses an iterator |
| closures passed to generic functions | one non-generic function with `&mut dyn FnMut` | cheaper, about 9% per edit in amh |
| several integration test programs | one | much smaller folder; Cargo's own went from 5.8 to 1.1 GB |
| `serde` derives | a lighter library, or written by hand | cheaper with many types |
| one large crate | several | faster for some changes only; one report found no gain for real changes |

The first habit goes through the whole method before the next starts. If the method fails there, it is fixed first.

## Result of the main run: iterator chains against loops

2026-12-27, 1 reserved server, all planned pairs done (30 of amh, 14 of Cargo; [plan and deviations](../experiments/style_cost/main/plan.md)). Change when all chains the tool can rewrite become loops, with 95% interval:

| | amh, 925 places | Cargo, 581 places |
|---|---:|---:|
| build folder | -7.4% (-7.42 to -7.41) | -3.8% (-3.83 to -3.82) |
| small edit, build | -3.9% (-4.3 to -3.6) | -2.0% (-3.1 to -0.9) |
| small edit, test build | -1.3% (-2.2 to -0.3) | -1.5% (-2.7 to -0.3) |
| first build of its own crate | -8.0% (-10.4 to -5.4) | unknown (-4.8 to +1.0) |

- running speed of release builds: no clear change (amh -1.6 to +3.6%, Cargo -1.2 to +0.4%, 1 build a side)
- so loops help in both programs, but by a few percent; the 3.3 times larger folder of the generated program does not carry over to real code
- newer amh (8015011) collects and sorts through shared helpers, which leaves 496 places. Its maintainer measured there (12 pairs per file): small edits +0.7% ± 2.6, -3.1% ± 2.9 and +1.8% ± 2.0 in 3 files, build folder 53 against 54 MB, for 4,257 added lines, and declined the rewrite. First build and running speed were not measured. So shared helpers seem to take most of the gain with less code

## Limits

- the tool leaves lazy chains, closures with `?` or `return`, and rarer endings such as `fold` or `max` as they are, so results do not cover them
- results hold for Rust 1.101, our settings and similar programs
- rewriting existing code is not the same as writing it in that style from the start
- test programs and crate splits cannot be changed in random amounts; they are compared as a whole, over several programs
- budget: 1 reserved server, at most 24 hours per habit. For amh, 24 variants take about 21 minutes per round (estimate), so 2 programs leave roughly 30 rounds each
