//! The one path every macro takes: find it among the crates listed under `cfg(macro2code)`, run it
//! alone, and do the same with what it wrote.
use crate::{
    project::{self, Member, Project},
    source::STD_DERIVES,
    srv::{Kind, Lines, Server},
};
use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::PathBuf,
    process::Command,
};
use syn::{Attribute, ImplItem, Item, Meta, TraitItem, parse2};

/// A procedural macro library, and how far it is below the listed crate that leads to it.
struct Library {
    path: PathBuf,
    macros: Vec<(String, Kind)>,
    /// Listed crates that lead here, with the distance from each.
    via: BTreeMap<String, usize>,
}

/// An attribute macro taken off an item, to be run on it.
struct Application {
    found: (PathBuf, String),
    arguments: TokenStream,
    line: usize,
}

pub struct Macros<'a> {
    member: &'a Member,
    server: Server,
    libraries: Vec<Library>,
}

fn run(command: &mut Command) -> Result<String, String> {
    let output = command
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("run cargo: {e}"))?;
    if !output.status.success() {
        return Err("cargo failed while building the macro crates".to_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

/// Lines of `[dependencies]` for the macro crates whose features differ from the project's.
fn project_features<'a>(
    project: &Project,
    scratch: &Value,
    macros: impl Iterator<Item = &'a String>,
) -> String {
    let packages = project::resolved(scratch);
    let mut lines = String::new();
    for (at, id) in macros.enumerate() {
        let Some((package, features)) = packages.get(id) else {
            continue;
        };
        let Some(theirs) = project.packages.get(package).filter(|t| *t != features) else {
            continue;
        };
        let (name, version, source) = package;
        let from = if let Some(git) = source.strip_prefix("git+") {
            let (url, rev) = git.split_once('#').unwrap_or((git, ""));
            format!("git = {url:?}, rev = {rev:?}")
        } else if let Some(folder) = source.strip_suffix("Cargo.toml") {
            format!("path = {folder:?}")
        } else {
            format!("version = \"={version}\"")
        };
        lines.push_str(&format!(
            "m2c_features_{at} = {{ package = {name:?}, {from}, default-features = false, \
             features = {:?} }}\n",
            theirs.iter().collect::<Vec<_>>()
        ));
    }
    lines
}

/// The macros run must be those the project resolves: the scratch package has the project's lock
/// file, but not its `[patch]`es.
fn same_as_project<'a>(
    project: &Project,
    scratch: &Value,
    macros: impl Iterator<Item = &'a String>,
) -> Result<(), String> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let packages = project::resolved(scratch);
    let nodes = list(&scratch["resolve"]["nodes"]);
    let mut queue: Vec<String> = macros.cloned().collect();
    let mut seen: BTreeSet<String> = queue.iter().cloned().collect();
    let proc_macros = seen.clone();
    while let Some(id) = queue.pop() {
        let (package, features) = packages.get(&id).ok_or("package without metadata")?;
        let (name, version, source) = package;
        let Some(theirs) = project.packages.get(package) else {
            return Err(format!(
                "the project does not resolve `{name}` {version} from {source}, which would run \
                 here (is it under `[patch]`?)"
            ));
        };
        if proc_macros.contains(&id) && theirs != features {
            return Err(format!(
                "`{name}` {version} has features {theirs:?} in the project but {features:?} \
                 here"
            ));
        }
        for node in nodes.iter().filter(|n| n["id"] == id.as_str()) {
            for dep in list(&node["deps"]) {
                let next = dep["pkg"].as_str().unwrap_or_default().to_owned();
                if seen.insert(next.clone()) {
                    queue.push(next);
                }
            }
        }
    }
    Ok(())
}

