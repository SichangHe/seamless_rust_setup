//! Find chains on the type-checked HIR, as a `rustc` wrapper under `cargo check`.
use std::{
    collections::BTreeMap, ops::ControlFlow, path::Path, process::Command, process::ExitCode,
};

use rustc_hir::{
    Body, CaptureBy, Closure, ClosureKind, Expr, ExprKind, FnRetTy, HirId, Node, QPath, TyKind,
    intravisit::{self, Visitor},
};
use rustc_middle::{
    hir::nested_filter,
    ty::{self, Ty, TyCtxt, TypeckResults, adjustment::Adjust},
};
use rustc_span::{Span, Symbol, sym};

use crate::place::{Place, Seg};

const OUT_ENV: &str = "STYLE_COST_OUT";
const SYSROOT_ENV: &str = "STYLE_COST_SYSROOT";
/// Adapters rewritten when they lead to a listed terminal.
const STAGES: [&str; 5] = ["map", "filter", "filter_map", "cloned", "copied"];
const TERMINALS: [&str; 9] = [
    "collect", "any", "all", "find", "find_map", "position", "count", "sum", "for_each",
];

/// Check all targets of `project` with this binary as wrapper, then merge what each compile found.
pub fn find(project: &str, out: &str) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(out).map_err(io)?;
    let out = std::fs::canonicalize(out).map_err(io)?;
    let parts = out.join("parts");
    std::fs::create_dir_all(&parts).map_err(io)?;
    let sysroot = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .map_err(io)?;
    let sysroot = String::from_utf8_lossy(&sysroot.stdout).trim().to_owned();
    // The project may pin no toolchain: keep the one this tool was built with.
    let status = Command::new(Path::new(&sysroot).join("bin/cargo"))
        .args(["check", "--all-targets"])
        .current_dir(project)
        .env("RUSTC", Path::new(&sysroot).join("bin/rustc"))
        .env(
            "RUSTC_WORKSPACE_WRAPPER",
            std::env::current_exe().map_err(io)?,
        )
        .env("LD_LIBRARY_PATH", Path::new(&sysroot).join("lib"))
        .env(SYSROOT_ENV, &sysroot)
        .env(OUT_ENV, &parts)
        .status()
        .map_err(io)?;
    if !status.success() {
        return Err("`cargo check` failed".to_owned());
    }
    let mut places = BTreeMap::<String, Place>::new();
    for part in std::fs::read_dir(&parts).map_err(io)? {
        let text = std::fs::read(part.map_err(io)?.path()).map_err(io)?;
        for place in serde_json::from_slice::<Vec<Place>>(&text).map_err(|e| e.to_string())? {
            let test = place.test;
            let merged = places.entry(place.id.clone()).or_insert(place);
            merged.test &= test;
        }
    }
    if places.is_empty() {
        return Err("no places: was the project already checked in this target folder?".to_owned());
    }
    let places: Vec<&Place> = places.values().collect();
    let json = serde_json::to_vec_pretty(&places).map_err(|e| e.to_string())?;
    std::fs::write(out.join("places.json"), json).map_err(io)?;
    report(&places);
    Ok(())
}

/// Counts per shape as found/converted/left, then the reasons for leaving.
fn report(places: &[&Place]) {
    let mut shapes = BTreeMap::<&str, [usize; 4]>::new();
    let mut reasons = BTreeMap::<&str, usize>::new();
    for place in places {
        let count = shapes.entry(&place.shape).or_default();
        count[0] += 1;
        match &place.rewrite {
            Ok(_) => count[1] += 1,
            Err(reason) => {
                count[2] += 1;
                *reasons.entry(reason).or_default() += 1;
            }
        }
        count[3] += usize::from(place.test && place.rewrite.is_ok());
    }
    println!("shape found converted left converted_in_tests");
    for (shape, [found, converted, left, test]) in shapes {
        println!("{shape} {found} {converted} {left} {test}");
    }
    for (reason, n) in reasons {
        println!("left {n}: {reason}");
    }
}

