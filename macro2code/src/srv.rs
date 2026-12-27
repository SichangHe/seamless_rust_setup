//! Run one procedural macro, alone, in the toolchain's `rust-analyzer-proc-macro-srv`.
//!
//! Its protocol (rust-analyzer's `proc-macro-api`, version 6) is one JSON object per line, with a
//! token tree flattened into arrays. Every token carries a span ID, which the server hands back on
//! the tokens a macro passes through. The ID sent here is the source line, so output tokens know
//! the line they came from.
use proc_macro2::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const API_VERSION: u64 = 6;
/// Literal kinds of the protocol, by number: the prefix and quote of each textual form.
const LITERALS: [(&str, char); 11] = [
    ("", ' '),
    ("b", '\''),
    ("", '\''),
    ("", ' '),
    ("", ' '),
    ("", '"'),
    ("r", '"'),
    ("b", '"'),
    ("br", '"'),
    ("c", '"'),
    ("cr", '"'),
];
const INTEGER: usize = 3;
const FLOAT: usize = 4;

/// Spans that stand for a line: span `n` starts on line `n`.
pub struct Lines(Vec<Span>);

impl Lines {
    pub fn new(count: usize) -> Result<Self, String> {
        let text = "a\n".repeat(count + 1);
        let tokens: TokenStream = text.parse().map_err(|_| "cannot make spans")?;
        Ok(Self(tokens.into_iter().map(|t| t.span()).collect()))
    }
    fn span(&self, line: u32) -> Span {
        let at = (line.max(1) as usize - 1).min(self.0.len() - 1);
        self.0[at]
    }
}

fn line_of(span: Span) -> u32 {
    span.start().line as u32
}

/// `(kind, raw hashes, text between the quotes, suffix)` of a literal.
fn split_literal(text: &str) -> (usize, usize, &str, &str) {
    if text.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        let hex = text.contains("0x");
        let suffixes = [
            "u128", "u16", "u32", "u64", "u8", "usize", "i128", "i16", "i32", "i64", "i8", "isize",
            "f32", "f64",
        ];
        let suffix = suffixes
            .iter()
            .find(|s| text.ends_with(*s) && !(hex && s.starts_with('f')))
            .map_or(0, |s| s.len());
        let (number, suffix) = text.split_at(text.len() - suffix);
        let float = !hex && (number.contains(['.', 'e', 'E']) || suffix.starts_with('f'));
        return (if float { FLOAT } else { INTEGER }, 0, number, suffix);
    }
    let quote = text.find(['"', '\'']).unwrap_or(0);
    let prefix = text[..quote].trim_end_matches('#');
    let hashes = quote - prefix.len();
    let mark = text[quote..].chars().next().unwrap_or('"');
    let kind = LITERALS
        .iter()
        .position(|&(p, m)| p == prefix && m == mark)
        .unwrap_or(0);
    let end = text.rfind(mark).unwrap_or(quote);
    (
        kind,
        hashes,
        &text[quote + 1..end],
        &text[end + 1 + hashes..],
    )
}

#[derive(Default)]
struct Flat {
    subtree: Vec<u32>,
    literal: Vec<u32>,
    punct: Vec<u32>,
    ident: Vec<u32>,
    token_tree: Vec<u32>,
    text: Vec<String>,
}

impl Flat {
    fn intern(&mut self, text: &str) -> u32 {
        self.text.push(text.to_owned());
        self.text.len() as u32 - 1
    }