impl<'a> Macros<'a> {
    /// Build the macro crates in a scratch package, at the versions of the project's lock file.
    pub fn load(project: &Project, member: &'a Member) -> Result<Self, String> {
        let cache = project::cache()?;
        let dir = cache.join(project::hash(&member.dir));
        let io = |e: std::io::Error| format!("{}: {e}", dir.display());
        fs::create_dir_all(dir.join("src")).map_err(io)?;
        let mut manifest =
            "[package]\nname = \"macros\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
                            [workspace]\n\n[dependencies]\n"
                .to_owned();
        for (alias, spec) in &member.macro_deps {
            manifest.push_str(&format!("{alias} = {spec}\n"));
        }
        fs::write(dir.join("Cargo.toml"), manifest).map_err(io)?;
        fs::write(dir.join("src/lib.rs"), "").map_err(io)?;
        fs::copy(project.root.join("Cargo.lock"), dir.join("Cargo.lock")).map_err(io)?;
        let cargo = |args: &[&str]| {
            let mut command = Command::new("cargo");
            command
                .args(args)
                .arg("--manifest-path")
                .arg(dir.join("Cargo.toml"))
                // The project's toolchain, though the scratch package is elsewhere.
                .current_dir(&project.root)
                // Finished libraries, linked from the shared build folder: another project's run
                // would replace them with another version while this one loads them.
                .env("CARGO_TARGET_DIR", dir.join("target"))
                .env("CARGO_BUILD_BUILD_DIR", cache.join("target"));
            command
        };
        let metadata = || -> Result<Value, String> {
            let meta = run(&mut cargo(&["metadata", "--format-version=1"]))?;
            serde_json::from_str(&meta).map_err(|e| e.to_string())
        };
        let meta = metadata()?;
        let empty = Vec::new();
        let list = |v: &'_ Value| v.as_array().cloned().unwrap_or_default();
        let nodes = meta["resolve"]["nodes"].as_array().unwrap_or(&empty);
        let node = |id: &Value| nodes.iter().find(|n| n["id"] == *id);
        let is_macro = |id: &Value| {
            list(&meta["packages"]).iter().any(|p| {
                p["id"] == *id
                    && list(&p["targets"])
                        .iter()
                        .any(|t| t["kind"][0] == "proc-macro")
            })
        };
        let root = node(&meta["resolve"]["root"]).ok_or("no scratch package")?;
        // Proc-macro packages below each listed crate, by distance.
        let mut found: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for dep in list(&root["deps"]) {
            let alias = dep["name"].as_str().unwrap_or_default().to_owned();
            let mut queue = VecDeque::from([(dep["pkg"].clone(), 0)]);
            let mut seen = BTreeSet::new();
            while let Some((id, distance)) = queue.pop_front() {
                let Some(name) = id.as_str() else { continue };
                if !seen.insert(name.to_owned()) {
                    continue;
                }
                if is_macro(&id) {
                    // Its own dependencies only help it to be a macro.
                    found
                        .entry(name.to_owned())
                        .or_default()
                        .insert(alias.clone(), distance);
                    continue;
                }
                for next in node(&id).map(|n| list(&n["deps"])).unwrap_or_default() {
                    queue.push_back((next["pkg"].clone(), distance + 1));
                }
            }
        }
        if found.is_empty() {
            return Err("the crates under cfg(macro2code) hold no procedural macros".to_owned());
        }
        // Features that other dependencies of the project turn on in a macro crate, turned on here.
        let more = project_features(project, &meta, found.keys());
        let meta = if more.is_empty() {
            meta
        } else {
            let manifest = fs::read_to_string(dir.join("Cargo.toml")).map_err(io)?;
            fs::write(dir.join("Cargo.toml"), manifest + &more).map_err(io)?;
            metadata()?
        };
        same_as_project(project, &meta, found.keys())?;
        let mut build = cargo(&["build", "--message-format=json"]);
        for id in found.keys() {
            build.args(["-p", id]);
        }
        let mut server = Server::start(&project.root)?;
        let mut libraries = Vec::new();
        for line in run(&mut build)?.lines() {
            let message: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
            let Some(via) = message["package_id"].as_str().and_then(|id| found.get(id)) else {
                continue;
            };
            if message["reason"] != "compiler-artifact"
                || message["target"]["kind"][0] != "proc-macro"
            {
                continue;
            }
            let path = PathBuf::from(message["filenames"][0].as_str().unwrap_or_default());
            libraries.push(Library {
                macros: server.list(&path)?,
                path,
                via: via.clone(),
            });
        }
        Ok(Self {
            member,
            server,
            libraries,
        })
    }

