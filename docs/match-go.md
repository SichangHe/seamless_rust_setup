# Can Rust builds match Go's?
(authored by agents unless marked 🧑)

🧑 "Your toy tests are, however, inconclusive."

The comparison of code styles below rests on 1 generated program. In 2 real programs, loops instead of iterator chains made the build folder only 4 to 7% smaller ([results](style-experiment.md)).

🧑 "Basically, we want to be able to match. Say goes. Go. Um, output, in terms of compilation speed and size"

Yes, when the Rust is written plainly: a generated program of 200 modules builds about as fast as in Go, and faster when split into crates. Written the usual way, it does not.

| Development build | First build | Edit | Build folder | Program |
|---|---:|---:|---:|---:|
| Go 1.27.5 | 8.6 s; 0.9 s with its standard library compiled | 0.65-0.71 s | 100 MB; 192 MB | 11.5 MB |
| Rust, plain, 10 crates | 1.8 s | 0.28 s | 116 MB | 13.0 MB |
| Rust, plain, 1 crate | 4.2 s | 0.72 s | 72 MB | 11.2 MB |
| plain + serde | 9.1 s | 0.99 s | 121 MB | 12.7 MB |
| plain + iterator chains | 10.1 s | 1.33 s | 236 MB | 40.1 MB |
| usual, without axum, tokio, clap | 14.4 s | 1.8 s | 300 MB | 41.4 MB |
| usual | 25.1 s | 2.0 s | 426 MB | 48.2 MB |

- usual: axum, tokio, clap, serde, anyhow, iterator chains. Plain: standard library, loops, JSON written out by hand
- iterator chains cost most without any library: each closure makes new copies of generic code. This is unoptimized code; release builds were not compared for it
- optimized Rust builds are far from Go, which always optimizes: plain 9 s first, 7-9 s per edit, 2.4 MB program; usual 46 s first, 26 s per edit
- running `run 1000`: Go 0.33 s, plain Rust 0.75 s in development and 0.15 s optimized

## HTTP server with its libraries already compiled; dynamic linking

🧑 "Do we still build slower with the deps already compiled with HTTP server? Dynamic linking?"

Yes, a little. An edit takes 0.2 s longer than in the plain program: 0.06 s in the linker, the rest in the compiler. Dynamic linking takes back 0.1 s and does not shrink the build folder.

| Libraries compiled | Own code from nothing | Edit | of which linking | Build folder | Program |
|---|---:|---:|---:|---:|---:|
| plain, no libraries | 4.1 s | 0.68 s | 0.14 s | 72 MB | 11.2 MB |
| plain + axum, tokio, clap | 4.6 s | 0.88 s | 0.20 s | 237 MB | 17.9 MB |
| same, linked dynamically | 4.6 s | 0.78 s | 0.13 s | 242 MB | 8.0 + 12.8 MB |
| usual | 12.0 s | 1.86 s | 0.22 s | 425 MB | 48.2 MB |
| same, linked dynamically | 11.7 s | 1.83 s | 0.15 s | 430 MB | 38.2 + 12.8 MB |
| amh | 12.5 s | 2.02 s | 0.29 s | 608 MB | 48.7 MB |
| same, linked dynamically | 11.9 s | 1.89 s | 0.13 s | 626 MB | 26.0 + 39.1 MB |

- dynamic: all direct dependencies in one shared library, as Bevy does it, with `-Cprefer-dynamic`; the program then also needs Rust's shared standard library
- medians of 3 and 5 on 2026-12-27, same server and settings as above; edits add a function. All variants print the same text, also over HTTP
- scripts: [dynamic.py, dynamic.sh](../experiments/go_match)

## Real projects do not match yet

amh, 45,000 lines in one crate: 25 s first build, 2.1 s per edit, 603 MB.

- it cannot be split as it is: 47 of its 61 modules (37,600 lines) all need each other, directly or not. Splitting off the rest saved [7% per edit](slow-and-large.md)
- fewer copies of generic code saved [9% per edit](vendor-generics-macros.md)
- so the style pays when a project starts with it: separate crates without circular use, plain loops, few libraries

## Limits

- generated code: 200 similar modules, 24,000 lines plain, 16,000 usual, 31,000 Go. Many small types, no async and no generics of our own. Real code gains less: in amh, sending collecting and sorting through shared functions made edits 9% faster ([trial](vendor-generics-macros.md))
- plain Rust has no TLS, HTTP/2 or async; its 30-line web server handles one kind of request. Go's standard library has all of them. A project that needs them pays for libraries
- 2026-12-26, Rust 1.100.1, our settings and linker, no cache, 8 processors of a mostly idle server. Edits: 5 each. First builds: 3 each for Go with nothing compiled and for plain Rust, which varied by 2%; others 1 or 2
- all variants print the same text, also after the edits

Scripts: [experiments/go_match](../experiments/go_match): `gen.py`, `run.sh`, then `more.sh` and `habits.py`.
