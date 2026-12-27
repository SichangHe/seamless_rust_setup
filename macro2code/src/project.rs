//! The project as `cargo metadata` sees it, and writing into it.
use crate::{Change, Changes, proven::Action};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
};

pub struct Project {
    pub root: PathBuf,
    pub members: Vec<Member>,
    /// Where Cargo builds, which holds no sources.
    pub target: PathBuf,
    /// Every package the project resolves, with its features.
    pub packages: BTreeMap<Package, BTreeSet<String>>,
}

/// Name, version and source, so that the same package compares equal from two manifests.
pub type Package = (String, String, String);

pub fn resolved(meta: &Value) -> BTreeMap<String, (Package, BTreeSet<String>)> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let features: BTreeMap<String, BTreeSet<String>> = list(&meta["resolve"]["nodes"])
        .iter()
        .map(|n| {
            (
                text(&n["id"]),
                list(&n["features"]).iter().map(text).collect(),
            )
        })
        .collect();
    list(&meta["packages"])
        .iter()
        .map(|p| {
            let id = text(&p["id"]);
            let source = match p["source"].as_str() {
                // A branch or tag and the commit it names are one source.
                Some(source) => match (source.split_once('?'), source.split_once('#')) {
                    (Some((url, _)), Some((_, commit))) => format!("{url}#{commit}"),
                    _ => source.to_owned(),
                },
                None => text(&p["manifest_path"]),
            };
            let package = (text(&p["name"]), text(&p["version"]), source);
            let features = features.get(&id).cloned().unwrap_or_default();
            (id, (package, features))
        })
        .collect()
}

pub fn cache() -> Result<PathBuf, String> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    Ok(var("XDG_CACHE_HOME")
        .or_else(|| var("HOME").map(|home| home.join(".cache")))
        .ok_or("set HOME")?
        .join("cargo-macro2code"))
}

