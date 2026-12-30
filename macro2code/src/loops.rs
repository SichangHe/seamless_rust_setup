//! Field loops: `impl<S: Struct> Trait for S` with loops over fields, copied for each marked type.
//!
//! What users write is described in `docs/field-loops.md`. Everything is known when copying, so
//! nothing is looked up while the program runs.
//!
//! The copy works on tokens, not on the syntax tree, so it also reaches into calls such as
//! `format!("{}", field.name)`. For each implementation and scope it writes 1 child `mod` beside
//! the types. In it, trait methods only call plain functions, which hold the code: rebuilds after
//! edits elsewhere are then faster (`docs/plain-generated-code.md`).
use proc_macro2::{Delimiter, Group, Ident, Literal, Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use syn::{
    Attribute, FnArg, GenericParam, Generics, ImplItem, Item, ItemImpl, ItemUse, Meta, Token, Type,
    TypeParamBound, parse::Parser, parse_quote, punctuated::Punctuated, spanned::Spanned,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Struct,
    Enum,
}

/// A `mod`: the crate it belongs to, and its path there.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Place {
    root: String,
    path: Vec<String>,
}

impl Place {
    /// `file` is relative to the package. `#[path]` is not followed.
    pub fn new(file: &Path, names: &str) -> Self {
        let mut parts: Vec<String> = file
            .with_extension("")
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect();
        let of_root = match parts.first().map(String::as_str) {
            Some("src") if parts.get(1).is_some_and(|p| p == "bin") => 3,
            Some("src") => 1,
            _ => 2,
        };
        let mut path = parts.split_off(of_root.min(parts.len()));
        if path
            .last()
            .is_some_and(|p| p == "mod" || (path.len() == 1 && (p == "main" || p == "lib")))
        {
            path.pop();
        }
        path.extend(
            names
                .split('.')
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
        );
        Place {
            root: parts.join("/"),
            path,
        }
    }

    fn tokens(&self) -> TokenStream {
        let parts = self.path.iter().map(|p| {
            syn::parse_str::<Ident>(p).unwrap_or_else(|_| Ident::new_raw(p, Span::call_site()))
        });
        quote!(crate #(:: #parts)*)
    }
}

/// An implementation for all structs or all enums.
pub struct Template {
    item: ItemImpl,
    shape: Shape,
    /// The `S` of `impl<S: Struct>`.
    param: String,
    trait_name: String,
    /// For messages.
    file: String,
    place: Place,
    /// Imports of its `mod`, which its copies need elsewhere.
    uses: Vec<ItemUse>,
    /// Every `("json", "name")` it asks for.
    options: BTreeSet<(String, String)>,
}

/// The shape and parameter of `impl<S: Struct> Trait for S`.
pub fn template(item: &Item) -> Option<(Shape, String)> {
    let Item::Impl(item) = item else { return None };
    item.trait_.as_ref()?;
    item.generics.type_params().find_map(|param| {
        let shape = param.bounds.iter().find_map(|bound| match bound {
            TypeParamBound::Trait(b) if b.path.is_ident("Struct") => Some(Shape::Struct),
            TypeParamBound::Trait(b) if b.path.is_ident("Enum") => Some(Shape::Enum),
            _ => None,
        })?;
        let Type::Path(of) = &*item.self_ty else {
            return None;
        };
        of.path
            .is_ident(&param.ident)
            .then(|| (shape, param.ident.to_string()))
    })
}

impl Template {
    pub fn new(item: &Item, file: String, place: Place, uses: Vec<ItemUse>) -> Option<Self> {
        let (shape, param) = template(item)?;
        let Item::Impl(item) = item else { return None };
        let trait_name = item.trait_.as_ref()?.1.segments.last()?.ident.to_string();
        let mut options = BTreeSet::new();
        asked(item.to_token_stream(), &mut options);
        Some(Template {
            item: item.clone(),
            shape,
            param,
            trait_name,
            file,
            place,
            uses,
            options,
        })
    }

    /// The name of the `mod` with its copies.
    pub fn module(&self) -> String {
        let shape = match self.shape {
            Shape::Struct => "structs",
            Shape::Enum => "enums",
        };
        format!("macro2code_{}_{shape}", self.trait_name.to_lowercase())
    }
}

/// Collect the texts of `.option("a", "b")` and `.has("a", "b")`.
fn asked(tokens: TokenStream, found: &mut BTreeSet<(String, String)>) {
    let mut call = false;
    for token in tokens {
        if let TokenTree::Group(group) = &token {
            if call && let Some(pair) = two_texts(group.stream()) {
                found.insert(pair);
            }
            asked(group.stream(), found);
        }
        call = matches!(&token, TokenTree::Ident(i) if i == "option" || i == "has");
    }
}

fn two_texts(tokens: TokenStream) -> Option<(String, String)> {
    let texts = Punctuated::<syn::LitStr, Token![,]>::parse_terminated
        .parse2(tokens)
        .ok()?;
    let texts: Vec<_> = texts.iter().map(syn::LitStr::value).collect();
    <[String; 2]>::try_from(texts).ok().map(Into::into)
}

/// The implementation that `derive(path)` on a type of this shape names, if any.
pub fn find<'t>(
    templates: &'t [Template],
    path: &syn::Path,
    item: &Item,
    place: &Place,
) -> Result<Option<(usize, &'t Template)>, String> {
    let shape = match item {
        Item::Struct(_) => Shape::Struct,
        Item::Enum(_) => Shape::Enum,
        _ => return Ok(None),
    };
    let first = path.segments.first().map(|s| s.ident.to_string());
    let ours = path.segments.len() == 1
        || first.is_some_and(|f| ["crate", "self", "super"].contains(&f.as_str()));
    let name = path.segments.last().map(|s| s.ident.to_string());
    let same: Vec<_> = templates
        .iter()
        .enumerate()
        .filter(|(_, t)| ours && Some(&t.trait_name) == name.as_ref() && t.place.root == place.root)
        .collect();
    let fits: Vec<_> = same.iter().filter(|(_, t)| t.shape == shape).collect();
    match (fits.as_slice(), same.is_empty()) {
        ([], true) => Ok(None),
        ([], false) => Err(format!(
            "`derive({})`: no implementation for {}; write `#[cfg(macro2code)] impl<{}> {} for {} {{ .. }}`",
            path.to_token_stream(),
            if shape == Shape::Struct {
                "structs"
            } else {
                "enums"
            },
            if shape == Shape::Struct {
                "S: Struct"
            } else {
                "E: Enum"
            },
            path.to_token_stream(),
            if shape == Shape::Struct { "S" } else { "E" },
        )),
        ([one], _) => Ok(Some(**one)),
        (many, _) => match many
            .iter()
            .filter(|(_, t)| t.place == *place)
            .collect::<Vec<_>>()[..]
        {
            [one] => Ok(Some(**one)),
            _ => Err(format!(
                "`derive({})`: several implementations have this name",
                path.to_token_stream()
            )),
        },
    }
}

