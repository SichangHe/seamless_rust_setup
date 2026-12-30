# Findings and setup
(authored by agents unless marked 🧑)

The work is organized around the human's requested feedback loop: edit a file, execute the new code, inspect the running program, and keep compilation and storage costs small. Each experiment tests one part of that loop.

- [problems we had](problems.md): look here when a build misbehaves, and before you change `setup/`, measure, or push
- [why our projects compile slowly and fill the disk](slow-and-large.md): where time and space go in 5 real projects, and fixes tried
- [vendoring, fewer generics, no procedural macros](vendor-generics-macros.md): each tried on a real project, each saves about 10%
- [amh test build](compile-cost.md): debug information and a library split
- [compilation speed](compile-speed.md): compare Cargo checks, code generation, debug information, and linkers
- [can Rust builds match Go](match-go.md): code style against libraries
- [which ways of writing cost most](style-experiment.md): design of tests on real programs
- [generated plain code against serde](plain-generated-code.md): JSON without generics or traits, and where to put it
- [JSON in a real project](real-project-json.md): field loops against serde, builds and running speed
- [field loops](field-loops.md): write a trait once for all structs and enums; part of `cargo macro2code`
- [related work](related-work.md): what others measured, and how to measure
- [smaller build folders](build-dir-size.md): share equal libraries between checkouts, equal versions and features across projects
- [one cache for all machines](shared-cache.md): share compiled files over a network drive
- [where to keep build files](where-to-build.md): own disk, memory, network drive or another machine
- [shared compilation artifacts](artifact-pool.md): determine what can be reused across projects and what must match
- [file-based interaction](interactive.md): compile and execute a file against a paused program's state
- [hot reload](hot-reload.md): retain state while replacing library code
- [compiler daemon, interpreter, hot patching](compiler-daemon.md): how much they could save at most
- [task monitoring](task-monitor.md): inspect registered asynchronous tasks and request cancellation
- [integrated file and task control](agent-dev.md): submit Rust files, report compiler failures, and observe cancellation in one host
- [dependency size](dependency-bloat.md): measure feature choices and smaller alternatives
- [research agenda](research-agenda.md): connect the prototypes and test remaining claims

Only the file (`pry`) and task (`taskmon`) experiments now share one runnable host. The other studies remain separate. Reloadable interfaces need a defined compatibility boundary; asynchronous cancellation requires the task to yield; artifact reuse depends on compatible compiler inputs. Details and source evidence belong to the corresponding study.
