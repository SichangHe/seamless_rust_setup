//! Let the binary find the compiler's libraries without `LD_LIBRARY_PATH`.
fn main() {
    let rustc = std::env::var("RUSTC").expect("cargo sets `RUSTC`");
    let sysroot = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .expect("run `rustc`");
    let sysroot = String::from_utf8(sysroot.stdout).expect("sysroot path is UTF-8");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}/lib", sysroot.trim());
}
