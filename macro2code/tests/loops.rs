//! Field loops: programs that use them compile, run and print what they should; mistakes are named.
//! Needs no network: they have no dependencies.
#[allow(dead_code)]
mod common;
use common::{Demo, ok};
use std::fs;

const MANIFEST: &str = r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(macro2code)", "cfg(verus_keep_ghost)"] }

[workspace]
"#;

fn demo(name: &str, main: &str) -> Demo {
    Demo::with(MANIFEST, name, main)
}

fn prints(demo: &Demo) -> String {
    demo.generate();
    ok(demo, "cargo", &["run", "-q", "--offline"])
}

/// The examples that the design was tried on, 2 of them by agents that only knew the help page.
#[test]
fn examples_run() {
    let main = |file: &str, main: &str| format!("#![allow(dead_code)]\n{file}\n{main}");
    let settings = include_str!("../../experiments/field_loops/by_new_agent_settings.rs");
    let bytes = include_str!("../../experiments/field_loops/by_new_agent_bytes.rs");
    let options = main(
        include_str!("../../experiments/field_loops/options.rs"),
        r#"fn main() {
            let read = |args: &[&str]| Serve::from_args(&mut args.iter().map(|a| a.to_string())).map(|s| (s.port, s.verbose));
            println!("{:?} {:?} {}", read(&["--port", "80", "--verbose"]), read(&["--verbose"]), Serve::help());
        }"#,
    );
    let changes = main(
        include_str!("../../experiments/field_loops/changes.rs"),
        r#"fn main() {
            let mut out = vec![];
            Size { width: 1, height: 2 }.changes(&Size { width: 1, height: 3 }, "size", &mut out);
            println!("{out:?}");
        }"#,
    );
    let json = main(
        &format!(
            "mod json {{ {} }}\nuse json::*;\n{}\n{}",
            include_str!("../../experiments/plain_json/json.rs"),
            include_str!("../../experiments/plain_json/trait.rs"),
            include_str!("../../experiments/field_loops/json.rs"),
        )
        .replace("//!", "//"),
        r#"fn main() {
            let read = |text: &str| <Server as Json>::read(&mut Reader::new(text));
            let server = read(r#"{"portNumber": 7, "x": [1], "host": "a\"b"}"\#);
            let mut out = String::new();
            if let Ok(server) = &server { server.write(&mut out); }
            println!("{out} {}", read("{}").is_err());
        }"#
        .replace("\\#", "#")
        .as_str(),
    );
    let run = |name: &'static str, text: &str| prints(&demo(name, text));
    let (settings, bytes, options, changes, json) = std::thread::scope(|s| {
        let (a, b, c, d, e) = (
            s.spawn(|| run("settings", settings)),
            s.spawn(|| run("bytes", bytes)),
            s.spawn(|| run("options", &options)),
            s.spawn(|| run("changes", &changes)),
            s.spawn(|| run("json", &json)),
        );
        let done = |t: std::thread::ScopedJoinHandle<'_, String>| t.join().expect("run");
        (done(a), done(b), done(c), done(d), done(e))
    });
    assert!(
        settings.contains("listen-port = 8080\n")
            && settings.contains("error: missing key `host`\n"),
        "{settings}"
    );
    assert!(
        settings.contains("Log { level: Debug, max_files: Some(3) }"),
        "{settings}"
    );
    assert!(
        bytes.contains("round trip and damage checks passed"),
        "{bytes}"
    );
    assert_eq!(
        options,
        "Ok((80, true)) Err(\"--port is required\") Serve a folder.\n  --port  port to listen on\n  --verbose  print each request\n"
    );
    assert_eq!(changes, "[\"size.height\"]\n");
    assert_eq!(json, "{\"host\":\"a\\\"b\",\"portNumber\":7} true\n");
}