    /// Breadth first, so children have higher indices than their parents.
    fn encode(stream: TokenStream, line: u32) -> Value {
        let mut flat = Flat::default();
        flat.subtree.extend([line, line, 0, 0, 0]);
        let mut queue = VecDeque::from([(0, stream)]);
        while let Some((at, stream)) = queue.pop_front() {
            let tokens: Vec<TokenTree> = stream.into_iter().collect();
            let start = flat.token_tree.len();
            flat.subtree[at * 5 + 3] = start as u32;
            flat.subtree[at * 5 + 4] = (start + tokens.len()) as u32;
            for token in tokens {
                let id = line_of(token.span());
                let tag = match token {
                    TokenTree::Group(group) => {
                        let child = flat.subtree.len() / 5;
                        let kind = match group.delimiter() {
                            Delimiter::None => 0,
                            Delimiter::Parenthesis => 1,
                            Delimiter::Brace => 2,
                            Delimiter::Bracket => 3,
                        };
                        let close = line_of(group.span_close());
                        flat.subtree.extend([id, close, kind, 0, 0]);
                        queue.push_back((child, group.stream()));
                        child << 2
                    }
                    TokenTree::Literal(literal) => {
                        let text = literal.to_string();
                        let (kind, hashes, symbol, suffix) = split_literal(&text);
                        let symbol = flat.intern(symbol);
                        let suffix = if suffix.is_empty() {
                            u32::MAX
                        } else {
                            flat.intern(suffix)
                        };
                        let kind = (kind | hashes << 8) as u32;
                        flat.literal.extend([id, symbol, kind, suffix]);
                        (flat.literal.len() / 4 - 1) << 2 | 1
                    }
                    TokenTree::Punct(punct) => {
                        let joint = (punct.spacing() == Spacing::Joint) as u32;
                        flat.punct.extend([id, punct.as_char() as u32, joint]);
                        (flat.punct.len() / 3 - 1) << 2 | 2
                    }
                    TokenTree::Ident(ident) => {
                        let text = ident.to_string();
                        let bare = text.strip_prefix("r#");
                        let symbol = flat.intern(bare.unwrap_or(&text));
                        flat.ident.extend([id, symbol, bare.is_some() as u32]);
                        (flat.ident.len() / 3 - 1) << 2 | 3
                    }
                };
                flat.token_tree.push(tag as u32);
            }
        }
        json!({"subtree": flat.subtree, "literal": flat.literal, "punct": flat.punct,
            "ident": flat.ident, "token_tree": flat.token_tree, "text": flat.text})
    }

    fn decode(value: &Value, lines: &Lines) -> Option<TokenStream> {
        let numbers = |name: &str| -> Option<Vec<u32>> {
            let list = value[name].as_array()?;
            list.iter().map(|n| Some(n.as_u64()? as u32)).collect()
        };
        let flat = Flat {
            subtree: numbers("subtree")?,
            literal: numbers("literal")?,
            punct: numbers("punct")?,
            ident: numbers("ident")?,
            token_tree: numbers("token_tree")?,
            text: value["text"]
                .as_array()?
                .iter()
                .map(|t| Some(t.as_str()?.to_owned()))
                .collect::<Option<_>>()?,
        };
        flat.stream(0, lines)
    }

    fn stream(&self, at: usize, lines: &Lines) -> Option<TokenStream> {
        let range =
            *self.subtree.get(at * 5 + 3)? as usize..*self.subtree.get(at * 5 + 4)? as usize;
        let mut tokens = Vec::new();
        for &tag in self.token_tree.get(range)? {
            let index = (tag >> 2) as usize;
            let (mut token, line): (TokenTree, u32) = match tag & 3 {
                0 => {
                    let [open, _, kind] = *self.subtree.get(index * 5..index * 5 + 3)? else {
                        return None;
                    };
                    let delimiter = match kind {
                        0 => Delimiter::None,
                        1 => Delimiter::Parenthesis,
                        2 => Delimiter::Brace,
                        _ => Delimiter::Bracket,
                    };
                    (
                        Group::new(delimiter, self.stream(index, lines)?).into(),
                        open,
                    )
                }
                1 => {
                    let [id, symbol, kind, suffix] = *self.literal.get(index * 4..index * 4 + 4)?
                    else {
                        return None;
                    };
                    let (prefix, mark) = *LITERALS.get((kind & 0xff) as usize)?;
                    let symbol = self.text.get(symbol as usize)?;
                    let suffix = self.text.get(suffix as usize).map_or("", String::as_str);
                    let text = if mark == ' ' {
                        format!("{symbol}{suffix}")
                    } else {
                        let hashes = "#".repeat((kind >> 8) as usize);
                        format!("{prefix}{hashes}{mark}{symbol}{mark}{hashes}{suffix}")
                    };
                    (text.parse::<Literal>().ok()?.into(), id)
                }
                2 => {
                    let [id, char, joint] = *self.punct.get(index * 3..index * 3 + 3)? else {
                        return None;
                    };
                    let spacing = if joint == 1 {
                        Spacing::Joint
                    } else {
                        Spacing::Alone
                    };
                    (Punct::new(char::from_u32(char)?, spacing).into(), id)
                }
                _ => {
                    let [id, symbol, raw] = *self.ident.get(index * 3..index * 3 + 3)? else {
                        return None;
                    };
                    let symbol = self.text.get(symbol as usize)?;
                    let ident = if raw == 1 {
                        Ident::new_raw(symbol, Span::call_site())
                    } else {
                        syn::parse_str::<proc_macro2::TokenStream>(symbol).ok()?;
                        Ident::new(symbol, Span::call_site())
                    };
                    (ident.into(), id)
                }
            };
            token.set_span(lines.span(line));
            tokens.push(token);
        }
        Some(tokens.into_iter().collect())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Derive,
    Attribute,
    Bang,
}

pub struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    pub fn start(root: &Path) -> Result<Self, String> {
        let sysroot = Command::new("rustc")
            .args(["--print", "sysroot"])
            .current_dir(root)
            .output()
            .map_err(|e| format!("run rustc: {e}"))?;
        let path = PathBuf::from(String::from_utf8_lossy(&sysroot.stdout).trim())
            .join("libexec/rust-analyzer-proc-macro-srv");
        let mut child = Command::new(&path)
            .env("RUST_ANALYZER_INTERNALS_DO_NOT_USE", "this is unstable")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut server = Self {
            child,
            input,
            output,
        };
        let version = server.ask(json!({"ApiVersionCheck": {}}))?["ApiVersionCheck"].as_u64();
        if version != Some(API_VERSION) {
            return Err(format!(
                "this toolchain's proc-macro server speaks protocol {version:?}, this tool \
                 {API_VERSION}"
            ));
        }
        Ok(server)
    }