/// Refuse a helper such as `json(nmae = "x")` that none of the type's implementations asks for.
/// `also_macros`: real macros run on the type too, so unknown groups may be theirs.
pub fn check_options(
    item: &mut Item,
    templates: &[&Template],
    also_macros: bool,
) -> Result<(), String> {
    let known: BTreeSet<_> = templates.iter().flat_map(|t| t.options.iter()).collect();
    let mut wrong = None;
    let mut check = |attrs: &mut Vec<Attribute>| {
        for attr in attrs.iter() {
            let Some(group) = attr.path().get_ident().map(ToString::to_string) else {
                continue;
            };
            if crate::source::BUILTIN_ATTRS.contains(&group.as_str()) {
                continue;
            }
            if !known.iter().any(|(g, _)| *g == group) {
                if !also_macros {
                    wrong.get_or_insert(format!("no implementation asks for `{group}(..)`"));
                }
                continue;
            }
            for name in helper(attr).iter().flat_map(BTreeMap::keys) {
                if !known.contains(&(group.clone(), name.clone())) {
                    wrong.get_or_insert(format!(
                        "no implementation asks for `{name}` in `{group}(..)`"
                    ));
                }
            }
            if let Err(why) = helper(attr) {
                wrong.get_or_insert(why);
            }
        }
    };
    if let Some(attrs) = crate::source::type_attrs(item) {
        check(attrs);
    }
    crate::source::each_inner_attrs(item, &mut check);
    wrong.map_or(Ok(()), Err)
}

/// The names and texts of `json(name = "x", skip)`.
fn helper(attr: &Attribute) -> Result<BTreeMap<String, String>, String> {
    let shown = attr.meta.to_token_stream();
    let bad = || format!("`{shown}`: write texts or bare names, as in `json(name = \"x\", skip)`");
    let metas = attr
        .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .map_err(|_| bad())?;
    let mut found = BTreeMap::new();
    for meta in metas {
        let name = meta.path().get_ident().ok_or_else(bad)?.to_string();
        let text = match &meta {
            Meta::Path(_) => String::new(),
            Meta::NameValue(pair) => match &pair.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(text),
                    ..
                }) => text.value(),
                _ => return Err(bad()),
            },
            Meta::List(_) => return Err(bad()),
        };
        if found.insert(name.clone(), text).is_some() {
            return Err(format!("`{shown}`: `{name}` twice"));
        }
    }
    Ok(found)
}

