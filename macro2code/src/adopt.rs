//! `cargo macro2code adopt`: mark what ordinary source leaves to procedural macros.
use crate::source::{
    BUILTIN_ATTRS, CFG, STD_DERIVES, derive_paths, each_inner_attrs, is_gate, marked, rust_files,
    type_attrs,
};
use crate::{Change, Changes, project, proven::Kind};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::{collections::BTreeMap, fs, path::Path};
use syn::{Attribute, Item, spanned::Spanned, visit::Visit};

/// Attribute macros worth gating for; other macros can be gated by hand.
const ATTRIBUTE_MACROS: [&str; 7] = [
    "tokio::main",
    "tokio::test",
    "async_trait",
    "async_trait::async_trait",
    "instrument",
    "tracing::instrument",
    "tower_lsp::async_trait",
];

/// Replace byte ranges; ranges do not overlap.
fn splice(text: &mut String, mut edits: Vec<(std::ops::Range<usize>, String)>) {
    edits.sort_by_key(|(range, _)| range.start);
    for (range, new) in edits.into_iter().rev() {
        text.replace_range(range, &new);
    }
}

struct Adopt<'a> {
    text: &'a str,
    /// Bare name to full path, from the file's `use`s.
    full: BTreeMap<String, String>,
    edits: Vec<(std::ops::Range<usize>, String)>,
    skipped: Vec<String>,
}

impl Adopt<'_> {
    fn uses(&mut self, tree: &syn::UseTree, prefix: &str) {
        match tree {
            syn::UseTree::Path(p) => self.uses(&p.tree, &format!("{prefix}{}::", p.ident)),
            syn::UseTree::Group(g) => {
                for tree in &g.items {
                    self.uses(tree, prefix);
                }
            }
            syn::UseTree::Name(n) if !prefix.is_empty() && !prefix.starts_with("crate::") => {
                self.full
                    .insert(n.ident.to_string(), format!("{prefix}{}", n.ident));
            }
            _ => {}
        }
    }

    fn wrap(&mut self, attr: &Attribute) {
        let range = attr.span().byte_range();
        let inner = attr.meta.span().byte_range();
        self.edits
            .push((range, format!("#[cfg_attr({CFG}, {})]", &self.text[inner])));
    }

    /// Gate an item of a file or `mod` that holds a macro to generate.
    fn gate(&mut self, items: &[Item]) {
        for item in items {
            // Marked by an earlier run.
            let attrs = crate::expand::attrs_of(&mut item.clone()).map(|a| a.clone());
            if attrs.iter().flatten().any(is_gate) {
                continue;
            }
            if let Item::Mod(module) = item {
                if let Some((_, items)) = &module.content {
                    self.gate(items);
                }
                continue;
            }
            // This crate is only its macro, so its import goes where the macro goes.
            let macro_only = matches!(item, Item::Use(u)
                if u.tree.to_token_stream().to_string().starts_with("async_trait ::"));
            // The prover needs this import even where the erased code does not, and `cargo fix`
            // would remove it.
            if matches!(item, Item::Use(u)
            if u.tree.to_token_stream().to_string().starts_with("vstd ::")
                && !u.attrs.iter().any(|a| {
                    a.to_token_stream().to_string().contains("unused_imports")
                }))
            {
                let at = item.span().byte_range().start;
                self.edits
                    .push((at..at, "#[allow(unused_imports)]\n".to_owned()));
            }
            let mut holds = Holds::default();
            holds.visit_item(item);
            let gate = if holds.verus {
                format!("any({CFG}, verus_keep_ghost)")
            } else if holds.attribute || macro_only {
                CFG.to_owned()
            } else {
                continue;
            };
            let at = item.span().byte_range().start;
            let indent = at - self.text[..at].rfind('\n').map_or(0, |i| i + 1);
            self.edits
                .push((at..at, format!("#[cfg({gate})]\n{}", " ".repeat(indent))));
            // In full, or `cargo fix` would remove the import the macro no longer seems to need.
            for range in holds.bare {
                if let Some(full) = self.full.get(&self.text[range.clone()]) {
                    self.edits.push((range, full.clone()));
                }
            }
        }
    }

    fn item(&mut self, item: &Item) {
        let mut copy = item.clone();
        let Some(attrs) = type_attrs(&mut copy) else {
            return;
        };
        let attrs = attrs.clone();
        let mut third_party = false;
        let mut conditional = false;
        let mut derive_edits = Vec::new();
        for attr in attrs.iter().filter(|a| a.path().is_ident("derive")) {
            let Ok(paths) = derive_paths(&attr.meta) else {
                return;
            };
            let (std, other): (Vec<_>, Vec<_>) = paths.iter().partition(|p| {
                p.segments.last().is_some_and(|s| {
                    let name = s.ident.to_string();
                    STD_DERIVES.contains(&name.as_str()) && !self.full.contains_key(&name)
                })
            });
            if other.is_empty() {
                continue;
            }
            third_party = true;
            let other: Vec<String> = other
                .iter()
                .map(|p| {
                    let written = p.to_token_stream().to_string().replace(' ', "");
                    self.full.get(&written).cloned().unwrap_or(written)
                })
                .collect();
            let marked = format!("#[cfg_attr({CFG}, derive({}))]", other.join(", "));
            let new = if std.is_empty() {
                marked
            } else {
                let std: Vec<String> = std
                    .iter()
                    .map(|p| p.to_token_stream().to_string().replace(' ', ""))
                    .collect();
                format!("#[derive({})]\n{marked}", std.join(", "))
            };
            derive_edits.push((attr.span().byte_range(), new));
        }
        for attr in attrs.iter().filter(|a| a.path().is_ident("cfg_attr")) {
            conditional |= attr.to_token_stream().to_string().contains("derive")
                && !matches!(marked(attr), Ok(Some(_)));
        }
        let mut inner = Vec::new();
        each_inner_attrs(&mut copy, &mut |attrs| {
            conditional |= attrs
                .iter()
                .any(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr"));
            inner.extend(attrs.iter().cloned());
        });
        if !third_party {
            return;
        }
        if conditional {
            self.skipped.push(format!(
                "line {}: conditional derive, field or variant",
                item.span().start().line
            ));
            return;
        }
        self.edits.extend(derive_edits);
        for attr in attrs.iter().chain(&inner) {
            let helper = attr
                .path()
                .get_ident()
                .is_some_and(|i| !BUILTIN_ATTRS.contains(&i.to_string().as_str()));
            if helper {
                self.wrap(attr);
            }
        }
    }
}

