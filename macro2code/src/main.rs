//! `cargo macro2code`: write what third-party derives generate into the project.
//!
//! Code generation in the manner of Go and Dart, in place of procedural and other macros. The
//! generated code is not meant to be read.
//!
//! - [`project`]: what `cargo metadata` says: members and their `cfg(macro2code)` dependencies
//! - [`source`]: find what is marked, place `include!` lines, assemble generated files
//! - [`expand`]: the one path every macro takes, recursively
//! - [`loops`]: copy the project's own field loops for each marked type
//! - [`srv`]: run a single procedural macro in the toolchain's proc-macro server
//! - [`print`]: keep each token on its source line
//! - [`adopt`]: mark ordinary source
//! - [`proven`]: what may be written, and how tokens are laid out, proven by Verus
//!
//! A macro sees only the item it is put on, so nothing of the project is compiled to generate:
//! stale or broken code cannot block it, and `println!` and the like stay as the macro wrote them.

mod adopt;
mod expand;
mod loops;
mod print;
mod project;
mod proven;
mod source;
mod srv;

use proven::{Action, Kind, decide};
use std::{collections::BTreeMap, path::PathBuf, process::ExitCode};

const USAGE: &str =
    "Save the code that procedural macros generate in the project, so builds never run the macros.

How it works:
  1. Mark: write normal code with macros, but behind `cfg(macro2code)`, which builds never turn on,
     so the compiler skips the macros:
       a derive:         #[cfg_attr(macro2code, derive(serde::Serialize))]
       any other macro:  #[cfg(macro2code)] above the item, at file or `mod` level
     In `Cargo.toml`, take the macro features and crates out of [dependencies] and list them under
     [target.'cfg(macro2code)'.dependencies]. `adopt` marks existing code, but not `Cargo.toml`.
  2. Generate: `cargo macro2code` runs the real macros and writes their code to `*.m2c` files beside
     your source files. It never compiles your project.
  3. Include: it also adds a line such as `include!(\"main.m2c\");` to your source file, which makes
     the compiler read the generated code there.
Commit the `*.m2c` files: then a fresh clone builds with plain `cargo build`, without this tool.

After you change marked code or update dependencies, run `cargo macro2code` again. If you forget:
  - `cargo build` fails if you edited an item that was already marked
  - `cargo test` fails on anything out of date; it needs this tool installed

Usage: cargo macro2code [COMMAND]
  (none)   generate
  --check  change nothing; fail if any generated file is missing, stale, edited or left over
  adopt    mark existing code
  loops    explain how to write such code generators yourself, as loops over fields in plain Rust
  --help   show this page

Resources: little CPU and disk, usually under a second. The first run with a set of macro crates
compiles them into ~/.cache with all processors, for seconds, and keeps them there (269 MB after many projects).";

/// A file as it was read and as it should be; `None` is no file.
pub struct Change {
    pub kind: Kind,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl Change {
    /// Line endings aside, so that a checkout which converts them is up to date.
    pub fn action(&self) -> Action {
        let (old, new) = (self.old.as_deref(), self.new.as_deref());
        decide(
            &source::WORDING,
            self.kind,
            old.map(str::as_bytes),
            new.map(str::as_bytes),
        )
    }
}

pub type Changes = BTreeMap<PathBuf, Change>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "macro2code")
        .collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => generate(false),
        ["--check"] => generate(true),
        ["adopt"] => adopt::adopt(),
        ["loops"] => {
            let page = include_str!("../../docs/field-loops.md");
            println!("{}", page.split("\n## Reasons").next().unwrap_or(page));
            Ok(())
        }
        ["-h" | "--help" | "help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}

fn generate(check: bool) -> Result<(), String> {
    let project = project::load(check)?;
    let _turn = project::lock(&project.root)?;
    let mut changes = Changes::new();
    for member in &project.members {
        source::plan(&project, member, &mut changes)?;
    }
    let stale: Vec<String> = changes
        .iter()
        .filter(|(_, change)| !matches!(change.action(), Action::Keep))
        .map(|(path, change)| {
            let why = match (&change.old, &change.new) {
                (_, None) => "left over",
                (None, _) => "missing",
                _ => "stale or edited",
            };
            format!("  {why}: {}", path.display())
        })
        .collect();
    if stale.is_empty() {
        if !check {
            eprintln!("up to date");
        }
        Ok(())
    } else if check {
        Err(format!(
            "generated code is out of date, run `cargo macro2code`\n{}",
            stale.join("\n")
        ))
    } else {
        project::write(&changes)
    }
}
