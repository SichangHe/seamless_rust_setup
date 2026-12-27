#!/usr/bin/env python3
"""`dynamic.py OUT_DIR` after gen.py: `lhttp` = lean's modules under usual's main (axum, tokio, clap). Then NAME_dyn for lhttp, usual and, if there, amh:
all direct dependencies in one shared library `deps_dylib`, as Bevy does it; needs RUSTFLAGS=-Cprefer-dynamic."""
import re, shutil, sys, tomllib
from pathlib import Path
o = Path(sys.argv[1])
def cp(a, b): shutil.rmtree(o / b, ignore_errors=True); shutil.copytree(o / a, o / b, ignore=shutil.ignore_patterns("target", ".git"))
cp("lean", "lhttp")
c = (o / "usual/Cargo.toml").read_text(); (o / "lhttp/Cargo.toml").write_text(re.sub(r"serde_json.*\n", "", c.replace('"usual"', '"lhttp"')))
m = (o / "usual/src/main.rs").read_text()
(o / "lhttp/src/main.rs").write_text("mod util;\n" + m.replace("&[fn(i64) -> Result<String>]", "&[fn(i64) -> Result<String, String>]").replace("Ok(f(n)? +", "Ok(f(n).map_err(anyhow::Error::msg)? +"))
for a in ["lhttp", "usual", "amh"]:
    if not (o / a).exists(): continue
    b = a + "_dyn"; cp(a, b); f = o / b / "Cargo.toml"; t = f.read_text(); deps = tomllib.loads(t)["dependencies"]
    body = re.search(r"^\[dependencies\]\n(.*?)(?=^\[|\Z)", t, re.S | re.M)[1]
    assert set(tomllib.loads(body)) == set(deps), "dependencies outside the one table"
    d = o / b / "deps_dylib"; (d / "src").mkdir(parents=True)
    (d / "Cargo.toml").write_text('[package]\nname = "deps_dylib"\nversion = "0.1.0"\nedition = "2024"\n[lib]\ncrate-type = ["dylib"]\n[dependencies]\n' + body)
    (d / "src/lib.rs").write_text("".join(f"pub use ::{k.replace('-', '_')} as _{i};\n" for i, k in enumerate(deps)))
    f.write_text(t.replace("[dependencies]\n", '[dependencies]\ndeps_dylib = { path = "deps_dylib" }\n', 1))
    g = o / b / "src/main.rs"; s = g.read_text(); k = re.match(r"(?:\s*(?://!|#!\[).*\n)*", s).end(); g.write_text(s[:k] + "use deps_dylib as _;\n" + s[k:])
