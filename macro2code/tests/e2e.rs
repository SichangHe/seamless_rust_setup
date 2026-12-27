//! The real command on a small project of its own. Needs crates.io or a filled Cargo cache.
//!
//! 🧑 "Make this a solid standard tool that. We'll put into our standard instructions for Rust."
use std::{collections::BTreeMap, fs, path::Path, process::Command};

const MANIFEST: &str = r#"[package]
name = "demo"
version = "1.2.3"
edition = "2024"

[dependencies]
serde = "1"
serde_json = "=1.0.140"
thiserror = "2"
clap = { version = "4", default-features = false, features = ["std"] }
tokio = { version = "1", features = ["rt", "time", "test-util"] }
tracing = { version = "0.1", default-features = false, features = ["std"] }

[target.'cfg(macro2code)'.dependencies]
async-trait = "0.1"
serde = { version = "1", features = ["derive"] }
thiserror = "2"
clap = { version = "4", default-features = false, features = ["std", "derive"] }
tokio = { version = "1", features = ["macros"] }
tracing = { version = "0.1", features = ["attributes"] }
verus_builtin_macros = "=0.0.0-2026-09-06-0133"
vstd = "=0.0.0-2026-09-06-0133"

[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(macro2code)", "cfg(verus_keep_ghost)"] }

[workspace]
"#;

const MAIN: &str = r##"mod types;

#[cfg_attr(macro2code, derive(clap::Parser), command(version))]
struct Cli {
    #[cfg_attr(macro2code, arg(long, default_value_t = 3))]
    retries: u8,
}

#[cfg(any(macro2code, verus_keep_ghost))]
use vstd::prelude::*;

#[cfg(any(macro2code, verus_keep_ghost))]
verus_builtin_macros::verus! {

pub fn half(x: u8) -> (r: u8)
    ensures
        r <= x,
{
    x / 2
}

}

#[cfg(macro2code)]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use clap::{CommandFactory, Parser};
    use types::Make;
    let version = Cli::command().get_version().map(str::to_owned);
    assert_eq!(version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    let retries = half(Cli::parse().retries * 2);
    let point = types::Source.point(retries).await.expect("point");
    let json = serde_json::to_string(&point).expect("JSON");
    println!("{json}");
}

#[cfg(test)]
mod tests {
    #[test]
    fn type_in_a_block() {
        #[cfg_attr(macro2code, derive(serde::Deserialize))]
        struct Local {
            x: u8,
        }
        let local: Local = serde_json::from_str(r#"{"x":1}"#).expect("JSON");
        assert_eq!(local.x, 1);
    }

    #[cfg(macro2code)]
    #[tokio::test(start_paused = true)]
    async fn panics_where_written() {
        tokio::time::sleep(std::time::Duration::from_secs(9)).await;
        let line = line!(); panic!("here {line}");
    }
}
"##;

const TYPES: &str = r#"#[cfg(macro2code)]
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default)]
#[cfg_attr(macro2code, derive(Serialize, Deserialize), serde(rename_all = "UPPERCASE"))]
pub struct Point {
    x: u8,
}

#[derive(Debug)]
#[cfg_attr(macro2code, derive(thiserror::Error), error("too big: {0}"))]
pub struct TooBig(u8);

#[cfg(macro2code)]
#[async_trait]
pub trait Make {
    async fn point(&self, x: u8) -> Result<Point, TooBig>;
}

pub struct Source;

#[cfg(macro2code)]
#[async_trait]
impl Make for Source {
    #[tracing::instrument(skip(self))]
    async fn point(&self, x: u8) -> Result<Point, TooBig> {
        if x > 100 {
            return Err(TooBig(x));
        }
        Ok(Point { x })
    }
}

#[cfg(test)]
#[cfg_attr(macro2code, derive(Serialize))]
pub struct OnlyInTests;
"#;

fn path_with_tool() -> std::ffi::OsString {
    let tool = Path::new(env!("CARGO_BIN_EXE_cargo-macro2code"));
    let mut path = tool.parent().expect("folder").as_os_str().to_owned();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    path
}

struct Demo(std::path::PathBuf);

impl Demo {
    fn run(&self, program: &str, args: &[&str]) -> (bool, String) {
        let output = Command::new(program)
            .args(args)
            .current_dir(&self.0)
            .env_remove("RUSTFLAGS")
            .env("RUST_BACKTRACE", "0")
            // The generated test runs `cargo macro2code`.
            .env("PATH", path_with_tool())
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .output()
            .expect("run");
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }
    fn tool(&self, args: &[&str]) -> (bool, String) {
        self.run(env!("CARGO_BIN_EXE_cargo-macro2code"), args)
    }
    fn ok(&self, program: &str, args: &[&str]) -> String {
        let (ok, text) = self.run(program, args);
        assert!(ok, "{program} {args:?}: {text}");
        text
    }
    fn edit(&self, path: &str, from: &str, to: &str) {
        let path = self.0.join(path);
        let text = fs::read_to_string(&path).expect("read");
        assert!(text.contains(from), "{from} not in {text}");
        fs::write(path, text.replacen(from, to, 1)).expect("write");
    }
    fn files(&self) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for dir in ["src"] {
            for entry in fs::read_dir(self.0.join(dir)).expect("list") {
                let path = entry.expect("entry").path();
                if path.is_file() {
                    files.insert(
                        path.display().to_string(),
                        fs::read_to_string(&path).expect("read"),
                    );
                }
            }
        }
        files
    }
    /// `--check` fails and changes nothing.
    fn stale(&self, why: &str) {
        let before = self.files();
        let (ok, text) = self.tool(&["--check"]);
        assert!(!ok && text.contains("out of date"), "{why}: {text}");
        assert_eq!(before, self.files(), "{why}: --check changed files");
    }
    fn fresh(&self) {
        let tool = env!("CARGO_BIN_EXE_cargo-macro2code");
        self.ok(tool, &[]);
        self.ok(tool, &["--check"]);
    }
}