/// `threadId` for `thread_id`, `notFound` for `NotFound`.
fn camel_case(name: &str) -> String {
    let mut out = String::new();
    let mut capital = false;
    for c in name.chars() {
        if c == '_' {
            capital = !out.is_empty();
        } else if capital {
            out.extend(c.to_uppercase());
            capital = false;
        } else if out.is_empty() {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// What is written beside a type, a variant or a field.
struct Notes {
    name: String,
    index: usize,
    doc: String,
    options: BTreeMap<(String, String), String>,
}

impl Notes {
    fn new(name: String, index: usize, attrs: &[Attribute]) -> Result<Self, String> {
        let mut lines = Vec::new();
        let mut options = BTreeMap::new();
        for attr in attrs {
            if let Meta::NameValue(pair) = &attr.meta
                && pair.path.is_ident("doc")
                && let syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(text),
                    ..
                }) = &pair.value
            {
                let text = text.value();
                lines.push(text.strip_prefix(' ').unwrap_or(&text).to_owned());
            } else if let Some(group) = attr.path().get_ident()
                && !crate::source::BUILTIN_ATTRS.contains(&group.to_string().as_str())
                && let Ok(found) = helper(attr)
            {
                for (name, text) in found {
                    options.insert((group.to_string(), name), text);
                }
            }
        }
        Ok(Notes {
            name,
            index,
            doc: lines.join("\n"),
            options,
        })
    }
}

struct Field {
    notes: Notes,
    member: syn::Member,
    ty: Type,
}

/// The fields of a struct or of 1 variant.
struct Record {
    notes: Notes,
    /// `Size` or `Command::Join`.
    path: TokenStream,
    fields: Vec<Field>,
}

fn plain(ident: &Ident) -> String {
    ident.to_string().trim_start_matches("r#").to_owned()
}

fn record(notes: Notes, path: TokenStream, fields: &syn::Fields) -> Result<Record, String> {
    let fields = fields
        .iter()
        .zip(fields.members())
        .enumerate()
        .map(|(index, (field, member))| {
            let name = match &member {
                syn::Member::Named(name) => plain(name),
                syn::Member::Unnamed(at) => at.index.to_string(),
            };
            Ok(Field {
                notes: Notes::new(name, index, &field.attrs)?,
                member,
                ty: field.ty.clone(),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Record {
        notes,
        path,
        fields,
    })
}

/// What a name of the implementation stands for while copying.
#[derive(Clone, Copy)]
enum Bound {
    Field {
        record: usize,
        field: usize,
    },
    /// `matched`: bound by `variant!(v)`, so its fields are in local variables.
    Variant {
        record: usize,
        matched: bool,
    },
    Slots {
        record: usize,
    },
}

#[derive(Clone, Default)]
struct Env {
    names: BTreeMap<String, Bound>,
    /// Enclosing field loops: the user's label, the label to leave, the label to go on.
    loops: Vec<(Option<String>, String, String)>,
    /// Whether a `break` without label means the innermost of `loops`.
    innermost: bool,
}

/// 1 implementation, copied for 1 type.
struct Copy<'a> {
    template: &'a Template,
    name: &'a Ident,
    /// The type with its generics, and whether it has any.
    ty: TokenStream,
    generic: bool,
    notes: Notes,
    records: Vec<Record>,
    /// Field types that the copy names.
    types: RefCell<BTreeSet<(usize, usize)>>,
    labels: RefCell<usize>,
}

type Tokens = Vec<TokenTree>;

fn ident(tokens: &[TokenTree], at: usize) -> Option<&Ident> {
    match tokens.get(at) {
        Some(TokenTree::Ident(ident)) => Some(ident),
        _ => None,
    }
}

fn is(tokens: &[TokenTree], at: usize, word: &str) -> bool {
    ident(tokens, at).is_some_and(|i| i == word)
}

fn punct(tokens: &[TokenTree], at: usize, chars: &str) -> bool {
    chars
        .chars()
        .enumerate()
        .all(|(i, c)| matches!(tokens.get(at + i), Some(TokenTree::Punct(p)) if p.as_char() == c))
}

fn group(tokens: &[TokenTree], at: usize, delimiter: Delimiter) -> Option<&Group> {
    match tokens.get(at) {
        Some(TokenTree::Group(group)) if group.delimiter() == delimiter => Some(group),
        _ => None,
    }
}

fn only_ident(group: &Group) -> Option<String> {
    let mut tokens = group.stream().into_iter();
    match (tokens.next(), tokens.next()) {
        (Some(TokenTree::Ident(ident)), None) => Some(ident.to_string()),
        _ => None,
    }
}

fn fail<T>(at: Span, why: &str) -> Result<T, String> {
    Err(format!("line {}: {why}", at.start().line))
}

/// Whether the last statement of a block is a `continue`, `break` or `return`.
fn leaves(block: TokenStream) -> bool {
    let mut t: Tokens = block.into_iter().collect();
    if punct(&t, t.len().wrapping_sub(1), ";") {
        t.pop();
    }
    let start = (0..t.len())
        .rev()
        .find(|&i| punct(&t, i, ";") || group(&t, i, Delimiter::Brace).is_some())
        .map_or(0, |i| i + 1);
    ["continue", "break", "return"]
        .iter()
        .any(|word| is(&t, start, word))
}

/// The end of what follows an `if` whose first block ended at `at`: its `else`s.
fn end_of_else(tokens: &[TokenTree], mut at: usize) -> usize {
    while is(tokens, at, "else") {
        at += 1;
        while at < tokens.len() && group(tokens, at, Delimiter::Brace).is_none() {
            at += 1;
        }
        at += 1;
    }
    at.min(tokens.len())
}

impl Copy<'_> {
    /// `::<S>()` at `at`; returns its end.
    fn of_param(&self, tokens: &[TokenTree], at: usize) -> Option<usize> {
        (punct(tokens, at, "::<")
            && ident(tokens, at + 3).is_some_and(|i| self.is_type(i))
            && punct(tokens, at + 4, ">")
            && group(tokens, at + 5, Delimiter::Parenthesis)?
                .stream()
                .is_empty())
        .then_some(at + 6)
    }

    fn is_type(&self, ident: &Ident) -> bool {
        *ident == self.template.param || ident == "Self"
    }

    /// `slots::<S>()` or `slots(v)` at `at`: the record and the end.
    fn record_of(
        &self,
        tokens: &[TokenTree],
        at: usize,
        word: &str,
        env: &Env,
    ) -> Option<(usize, usize)> {
        if !is(tokens, at, word) {
            return None;
        }
        if self.template.shape == Shape::Struct
            && let Some(end) = self.of_param(tokens, at + 1)
        {
            return Some((0, end));
        }
        let of = only_ident(group(tokens, at + 1, Delimiter::Parenthesis)?)?;
        match env.names.get(&of) {
            Some(Bound::Variant { record, .. }) => Some((*record, at + 2)),
            _ => None,
        }
    }

    /// The loop over fields or variants at `at`: its variable, what it visits, body and end.
    fn field_loop<'t>(
        &self,
        tokens: &'t [TokenTree],
        at: usize,
        env: &Env,
    ) -> Option<(String, Vec<Bound>, &'t Group, usize)> {
        let name = ident(tokens, at + 1)?.to_string();
        if !is(tokens, at, "for") || !is(tokens, at + 2, "in") {
            return None;
        }
        let (visits, end) =
            if let Some((record, end)) = self.record_of(tokens, at + 3, "fields", env) {
                let visits = (0..self.records[record].fields.len())
                    .map(|field| Bound::Field { record, field })
                    .collect();
                (visits, end)
            } else if is(tokens, at + 3, "variants") && self.template.shape == Shape::Enum {
                let visits = (0..self.records.len())
                    .map(|record| Bound::Variant {
                        record,
                        matched: false,
                    })
                    .collect();
                (visits, self.of_param(tokens, at + 4)?)
            } else {
                return None;
            };
        Some((name, visits, group(tokens, end, Delimiter::Brace)?, end + 1))
    }

    fn copy_loop(
        &self,
        label: Option<String>,
        (name, visits, body, _): (String, Vec<Bound>, &Group, usize),
        env: &Env,
        out: &mut Tokens,
    ) -> Result<(), String> {
        let number = self.labels.replace_with(|n| *n + 1);
        let (leave, next) = match &label {
            Some(label) => (label.clone(), format!("{label}_next")),
            None => (format!("leave_{number}"), format!("next_{number}")),
        };
        let mut copies = TokenStream::new();
        let next_label = syn::Lifetime::new(&format!("'{next}"), Span::call_site());
        for bound in visits {
            let mut env = env.clone();
            env.names.insert(name.clone(), bound);
            env.loops.push((label.clone(), leave.clone(), next.clone()));
            env.innermost = true;
            let body = self.rewrite(body.stream(), env)?;
            copies.extend(quote!(#next_label: { #body }));
        }
        let leave = syn::Lifetime::new(&format!("'{leave}"), Span::call_site());
        out.extend(quote!(#leave: { #copies }));
        Ok(())
    }

    fn slot(&self, name: &str, field: &Field) -> Ident {
        format_ident!("{name}_{}", field.notes.name)
    }

    fn field_type(&self, record: usize, field: usize) -> TokenStream {
        self.types.borrow_mut().insert((record, field));
        if self.generic {
            let (ty, number) = (&self.ty, self.number(record, field));
            quote!(<#ty as types::Of<#number>>::Type)
        } else {
            let name = self.type_name(record, field);
            quote!(types::#name)
        }
    }

    fn type_name(&self, record: usize, field: usize) -> Ident {
        format_ident!("{}_{record}_{field}", plain(self.name))
    }

    fn number(&self, record: usize, field: usize) -> Literal {
        let before: usize = self.records[..record].iter().map(|r| r.fields.len()).sum();
        Literal::usize_unsuffixed(before + field)
    }

    /// `.name`, `.option(..)` and so on, or `NAME`, `option(..)` after `S::`; `at` is that word.
    fn note(
        &self,
        notes: &Notes,
        tokens: &[TokenTree],
        at: usize,
        words: [&str; 5],
    ) -> Result<Option<(TokenStream, usize)>, String> {
        let Some(word) = ident(tokens, at) else {
            return Ok(None);
        };
        let [name, doc, index, camel, lower] = words;
        if word == name {
            return Ok(Some((
                Literal::string(&notes.name).into_token_stream(),
                at + 1,
            )));
        }
        if word == doc {
            return Ok(Some((
                Literal::string(&notes.doc).into_token_stream(),
                at + 1,
            )));
        }
        if word == camel {
            return Ok(Some((
                Literal::string(&camel_case(&notes.name)).into_token_stream(),
                at + 1,
            )));
        }
        if word == lower {
            return Ok(Some((
                Literal::string(&notes.name.to_lowercase()).into_token_stream(),
                at + 1,
            )));
        }
        if word == index {
            let index = Literal::usize_unsuffixed(notes.index);
            return Ok(Some((index.into_token_stream(), at + 1)));
        }
        if word != "option" && word != "has" {
            return Ok(None);
        }
        let Some(args) = group(tokens, at + 1, Delimiter::Parenthesis) else {
            return Ok(None);
        };
        let Some(pair) = two_texts(args.stream()) else {
            return fail(
                word.span(),
                &format!("`{word}` takes 2 texts, as in `{word}(\"json\", \"name\")`"),
            );
        };
        let text = notes.options.get(&pair);
        let tokens = if word == "has" {
            let has = text.is_some();
            quote!(#has)
        } else {
            text.map_or_else(|| quote!(None::<&'static str>), |t| quote!(Some(#t)))
        };
        Ok(Some((tokens, at + 2)))
    }

    /// The notes that `field`, `v` or `S` at `at` has, and where the word after them is.
    fn notes_at(&self, tokens: &[TokenTree], at: usize, env: &Env) -> Option<(&Notes, usize)> {
        let name = ident(tokens, at)?;
        if self.is_type(name) && punct(tokens, at + 1, "::") {
            return Some((&self.notes, at + 3));
        }
        if !punct(tokens, at + 1, ".") {
            return None;
        }
        match env.names.get(&name.to_string())? {
            Bound::Field { record, field } => {
                Some((&self.records[*record].fields[*field].notes, at + 2))
            }
            Bound::Variant { record, .. } => Some((&self.records[*record].notes, at + 2)),
            Bound::Slots { .. } => None,
        }
    }

    /// Write `found.build()`; without `slots`, no slot was filled.
    fn build(&self, slots: Option<&str>, record: usize) -> TokenStream {
        let Record { path, fields, .. } = &self.records[record];
        let members = fields.iter().map(|f| &f.member);
        let values = fields.iter().map(|f| match slots {
            Some(slots) => {
                let slot = self.slot(slots, f);
                quote!(#slot.unwrap())
            }
            None => quote!(None.unwrap()),
        });
        quote!((#path { #(#members: #values),* }))
    }

    /// Copy `tokens` with `env`'s names replaced.
    fn rewrite(&self, tokens: TokenStream, mut env: Env) -> Result<TokenStream, String> {
        let t: Tokens = tokens.into_iter().collect();
        let mut out = Tokens::new();
        // Before the body of an ordinary loop, and there after a `match`.
        let (mut before_body, mut before_match) = (false, false);
        let mut at = 0;
        while at < t.len() {
            let after_dot =
                at > 0 && punct(&t, at - 1, ".") && !(at > 1 && punct(&t, at - 2, ".."));
            let word = ident(&t, at).filter(|_| !after_dot);
            let text = word.map(ToString::to_string).unwrap_or_default();
            // `'label: for field in ..`
            if punct(&t, at, "'")
                && punct(&t, at + 2, ":")
                && let Some(label) = ident(&t, at + 1)
                && let Some(found) = self.field_loop(&t, at + 3, &env)
            {
                let end = found.3;
                self.copy_loop(Some(label.to_string()), found, &env, &mut out)?;
                at = end;
                continue;
            }
            let Some(word) = word else {
                at += 1;
                match &t[at - 1] {
                    TokenTree::Group(group) => {
                        let mut inner = env.clone();
                        if group.delimiter() == Delimiter::Brace && before_body {
                            let pattern = punct(&t, at, "=") || is(&t, at, "in");
                            if before_match {
                                before_match = false;
                            } else if !pattern {
                                before_body = false;
                                inner.innermost = false;
                            }
                        }
                        let stream = if group.delimiter() == Delimiter::Brace
                            && binds_variant(group.stream())
                        {
                            self.arms(group.stream(), &inner)?
                        } else {
                            self.rewrite(group.stream(), inner)?
                        };
                        let mut copy = Group::new(group.delimiter(), stream);
                        copy.set_span(group.span());
                        out.push(copy.into());
                    }
                    token => out.push(token.clone()),
                }
                continue;
            };
            if let Some(found) = self.field_loop(&t, at, &env) {
                let end = found.3;
                self.copy_loop(None, found, &env, &mut out)?;
                at = end;
                continue;
            }
            // `let mut found = slots::<S>();`
            if text == "let" {
                let name_at = at + 1 + usize::from(is(&t, at + 1, "mut"));
                if let Some(name) = ident(&t, name_at)
                    && punct(&t, name_at + 1, "=")
                    && let Some((record, end)) = self.record_of(&t, name_at + 2, "slots", &env)
                    && punct(&t, end, ";")
                {
                    let name = name.to_string();
                    for (i, field) in self.records[record].fields.iter().enumerate() {
                        let (slot, ty) = (self.slot(&name, field), self.field_type(record, i));
                        out.extend(quote!(let mut #slot: Option<#ty> = None;));
                    }
                    env.names.insert(name, Bound::Slots { record });
                    at = end + 1;
                    continue;
                }
            }
            if let Some((record, end)) = self.record_of(&t, at, "slots", &env)
                && punct(&t, end, ".")
                && is(&t, end + 1, "build")
            {
                out.extend(self.build(None, record));
                at = end + 3;
                continue;
            }
            // `if field.has(..) { .. } else { .. }`
            if text == "if"
                && let Some((notes, note)) = self.notes_at(&t, at + 1, &env)
                && is(&t, note, "has")
                && let Some(args) = group(&t, note + 1, Delimiter::Parenthesis)
                && let Some(pair) = two_texts(args.stream())
                && let Some(then) = group(&t, note + 2, Delimiter::Brace)
            {
                let after = note + 3;
                if notes.options.contains_key(&pair) {
                    let statement = at == 0
                        || punct(&t, at - 1, ";")
                        || group(&t, at - 1, Delimiter::Brace).is_some();
                    let leaves = statement && leaves(then.stream());
                    let then = self.rewrite(then.stream(), env.clone())?;
                    out.extend(quote!({ #then }));
                    // `if field.has("json", "skip") { continue; }`: the rest need not compile
                    at = if leaves {
                        t.len()
                    } else {
                        end_of_else(&t, after)
                    };
                } else if !is(&t, after, "else") {
                    out.extend(quote!({}));
                    at = after;
                } else {
                    // the block or the next `if`
                    at = after + 1;
                }
                continue;
            }
            if let Some((notes, note)) = self.notes_at(&t, at, &env) {
                let words = if self.is_type(word) {
                    ["NAME", "DOC", "", "", ""]
                } else {
                    ["name", "doc", "index", "camel", "lower"]
                };
                if let Some((tokens, end)) = self.note(notes, &t, note, words)? {
                    out.extend(tokens);
                    at = end;
                    continue;
                }
            }
            if let Some(bound) = env.names.get(&text) {
                at = self.bound(*bound, &text, &t, at, &env, &mut out)?;
                continue;
            }
            if self.is_type(word) {
                let ty = &self.ty;
                if self.generic && punct(&t, at + 1, "::") {
                    out.extend(quote!(<#ty>));
                } else {
                    out.extend(ty.clone());
                }
                at += 1;
                continue;
            }
            if ["fields", "variants", "slots"].contains(&text.as_str())
                && (self.of_param(&t, at + 1).is_some()
                    || self.record_of(&t, at, &text, &env).is_some())
            {
                let why = match text.as_str() {
                    "slots" => {
                        "write `let mut found = slots::<S>();` or `slots(v).build()`".to_owned()
                    }
                    _ => format!(
                        "`{text}` only works as `for x in {text}..`, `fields::<S>()` only for structs"
                    ),
                };
                return fail(word.span(), &why);
            }
            if text == "variant" && punct(&t, at + 1, "!") {
                let name = group(&t, at + 2, Delimiter::Parenthesis).and_then(only_ident);
                let Some((
                    name,
                    Bound::Variant {
                        record,
                        matched: true,
                    },
                )) = name.and_then(|n| Some((n.clone(), *env.names.get(&n)?)))
                else {
                    return fail(
                        word.span(),
                        "`variant!(v)` goes before `=>` in a `match`, for enums, with a name of your choice",
                    );
                };
                let Record { path, fields, .. } = &self.records[record];
                let members = fields.iter().map(|f| &f.member);
                let values = fields.iter().map(|f| self.slot(&name, f));
                out.extend(quote!(#path { #(#members: #values,)* .. }));
                at += 3;
                continue;
            }
            let path = punct(&t, at + 1, "::");
            match text.as_str() {
                "self" if path => out.extend(self.template.place.tokens()),
                "super" if path && !(at > 1 && punct(&t, at - 2, "::")) => {
                    let mut place = self.template.place.clone();
                    place.path.pop();
                    out.extend(place.tokens());
                }
                "self" => out.push(Ident::new("this", word.span()).into()),
                "break" | "continue" => {
                    let label = punct(&t, at + 1, "'").then(|| ident(&t, at + 2)).flatten();
                    let of = match label {
                        Some(label) => env
                            .loops
                            .iter()
                            .rev()
                            .find(|l| l.0.as_deref() == Some(&*label.to_string())),
                        None => env.loops.last().filter(|_| env.innermost),
                    };
                    if let Some((_, leave, next)) = of {
                        let to = if text == "break" { leave } else { next };
                        let to = syn::Lifetime::new(&format!("'{to}"), word.span());
                        out.extend(quote!(break #to));
                        at += if label.is_some() { 3 } else { 1 };
                        continue;
                    }
                    out.push(t[at].clone());
                }
                "loop" | "while" => before_body = true,
                "for" if !punct(&t, at + 1, "<") => before_body = true,
                "match" if before_body => before_match = true,
                _ => {}
            }
            if !["self", "super", "break", "continue"].contains(&text.as_str())
                || (text == "super" && !(path && !(at > 1 && punct(&t, at - 2, "::"))))
            {
                out.push(t[at].clone());
            }
            at += 1;
        }
        Ok(out.into_iter().collect())
    }

    /// Replace a use of a loop's variable or of slots at `at`; returns its end.
    fn bound(
        &self,
        bound: Bound,
        name: &str,
        t: &[TokenTree],
        at: usize,
        env: &Env,
        out: &mut Tokens,
    ) -> Result<usize, String> {
        let span = t[at].span();
        match bound {
            Bound::Field { record, field } => {
                if punct(t, at + 1, "::") && is(t, at + 3, "Type") {
                    let ty = self.field_type(record, field);
                    if punct(t, at + 4, "::") {
                        out.extend(quote!(<#ty>));
                    } else {
                        out.extend(ty);
                    }
                    return Ok(at + 4);
                }
                let of = if is(t, at + 2, "of") {
                    quote!(&)
                } else {
                    quote!(&mut)
                };
                if punct(t, at + 1, ".")
                    && (is(t, at + 2, "of") || is(t, at + 2, "of_mut"))
                    && let Some(args) = group(t, at + 3, Delimiter::Parenthesis)
                {
                    let found = &self.records[record].fields[field];
                    let from = only_ident(args).and_then(|i| Some((env.names.get(&i)?, i)));
                    match from {
                        Some((
                            Bound::Variant {
                                matched: true,
                                record: of,
                            },
                            v,
                        )) if *of == record => {
                            let value = self.slot(&v, found);
                            out.extend(quote!(#value));
                        }
                        Some(_) => return fail(span, "this has no value to take the field of"),
                        None if self.template.shape == Shape::Enum => {
                            return fail(
                                span,
                                "in an enum, take fields of `v` in the arm `variant!(v) => ..`",
                            );
                        }
                        None => {
                            let value = self.rewrite(args.stream(), env.clone())?;
                            let member = &found.member;
                            if args.stream().into_iter().count() == 1 {
                                out.extend(quote!((#of #value.#member)));
                            } else {
                                out.extend(quote!((#of (#value).#member)));
                            }
                        }
                    }
                    return Ok(at + 4);
                }
                fail(
                    span,
                    &format!(
                        "`{name}` has `.name`, `.camel`, `.lower`, `.index`, `.doc`, `.option(..)`, `.has(..)`, `.of(..)`, `.of_mut(..)` and `{name}::Type`"
                    ),
                )
            }
            Bound::Variant { .. } => fail(
                span,
                &format!(
                    "`{name}` has `.name`, `.camel`, `.lower`, `.index`, `.doc`, `.option(..)`, `.has(..)`; its fields are in `for field in fields({name})`"
                ),
            ),
            Bound::Slots { record } => {
                if let Some(index) = group(t, at + 1, Delimiter::Bracket)
                    && let Some(Bound::Field { record: of, field }) =
                        only_ident(index).and_then(|i| env.names.get(&i))
                    && *of == record
                {
                    let slot = self.slot(name, &self.records[record].fields[*field]);
                    out.extend(quote!(#slot));
                    return Ok(at + 2);
                }
                if punct(t, at + 1, ".") && is(t, at + 2, "build") {
                    out.extend(self.build(Some(name), record));
                    return Ok(at + 4);
                }
                fail(
                    span,
                    &format!(
                        "use slots as `{name}[field]` in a loop over the same fields, or `{name}.build()`"
                    ),
                )
            }
        }
    }

    /// The arms of a `match`, those with `variant!(v)` once per variant.
    fn arms(&self, tokens: TokenStream, env: &Env) -> Result<TokenStream, String> {
        let t: Tokens = tokens.into_iter().collect();
        let mut out = TokenStream::new();
        let mut at = 0;
        while at < t.len() {
            let start = at;
            while at < t.len() && !punct(&t, at, "=>") {
                at += 1;
            }
            let pattern: TokenStream = t[start..at].iter().cloned().collect();
            at += 2;
            let body_at = at.min(t.len());
            if group(&t, at, Delimiter::Brace).is_some() {
                at += 1;
            } else {
                while at < t.len() && !punct(&t, at, ",") {
                    at += 1;
                }
            }
            let body: TokenStream = t[body_at..at.min(t.len())].iter().cloned().collect();
            if punct(&t, at, ",") {
                at += 1;
            }
            let copies = if bound_variant(pattern.clone()).is_some() {
                (0..self.records.len()).map(Some).collect()
            } else {
                vec![None]
            };
            for record in copies {
                let mut env = env.clone();
                if let (Some(record), Some(name)) = (record, bound_variant(pattern.clone())) {
                    let matched = true;
                    env.names.insert(name, Bound::Variant { record, matched });
                }
                let pattern = self.rewrite(pattern.clone(), env.clone())?;
                let body = self.rewrite(body.clone(), env)?;
                out.extend(quote!(#pattern => #body,));
            }
        }
        Ok(out)
    }

    /// Whether the code of a method can move to a plain function.
    fn movable(&self, method: &syn::ImplItemFn, generics: &Generics) -> bool {
        let sig = &method.sig;
        // With type parameters it is compiled where it is used in any case. A returned reference
        // may borrow from `self` by a rule that plain functions do not have.
        let returned = sig.output.to_token_stream().to_string();
        generics.type_params().next().is_none()
            && generics.const_params().next().is_none()
            && sig.generics.type_params().next().is_none()
            && sig.generics.const_params().next().is_none()
            && sig.generics.where_clause.is_none()
            && sig.asyncness.is_none()
            && sig.constness.is_none()
            && sig.unsafety.is_none()
            && !returned.contains('&')
            && !returned.contains('\'')
    }

    /// The method as it stands in the trait implementation, and the function it calls, if any.
    fn method(
        &self,
        method: &syn::ImplItemFn,
        generics: &Generics,
    ) -> Result<(TokenStream, TokenStream), String> {
        let body = self.rewrite(
            method
                .block
                .stmts
                .iter()
                .map(ToTokens::to_token_stream)
                .collect(),
            Env::default(),
        )?;
        let attrs = &method.attrs;
        let sig: syn::Signature = {
            // `self` stays here
            let mut sig = method.sig.clone();
            let receiver = sig.receiver().cloned();
            if receiver.is_some() {
                sig.inputs = sig.inputs.into_iter().skip(1).collect();
            }
            let sig = self.rewrite(sig.to_token_stream(), Env::default())?;
            let mut sig: syn::Signature = syn::parse2(sig).map_err(|e| e.to_string())?;
            if let Some(receiver) = receiver {
                sig.inputs.insert(0, FnArg::Receiver(receiver));
            }
            sig
        };
        let takes_self = sig.receiver().is_some();
        if !self.movable(method, generics) {
            let this = takes_self.then(|| quote!(let this = self;));
            return Ok((quote!(#(#attrs)* #sig { #this #body }), TokenStream::new()));
        }
        let function = format_ident!("{}_{}", plain(&sig.ident), plain(self.name));
        let mut outer = sig.clone();
        let mut inner = sig;
        inner.ident = function.clone();
        inner.generics = merge(generics, &inner.generics);
        let mut args = Vec::new();
        for (i, (outer, inner)) in outer.inputs.iter_mut().zip(&mut inner.inputs).enumerate() {
            match outer {
                FnArg::Receiver(receiver) => {
                    let ty = &self.ty;
                    let of = match (&receiver.reference, &receiver.mutability) {
                        _ if receiver.colon_token.is_some() => {
                            let ty = self.rewrite(receiver.ty.to_token_stream(), Env::default())?;
                            quote!(#ty)
                        }
                        (Some((and, lifetime)), mutable) => quote!(#and #lifetime #mutable #ty),
                        (None, _) => quote!(#ty),
                    };
                    let mutable = receiver.mutability.filter(|_| receiver.reference.is_none());
                    *inner = parse_quote!(#mutable this: #of);
                    if receiver.reference.is_none() {
                        receiver.mutability = None;
                    }
                    args.push(quote!(self));
                }
                FnArg::Typed(arg) => {
                    let name = format_ident!("a{i}");
                    arg.pat = parse_quote!(#name);
                    args.push(quote!(#name));
                }
            }
        }
        let where_clause = &inner.generics.where_clause;
        let (name, params, inputs, output) =
            (&inner.ident, &inner.generics, &inner.inputs, &inner.output);
        Ok((
            quote!(#(#attrs)* #[inline] #outer { #function(#(#args),*) }),
            quote!(fn #name #params (#inputs) #output #where_clause { #body }),
        ))
    }
}

/// Lifetimes first, as Rust wants; what both have only once.
fn merge(a: &Generics, b: &Generics) -> Generics {
    let mut merged = Generics::default();
    let mut seen = BTreeSet::new();
    let all: Vec<_> = a.params.iter().chain(&b.params).collect();
    let is_lifetime = |p: &&&GenericParam| matches!(p, GenericParam::Lifetime(_));
    let lifetimes = all.iter().filter(is_lifetime);
    for param in lifetimes.chain(all.iter().filter(|p| !is_lifetime(p))) {
        let name = match param {
            GenericParam::Lifetime(p) => p.lifetime.to_string(),
            GenericParam::Type(p) => p.ident.to_string(),
            GenericParam::Const(p) => p.ident.to_string(),
        };
        if seen.insert(name) {
            merged.params.push((*param).clone());
        }
    }
    for clause in [&a.where_clause, &b.where_clause].into_iter().flatten() {
        merged
            .make_where_clause()
            .predicates
            .extend(clause.predicates.clone());
    }
    merged
}

/// Whether a `match` body has an arm with `variant!(..)` before its `=>`.
fn binds_variant(tokens: TokenStream) -> bool {
    let t: Tokens = tokens.into_iter().collect();
    let mut pattern_from = 0;
    (0..t.len()).any(|at| {
        if punct(&t, at, "=>") {
            let pattern = t[pattern_from..at].iter().cloned().collect();
            pattern_from = at + 2;
            return bound_variant(pattern).is_some();
        }
        false
    })
}

/// The `v` of a pattern with `variant!(v)`.
fn bound_variant(pattern: TokenStream) -> Option<String> {
    let t: Tokens = pattern.into_iter().collect();
    // A block of an arm before is no pattern.
    let from = (0..t.len())
        .rev()
        .find(|&i| group(&t, i, Delimiter::Brace).is_some() && i + 1 < t.len())
        .unwrap_or(0);
    (from..t.len()).find_map(|at| match &t[at] {
        TokenTree::Group(g) if g.delimiter() != Delimiter::Brace => bound_variant(g.stream()),
        _ if is(&t, at, "variant") && punct(&t, at + 1, "!") => {
            only_ident(group(&t, at + 2, Delimiter::Parenthesis)?)
        }
        _ => None,
    })
}

/// The copies of 1 implementation in 1 scope.
pub struct Module<'t> {
    template: &'t Template,
    items: TokenStream,
    types: TokenStream,
    names: Vec<Ident>,
    generic: bool,
}

impl<'t> Module<'t> {
    pub fn new(template: &'t Template) -> Self {
        Module {
            template,
            items: TokenStream::new(),
            types: TokenStream::new(),
            names: Vec::new(),
            generic: false,
        }
    }

    /// Copy the implementation for the type `item`, whose `cfg`s are `cfgs`.
    pub fn add(&mut self, item: &Item, cfgs: &str) -> Result<(), String> {
        let template = self.template;
        let cfgs = Attribute::parse_outer
            .parse_str(cfgs)
            .map_err(|e| e.to_string())?;
        let (name, declared, attrs) = match item {
            Item::Struct(i) => (&i.ident, &i.generics, &i.attrs),
            Item::Enum(i) => (&i.ident, &i.generics, &i.attrs),
            _ => return Err("only structs and enums have field loops".to_owned()),
        };
        let notes =
            |name: &Ident, index, attrs: &[Attribute]| Notes::new(plain(name), index, attrs);
        let records = match item {
            Item::Struct(i) => vec![record(notes(name, 0, attrs)?, quote!(#name), &i.fields)?],
            Item::Enum(i) => i
                .variants
                .iter()
                .enumerate()
                .map(|(index, v)| {
                    let variant = &v.ident;
                    record(
                        notes(variant, index, &v.attrs)?,
                        quote!(#name::#variant),
                        &v.fields,
                    )
                })
                .collect::<Result<_, _>>()?,
            _ => Vec::new(),
        };
        let (_, ty_generics, _) = declared.split_for_impl();
        let copy = Copy {
            template,
            name,
            ty: quote!(#name #ty_generics),
            generic: !declared.params.is_empty(),
            notes: notes(name, 0, attrs)?,
            records,
            types: RefCell::default(),
            labels: RefCell::default(),
        };
        let within = |why: String| {
            format!(
                "`impl {} for {}`, {}, {why} (copied for `{name}`)",
                template.trait_name, template.param, template.file
            )
        };
        // Of the implementation: all parameters but `S`. Of the type: `T: Trait`.
        let mut own = template.item.generics.clone();
        own.params = own
            .params
            .into_iter()
            .filter(|p| !matches!(p, GenericParam::Type(p) if p.ident == template.param))
            .collect();
        let (_, trait_path, _) = template.item.trait_.as_ref().ok_or("no trait")?;
        let trait_path = copy
            .rewrite(trait_path.to_token_stream(), Env::default())
            .map_err(within)?;
        let mut of_type = declared.clone();
        for param in of_type.type_params_mut() {
            param.eq_token = None;
            param.default = None;
            param
                .bounds
                .push(syn::parse2(trait_path.clone()).map_err(|e| e.to_string())?);
        }
        for param in &mut of_type.params {
            if let GenericParam::Const(param) = param {
                param.eq_token = None;
                param.default = None;
            }
        }
        // What is read lives at least as long as the type that borrows from it.
        for long in own
            .lifetimes()
            .map(|l| l.lifetime.clone())
            .collect::<Vec<_>>()
        {
            for short in declared
                .lifetimes()
                .map(|l| l.lifetime.clone())
                .filter(|s| *s != long)
            {
                of_type
                    .make_where_clause()
                    .predicates
                    .push(parse_quote!(#long: #short));
            }
        }
        let generics = merge(&own, &of_type);
        let mut members = TokenStream::new();
        for member in &template.item.items {
            if let ImplItem::Fn(method) = member {
                let (member, function) = copy.method(method, &generics).map_err(within)?;
                members.extend(member);
                if !function.is_empty() {
                    self.items.extend(quote!(#(#cfgs)* #function));
                }
            } else {
                members.extend(
                    copy.rewrite(member.to_token_stream(), Env::default())
                        .map_err(within)?,
                );
            }
        }
        let (impl_generics, _, where_clause) = generics.split_for_impl();
        let ty = &copy.ty;
        self.items.extend(quote! {
            #(#cfgs)*
            impl #impl_generics #trait_path for #ty #where_clause { #members }
        });
        // `Self` in a field's type is the type.
        let field_type = |record: usize, field: usize| {
            copy.rewrite(
                copy.records[record].fields[field].ty.to_token_stream(),
                Env::default(),
            )
        };
        for (record, field) in copy.types.borrow().iter().copied() {
            let of = field_type(record, field)?;
            if copy.generic {
                self.generic = true;
                let number = copy.number(record, field);
                let mut params = declared.clone();
                params.where_clause = None;
                let (params, _, _) = params.split_for_impl();
                let bounds = &declared.where_clause;
                self.types.extend(
                    quote!(#(#cfgs)* impl #params Of<#number> for #ty #bounds { type Type = #of; }),
                );
            } else {
                let name = copy.type_name(record, field);
                self.types.extend(quote!(#(#cfgs)* pub type #name = #of;));
            }
        }
        self.names.push(name.clone());
        Ok(())
    }

    /// The `mod`, to stand in the scope at `place`.
    pub fn finish(self, place: &Place) -> TokenStream {
        let Module {
            template,
            items,
            types,
            names,
            generic,
        } = self;
        let module = format_ident!("{}", template.module());
        let imports = if *place == template.place {
            quote!(
                use super::*;
            )
        } else {
            let from = template.place.tokens();
            let mut parent = template.place.clone();
            parent.path.pop();
            let parent = parent.tokens();
            let uses = template.uses.iter().map(|u| {
                let attrs = u.attrs.iter().filter(|a| a.path().is_ident("cfg"));
                let colon = &u.leading_colon;
                let tree = match &u.tree {
                    syn::UseTree::Path(p) if p.ident == "self" => {
                        let rest = &p.tree;
                        quote!(#from::#rest)
                    }
                    syn::UseTree::Path(p) if p.ident == "super" => {
                        let rest = &p.tree;
                        quote!(#parent::#rest)
                    }
                    tree => quote!(#colon #tree),
                };
                quote!(#(#attrs)* use #tree;)
            });
            let named = |name: &Ident| {
                template
                    .uses
                    .iter()
                    .any(|u| imports(&u.tree, &name.to_string()))
            };
            let own = names.iter().filter(|n| !named(n));
            quote!(use #from::*; #(#uses)* #(use super::#own;)*)
        };
        let of = generic.then(|| {
            quote!(
                pub(super) trait Of<const FIELD: usize> {
                    type Type;
                }
            )
        });
        let types =
            (!types.is_empty()).then(|| quote!(mod types { use super::super::*; #of #types }));
        quote!(mod #module { #imports #types #items })
    }
}

/// Whether a `use` brings in `name`.
fn imports(tree: &syn::UseTree, name: &str) -> bool {
    match tree {
        syn::UseTree::Path(p) => imports(&p.tree, name),
        syn::UseTree::Name(n) => n.ident == name,
        syn::UseTree::Rename(r) => r.rename == name,
        syn::UseTree::Group(g) => g.items.iter().any(|t| imports(t, name)),
        syn::UseTree::Glob(_) => false,
    }
}

/// For the message of a type that has no scope of its own.
pub fn in_block(item: &Item) -> String {
    format!(
        "line {}: a type inside a function cannot use field loops; move it out",
        item.span().start().line
    )
}
