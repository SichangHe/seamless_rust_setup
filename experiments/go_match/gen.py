#!/usr/bin/env python3
"""Write the same program in 4 ways: `gen.py OUT_DIR [MODULES]`.

go: standard library, 10 packages. usual: Rust with axum, tokio, serde, clap, iterator chains. lean: Rust with the standard library only,
plain loops, no macros beyond format!. split: lean, in 10 crates. All print the same text for `run N`; `serve PORT` answers GET /run?n=N.
"""
import sys
from pathlib import Path
out, M = Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 200
P = 10
def w(p, s): p = out / p; p.parent.mkdir(parents=True, exist_ok=True); p.write_text(s)
OPS = 12
def cases(i, f): return "".join(f(k, (i * 7 + k * 13) % 97 + 2, (i + k) % 5) for k in range(OPS))

GO = lambda i: f'''package p{i % P}

import (
	"encoding/json"
	"errors"
	"sort"
	"strconv"
	"strings"
)

type Rec{i} struct {{
	Id    int64            `json:"id"`
	Name  string           `json:"name"`
	Tags  []string         `json:"tags"`
	Attrs map[string]int64 `json:"attrs"`
}}

type Sum{i} struct {{
	Name  string `json:"name"`
	Count int64  `json:"count"`
	Total int64  `json:"total"`
	Best  *Rec{i} `json:"best"`
}}

func Parse{i}(line string) (Rec{i}, error) {{
	f := strings.Split(line, "|")
	if len(f) != 4 {{
		return Rec{i}{{}}, errors.New("rec{i}: fields")
	}}
	id, err := strconv.ParseInt(f[0], 10, 64)
	if err != nil {{
		return Rec{i}{{}}, err
	}}
	r := Rec{i}{{Id: id, Name: f[1], Tags: strings.Split(f[2], ","), Attrs: map[string]int64{{}}}}
	for _, kv := range strings.Split(f[3], ",") {{
		k, v, ok := strings.Cut(kv, "=")
		if !ok {{
			return Rec{i}{{}}, errors.New("rec{i}: attribute")
		}}
		n, err := strconv.ParseInt(v, 10, 64)
		if err != nil {{
			return Rec{i}{{}}, err
		}}
		r.Attrs[k] = n
	}}
	return r, nil
}}

func step{i}(s int64, op int64) int64 {{
	switch op % {OPS} {{
{cases(i, lambda k, a, b: f"""	case {k}:
		if s%{a} == {b} {{
			return s*{a} + op
		}}
		return s + {a + b}
""")}	}}
	return s
}}

func Summarize{i}(rs []Rec{i}) []Sum{i} {{
	by := map[string]*Sum{i}{{}}
	for i := range rs {{
		r := &rs[i]
		s := by[r.Name]
		if s == nil {{
			s = &Sum{i}{{Name: r.Name}}
			by[r.Name] = s
		}}
		s.Count++
		t := r.Id
		for _, v := range r.Attrs {{
			t += v
		}}
		s.Total = step{i}(s.Total, t) % 1000003
		if s.Best == nil || r.Id > s.Best.Id {{
			s.Best = r
		}}
	}}
	out := make([]Sum{i}, 0, len(by))
	for _, s := range by {{
		out = append(out, *s)
	}}
	sort.Slice(out, func(a, b int) bool {{ return out[a].Name < out[b].Name }})
	return out
}}

func Run{i}(n int64) (string, error) {{
	rs := []Rec{i}{{}}
	for j := int64(0); j < n; j++ {{
		line := strconv.FormatInt(j*{i + 3}, 10) + "|n" + strconv.FormatInt(j%3, 10) + "|a,b{i}|x=" + strconv.FormatInt(j, 10) + ",y={i}"
		r, err := Parse{i}(line)
		if err != nil {{
			return "", err
		}}
		rs = append(rs, r)
	}}
	b, err := json.Marshal(Summarize{i}(rs))
	return string(b), err
}}
'''
STEP = lambda i: f'''fn step{i}(s: i64, op: i64) -> i64 {{
    match op % {OPS} {{
{cases(i, lambda k, a, b: f"""        {k} => if s % {a} == {b} {{ s * {a} + op }} else {{ s + {a + b} }},
""")}        _ => s,
    }}
}}
'''
USUAL = lambda i: f'''use anyhow::{{Context, Result, bail}};
use serde::Serialize;
use std::collections::{{BTreeMap, HashMap}};

#[derive(Clone, Debug, Serialize)]
pub struct Rec{i} {{
    id: i64,
    name: String,
    tags: Vec<String>,
    attrs: BTreeMap<String, i64>,
}}

#[derive(Clone, Debug, Serialize)]
pub struct Sum{i} {{
    name: String,
    count: i64,
    total: i64,
    best: Option<Rec{i}>,
}}

pub fn parse{i}(line: &str) -> Result<Rec{i}> {{
    let f: Vec<&str> = line.split('|').collect();
    let [id, name, tags, attrs] = f[..] else {{ bail!("rec{i}: fields") }};
    Ok(Rec{i} {{
        id: id.parse()?,
        name: name.to_string(),
        tags: tags.split(',').map(str::to_string).collect(),
        attrs: attrs
            .split(',')
            .map(|kv| {{
                let (k, v) = kv.split_once('=').context("rec{i}: attribute")?;
                Ok((k.to_string(), v.parse()?))
            }})
            .collect::<Result<_>>()?,
    }})
}}

{STEP(i)}
pub fn summarize{i}(rs: &[Rec{i}]) -> Vec<Sum{i}> {{
    let mut by: HashMap<&str, Vec<&Rec{i}>> = HashMap::new();
    for r in rs {{
        by.entry(&r.name).or_default().push(r);
    }}
    let mut out: Vec<Sum{i}> = by
        .into_iter()
        .map(|(name, rs)| Sum{i} {{
            name: name.to_string(),
            count: rs.len() as i64,
            total: rs.iter().fold(0, |s, r| step{i}(s, r.id + r.attrs.values().sum::<i64>()) % 1000003),
            best: rs.iter().max_by_key(|r| r.id).map(|r| (*r).clone()),
        }})
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}}

pub fn run{i}(n: i64) -> Result<String> {{
    let rs = (0..n)
        .map(|j| parse{i}(&format!("{{}}|n{{}}|a,b{i}|x={{j}},y={i}", j * {i + 3}, j % 3)))
        .collect::<Result<Vec<_>>>()?;
    Ok(serde_json::to_string(&summarize{i}(&rs))?)
}}
'''
LEAN = lambda i, u: f'''use {u}::{{cut, parse_int, split, text, texts, ints, int}};
use std::collections::BTreeMap;

pub struct Rec{i} {{
    id: i64,
    name: String,
    tags: Vec<String>,
    attrs: BTreeMap<String, i64>,
}}

pub struct Sum{i} {{
    name: String,
    count: i64,
    total: i64,
    best: usize,
}}

pub fn parse{i}(line: &str) -> Result<Rec{i}, String> {{
    let f = split(line, '|');
    if f.len() != 4 {{
        return Err("rec{i}: fields".to_string());
    }}
    let id = parse_int(&f[0])?;
    let mut attrs = BTreeMap::new();
    for kv in split(&f[3], ',') {{
        let Some((k, v)) = cut(&kv, '=') else {{ return Err("rec{i}: attribute".to_string()) }};
        attrs.insert(k, parse_int(&v)?);
    }}
    Ok(Rec{i} {{ id, name: f[1].clone(), tags: split(&f[2], ','), attrs }})
}}

{STEP(i)}
pub fn summarize{i}(rs: &[Rec{i}]) -> Vec<Sum{i}> {{
    let mut place: BTreeMap<String, usize> = BTreeMap::new();
    let mut out: Vec<Sum{i}> = Vec::new();
    for (j, r) in rs.iter().enumerate() {{
        let at = match place.get(&r.name) {{
            Some(at) => *at,
            None => {{
                place.insert(r.name.clone(), out.len());
                out.push(Sum{i} {{ name: r.name.clone(), count: 0, total: 0, best: j }});
                out.len() - 1
            }}
        }};
        let s = &mut out[at];
        s.count += 1;
        let mut t = r.id;
        for v in r.attrs.values() {{
            t += v;
        }}
        s.total = step{i}(s.total, t) % 1000003;
        if r.id > rs[s.best].id {{
            s.best = j;
        }}
    }}
    // names come first in the order n0, n1, n2
    out
}}

fn json_rec{i}(o: &mut String, r: &Rec{i}) {{
    o.push_str("{{\\"id\\":");
    int(o, r.id);
    o.push_str(",\\"name\\":");
    text(o, &r.name);
    o.push_str(",\\"tags\\":");
    texts(o, &r.tags);
    o.push_str(",\\"attrs\\":");
    ints(o, &r.attrs);
    o.push('}}');
}}

pub fn run{i}(n: i64) -> Result<String, String> {{
    let mut rs = Vec::new();
    let mut j = 0;
    while j < n {{
        let mut line = String::new();
        int(&mut line, j * {i + 3});
        line.push_str("|n");
        int(&mut line, j % 3);
        line.push_str("|a,b{i}|x=");
        int(&mut line, j);
        line.push_str(",y={i}");
        rs.push(parse{i}(&line)?);
        j += 1;
    }}
    let mut o = "[".to_string();
    for s in summarize{i}(&rs) {{
        if o.len() > 1 {{
            o.push(',');
        }}
        o.push_str("{{\\"name\\":");
        text(&mut o, &s.name);
        o.push_str(",\\"count\\":");
        int(&mut o, s.count);
        o.push_str(",\\"total\\":");
        int(&mut o, s.total);
        o.push_str(",\\"best\\":");
        json_rec{i}(&mut o, &rs[s.best]);
        o.push('}}');
    }}
    o.push(']');
    Ok(o)
}}
'''
UTIL = '''use std::collections::BTreeMap;

pub fn split(s: &str, by: char) -> Vec<String> {
    let mut v = Vec::new();
    for x in s.split(by) {
        v.push(x.to_string());
    }
    v
}

pub fn cut(s: &str, by: char) -> Option<(String, String)> {
    let (a, b) = s.split_once(by)?;
    Some((a.to_string(), b.to_string()))
}

pub fn parse_int(s: &str) -> Result<i64, String> {
    match s.parse::<i64>() {
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

pub fn int(o: &mut String, n: i64) {
    o.push_str(&n.to_string());
}

pub fn text(o: &mut String, s: &str) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\\\\""),
            '\\\\' => o.push_str("\\\\\\\\"),
            '\\n' => o.push_str("\\\\n"),
            c if (c as u32) < 32 => o.push_str(&format!("\\\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}

pub fn texts(o: &mut String, v: &[String]) {
    o.push('[');
    for (i, s) in v.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        text(o, s);
    }
    o.push(']');
}

pub fn ints(o: &mut String, m: &BTreeMap<String, i64>) {
    o.push('{');
    for (i, (k, n)) in m.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        text(o, k);
        o.push(':');
        int(o, *n);
    }
    o.push('}');
}
'''
PROFILE = '[profile.dev]\ndebug = "line-tables-only"\n[profile.dev.package."*"]\ndebug = false\n'
R = range(M)
# Go
w("go/go.mod", "module app\n\ngo 1.22\n")
for i in R: w(f"go/p{i % P}/m{i}.go", GO(i))
w("go/main.go", 'package main\n\nimport (\n' + "".join(f'\t"app/p{p}"\n' for p in range(P)) + '''	"flag"
	"fmt"
	"net/http"
	"os"
	"strconv"
	"strings"
)

func all(n int64) (string, error) {
	var o strings.Builder
	for _, f := range []func(int64) (string, error){
''' + "".join(f"\t\tp{i % P}.Run{i},\n" for i in R) + '''	} {
		s, err := f(n)
		if err != nil {
			return "", err
		}
		o.WriteString(s + "\\n")
	}
	return o.String(), nil
}

func main() {
	flag.Parse()
	n, err := strconv.ParseInt(flag.Arg(1), 10, 64)
	if err != nil {
		fmt.Fprintln(os.Stderr, "usage: app run N | serve PORT")
		os.Exit(2)
	}
	if flag.Arg(0) == "run" {
		s, err := all(n)
		if err != nil {
			panic(err)
		}
		fmt.Print(s)
		return
	}
	http.HandleFunc("GET /run", func(w http.ResponseWriter, r *http.Request) {
		n, _ := strconv.ParseInt(r.URL.Query().Get("n"), 10, 64)
		s, err := all(n)
		if err != nil {
			http.Error(w, err.Error(), 500)
			return
		}
		fmt.Fprint(w, s)
	})
	panic(http.ListenAndServe("127.0.0.1:"+strconv.FormatInt(n, 10), nil))
}
''')
# usual Rust
w("usual/Cargo.toml", '[package]\nname = "usual"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n[dependencies]\nanyhow = "1"\naxum = "0.8"\nclap = { version = "4", features = ["derive"] }\nserde = { version = "1", features = ["derive"] }\nserde_json = "1"\ntokio = { version = "1", features = ["full"] }\n' + PROFILE)
for i in R: w(f"usual/src/m{i}.rs", USUAL(i))
w("usual/src/main.rs", "".join(f"mod m{i};\n" for i in R) + '''use anyhow::Result;
use axum::{Router, extract::Query, http::StatusCode, routing::get};
use clap::Parser;

#[derive(Parser)]
enum Args {
    Run { n: i64 },
    Serve { port: u16 },
}

#[derive(serde::Deserialize)]
struct Q {
    n: i64,
}

fn all(n: i64) -> Result<String> {
    let fs: &[fn(i64) -> Result<String>] = &[''' + ", ".join(f"m{i}::run{i}" for i in R) + '''];
    fs.iter().map(|f| Ok(f(n)? + "\\n")).collect()
}

async fn handle(Query(q): Query<Q>) -> Result<String, (StatusCode, String)> {
    all(q.n).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[tokio::main]
async fn main() -> Result<()> {
    match Args::parse() {
        Args::Run { n } => print!("{}", all(n)?),
        Args::Serve { port } => {
            let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
            axum::serve(l, Router::new().route("/run", get(handle))).await?;
        }
    }
    Ok(())
}
''')
def lean_main(path, table): return '''use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn all(n: i64) -> Result<String, String> {
    let mut o = String::new();
    for f in TABLE {
        o.push_str(&f(n)?);
        o.push('\\n');
    }
    Ok(o)
}

fn answer(mut c: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(c.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    for l in lines {
        if l?.is_empty() {
            break;
        }
    }
    let n = first.strip_prefix("GET /run?n=").and_then(|s| s.split(' ').next()).and_then(|s| s.parse().ok());
    let (status, body) = match n.map(all) {
        Some(Ok(s)) => ("200 OK", s),
        Some(Err(e)) => ("500 Internal Server Error", e),
        None => ("404 Not Found", String::new()),
    };
    write!(c, "HTTP/1.1 {status}\\r\\nContent-Length: {}\\r\\nConnection: close\\r\\n\\r\\n{body}", body.len())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: i64 = args.get(2).and_then(|n| n.parse().ok()).unwrap_or_else(|| {
        eprintln!("usage: app run N | serve PORT");
        std::process::exit(2)
    });
    if args[1] == "run" {
        print!("{}", all(n).expect("the built-in input is valid"));
        return;
    }
    let l = TcpListener::bind(("127.0.0.1", n as u16)).expect("the port is free");
    for c in l.incoming().flatten() {
        std::thread::spawn(|| answer(c));
    }
}

const TABLE: &[fn(i64) -> Result<String, String>] = &[''' + ", ".join(table) + "];\n"
w("lean/Cargo.toml", '[package]\nname = "lean"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n' + PROFILE)
w("lean/src/util.rs", UTIL)
for i in R: w(f"lean/src/m{i}.rs", LEAN(i, "crate::util"))
w("lean/src/main.rs", "mod util;\n" + "".join(f"mod m{i};\n" for i in R) + lean_main("", [f"m{i}::run{i}" for i in R]))
w("split/Cargo.toml", '[package]\nname = "split"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\nmembers = ["p*", "util"]\n[dependencies]\n' + "".join(f'p{p} = {{ path = "p{p}" }}\n' for p in range(P)) + PROFILE)
w("split/util/Cargo.toml", '[package]\nname = "util"\nversion = "0.1.0"\nedition = "2024"\n'); w("split/util/src/lib.rs", UTIL)
for p in range(P):
    w(f"split/p{p}/Cargo.toml", f'[package]\nname = "p{p}"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\nutil = {{ path = "../util" }}\n')
    w(f"split/p{p}/src/lib.rs", "".join(f"pub mod m{i};\n" for i in R if i % P == p))
for i in R: w(f"split/p{i % P}/src/m{i}.rs", LEAN(i, "util"))
w("split/src/main.rs", lean_main("", [f"p{i % P}::m{i}::run{i}" for i in R]))