const SHOW: &str = r##"//! The implementation and its private-ish helpers, away from the types.
use std::fmt::Write as _;
pub(crate) fn quote(out: &mut String, text: &str) {
    write!(out, "{text:?}").unwrap();
}
pub trait Show {
    const KIND: &'static str;
    fn show(&self, out: &mut String);
    fn first(&self) -> &str {
        ""
    }
}
impl Show for u8 {
    const KIND: &'static str = "byte";
    fn show(&self, out: &mut String) {
        write!(out, "{self}").unwrap();
    }
}
impl Show for &str {
    const KIND: &'static str = "text";
    fn show(&self, out: &mut String) {
        quote(out, self);
    }
    fn first(&self) -> &str {
        self
    }
}
impl<T: Show> Show for Vec<T> {
    const KIND: &'static str = "list";
    fn show(&self, out: &mut String) {
        for item in self {
            item.show(out);
            out.push(';');
        }
    }
}
#[cfg(macro2code)]
impl<S: Struct> Show for S {
    const KIND: &'static str = S::NAME;
    fn show(&self, out: &mut String) {
        write!(out, "{}[{}]{{", S::option("show", "title").unwrap_or(S::NAME), S::DOC).unwrap();
        for field in fields::<S>() {
            if field.has("show", "skip") {
                continue;
            } else if field.has("show", "stop") {
                break;
            }
            // an ordinary loop inside has its own `break` and `continue`
            for i in 0..3 {
                if i == 0 { continue; }
                out.push('.');
                break;
            }
            write!(out, "{}:{}#{}=", field.name, <field::Type as Show>::KIND, field.index).unwrap();
            field.of(self).show(out);
            out.push(' ');
        }
        out.push('}');
    }
    fn first(&self) -> &str {
        for field in fields::<S>() {
            if field.has("show", "skip") {} else {
                return field.of(self).first();
            }
        }
        ""
    }
}
#[cfg(macro2code)]
impl<E: Enum> Show for E {
    const KIND: &'static str = E::NAME;
    fn show(&self, out: &mut String) {
        'all: for v in variants::<E>() {
            for field in fields(v) {
                if field.name == "never" { break 'all; }
            }
            out.push_str(v.name);
            out.push('|');
        }
        match self {
            variant!(v) if v.has("show", "hidden") => out.push_str("hidden"),
            variant!(v) => {
                out.push_str(v.name);
                for field in fields(v) {
                    out.push(' ');
                    field.of(v).show(out);
                }
            }
        }
    }
}
/// Borrows from its input.
pub trait Read<'de>: Sized {
    fn read(input: &mut std::str::Split<'de, char>) -> Option<Self>;
}
impl<'de: 'a, 'a> Read<'de> for &'a str {
    fn read(input: &mut std::str::Split<'de, char>) -> Option<Self> {
        input.next()
    }
}
#[cfg(macro2code)]
impl<'de, S: Struct> Read<'de> for S {
    fn read(input: &mut std::str::Split<'de, char>) -> Option<Self> {
        let mut found = slots::<S>();
        for field in fields::<S>() {
            found[field] = Some(<field::Type>::read(input)?);
        }
        Some(found.build())
    }
}
/// Names in the spelling that the type asks for.
pub trait Spelled {
    fn spelled(&self) -> &'static str;
}
#[cfg(macro2code)]
impl<S: Struct> Spelled for S {
    fn spelled(&self) -> &'static str {
        let mut last = "";
        for field in fields::<S>() {
            last = field.option("spelled", "name").unwrap_or(if S::has("spelled", "camel") { field.camel } else { field.name });
            print!("{last} ");
        }
        last
    }
}
#[cfg(macro2code)]
impl<E: Enum> Spelled for E {
    fn spelled(&self) -> &'static str {
        match self {
            variant!(v) => if E::has("spelled", "lower") { v.lower } else { v.camel },
        }
    }
}
pub trait Reset {
    fn reset(&mut self);
    fn count(self) -> usize;
}
impl Reset for u8 {
    fn reset(&mut self) { *self = 0; }
    fn count(self) -> usize { 1 }
}
#[cfg(macro2code)]
impl<S: Struct> Reset for S {
    fn reset(&mut self) {
        for field in fields::<S>() {
            field.of_mut(self).reset();
        }
    }
    fn count(self) -> usize {
        let mut count = 0;
        for field in fields::<S>() { count += field.of(&self).clone().count(); }
        count
    }
}
"##;

