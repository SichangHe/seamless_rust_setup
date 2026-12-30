//! A small project with the real tool on `PATH`. Needs crates.io or a filled Cargo cache.
use std::{fs, path::PathBuf, process::Command};

const MANIFEST: &str = r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[dependencies]
serde = "1"
serde_json = "1"
tokio = { version = "1", features = ["rt"] }

[target.'cfg(macro2code)'.dependencies]
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros"] }

[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(macro2code)", "cfg(verus_keep_ghost)"] }

[workspace]
"#;

pub struct Demo {
    pub dir: PathBuf,
}

impl Demo {
    pub fn new(name: &str, main: &str) -> Self {
        Self::with(MANIFEST, name, main)
    }

    pub fn with(manifest: &str, name: &str, main: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("macro2code-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("src")).expect("create");
        fs::write(dir.join("Cargo.toml"), manifest).expect("write");
        fs::write(dir.join("src/main.rs"), main).expect("write");
        let demo = Self { dir };
        ok(&demo, "cargo", &["generate-lockfile"]);
        demo
    }

    pub fn command(&self, program: &str, args: &[&str]) -> Command {
        let tool = PathBuf::from(env!("CARGO_BIN_EXE_cargo-macro2code"));
        let mut path = tool.parent().expect("folder").as_os_str().to_owned();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let mut command = Command::new(program);
        // With 1 folder for all, demos would run each other's program.
        command.env_remove("CARGO_BUILD_BUILD_DIR");
        command
            .args(args)
            .current_dir(&self.dir)
            .env("PATH", path)
            .env_remove("RUSTFLAGS")
            .env("CARGO_TARGET_DIR", self.dir.join("target"));
        command
    }

    pub fn run(&self, program: &str, args: &[&str]) -> (bool, String) {
        let output = self.command(program, args).output().expect("run");
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }

    pub fn tool(&self, args: &[&str]) -> (bool, String) {
        self.run(env!("CARGO_BIN_EXE_cargo-macro2code"), args)
    }

    pub fn generate(&self) {
        ok(self, env!("CARGO_BIN_EXE_cargo-macro2code"), &[]);
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.dir.join(path)).expect("read")
    }

    pub fn edit(&self, path: &str, from: &str, to: &str) {
        let text = self.read(path);
        assert!(text.contains(from), "{from} not in {text}");
        fs::write(self.dir.join(path), text.replacen(from, to, 1)).expect("write");
    }
}

impl Drop for Demo {
    fn drop(&mut self) {
        // Kept after a failure, to look at.
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.dir).expect("clean up");
        }
    }
}

pub fn ok(demo: &Demo, program: &str, args: &[&str]) -> String {
    let (done, text) = demo.run(program, args);
    assert!(done, "{program} {args:?}: {text}");
    text
}
