#!/bin/bash
# Usage: make_variants.sh ROOT   (after fixes.sh created teamtypev_nocdylib). Makes private copies:
# dw_nosqlxmacros: sqlx without its macros; the five `sqlx::query!` uses become runtime `sqlx::query`.
# teamtypev_slim: teamtypev_nocdylib, and its build script no longer compiles automerge to re-check a tracked file.
set -eu
cd "$1/src"
rm -rf dw_nosqlxmacros teamtypev_slim
cp -r dw dw_nosqlxmacros
sed -i 's/^sqlx = { version = "0.8", features/sqlx = { version = "0.8", default-features = false, features/' dw_nosqlxmacros/Cargo.toml
python3 -I - dw_nosqlxmacros/src <<'PY'
import re, sys
from pathlib import Path
n = 0
for f in ["idx_file_downloading.rs", "idx_line_processing.rs", "idx_line_processing/actor.rs"]:
    path = Path(sys.argv[1]) / f
    s = path.read_text()
    def convert(m):
        global n
        n += 1
        sql, rest = re.match(r'\s*(r#".*?"#|".*?")\s*,?(.*)$', m[1], re.S).groups()
        sql = sql.replace(' as "processed_idx_file_at!"', "").replace(' as "id: i32"', " as id")
        args = [a.split("//")[0].strip() for a in re.split(r",\s*\n", rest) if a.split("//")[0].strip()]
        return f"sqlx::query({sql})" + "".join(f".bind({a.rstrip(',')})" for a in args)
    s = re.sub(r"sqlx::query!\((.*?)\n\s*\)(?=\s*\n\s*\.)", convert, s, flags=re.S)
    s = s.replace("record.processed_idx_file_at", 'sqlx::Row::get::<sqlx::types::time::OffsetDateTime, _>(&record, "processed_idx_file_at")')
    s = s.replace("row.map(|row| {", 'row.map(|row| {\n let id: i32 = sqlx::Row::get(&row, "id");').replace("row.id,", "id,").replace("row.id\n", "id\n")
    path.write_text(s)
assert n == 5, n
PY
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