/// Act as `rustc`, recording the chains of the crate once it type-checks.
pub fn wrap(mut args: Vec<String>) -> ExitCode {
    let build_script = args.iter().any(|a| a == "build_script_build");
    if let Ok(sysroot) = std::env::var(SYSROOT_ENV) {
        args.extend(["--sysroot".to_owned(), sysroot]);
    }
    let out = std::env::var(OUT_ENV).ok().filter(|_| !build_script);
    rustc_driver::catch_with_exit_code(move || {
        rustc_driver::compiler_entrypoint(&args, &mut Callbacks(out))
    })
}

struct Callbacks(Option<String>);

impl rustc_driver::Callbacks for Callbacks {
    fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        let Some(out) = &self.0 else {
            return rustc_driver::Compilation::Continue;
        };
        let mut chains = Chains {
            tcx,
            places: Vec::new(),
        };
        tcx.hir_visit_all_item_likes_in_crate(&mut chains);
        if !chains.places.is_empty() {
            let kind = if tcx.sess.is_test_crate() {
                "test"
            } else {
                "normal"
            };
            let krate = tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE);
            let types: Vec<String> = tcx.crate_types().iter().map(|t| format!("{t:?}")).collect();
            let file = format!("{out}/{krate}-{}-{kind}.json", types.join("-"));
            let json = serde_json::to_vec(&chains.places).expect("places serialize");
            std::fs::write(file, json).expect("write places");
        }
        rustc_driver::Compilation::Continue
    }
}

struct Chains<'tcx> {
    tcx: TyCtxt<'tcx>,
    places: Vec<Place>,
}

impl<'tcx> Visitor<'tcx> for Chains<'tcx> {
    type NestedFilter = nested_filter::OnlyBodies;

    fn maybe_tcx(&mut self) -> Self::MaybeTyCtxt {
        self.tcx
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if let Some(place) = self.chain(expr) {
            self.places.push(place);
        }
        intravisit::walk_expr(self, expr);
    }
}

/// One method call of the `Iterator` trait.
#[derive(Clone, Copy)]
struct Link<'tcx> {
    expr: &'tcx Expr<'tcx>,
    name: Symbol,
    turbofish: Option<Span>,
    receiver: &'tcx Expr<'tcx>,
    args: &'tcx [Expr<'tcx>],
}

impl<'tcx> Chains<'tcx> {
    fn typeck(&self, id: HirId) -> &'tcx TypeckResults<'tcx> {
        self.tcx.typeck(id.owner.def_id)
    }

