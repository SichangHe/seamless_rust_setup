#!/usr/bin/env python3
"""`habits.py OUT_DIR` after gen.py: `lean` plus one habit each. serde: derive + serde_json instead of written-out JSON; chains: iterator chains."""
import re, shutil, sys
from pathlib import Path
o = Path(sys.argv[1])
def copy(name, deps=""):
    shutil.rmtree(o / name, ignore_errors=True); shutil.copytree(o / "lean", o / name, ignore=shutil.ignore_patterns("target"))
    c = o / name / "Cargo.toml"; c.write_text(c.read_text().replace('"lean"', f'"{name}"').replace("[workspace]\n", "[workspace]\n[dependencies]\n" + deps))
    return sorted((o / name / "src").glob("m[0-9]*.rs"))
def sub(s, a, b):
    s, n = re.subn(a, b, s, flags=re.S); assert n == 1, a; return s
for f in copy("hserde", 'serde = { version = "1", features = ["derive"] }\nserde_json = "1"\n'):
    i, s = f.stem[1:], f.read_text()
    s = s.replace(f"pub struct Rec{i}", f"#[derive(serde::Serialize)]\npub struct Rec{i}").replace(f"pub struct Sum{i} ", f"#[derive(serde::Serialize)]\npub struct Sum{i}<'a> ")
    s = s.replace("best: usize", f"best: &'a Rec{i}").replace("best: j }", "best: r }").replace("rs[s.best].id", "s.best.id").replace("s.best = j", "s.best = r").replace("(j, r)", "(_, r)").replace(f"Vec<Sum{i}>", f"Vec<Sum{i}<'_>>")
    s = sub(s, r"fn json_rec.*?\n}\n", ""); s = sub(s, r'    let mut o = "\["\.to_string\(\);.*Ok\(o\)', f"    serde_json::to_string(&summarize{i}(&rs)).map_err(|e| e.to_string())")
    f.write_text(s.replace("cut, parse_int, split, text, texts, ints, int", "cut, parse_int, split, int"))
for f in copy("hchains"):
    i, s = f.stem[1:], f.read_text(); u = (o / "usual/src" / f.name).read_text()
    parse = re.search(rf"pub fn parse{i}.*?\n}}\n", u, re.S)[0].replace(f"Result<Rec{i}>", f"Result<Rec{i}, String>").replace("bail!(", "return Err(").replace('fields")', 'fields".to_string())').replace(".parse()?", ".parse().map_err(|e: std::num::ParseIntError| e.to_string())?").replace('.context("', '.ok_or("').replace("Result<_>", "Result<_, String>")
    summ = re.search(rf"pub fn summarize{i}.*?\n}}\n", u, re.S)[0].replace(".map(|r| (*r).clone())", ".and_then(|b| all.iter().position(|r| r.id == b.id)).unwrap_or(0)").replace("(rs: &[", "(all: &[").replace("for r in rs {", "for r in all {").replace("into_iter()\n        .map(|(name, rs)|", "into_iter()\n        .map(|(name, rs)|")
    s = sub(s, rf"pub fn parse{i}.*?\n}}\n", lambda m: parse); s = sub(s, rf"pub fn summarize{i}.*?\n}}\n", lambda m: summ)
    s = sub(s, r"    let mut rs = Vec::new\(\);.*?        j \+= 1;\n    }\n", lambda m: re.search(r"    let rs = \(0\.\.n\).*?;\n", u, re.S)[0].replace("Result<Vec<_>>", "Result<Vec<_>, String>"))
    f.write_text(s.replace("{cut, parse_int, split, text, texts, ints, int};\nuse std::collections::BTreeMap;", "{text, texts, ints, int};\nuse std::collections::{BTreeMap, HashMap};"))