const TYPES: &str = r##"mod show;
mod inner {
    type Byte = u8;
    /// A pair
    /// of things.
    #[cfg_attr(macro2code, derive(Show), show(title = "PAIR"))]
    pub struct Pair<'a, T> {
        #[cfg_attr(macro2code, show(skip))]
        pub hidden: std::cell::Cell<u8>,
        pub(super) name: &'a str,
        pub r#type: Vec<T>,
        #[cfg_attr(macro2code, show(stop))]
        pub end: Byte,
    }
    #[cfg_attr(macro2code, derive(Show))]
    pub enum Event<'a> {
        Quit,
        #[cfg_attr(macro2code, show(hidden))]
        Secret(&'a str),
        Key(Byte, &'a str),
        Move { x: Byte, v: Byte },
    }
    #[cfg_attr(macro2code, derive(crate::show::Read, Show))]
    pub struct Names<'a>(pub &'a str, Private<'a>);
    /// A private type in a public one.
    #[cfg_attr(macro2code, derive(crate::show::Read, Show))]
    struct Private<'a>(&'a str);
    #[derive(Debug)]
    #[cfg_attr(macro2code, derive(Reset))]
    pub struct Counts { a: Byte, pub b: u8 }
    pub fn counts() -> Counts { Counts { a: 3, b: 4 } }
}
#[cfg_attr(macro2code, derive(crate::show::Spelled), spelled(camel))]
#[allow(dead_code)]
struct Thread { thread_id: u8, r#type: u8, is_api_error_message: u8, #[cfg_attr(macro2code, spelled(name = "as_is"))] kept: u8 }
#[cfg_attr(macro2code, derive(crate::show::Spelled))]
#[allow(dead_code)]
struct Plain { thread_id: u8 }
#[cfg_attr(macro2code, derive(crate::show::Spelled), spelled(lower))]
enum Lower { NotFound }
#[cfg_attr(macro2code, derive(crate::show::Spelled))]
enum Camel { NotFound }
use inner::*;
use show::{Read, Reset, Show};
fn show(value: &impl Show) {
    let mut out = String::new();
    value.show(&mut out);
    println!("{out}");
}
fn main() {
    let pair = Pair { hidden: 1.into(), name: "n", r#type: vec![1u8, 2], end: 9 };
    show(&pair);
    assert_eq!(pair.hidden.get(), 1);
    println!("{} {}", pair.first(), <Pair<u8> as Show>::KIND);
    for event in [Event::Quit, Event::Secret("s"), Event::Key(1, "k"), Event::Move { x: 1, v: 2 }] {
        show(&event);
    }
    let text = String::from("ab,cd");
    let names = Names::read(&mut text.split(',')).unwrap();
    show(&names);
    println!("{}", Names::read(&mut "ab".split(',')).is_none());
    let mut counts = counts();
    counts.reset();
    println!("{counts:?}");
    println!("{}", counts.count());
    use crate::show::Spelled;
    Thread { thread_id: 1, r#type: 1, is_api_error_message: 1, kept: 1 }.spelled();
    Plain { thread_id: 1 }.spelled();
    println!("{} {}", Lower::NotFound.spelled(), Camel::NotFound.spelled());
}
"##;

/// Implementation and types in different `mod`s; generics, borrowed fields, private fields and
/// aliases, raw names, labels, constants, returned references.
#[test]
fn across_modules() {
    let demo = demo("across", TYPES);
    fs::write(demo.dir.join("src/show.rs"), SHOW).expect("write");
    assert_eq!(
        prints(&demo),
        "PAIR[A pair\nof things.]{.name:text#1=\"n\" .type:list#2=1;2; }\n\
         n Pair\n\
         Quit|Secret|Key|Move|Quit\n\
         Quit|Secret|Key|Move|hidden\n\
         Quit|Secret|Key|Move|Key 1 \"k\"\n\
         Quit|Secret|Key|Move|Move 1 2\n\
         Names[]{.0:text#0=\"ab\" .1:Private#1=Private[A private type in a public one.]{.0:text#0=\"cd\" } }\n\
         true\n\
         Counts { a: 0, b: 0 }\n2\n\
         threadId type isApiErrorMessage as_is thread_id notfound notFound\n"
    );
    // An edited implementation or type must not build with old copies.
    let forgets = |file: &str, from: &str, to: &str| {
        let path = format!("src/{file}");
        let text = demo.read(&path);
        demo.edit(&path, from, to);
        let (ok, out) = demo.run("cargo", &["check", "-q", "--offline"]);
        assert!(!ok && out.contains("run `cargo macro2code`"), "{out}");
        fs::write(demo.dir.join(path), text).expect("write");
    };
    forgets("show.rs", "out.push('}');", "out.push(')');");
    forgets("main.rs", "title = \"PAIR\"", "title = \"P\"");
}

/// Mistakes that agents made or would make: refused with the reason, before anything is written.
#[test]
fn mistakes_are_named() {
    let good = "trait Show { fn show(&self); }\n\
        impl Show for u8 { fn show(&self) {} }\n\
        #[cfg(macro2code)]\n\
        impl<S: Struct> Show for S {\n\
        \x20   fn show(&self) {\n\
        \x20       for field in fields::<S>() { let _ = field.option(\"show\", \"name\"); }\n\
        \x20   }\n\
        }\n\
        #[cfg_attr(macro2code, derive(Show))]\n\
        struct Size { #[cfg_attr(macro2code, show(name = \"w\"))] width: u8 }\n\
        fn main() {}\n";
    let mistakes = [
        (
            "show(name =",
            "show(nmae =",
            "no implementation asks for `nmae` in `show(..)`",
        ),
        (
            "show(name =",
            "shwo(name =",
            "no implementation asks for `shwo(..)`",
        ),
        ("name = \"w\"", "name = 3", "write texts or bare names"),
        (
            "struct Size { ",
            "enum Size { A { ",
            "no implementation for enums",
        ),
        (
            "let _ = field",
            "let _ = field.nmae; let _ = field",
            "`field` has `.name`",
        ),
        (
            "for field in fields::<S>()",
            "for field in fields::<S>().rev()",
            "`fields` only works as",
        ),
        (
            "let _ = field",
            "let _ = (slots::<S>(), 0); let _ = field",
            "write `let mut found = slots::<S>();`",
        ),
    ];
    let demo = demo("mistakes", good);
    for (from, to, why) in mistakes {
        let mut text = good.replacen(from, to, 1);
        assert_ne!(text, good, "{from}");
        if to.starts_with("enum") {
            text = text.replace("width: u8 }", "width: u8 } }");
        }
        fs::write(demo.dir.join("src/main.rs"), &text).expect("write");
        let (ok, out) = demo.tool(&[]);
        assert!(!ok && out.contains(why), "{to}: {out}");
        assert_eq!(demo.read("src/main.rs"), text);
    }
}