fn write(dir: &Path, path: &str, text: &str) {
    fs::write(dir.join(path), text).expect("write");
}

#[test]
fn generate_and_check() {
    let demo = Demo(std::env::temp_dir().join(format!("macro2code-e2e-{}", std::process::id())));
    let dir = &demo.0;
    fs::create_dir_all(dir.join("src")).expect("create");
    write(dir, "Cargo.toml", MANIFEST);
    write(dir, "src/main.rs", MAIN);
    write(dir, "src/types.rs", TYPES);
    // Pin an older serde, to update it later.
    demo.ok("cargo", &["generate-lockfile"]);
    demo.ok("cargo", &["update", "-p", "serde", "--precise", "1.0.225"]);

    demo.fresh();
    assert!(demo.ok("cargo", &["run", "-q"]).contains(r#"{"X":3}"#));
    // A panic names the line of the hand-written file, in its generated twin.
    let (ok, text) = demo.run("cargo", &["test", "-q"]);
    let main = fs::read_to_string(dir.join("src/main.rs")).expect("read");
    let line = 1 + main
        .lines()
        .position(|l| l.contains("panic!("))
        .expect("panic");
    assert!(
        !ok && text.contains(&format!("src/main.tests.m2c:{line}:")),
        "{line}: {text}"
    );
    assert!(text.contains(&format!("here {line}")), "{text}");
    let tree = demo.ok("cargo", &["tree", "-e", "normal", "--prefix=none"]);
    // `thiserror` always builds its own macro; nothing else does.
    for gone in [
        "serde_derive",
        "clap_derive",
        "tokio-macros",
        "async-trait",
        "tracing-attributes",
        "verus_builtin_macros",
    ] {
        assert!(!tree.contains(gone), "{gone}: {tree}");
    }
    let first = demo.files();
    for path in demo.files().keys().filter(|p| p.ends_with(".m2c")) {
        fs::remove_file(path).expect("remove");
    }
    demo.fresh();
    assert_eq!(first, demo.files(), "two runs differ");

    // Editing gated code or a marked type without generating again fails the build.
    let unbuilt = |why: &str| {
        demo.stale(why);
        let (ok, text) = demo.run("cargo", &["check"]);
        assert!(
            !ok && text.contains("run `cargo macro2code`"),
            "{why}: {text}"
        );
    };
    demo.edit("src/main.rs", "x / 2", "x / 3");
    unbuilt("changed verus body");
    demo.fresh();
    demo.edit("src/types.rs", "x > 100", "x > 99");
    unbuilt("changed async body");
    demo.fresh();
    demo.edit("src/types.rs", "UPPERCASE", "lowercase");
    unbuilt("changed serde attribute");
    demo.fresh();
    // Edits elsewhere do not.
    demo.edit(
        "src/types.rs",
        "pub struct Source;",
        "// moved\npub struct Source;",
    );
    demo.ok("cargo", &["check"]);

    demo.edit(
        "src/types.rs",
        "    x: u8,",
        "    x: u8,\n    y: Option<u8>,",
    );
    demo.edit("src/types.rs", "Point { x }", "Point { x, y: None }");
    demo.stale("changed field");
    demo.fresh();

    fs::remove_file(dir.join("src/types.m2c")).expect("remove");
    demo.stale("deleted file");
    demo.fresh();
    demo.edit("src/types.m2c", "\"x\"", "\"z\"");
    demo.stale("edited file");
    demo.fresh();

    demo.edit(
        "src/types.rs",
        "#[cfg(test)]",
        "#[cfg_attr(macro2code, derive(Serialize))]\npub struct New;\n\n#[cfg(test)]",
    );
    demo.stale("new type");
    demo.fresh();

    demo.ok("cargo", &["update", "-p", "serde"]);
    demo.stale("updated serde");
    demo.fresh();

    // Code that does not compile does not block generation.
    demo.edit(
        "src/types.rs",
        "pub struct New;",
        "pub struct New;\npub fn broken() -> Missing {}",
    );
    demo.edit("src/types.rs", "x > 99", "x > missing");
    demo.ok(env!("CARGO_BIN_EXE_cargo-macro2code"), &[]);
    let (ok, text) = demo.run("cargo", &["check"]);
    let types = fs::read_to_string(dir.join("src/types.rs")).expect("read");
    let line = 1 + types
        .lines()
        .position(|l| l.contains("x > missing"))
        .expect("line");
    assert!(
        !ok && text.contains(&format!("src/types.m2c:{line}:")),
        "{line}: {text}"
    );

    let good = demo.files();
    demo.edit(
        "src/types.rs",
        "derive(Serialize))]\npub struct New;",
        "derive(serde::Nope))]\npub struct New;",
    );
    let (ok, text) = demo.tool(&[]);
    assert!(
        !ok && text.contains("no listed crate has the derive"),
        "{text}"
    );
    demo.edit(
        "src/types.rs",
        "derive(serde::Nope))]",
        "derive(Serialize))]",
    );
    assert_eq!(good, demo.files(), "refusal left changes");
    if std::env::var_os("M2C_KEEP").is_none() {
        fs::remove_dir_all(dir).expect("clean up");
    }
}
