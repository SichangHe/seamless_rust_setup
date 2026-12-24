# Source on the build machine: pinned toolchain, our linker and everything Cargo writes in memory ($R on tmpfs, sources in $R/src/PROJECT).
R=${R:-/dev/shm/rcc}
export PATH="$R/tc/stable/bin:$PATH" CARGO_HOME="$R/ch" TMPDIR="$R/tmp" CARGO_BUILD_JOBS="${N_JOBS:-8}" CARGO_INCREMENTAL=1
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$R/seamless_rust_setup/linker"
low() { nice -n 19 ionice -c3 timeout "${LIMIT_S:-300}" "$@"; }
