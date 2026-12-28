"""Usage: make.py VARIANT TYPES DIR [FIELD]: the same program with one JSON method. VARIANT: serde, miniserde, nanoserde, plain, none;
plain_mod: generated functions in 1 child module; plain_mods: 1 child module per type;
plain_trait: trait.rs by hand, its implementations for the types generated in 1 child module; plain_forward: the same, but those only call functions there.
FIELD: one more field, of this name, in T5."""
import pathlib, random, sys
name, count, out = sys.argv[1], int(sys.argv[2]), pathlib.Path(sys.argv[3])
variant, layout = (name.split("_") + [""])[:2]
rng = random.Random(7)
here = pathlib.Path(__file__).parent
KINDS = ["String"] * 4 + ["u64"] * 3 + ["i64", "bool", "bool"] + ["Option<String>"] * 3 + ["Option<u64>", "Vec<String>", "Vec<u64>"]
types = []
for i in range(count):
    fields = [(f"field_{i}_{j}", rng.choice(KINDS)) for j in range(rng.randint(3, 11))]
    if i % 4:
        fields.append((f"inner_{i}", rng.choice([f"T{i-1}", f"Vec<T{i-1}>", f"Option<T{i-1}>"])))
    types.append(fields)
if len(sys.argv) > 4: types[5].append((sys.argv[4], "u64"))
def sample(t, k):
    if t == "String": return f'"text \\"{k}\\" of some length".to_owned()'
    if t == "u64": return f"{k * 7919}"
    if t == "i64": return f"-{k * 31}"
    if t == "bool": return "true" if k % 2 else "false"
    inner = t[t.index("<") + 1:-1] if "<" in t else None
    if t.startswith("Option"): return f"Some({sample(inner, k)})"
    if t.startswith("Vec"): return f"vec![{sample(inner, k)}, {sample(inner, k + 1)}]"
    return f"{t}::sample()"
trait = layout in ("trait", "forward")
def write(t, v, ref=False):
    if trait: return f"{v}.write(out);"
    r = v if ref else f"&{v}"
    d = f"*{v}" if ref else v
    if t == "String": return f"json::write_str(out, {r});"
    if t in ("u64", "i64", "bool"): return f"json::write_{t}(out, {d});"
    if t.startswith("Option"): return f'match {r} {{ None => out.push_str("null"), Some(x) => {{ {write(t[7:-1], "x", True)} }} }}'
    if t.startswith("Vec"): return f"out.push('['); let mut comma = false; for x in {r} {{ if comma {{ out.push(','); }} comma = true; {write(t[4:-1], 'x', True)} }} out.push(']');"
    return f"write_{t.lower()}(out, {r});"
def read(t):
    if trait: return "Json::read(r)?"
    if t == "String": return "r.string()?"
    if t in ("u64", "i64", "bool"): return f"r.{t}()?"
    if t.startswith("Option"): return f"if r.null() {{ None }} else {{ Some({read(t[7:-1])}) }}"
    if t.startswith("Vec"): return f"{{ let mut items = Vec::new(); let mut first = true; r.open(b'[')?; while r.more(b']', &mut first)? {{ items.push({read(t[4:-1])}); }} items }}"
    return f"read_{t.lower()}(r)?"
derive = {"serde": "#[derive(serde::Serialize, serde::Deserialize)]\n", "miniserde": "#[derive(miniserde::Serialize, miniserde::Deserialize)]\n",
          "nanoserde": "#[derive(nanoserde::SerJson, nanoserde::DeJson)]\n"}.get(variant, "")
src, functions = [], []
for i, fields in enumerate(types):
    src.append(derive + f"pub struct T{i} {{\n" + "".join(f"    pub {n}: {t},\n" for n, t in fields) + "}\n")
    src.append(f"impl T{i} {{\n    pub fn sample() -> Self {{\n        Self {{\n" + "".join(f"            {n}: {sample(t, k + 1)},\n" for k, (n, t) in enumerate(fields)) + "        }\n    }\n}\n")
    if variant != "plain": continue
    body = "".join(f'    out.push_str("{"{" if k == 0 else ","}\\"{n}\\":");\n    {write(t, f"v.{n}")}\n' for k, (n, t) in enumerate(fields))
    functions.append(f"pub fn write_t{i}(out: &mut String, v: &T{i}) {{\n{body}    out.push('}}');\n}}\n")
    lets = "".join(f"    let mut {n} = None;\n" for n, _ in fields)
    arms = "".join(f'            "{n}" => {n} = Some({read(t)}),\n' for n, t in fields)
    ends = "".join(f"        {n}: " + (f"{n}.unwrap_or_default(),\n" if t.startswith("Option") else f'match {n} {{ Some(x) => x, None => return Err(r.fail("no field `{n}`")) }},\n') for n, t in fields)
    if trait: ends = "".join(f"        {n}: match {n} {{ Some(x) => x, None => Json::missing(r, \"{n}\")? }},\n" for n, _ in fields)
    functions[-1] += (f"pub fn read_t{i}(r: &mut Reader) -> Res<T{i}> {{\n{lets}    let mut first = true;\n    r.open(b'{{')?;\n    while r.more(b'}}', &mut first)? {{\n        match &*r.key()? {{\n{arms}            _ => r.skip()?,\n        }}\n    }}\n    Ok(T{i} {{\n{ends}    }})\n}}\n")
    if trait:
        write_fn, read_fn = functions[-1].split("pub fn read_", 1)
        if layout == "forward": functions[-1] += f"impl Json for T{i} {{\n    #[inline]\n    fn write(&self, out: &mut String) {{\n        write_t{i}(out, self)\n    }}\n    #[inline]\n    fn read(r: &mut Reader) -> Res<Self> {{\n        read_t{i}(r)\n    }}\n}}\n"
        else: functions[-1] = f"impl Json for T{i} {{\n" + write_fn.replace(f"pub fn write_t{i}(out: &mut String, v: &T{i}) {{", "fn write(&self, out: &mut String) {\n    let v = self;") + "pub fn read_".replace("pub fn read_", "fn read") + read_fn[len(f"t{i}"):] + "}\n"
