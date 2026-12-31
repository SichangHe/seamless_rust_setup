# Problems we had, by what you see
(authored by agents unless marked 🧑)

find your symptom, or read the section for what you are about to do. Only what can happen again; the linked page has the details

## Building with the installed setup

- build of a dependency takes long, though another machine compiled it already
  - libc patch versions differ, so macro crates and all that use them miss the shared cache
  - normal for the 1st build after a system update; later ones hit ([shared cache](shared-cache.md))
- same crates compile again in every new folder, shared cache on
  - maybe a damaged entry: rejected each time, never replaced
  - delete that entry from the shared folder ([shared cache](shared-cache.md))
  - or they are not from Cargo's registry: Git dependencies never go through the cache, so that entries name no private project
- builds hang or slow down, network drive dead
  - wrapper gives up after 1 s and compiles normally; if not, `~/.cargo/seamless_rust_setup/shared-cache off`
- program starts nowhere but where it was built: `GLIBC_2.x not found`
  - built on a newer system; build on the oldest one you run
- 1st build after a day or more is 10 to 20 s slower
  - `shrink` dropped incremental data unused for 24 h; intended ([smaller build folders](build-dir-size.md))
- debugger shows no local variables, no file and line in dependencies
  - `setup/config.toml` leaves them out to save space; its comment says how to get them back
- wrong program runs, no error
  - 2 checkouts share 1 build folder; give each its own, as `setup/config.toml` does ([start here](start-here.md))
- `Permission denied` from Cargo in a read-only source copy
  - set `CARGO_TARGET_DIR` to a writable folder

## Building on a server or another machine

- build uses 1 processor, several times slower
  - `taskset` onto isolated processors: the system does not spread threads there
  - look first: `cat /sys/devices/system/cpu/isolated` ([where to build](where-to-build.md))
- build on a network drive never ends
  - each small file costs milliseconds; put build files on the machine's own disk ([where to build](where-to-build.md))
- machine swaps, or job is killed at its memory limit, with build files in `/tmp` or `/dev/shm`
  - files there are memory, and count for the job; delete each run's folder before the next
- `remote-cargo fmt` or `fix` is refused
  - nothing is copied back; run them with local `cargo`
- ssh command ends early after `pkill -f NAME`
  - it matches its own shell, whose command line has NAME; write `pkill -f '[N]AME'`

## Measuring

- build time looks great
  - build may have failed: `grep` for the time alone hid builds that never ran
  - check exit status, show errors, and check that the program changed
- edit has no effect, or numbers are random, in hot reload
  - closure as large as a pointer: old code goes on, no error; use `HotFn::current(f).call(..)` ([compiler daemon](compiler-daemon.md))
  - data type changed: old data is read in the new layout, no error; restart the program
- long run stands still unnoticed
  - background watch may never report; look yourself when the run should be done
  - on a borrowed machine, copy results away during the run: its end may wipe them

## Changing `setup/`

`setup/test.sh` (about 10 s; GitHub runs it on each push) fails on the faults we had: programs with a hyphen in their name, a caller's lock kept, a locked build folder deleted, files linked that are written in place, private files sent by `remote-cargo`, state lost by installing again. Not covered:

- a fix here changes no machine: each has its own copy. Run `setup/install.sh` on each; it updates in place, also during builds
  - `remote-cargo` is separate: copy it to its folder on `PATH` under a new name, then rename it over the old one
- `rustc-wrapper`
  - start daemons outside the job (`setup/cache-daemon`), else they hold its memory reservation or die with it
  - never let it change what a library file holds: builds that skip the wrapper use the same files and break ([example](build-dir-size.md))
- `shrink`
  - try it on copies of build folders first
  - it holds 1 open file per lock, and systemd services start with a limit of 1024. Out of files, Python's `glob` finds nothing and reports no error, so a locked build folder looks free: it raises the limit and leaves out folders beyond it
  - `SHRINK_DIRS`, `SHRINK_DELETIONS` and `SHRINK_SECONDS` work only when you run it by hand: `gc` starts through `systemd-run` and does not pass them on. For a gentle first run on a busy server, set them low and run it by hand
  - it handles 40 build folders per run (`SHRINK_DIRS`): with 1098, a run would read the records of all and make every build wait
  - it deletes at most about 5000 files of old incremental data per run (`SHRINK_DELETIONS`); a first run on a busy server would have deleted thousands of folders at once
  - keep dependencies older than what uses them, else mass rebuilds ([what linking must respect](build-dir-size.md))

## Publishing

- this repository is public. In our own clones, a hook refuses pushes with names of our private repositories and machines, or paths in home folders
  - it cannot know other private things, such as people or unpublished results: read the diff for those