    /// The macro a path names, or `None` if it is not from a listed crate.
    ///
    /// A path starting with a listed crate, or a name a `use` takes from one, is looked up below
    /// that crate, nearest first. A bare derive or `name!` with no such `use` is looked up
    /// everywhere. A bare attribute is not: `#[test]` is the compiler's, not `tokio`'s.
    fn find(
        &self,
        path: &syn::Path,
        kind: Kind,
        uses: &BTreeMap<String, String>,
    ) -> Result<Option<(PathBuf, String)>, String> {
        let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        let (first, mut name) = match segments.as_slice() {
            [name] => (uses.get(name).cloned(), name.clone()),
            [first, .., name] => (Some(first.clone()), name.clone()),
            [] => return Ok(None),
        };
        // Features the project turns on can give a listed crate a `Debug` of its own.
        let builtin = matches!(kind, Kind::Derive)
            && segments.len() == 1
            && first.is_none()
            && STD_DERIVES.contains(&name.as_str());
        if builtin {
            return Ok(None);
        }
        let listed = |alias: &String| {
            self.member
                .macro_deps
                .iter()
                .any(|(dep, _)| dep.replace('-', "_") == *alias)
        };
        let alias = first.clone().filter(listed);
        if alias.is_none() && first.is_none() && kind == Kind::Attribute {
            // Left alone, it would be missing from builds without a word about why.
            let ours = |l: &Library| l.macros.iter().any(|(n, k)| *n == name && *k == kind);
            if name != "test" && self.libraries.iter().any(ours) {
                return Err(format!(
                    "`#[{name}]` with no `use` of a listed crate: write its full path"
                ));
            }
        }
        if alias.is_none() && (first.is_some() || kind == Kind::Attribute) {
            return Ok(None);
        }
        // `tokio` re-exports other macros under these names without its multi-threaded runtime.
        if alias.as_deref() == Some("tokio")
            && (name == "main" || name == "test")
            && !self.member.tokio_multi_thread
        {
            name.push_str("_rt");
        }
        let mut matches: Vec<(usize, &Library)> = self
            .libraries
            .iter()
            .filter(|l| l.macros.iter().any(|(n, k)| *n == name && *k == kind))
            .filter_map(|l| match &alias {
                Some(alias) => l.via.get(alias).map(|d| (*d, l)),
                None => Some((0, l)),
            })
            .collect();
        matches.sort_by_key(|(distance, _)| *distance);
        match matches.as_slice() {
            [] => Ok(None),
            [(a, _), (b, _), ..] if a == b => Err(format!(
                "`{name}` is in several listed macro crates; write its full path"
            )),
            [(_, library), ..] => Ok(Some((library.path.clone(), name))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call(
        &mut self,
        (library, name): (PathBuf, String),
        input: TokenStream,
        attribute: Option<TokenStream>,
        lines: &Lines,
        line: usize,
    ) -> Result<TokenStream, String> {
        let dir = self.member.dir.clone();
        let out = self.server.expand(
            &library,
            &name,
            input,
            attribute,
            &self.member.env,
            &dir,
            lines,
            line as u32,
        )?;
        if out.to_string().contains(&*dir.to_string_lossy()) {
            return Err(format!(
                "`{name}` put this machine's path to the package into its output, which would \
                 be wrong once committed; keep it as a macro"
            ));
        }
        Ok(out)
    }

    /// Run the derive named by `path` on a type.
    pub fn derive(
        &mut self,
        path: &syn::Path,
        input: TokenStream,
        uses: &BTreeMap<String, String>,
        lines: &Lines,
        line: usize,
    ) -> Result<TokenStream, String> {
        let found = self.find(path, Kind::Derive, uses)?.ok_or_else(|| {
            format!(
                "no listed crate has the derive `{}`; add its crate under \
                 [target.'cfg(macro2code)'.dependencies]",
                path.to_token_stream()
            )
        })?;
        self.call(found, input, None, lines, line)
    }

    /// Remove and return the first attribute that is a listed macro.
    fn take_attribute(
        &mut self,
        attrs: &mut Vec<Attribute>,
        uses: &BTreeMap<String, String>,
    ) -> Result<Option<Application>, String> {
        for at in 0..attrs.len() {
            let attr = &attrs[at];
            if attr.path().is_ident("derive") {
                let paths = crate::source::derive_paths(&attr.meta)?;
                for path in paths {
                    if self.find(&path, Kind::Derive, uses)?.is_some() {
                        return Err("a listed derive inside a gated item: mark that type with \
                                    `cfg_attr(macro2code, derive(..))` outside it"
                            .to_owned());
                    }
                }
            }
            if attr.path().is_ident("cfg_attr")
                && attr.to_token_stream().to_string().contains("macro2code")
            {
                return Err(
                    "`cfg_attr(macro2code, ..)` inside a gated item: write the attribute \
                            without it"
                        .to_owned(),
                );
            }
            if let Some(found) = self.find(attr.path(), Kind::Attribute, uses)? {
                let arguments = match &attr.meta {
                    Meta::Path(_) => TokenStream::new(),
                    Meta::List(list) => list.tokens.clone(),
                    Meta::NameValue(pair) => pair.value.to_token_stream(),
                };
                let line = attr.pound_token.span.start().line;
                attrs.remove(at);
                return Ok(Some(Application {
                    found,
                    arguments,
                    line,
                }));
            }
        }
        Ok(None)
    }

    /// One item with every listed macro in it expanded.
    pub fn item(
        &mut self,
        mut item: Item,
        uses: &BTreeMap<String, String>,
        lines: &Lines,
    ) -> Result<TokenStream, String> {
        if let Some(attrs) = attrs_of(&mut item)
            && let Some(Application {
                found,
                arguments,
                line,
            }) = self.take_attribute(attrs, uses)?
        {
            let out = self.call(
                found,
                item.into_token_stream(),
                Some(arguments),
                lines,
                line,
            )?;
            return self.items(out, uses, lines);
        }
        match &mut item {
            Item::Macro(call) if call.ident.is_none() => {
                if let Some(found) = self.find(&call.mac.path, Kind::Bang, uses)? {
                    let line = call.mac.bang_token.span.start().line;
                    let out = self.call(found, call.mac.tokens.clone(), None, lines, line)?;
                    let inner = self.items(out, uses, lines)?;
                    let attrs = &call.attrs;
                    return Ok(if attrs.is_empty() {
                        inner
                    } else {
                        each_item(inner)?.map(|i| quote!(#(#attrs)* #i)).collect()
                    });
                }
            }
            Item::Mod(module) => {
                let Some((brace, items)) = module.content.take() else {
                    return Err(
                        "`mod name;` cannot be gated; gate the items in its file".to_owned()
                    );
                };
                let mut inner = TokenStream::new();
                for item in items {
                    inner.extend(self.item(item, uses, lines)?);
                }
                let (attrs, vis, name) = (&module.attrs, &module.vis, &module.ident);
                let mut body = proc_macro2::Group::new(proc_macro2::Delimiter::Brace, inner);
                body.set_span(brace.span.join());
                return Ok(quote!(#(#attrs)* #vis mod #name #body));
            }
            Item::Impl(block) => {
                let mut members = Vec::new();
                for member in std::mem::take(&mut block.items) {
                    members.extend(self.impl_item(member, uses, lines)?);
                }
                block.items = members;
            }
            Item::Trait(block) => {
                let mut members = Vec::new();
                for member in std::mem::take(&mut block.items) {
                    members.extend(self.trait_item(member, uses, lines)?);
                }
                block.items = members;
            }
            _ => {}
        }
        Ok(item.into_token_stream())
    }

    fn items(
        &mut self,
        tokens: TokenStream,
        uses: &BTreeMap<String, String>,
        lines: &Lines,
    ) -> Result<TokenStream, String> {
        let mut out = TokenStream::new();
        for item in each_item(tokens)? {
            out.extend(self.item(item, uses, lines)?);
        }
        Ok(out)
    }

    fn impl_item(
        &mut self,
        mut item: ImplItem,
        uses: &BTreeMap<String, String>,
        lines: &Lines,
    ) -> Result<Vec<ImplItem>, String> {
        if let ImplItem::Fn(function) = &mut item
            && let Some(Application {
                found,
                arguments,
                line,
            }) = self.take_attribute(&mut function.attrs, uses)?
        {
            let out = self.call(
                found,
                item.into_token_stream(),
                Some(arguments),
                lines,
                line,
            )?;
            let block: syn::ItemImpl = parse2(quote!(impl X { #out })).map_err(unreadable)?;
            let mut members = Vec::new();
            for member in block.items {
                members.extend(self.impl_item(member, uses, lines)?);
            }
            return Ok(members);
        }
        Ok(vec![item])
    }

    fn trait_item(
        &mut self,
        mut item: TraitItem,
        uses: &BTreeMap<String, String>,
        lines: &Lines,
    ) -> Result<Vec<TraitItem>, String> {
        if let TraitItem::Fn(function) = &mut item
            && let Some(Application {
                found,
                arguments,
                line,
            }) = self.take_attribute(&mut function.attrs, uses)?
        {
            let out = self.call(
                found,
                item.into_token_stream(),
                Some(arguments),
                lines,
                line,
            )?;
            let block: syn::ItemTrait = parse2(quote!(trait X { #out })).map_err(unreadable)?;
            let mut members = Vec::new();
            for member in block.items {
                members.extend(self.trait_item(member, uses, lines)?);
            }
            return Ok(members);
        }
        Ok(vec![item])
    }
}

fn unreadable(e: syn::Error) -> String {
    format!("cannot parse what a macro wrote: {e}")
}

fn each_item(tokens: TokenStream) -> Result<impl Iterator<Item = Item>, String> {
    let file: syn::File = parse2(
        tokens
            .into_iter()
            .collect::<Vec<TokenTree>>()
            .into_iter()
            .collect(),
    )
    .map_err(unreadable)?;
    Ok(file.items.into_iter())
}

pub fn attrs_of(item: &mut Item) -> Option<&mut Vec<Attribute>> {
    Some(match item {
        Item::Const(i) => &mut i.attrs,
        Item::Enum(i) => &mut i.attrs,
        Item::Fn(i) => &mut i.attrs,
        Item::Impl(i) => &mut i.attrs,
        Item::Macro(i) => &mut i.attrs,
        Item::Mod(i) => &mut i.attrs,
        Item::Static(i) => &mut i.attrs,
        Item::Struct(i) => &mut i.attrs,
        Item::Trait(i) => &mut i.attrs,
        Item::Type(i) => &mut i.attrs,
        Item::Union(i) => &mut i.attrs,
        Item::Use(i) => &mut i.attrs,
        _ => return None,
    })
}