pub fn hash(path: &Path) -> String {
    let mut hash = DefaultHasher::new();
    path.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// Runs on one project take turns, for as long as the returned file is open.
pub fn lock(root: &Path) -> Result<fs::File, String> {
    let dir = cache()?;
    let io = |e: std::io::Error| format!("{}: {e}", dir.display());
    fs::create_dir_all(&dir).map_err(io)?;
    let file = fs::File::create(dir.join(format!("{}.lock", hash(root)))).map_err(io)?;
    file.lock().map_err(io)?;
    Ok(file)
}

/// A workspace member.
pub struct Member {
    pub dir: PathBuf,
    /// Lines of `[dependencies]` for the scratch package, at the locked versions.
    pub macro_deps: Vec<(String, String)>,
    /// What Cargo would tell a macro about the package.
    pub env: Vec<(String, String)>,
    pub tokio_multi_thread: bool,
}

/// `check` forbids Cargo to update `Cargo.lock`.
pub fn load(check: bool) -> Result<Project, String> {
    let mut command = Command::new("cargo");
    command.args(["metadata", "--format-version=1"]);
    if check {
        command.arg("--locked");
    }
    let output = command.output().map_err(|e| format!("run cargo: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let meta: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let packages = list(&meta["packages"]);
    let package = |id: &Value| packages.iter().find(|p| p["id"] == *id);
    let mut members = Vec::new();
    for id in list(&meta["workspace_members"]) {
        let this = package(&id).ok_or("member without package")?;
        let node = list(&meta["resolve"]["nodes"])
            .into_iter()
            .find(|n| n["id"] == id)
            .ok_or("member without node")?;
        let mut macro_deps = Vec::new();
        for dep in list(&this["dependencies"]) {
            if dep["target"] != "cfg(macro2code)" {
                continue;
            }
            let name = text(&dep["name"]);
            let alias = dep["rename"].as_str().unwrap_or(&name).to_owned();
            let locked = list(&node["deps"])
                .iter()
                .filter_map(|d| package(&d["pkg"]))
                .find(|p| p["name"] == dep["name"])
                .ok_or_else(|| format!("`{name}` is not resolved"))?;
            let version = text(&locked["version"]);
            let source = text(&locked["source"]);
            let from = if let Some(git) = source.strip_prefix("git+") {
                let (url, rev) = git.split_once('#').ok_or("git source without commit")?;
                let url = url.split('?').next().unwrap_or(url);
                format!("git = {url:?}, rev = {rev:?}")
            } else if let Some(path) = dep["path"].as_str() {
                format!("path = {path:?}")
            } else if source.contains("crates.io") {
                format!("version = \"={version}\"")
            } else {
                return Err(format!("`{name}`: only crates.io, git and path sources"));
            };
            let features: Vec<String> = list(&dep["features"]).iter().map(text).collect();
            macro_deps.push((
                alias,
                format!(
                    "{{ package = {name:?}, {from}, default-features = {}, features = {features:?} }}",
                    dep["uses_default_features"].as_bool().unwrap_or(true)
                ),
            ));
        }
        macro_deps.sort();
        let manifest = PathBuf::from(text(&this["manifest_path"]));
        let authors: Vec<String> = list(&this["authors"]).iter().map(text).collect();
        let name = text(&this["name"]);
        let env = [
            (
                "CARGO_MANIFEST_DIR",
                manifest
                    .parent()
                    .map_or_else(String::new, |d| d.display().to_string()),
            ),
            ("CARGO_CRATE_NAME", name.replace('-', "_")),
            ("CARGO_PKG_NAME", name),
            ("CARGO_PKG_VERSION", text(&this["version"])),
            ("CARGO_PKG_DESCRIPTION", text(&this["description"])),
            ("CARGO_PKG_AUTHORS", authors.join(":")),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec();
        let tokio_multi_thread = list(&meta["resolve"]["nodes"]).iter().any(|n| {
            text(&n["id"]).contains("#tokio@")
                && list(&n["features"]).iter().any(|f| f == "rt-multi-thread")
        });
        members.push(Member {
            dir: manifest
                .parent()
                .ok_or("manifest without folder")?
                .to_owned(),
            macro_deps,
            env,
            tokio_multi_thread,
        });
    }
    Ok(Project {
        root: PathBuf::from(text(&meta["workspace_root"])),
        members,
        target: PathBuf::from(text(&meta["target_directory"])),
        packages: resolved(&meta).into_values().collect(),
    })
}

/// Write what differs, each file whole or not at all, and nothing if any file changed since it was
/// read. The next build is what checks the result: it fails on anything the compiler rejects.
pub fn write(changes: &Changes) -> Result<(), String> {
    for (path, change) in changes {
        unchanged(path, change)?;
    }
    let mut actions = Vec::new();
    for (path, change) in changes {
        match change.action() {
            Action::Keep => {}
            Action::Refuse => {
                return Err(format!(
                    "{}: nothing was written, because this would lose text that this tool did not \
                     write; rename the file if its name ends in `.m2c`, else report a bug",
                    path.display()
                ));
            }
            action => actions.push((path, change, action)),
        }
    }
    for (path, change, action) in actions {
        match action {
            Action::Write(new) => replace(path, change, &new)?,
            _ => {
                unchanged(path, change)?;
                fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        eprintln!("wrote {}", path.display());
    }
    Ok(())
}

fn unchanged(path: &Path, change: &Change) -> Result<(), String> {
    if fs::read_to_string(path).ok() == change.old {
        Ok(())
    } else {
        Err(format!(
            "{} changed while this ran; run `cargo macro2code` again",
            path.display()
        ))
    }
}

/// Write beside, then rename over: a killed run leaves the old file or the new one.
fn replace(path: &Path, change: &Change, new: &[u8]) -> Result<(), String> {
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    // Through a symlink, to the file it names.
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if let Some(folder) = real.parent() {
        fs::create_dir_all(folder).map_err(io)?;
    }
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let beside = real.with_file_name(format!(".{name}.m2c-tmp"));
    fs::write(&beside, new).map_err(io)?;
    if let Ok(meta) = fs::metadata(&real) {
        fs::set_permissions(&beside, meta.permissions()).map_err(io)?;
    }
    if let Err(why) = unchanged(path, change) {
        fs::remove_file(&beside).map_err(io)?;
        return Err(why);
    }
    fs::rename(&beside, &real).map_err(io)
}
