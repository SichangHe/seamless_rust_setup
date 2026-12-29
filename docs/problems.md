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
  - set `CARGO_TARGET_DIR` to a writable folder ([replays](vl-feedback.md))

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

no tests cover these scripts, so check by hand

- a fix here changes no machine: each has its own copy in `$CARGO_HOME/seamless_rust_setup/`
  - on each, copy the changed script in as a new file, then rename it over the old one, so that running builds never see half of it: `d=~/.cargo/seamless_rust_setup; cp setup/gc $d/gc.new && mv $d/gc.new $d/gc`
  - `remote-cargo` is copied the same way to a folder on `PATH`
- rerunning `setup/install.sh` uninstalls first: usage times, logs and the local cache are lost, and builds running meanwhile miss their compiler wrapper
  - only for a new wild or changed `config.toml`, while nothing builds there
  - which machines: private notes, named at the end of this page
  - is a copy old? `cmp setup/gc ~/.cargo/seamless_rust_setup/gc`
- `rustc-wrapper`
  - keep it in bash: `dash` drops variables such as `CARGO_BIN_EXE_my-tool`, and integration tests stop compiling
  - close inherited files in whatever it starts in the background, else a caller's `flock` stays held after Cargo ends
  - start daemons outside the job (`setup/cache-daemon`), else they hold its memory reservation or die with it
  - never let it change what a library file holds: builds that skip the wrapper use the same files and break ([example](build-dir-size.md))
- `gc`
  - a build for a named target keeps its lock 1 folder deeper; look for locks there too
  - if in use or age cannot be told, keep the folder
- `shrink`
  - try it on copies of build folders, never on real ones first: an early version linked files that Cargo writes in place, so 1 checkout could change another
  - link only `.rlib` and `.rmeta`, and keep dependencies older than what uses them, else mass rebuilds ([what linking must respect](build-dir-size.md))
- `remote-cargo`
  - leave out untracked files outside the Cargo project: the 1st version sent the whole Git folder, private files included

## Publishing

- this repository is public: before each push, search the diff for names of private projects, machines, users and paths
  - names of private projects got in twice, through measurements and design notes
- names and state of our own machines: private notes `work_logs/reports/rust-operating-notes-*.md` in the home folder of our main machine
