//! Empty the body of every function in vendored crates that no program of the build contains.
//!
//! Usage: `stub-unused VENDOR_DIR USED_LINES`; `USED_LINES` holds `FILE:LINE` of each linked function, relative to `VENDOR_DIR`.
//! A body becomes `{ panic!("emptied") }`: the linker found no way to reach it, so it should never run; if it does, the panic names the place. All types and callers still compile.
//! Kept: functions containing a used line, `const fn` (the compiler itself may run them), `#[inline(always)]` (part of its callers, so it has no line of its own), and `-> impl Trait` (the type comes from the body).
//! Functions written by macros are not seen and stay as they are, as does code under attribute macros.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::{env, fs};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// Attributes that do not rewrite the code below them.
const PLAIN_ATTRIBUTES: [&str; 28] = [
    "allow", "automatically_derived", "cfg", "cfg_attr", "cold", "deny", "deprecated", "derive", "doc", "expect", "forbid", "ignore", "inline", "must_use",
    "no_mangle", "non_exhaustive", "path", "repr", "rustfmt", "clippy", "rustversion", "target_feature", "test", "track_caller", "unsafe", "warn", "macro_use", "diagnostic",
];

/// Attribute macros write new code, whose functions may carry other line numbers.
fn rewritten(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| a.path().segments.first().is_some_and(|s| !PLAIN_ATTRIBUTES.contains(&s.ident.to_string().as_str())))
}

const MIN_BODY_BYTES: usize = 24;

struct Stubber<'a> {
    used_lines: &'a BTreeSet<usize>,
    bodies: Vec<std::ops::Range<usize>>,
    n_functions: usize,
}

struct HasImplTrait(bool);

impl<'ast> Visit<'ast> for HasImplTrait {
    fn visit_type_impl_trait(&mut self, _: &'ast syn::TypeImplTrait) {
        self.0 = true;
    }
}

impl Stubber<'_> {
    /// Returns whether the body goes away, so nothing inside it matters.
    fn stub(&mut self, attrs: &[syn::Attribute], sig: &syn::Signature, block: &syn::Block) -> bool {
        self.n_functions += 1;
        let lines = sig.span().start().line..=block.span().end().line;
        let mut opaque = HasImplTrait(false);
        opaque.visit_return_type(&sig.output);
        let body = block.span().byte_range();
        let always_inlined = attrs.iter().any(|a| {
            // Also inside `cfg_attr(...)`.
            a.meta.require_list().is_ok_and(|list| {
                let text = format!("{} {}", a.path().get_ident().map(ToString::to_string).unwrap_or_default(), list.tokens);
                text.contains("inline") && text.contains("always")
            })
        });
        let keep = always_inlined || rewritten(attrs) || sig.constness.is_some() || opaque.0 || body.len() < MIN_BODY_BYTES || self.used_lines.range(lines).next().is_some();
        if !keep {
            self.bodies.push(body);
        }
        !keep
    }
}

impl<'ast> Visit<'ast> for Stubber<'_> {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !rewritten(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        if !rewritten(&i.attrs) {
            visit::visit_item_impl(self, i);
        }
    }

    fn visit_item_trait(&mut self, t: &'ast syn::ItemTrait) {
        if !rewritten(&t.attrs) {
            visit::visit_item_trait(self, t);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !self.stub(&f.attrs, &f.sig, &f.block) {
            visit::visit_item_fn(self, f);
        }
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !self.stub(&f.attrs, &f.sig, &f.block) {
            visit::visit_impl_item_fn(self, f);
        }
    }

    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        if let Some(block) = &f.default
            && !self.stub(&f.attrs, &f.sig, block)
        {
            visit::visit_trait_item_fn(self, f);
        }
    }
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
        if path.is_dir() {
            // Large bindings that Linux builds never compile.
            if path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("windows")) {
                continue;
            }
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("build.rs") {
            found.push(path);
        }
    }
}

fn main() {
    let mut args = env::args().skip(1).map(PathBuf::from);
    let (vendor, used) = (args.next().expect("VENDOR_DIR"), args.next().expect("USED_LINES"));
    let mut file2lines: HashMap<PathBuf, BTreeSet<usize>> = HashMap::new();
    for row in fs::read_to_string(used).unwrap().lines() {
        let (file, line) = row.rsplit_once(':').expect("FILE:LINE");
        file2lines.entry(vendor.join(file)).or_default().insert(line.parse().unwrap());
    }
    let mut files = Vec::new();
    rust_files(&vendor, &mut files);
    let (mut n_functions, mut n_stubbed, mut n_bytes, mut n_removed, mut n_unparsed) = (0, 0, 0, 0, 0);
    let none = BTreeSet::new();
    for path in files {
        // Files that are not UTF-8 or not a whole module (test data, `include!` pieces) stay unchanged.
        let Ok(mut text) = fs::read_to_string(&path) else { continue };
        let Ok(tree) = syn::parse_file(&text) else {
            n_unparsed += 1;
            continue;
        };
        let mut stubber = Stubber { used_lines: file2lines.get(&path).unwrap_or(&none), bodies: Vec::new(), n_functions: 0 };
        stubber.visit_file(&tree);
        n_functions += stubber.n_functions;
        n_stubbed += stubber.bodies.len();
        n_bytes += text.len();
        for body in stubber.bodies.iter().rev() {
            n_removed += body.len();
            text.replace_range(body.clone(), "{ panic!(\"emptied\") }");
        }
        if !stubber.bodies.is_empty() {
            fs::write(&path, text).unwrap();
        }
    }
    println!("{n_stubbed} of {n_functions} functions emptied, {} of {} KB of source, {n_unparsed} files not parsed", n_removed / 1000, n_bytes / 1000);
}