if trait: src.append((here / "trait.rs").read_text())
if layout == "mod" or trait: src.append("pub mod generated {\nuse super::*;\n" + "".join(functions) + "}\n" + ("" if layout == "trait" else "use generated::*;\n"))
elif layout == "mods": src += [f"pub mod generated_{i} {{\nuse super::*;\n{f}}}\nuse generated_{i}::*;\n" for i, f in enumerate(functions)]
else: src += functions
to = {"serde": "serde_json::to_string(&v).expect(\"write\")", "miniserde": "miniserde::json::to_string(&v)", "nanoserde": "nanoserde::SerJson::serialize_json(&v)"}
fr = {"serde": "serde_json::from_str(text).expect(\"read\")", "miniserde": "miniserde::json::from_str(text).expect(\"read\")", "nanoserde": "nanoserde::DeJson::deserialize_json(text).expect(\"read\")"}
for i in range(count):
    if trait:
        w = "let mut out = String::new(); v.write(&mut out); out"; rd = "let mut r = Reader::new(text); let v = Json::read(&mut r).expect(\"read\"); r.end().expect(\"end\"); v"
    elif variant == "plain":
        w = f"let mut out = String::new(); write_t{i}(&mut out, &v); out"; rd = f"let mut r = Reader::new(text); let v = read_t{i}(&mut r).expect(\"read\"); r.end().expect(\"end\"); v"
    elif variant == "none": w = "String::new()"; rd = f"T{i}::sample()"
    else: w = to[variant]; rd = fr[variant]
    src.append(f"fn save_{i}(v: &T{i}) -> String {{ let v = v; {w.replace('&v', 'v')} }}\nfn load_{i}({'_' if variant == 'none' else ''}text: &str) -> T{i} {{ {rd} }}\n")
main = ("mod json;\nuse json::{Reader, Res};\n" if variant == "plain" else "") + "#![allow(dead_code)]\n"
if variant == "plain": main = "#![allow(dead_code)]\nmod json;\nuse json::{Reader, Res};\n"
calls = "".join(f"    texts.push(save_{i}(&T{i}::sample()));\n" for i in range(count))
loads = "".join(f"        bytes += save_{i}(&load_{i}(&texts[{i}])).len();\n" for i in range(count))
main += "".join(src) + f"""fn unrelated(n: usize) -> usize {{
    n + 1
}}
fn main() {{
    let mut texts: Vec<String> = Vec::new();
{calls}    let rounds: usize = std::env::args().nth(1).map_or(1, |n| n.parse().expect("number"));
    let start = std::time::Instant::now();
    let mut bytes = unrelated(0);
    for _ in 0..rounds {{
{loads}    }}
    if rounds > 1 {{ println!("{{:.3}}", start.elapsed().as_secs_f64() * 1e6 / rounds as f64); }}
    else {{ for text in &texts {{ println!("{{text}}"); }} println!("{{bytes}}"); }}
}}
"""
deps = {"serde": 'serde = { version = "1", features = ["derive"] }\nserde_json = "1"\n', "miniserde": 'miniserde = "0.1"\n', "nanoserde": 'nanoserde = { version = "0.2", default-features = false, features = ["json"] }\n'}.get(variant, "")
(out / "src").mkdir(parents=True, exist_ok=True)
(out / "src/main.rs").write_text(main)
if variant == "plain": (out / "src/json.rs").write_text((here / "json.rs").read_text())
(out / "Cargo.toml").write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n{deps}[profile.dev]\ndebug = "line-tables-only"\n[profile.dev.package."*"]\ndebug = false\n[workspace]\n')
