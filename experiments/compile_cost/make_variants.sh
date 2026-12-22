#!/bin/bash
# Usage: make_variants.sh ROOT   (after fixes.sh created teamtypev_nocdylib). Makes private copies:
# crawler_nosqlxmacros: sqlx without its macros (default build only; the private project's query edits are not kept here).
# teamtypev_slim: teamtypev_nocdylib, and its build script no longer compiles automerge to re-check a tracked file.
set -eu
cd "$1/src"
rm -rf crawler_nosqlxmacros teamtypev_slim
cp -r crawler crawler_nosqlxmacros
sed -i 's/^sqlx = { version = "0.8", features/sqlx = { version = "0.8", default-features = false, features/' crawler_nosqlxmacros/Cargo.toml
cp -r teamtypev_nocdylib teamtypev_slim
python3 -I - teamtypev_slim/crates/teamtype <<'PY'
import re, sys
from pathlib import Path
b = Path(sys.argv[1]) / "build.rs"; s = b.read_text()
s = s.replace("    instantiate_initial_automerge_doc()?;\n", "").replace("use automerge::{AutoCommit, ObjType, transaction::Transactable};\n", "")
s = re.sub(r"fn instantiate_initial_automerge_doc\(\).*?\n}\n", "", s, count=1, flags=re.S)
b.write_text(s)
c = Path(sys.argv[1]) / "Cargo.toml"; s = c.read_text()
head, tail = s.split("[build-dependencies]", 1)
c.write_text(head + "[build-dependencies]" + tail.replace('automerge = "0.10"\n', "", 1))
PY
# Cargo treats vendored path dependencies as our own code and keeps incremental caches for them; turn that off.
printf '\n[profile.dev.package.iroh]\nincremental = false\n[profile.dev.package.iroh-relay]\nincremental = false\n' >>teamtypev_slim/Cargo.toml