impl<'ast> Visit<'ast> for Adopt<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        self.item(item);
        syn::visit::visit_item(self, item);
    }

    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        self.uses(&u.tree, "");
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if third_party_derive(mac.tokens.clone()) {
            self.skipped.push(format!(
                "line {}: derives inside a macro call; move those types out",
                mac.span().start().line
            ));
        }
    }
}

/// Whether the tokens hold a `derive(..)` naming more than the compiler's derives.
fn third_party_derive(tokens: TokenStream) -> bool {
    let mut after_derive = false;
    for token in tokens {
        if let TokenTree::Group(group) = &token {
            let other = after_derive
                && group.stream().into_iter().any(|t| {
                    matches!(t, TokenTree::Ident(i) if !STD_DERIVES.contains(&i.to_string().as_str()))
                });
            if other || third_party_derive(group.stream()) {
                return true;
            }
        }
        after_derive = token.to_string() == "derive";
    }
    false
}

#[derive(Default)]
struct Holds {
    /// Attribute paths of one name, to be written in full.
    bare: Vec<std::ops::Range<usize>>,
    verus: bool,
    attribute: bool,
}

impl<'ast> Visit<'ast> for Holds {
    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        let path = attr.path().to_token_stream().to_string().replace(' ', "");
        if ATTRIBUTE_MACROS.contains(&path.as_str()) {
            self.attribute = true;
            if attr.path().get_ident().is_some() {
                self.bare.push(attr.path().span().byte_range());
            }
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.verus |= mac.path.segments.last().is_some_and(|s| s.ident == "verus");
    }
}

pub fn adopt() -> Result<(), String> {
    let output = std::process::Command::new("cargo")
        .args(["metadata", "--format-version=1", "--no-deps"])
        .output()
        .map_err(|e| format!("run cargo: {e}"))?;
    let meta: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| String::from_utf8_lossy(&output.stderr).into_owned())?;
    let text = |key: &str| Path::new(meta[key].as_str().unwrap_or_default()).to_owned();
    let target = text("target_directory");
    let _turn = project::lock(&text("workspace_root"))?;
    let mut changes = Changes::new();
    for package in meta["packages"].as_array().into_iter().flatten() {
        let manifest = Path::new(package["manifest_path"].as_str().unwrap_or_default());
        let dir = manifest.parent().ok_or("manifest without folder")?;
        let (mut sources, mut generated) = (Vec::new(), Vec::new());
        rust_files(dir, &target, &mut sources, &mut generated)?;
        for path in sources {
            let read = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = read.replace("\r\n", "\n");
            let file = match syn::parse_file(&text) {
                Ok(file) => file,
                Err(why) => {
                    eprintln!("skipped {}: {why}", path.display());
                    continue;
                }
            };
            let mut adopt = Adopt {
                text: &text,
                full: BTreeMap::new(),
                edits: Vec::new(),
                skipped: Vec::new(),
            };
            // All `use`s first: they apply wherever they stand in their module.
            for item in &file.items {
                if let Item::Use(u) = item {
                    adopt.uses(&u.tree, "");
                }
            }
            adopt.visit_file(&file);
            adopt.gate(&file.items);
            for skipped in &adopt.skipped {
                eprintln!("left as is: {}: {skipped}", path.display());
            }
            if adopt.edits.is_empty() {
                continue;
            }
            let mut new = text.clone();
            splice(&mut new, adopt.edits);
            let change = Change {
                kind: Kind::Adopted,
                old: Some(read),
                new: Some(new),
            };
            changes.insert(path, change);
        }
    }
    project::write(&changes)?;
    eprintln!(
        "Now, per package: move the macro crates (or their macro features) under\n\
         [target.'cfg(macro2code)'.dependencies], add\n\
         [lints.rust] unexpected_cfgs = {{ level = \"warn\", check-cfg = [\"cfg(macro2code)\", \"cfg(verus_keep_ghost)\"] }}\n\
         then run `cargo macro2code`."
    );
    Ok(())
}