    fn link(&self, expr: &'tcx Expr<'tcx>) -> Option<Link<'tcx>> {
        let ExprKind::MethodCall(segment, receiver, args, _) = expr.kind else {
            return None;
        };
        let method = self
            .typeck(expr.hir_id)
            .type_dependent_def_id(expr.hir_id)?;
        let trait_id = self.tcx.trait_of_assoc(method)?;
        self.tcx
            .is_diagnostic_item(sym::Iterator, trait_id)
            .then(|| Link {
                expr,
                name: segment.ident.name,
                turbofish: segment.args.and_then(|a| a.args.first()).map(|a| a.span()),
                receiver,
                args,
            })
    }

    /// The place whose chain ends at `expr`, if it passes a function to any `Iterator` method.
    fn chain(&self, expr: &'tcx Expr<'tcx>) -> Option<Place> {
        let end = self.link(expr)?;
        if let Node::Expr(parent) = self.tcx.parent_hir_node(expr.hir_id)
            && self
                .link(parent)
                .is_some_and(|p| p.receiver.hir_id == expr.hir_id)
        {
            return None;
        }
        let mut links = vec![end];
        while let Some(link) = self.link(links[links.len() - 1].receiver) {
            links.push(link);
        }
        let takes_function = |link: &Link<'tcx>| {
            link.args.iter().any(|a| {
                let ty = self.typeck(a.hir_id).expr_ty_adjusted(a);
                matches!(
                    ty.peel_refs().kind(),
                    ty::Closure(..) | ty::FnDef(..) | ty::FnPtr(..)
                )
            })
        };
        if !links.iter().any(takes_function) {
            return None;
        }
        let map = self.tcx.sess.source_map();
        let span = expr.span.source_callsite();
        let start = map.lookup_byte_offset(span.lo());
        let file = start.sf.name.prefer_local_unconditionally().to_string();
        let position = map.lookup_char_pos(span.lo());
        let n_stages = links[1..]
            .iter()
            .take_while(|l| STAGES.contains(&l.name.as_str()))
            .count();
        let listed = TERMINALS.contains(&end.name.as_str());
        let rewrite = if expr.span.from_expansion() {
            Err("written by a macro".to_owned())
        } else if !listed {
            Err(format!("last method `{}` is not listed", end.name))
        } else if !links[..=n_stages].iter().any(takes_function) {
            Err("functions only in unlisted adapters".to_owned())
        } else {
            self.template(&links[..=n_stages])
        };
        Some(Place {
            id: format!("{file}:{}:{}", position.line, position.col.0 + 1),
            file,
            lo: start.pos.0 as usize,
            hi: start.pos.0 as usize + (span.hi().0 - span.lo().0) as usize,
            shape: end.name.to_string(),
            test: self.tcx.sess.is_test_crate(),
            rewrite,
        })
    }

    /// Byte range in its file of code written there, taking a macro call as a whole.
    fn src(&self, chain: Span, span: Span) -> Result<Seg, String> {
        let span = span.source_callsite();
        let chain = chain.source_callsite();
        if !chain.contains(span) {
            return Err("part of the chain comes from elsewhere, like a macro".to_owned());
        }
        let start = self
            .tcx
            .sess
            .source_map()
            .lookup_byte_offset(span.lo())
            .pos
            .0 as usize;
        Ok(Seg::Src(
            start,
            start + (span.hi().0 - span.lo().0) as usize,
        ))
    }

    /// Code applying the function `arg` to `input`, inlining a closure's body.
    fn call(&self, chain: Span, arg: &'tcx Expr<'tcx>, input: &str) -> Result<Vec<Seg>, String> {
        let lit = |s: &str| Seg::Lit(s.to_owned());
        match arg.kind {
            ExprKind::Path(QPath::Resolved(_, path))
                if matches!(path.res, rustc_hir::def::Res::Local(_)) =>
            {
                Err("function is a local variable".to_owned())
            }
            ExprKind::Path(_) => Ok(vec![
                lit("("),
                self.src(chain, arg.span)?,
                lit(&format!(")({input})")),
            ]),
            ExprKind::Closure(&Closure {
                capture_clause,
                body,
                fn_decl,
                kind,
                ..
            }) => {
                if !matches!(kind, ClosureKind::Closure) {
                    return Err("async closure".to_owned());
                }
                if !matches!(capture_clause, CaptureBy::Ref) {
                    return Err("`move` closure".to_owned());
                }
                let body: &Body<'tcx> = self.tcx.hir_body(body);
                if Escapes.visit_expr(body.value).is_break() {
                    return Err("closure body has `?` or `return`".to_owned());
                }
                let [param] = body.params else {
                    return Err("closure without exactly one parameter".to_owned());
                };
                let mut code = vec![lit("{ let "), self.src(chain, param.pat.span)?];
                if let Some(ty) = fn_decl.inputs.first()
                    && !matches!(ty.kind, TyKind::Infer(()))
                {
                    code.extend([lit(": "), self.src(chain, ty.span)?]);
                }
                code.push(lit(&format!(" = {input}; ")));
                if let FnRetTy::Return(ty) = fn_decl.output {
                    code.extend([lit("let sc_ret: "), self.src(chain, ty.span)?, lit(" = ")]);
                    code.extend([self.src(chain, body.value.span)?, lit("; sc_ret }")]);
                } else {
                    code.extend([self.src(chain, body.value.span)?, lit(" }")]);
                }
                Ok(code)
            }
            _ => Err("function is neither a closure nor a path".to_owned()),
        }
    }

    /// The loop for `links`: the terminal first, then the stages from last to first.
    fn template(&self, links: &[Link<'tcx>]) -> Result<Vec<Seg>, String> {
        let lit = |s: &str| Seg::Lit(s.to_owned());
        let end = links[0];
        let chain = end.expr.span;
        let source = links[links.len() - 1].receiver;
        // These take `&mut self`: borrow the source like the call did, unless stages consume it.
        let borrows = matches!(
            end.name.as_str(),
            "any" | "all" | "find" | "find_map" | "position"
        );
        for (i, link) in links.iter().enumerate() {
            let adjusted = self
                .typeck(link.receiver.hir_id)
                .expr_adjustments(link.receiver);
            let auto_deref = adjusted.iter().any(|a| matches!(a.kind, Adjust::Deref(_)));
            if auto_deref && !(i == 0 && borrows) {
                return Err("receiver is auto-dereferenced".to_owned());
            }
        }
        let mut stages = Vec::new();
        let mut item = "sc_0".to_owned();
        let mut filtered = false;
        for (n, stage) in links[1..].iter().rev().enumerate() {
            let next = format!("sc_{}", n + 1);
            match (stage.name.as_str(), stage.args) {
                ("map", [f]) => {
                    stages.push(lit(&format!("let {next} = ")));
                    stages.extend(self.call(chain, f, &item)?);
                    stages.push(lit(";\n"));
                    item = next;
                }
                ("filter", [f]) => {
                    filtered = true;
                    stages.push(lit("let sc_keep: bool = "));
                    stages.extend(self.call(chain, f, &format!("&{item}"))?);
                    stages.push(lit(";\nif !sc_keep { continue; }\n"));
                }
                ("filter_map", [f]) => {
                    filtered = true;
                    // `let`-`else` rejects a value ending in `}`.
                    let (open, close) = match f.kind {
                        ExprKind::Closure(_) => ("(", ")"),
                        _ => ("", ""),
                    };
                    stages.push(lit(&format!(
                        "let ::std::option::Option::Some({next}) = {open}"
                    )));
                    stages.extend(self.call(chain, f, &item)?);
                    stages.push(lit(&format!("{close} else {{ continue }};\n")));
                    item = next;
                }
                ("cloned", []) => {
                    stages.push(lit(&format!(
                        "let {next} = ::std::clone::Clone::clone({item});\n"
                    )));
                    item = next;
                }
                ("copied", []) => {
                    stages.push(lit(&format!("let {next} = *{item};\n")));
                    item = next;
                }
                _ => return Err("unexpected adapter arguments".to_owned()),
            }
        }
        // `before` the loop, `each` item after the stages, the `value` after the loop.
        let mut before = String::new();
        let mut each = Vec::new();
        let mut label = "";
        let value = match (end.name.as_str(), end.args) {
            ("any" | "all", [f]) => {
                let any = end.name.as_str() == "any";
                before = format!("let mut sc_found = {};\n", !any);
                each.push(lit("let sc_hit: bool = "));
                each.extend(self.call(chain, f, &item)?);
                let not = if any { "" } else { "!" };
                each.push(lit(&format!(
                    ";\nif {not}sc_hit {{ sc_found = {any}; break; }}\n"
                )));
                "sc_found"
            }
            ("find", [f]) => {
                before = "let mut sc_found = ::std::option::Option::None;\n".to_owned();
                each.push(lit("let sc_hit: bool = "));
                each.extend(self.call(chain, f, &format!("&{item}"))?);
                each.push(lit(&format!(
                    ";\nif sc_hit {{ sc_found = ::std::option::Option::Some({item}); break; }}\n"
                )));
                "sc_found"
            }
            ("find_map", [f]) => {
                before = "let mut sc_found = ::std::option::Option::None;\n".to_owned();
                each.push(lit("let sc_hit = "));
                each.extend(self.call(chain, f, &item)?);
                each.push(lit(";\nif let ::std::option::Option::Some(sc_value) = sc_hit { sc_found = ::std::option::Option::Some(sc_value); break; }\n"));
                "sc_found"
            }
            ("position", [f]) => {
                before =
                    "let mut sc_found = ::std::option::Option::None;\nlet mut sc_index = 0usize;\n"
                        .to_owned();
                each.push(lit("let sc_hit: bool = "));
                each.extend(self.call(chain, f, &item)?);
                each.push(lit(";\nif sc_hit { sc_found = ::std::option::Option::Some(sc_index); break; }\nsc_index += 1;\n"));
                "sc_found"
            }
            ("count", []) => {
                before = "let mut sc_count = 0usize;\n".to_owned();
                each.push(lit(&format!("let _ = {item};\nsc_count += 1;\n")));
                "sc_count"
            }
            ("sum", []) => {
                let ty = self.typeck(end.expr.hir_id).expr_ty(end.expr);
                let zero = match ty.kind() {
                    ty::Int(_) | ty::Uint(_) => "0",
                    ty::Float(_) => "-0.0",
                    _ => return Err("sum of a type that is not a number".to_owned()),
                };
                before = format!("let mut sc_sum: {ty} = {zero};\n");
                each.push(lit(&format!("sc_sum += {item};\n")));
                "sc_sum"
            }
            ("for_each", [f]) => {
                each.extend(self.call(chain, f, &item)?);
                each.push(lit(";\n"));
                ""
            }
            ("collect", []) => {
                let ty = self.typeck(end.expr.hir_id).expr_ty(end.expr);
                let (wrapper, target) = self.fallible(ty);
                let element = if let Some((ok, fail)) = wrapper {
                    label = "'sc_done: ";
                    each.push(lit(&format!(
                        "let sc_ok = match {item} {{ ::std::{ok}(sc_value) => sc_value, {fail} }};\n"
                    )));
                    "sc_ok".to_owned()
                } else {
                    item.clone()
                };
                let mut item_ty = self.item_type(links[0].receiver);
                if wrapper.is_some() {
                    item_ty = item_ty.and_then(|t| match t.kind() {
                        ty::Adt(_, args) => args.types().next(),
                        _ => None,
                    });
                }
                let (init, push) = self.container(target, &element, item_ty, filtered)?;
                before = init;
                each.push(lit(&push));
                match wrapper {
                    Some(("result::Result::Ok", _)) if target.is_unit() => {
                        "::std::result::Result::Ok(())"
                    }
                    Some(("option::Option::Some", _)) if target.is_unit() => {
                        "::std::option::Option::Some(())"
                    }
                    Some(("result::Result::Ok", _)) => "::std::result::Result::Ok(sc_out)",
                    Some(_) => "::std::option::Option::Some(sc_out)",
                    None if target.is_unit() => "",
                    None => "sc_out",
                }
            }
            _ => return Err("unexpected terminal arguments".to_owned()),
        };
        // A `match`, unlike a block, keeps the source's temporaries alive as long as the chain did.
        let by_ref = borrows && links.len() == 1;
        // Only a struct literal needs parentheses after `match`.
        let braces = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(source.span)
            .is_ok_and(|s| s.contains('{'));
        let (open, close) = if braces || by_ref {
            ("(", ")")
        } else {
            ("", "")
        };
        let mut code = vec![
            lit(&format!(
                "(match {}{open}",
                if by_ref { "&mut " } else { "" }
            )),
            self.src(chain, source.span)?,
            lit(&format!("{close} {{ sc_iter => ")),
        ];
        // The turbofish may be all that tells the compiler some type.
        if let Some(ty) = end.turbofish {
            code.extend([lit("{ let sc_result: "), self.src(chain, ty)?, lit(" = ")]);
        }
        code.push(lit(&format!("{label}{{\n{before}for sc_0 in sc_iter {{\n")));
        code.extend(stages);
        code.extend(each);
        code.push(lit(&format!("}}\n{value}\n}}")));
        if end.turbofish.is_some() {
            code.push(lit("; sc_result }"));
        }
        code.push(lit(" })"));
        Ok(code)
    }

    /// `Iterator::Item` of the iterator `expr`.
    fn item_type(&self, expr: &'tcx Expr<'tcx>) -> Option<Ty<'tcx>> {
        let owner = expr.hir_id.owner.def_id;
        let iterator = self.typeck(expr.hir_id).expr_ty_adjusted(expr);
        let item = self.tcx.get_diagnostic_item(sym::IteratorItem)?;
        let projection = Ty::new_projection(self.tcx, ty::IsRigid::No, item, [iterator]);
        let typing_env = ty::TypingEnv::post_analysis(self.tcx, owner);
        self.tcx
            .try_normalize_erasing_regions(typing_env, ty::Unnormalized::new_wip(projection))
            .ok()
    }

    /// For `Result<C, E>` and `Option<C>`: the success variant and the other match arm, and `C`.
    fn fallible(&self, ty: Ty<'tcx>) -> (Option<(&'static str, &'static str)>, Ty<'tcx>) {
        if let ty::Adt(adt, args) = ty.kind() {
            if self.tcx.is_diagnostic_item(sym::Result, adt.did()) {
                let fail = "::std::result::Result::Err(sc_error) => break 'sc_done ::std::result::Result::Err(sc_error)";
                return (Some(("result::Result::Ok", fail)), args.type_at(0));
            }
            if self.tcx.is_diagnostic_item(sym::Option, adt.did()) {
                let fail =
                    "::std::option::Option::None => break 'sc_done ::std::option::Option::None";
                return (Some(("option::Option::Some", fail)), args.type_at(0));
            }
        }
        (None, ty)
    }

    /// Declaration of the collection and the statement adding `element` to it.
    fn container(
        &self,
        ty: Ty<'tcx>,
        element: &str,
        item: Option<Ty<'tcx>>,
        filtered: bool,
    ) -> Result<(String, String), String> {
        if ty.is_unit() {
            return Ok((String::new(), format!("let () = {element};\n")));
        }
        let ty::Adt(adt, args) = ty.kind() else {
            return Err(format!("collects into `{ty}`"));
        };
        let path = self.tcx.def_path_str(adt.did());
        let name = path.rsplit("::").next().unwrap_or_default();
        // Like `collect`, reserve the source's lower size bound, unknown after a filter.
        let hint = "::std::iter::Iterator::size_hint(&sc_iter).0";
        let new =
            |path: &str| format!("let mut sc_out: ::std::{path}<_> = ::std::{path}::new();\n");
        let hashed = |path: &str, params: &str| {
            let reserve = if filtered {
                String::new()
            } else {
                format!("sc_out.reserve({hint});\n")
            };
            format!(
                "let mut sc_out: ::std::collections::{path}<{params}> = ::std::collections::{path}::new();\n{reserve}"
            )
        };
        let standard_hasher = |i: usize| args.type_at(i).to_string().ends_with("RandomState");
        Ok(match name {
            "Vec" => {
                let init = if filtered {
                    new("vec::Vec")
                } else {
                    format!("let mut sc_out: ::std::vec::Vec<_> = ::std::vec::Vec::with_capacity({hint});\n")
                };
                (init, format!("sc_out.push({element});\n"))
            }
            "VecDeque" => (new("collections::VecDeque"), format!("sc_out.push_back({element});\n")),
            "BTreeSet" => (new("collections::BTreeSet"), format!("sc_out.insert({element});\n")),
            "BTreeMap" => (
                "let mut sc_out: ::std::collections::BTreeMap<_, _> = ::std::collections::BTreeMap::new();\n".to_owned(),
                format!("let (sc_key, sc_val) = {element};\nsc_out.insert(sc_key, sc_val);\n"),
            ),
            "HashSet" if standard_hasher(1) => (hashed("HashSet", "_"), format!("sc_out.insert({element});\n")),
            "HashMap" if standard_hasher(2) => (
                hashed("HashMap", "_, _"),
                format!("let (sc_key, sc_val) = {element};\nsc_out.insert(sc_key, sc_val);\n"),
            ),
            "String" => {
                let push = match item.map(|t| (t.peel_refs().kind(), t.is_ref())) {
                    Some((ty::Char, false)) => format!("sc_out.push({element});\n"),
                    Some((ty::Char, true)) => format!("sc_out.push(*{element});\n"),
                    Some(_) => format!("sc_out.push_str(&{element});\n"),
                    None => return Err("unknown item type collected into `String`".to_owned()),
                };
                let init = "let mut sc_out = ::std::string::String::new();\n".to_owned();
                (init, push)
            }
            "Map" if path.starts_with("serde_json") => (
                "let mut sc_out = ::serde_json::Map::new();\n".to_owned(),
                format!("let (sc_key, sc_val) = {element};\nsc_out.insert(sc_key, sc_val);\n"),
            ),
            _ => return Err(format!("collects into `{path}`")),
        })
    }
}

/// Breaks at anything that would leave an enclosing function once inlined.
struct Escapes;

impl<'tcx> Visitor<'tcx> for Escapes {
    type Result = ControlFlow<()>;

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) -> ControlFlow<()> {
        match expr.kind {
            ExprKind::Ret(_) | ExprKind::Yield(..) | ExprKind::Become(_) => ControlFlow::Break(()),
            _ => intravisit::walk_expr(self, expr),
        }
    }
}