    fn ask(&mut self, request: Value) -> Result<Value, String> {
        let io = |e: std::io::Error| format!("proc-macro server: {e}");
        writeln!(self.input, "{request}").map_err(io)?;
        self.input.flush().map_err(io)?;
        let mut line = String::new();
        // A macro may print to the same stream.
        while !line.starts_with('{') {
            line.clear();
            if self.output.read_line(&mut line).map_err(io)? == 0 {
                return Err("the proc-macro server stopped".to_owned());
            }
        }
        serde_json::from_str(&line).map_err(|e| format!("proc-macro server: {e}"))
    }

    pub fn list(&mut self, library: &Path) -> Result<Vec<(String, Kind)>, String> {
        let answer = self.ask(json!({"ListMacros": {"dylib_path": library}}))?;
        let list = answer["ListMacros"]["Ok"]
            .as_array()
            .ok_or_else(|| format!("cannot load {}: {answer}", library.display()))?;
        Ok(list
            .iter()
            .filter_map(|pair| {
                let kind = match pair[1].as_str()? {
                    "CustomDerive" => Kind::Derive,
                    "Attr" => Kind::Attribute,
                    // rust-analyzer's old name, which the server still uses.
                    "FuncLike" => Kind::Bang,
                    _ => return None,
                };
                Some((pair[0].as_str()?.to_owned(), kind))
            })
            .collect())
    }

    /// `line` is that of the invocation, for tokens the macro makes itself.
    #[allow(clippy::too_many_arguments)]
    pub fn expand(
        &mut self,
        library: &Path,
        name: &str,
        input: TokenStream,
        attribute: Option<TokenStream>,
        env: &[(String, String)],
        directory: &Path,
        lines: &Lines,
        line: u32,
    ) -> Result<TokenStream, String> {
        let answer = self.ask(json!({"ExpandMacro": {
            "lib": library,
            "env": env,
            "current_dir": directory,
            "macro_name": name,
            "macro_body": Flat::encode(input, line),
            "attributes": attribute.map(|a| Flat::encode(a, line)),
            "has_global_spans": {"def_site": line, "call_site": line, "mixed_site": line},
        }}))?;
        let result = &answer["ExpandMacro"];
        if let Some(panic) = result["Err"].as_str() {
            return Err(format!("`{name}` failed: {panic}"));
        }
        Flat::decode(&result["Ok"], lines)
            .ok_or_else(|| format!("`{name}`: unreadable answer from the proc-macro server"))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // It has nothing to flush, and must not outlive us.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
