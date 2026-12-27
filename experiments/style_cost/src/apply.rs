//! Splice the chosen rewrites into the sources.
use std::{collections::BTreeMap, collections::BTreeSet, path::Path};

use crate::place::{Place, Seg};

pub fn apply(places: &str, project: &str, choice: &[&str]) -> Result<(), String> {
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let places: Vec<Place> =
        serde_json::from_str(&read(Path::new(places))?).map_err(|e| e.to_string())?;
    let chosen = choose(&places, choice)?;
    let mut files = BTreeMap::<&str, Vec<&Place>>::new();
    for place in &chosen {
        files.entry(&place.file).or_default().push(place);
    }
    for (file, mut places) in files {
        // Outer places before the places inside them.
        places.sort_by_key(|p| (p.lo, usize::MAX - p.hi));
        let path = Path::new(project).join(file);
        let source = read(&path)?;
        let mut out = String::new();
        render(&source, 0, source.len(), &places, &mut out)?;
        std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    for place in chosen {
        println!("{}", place.id);
    }
    Ok(())
}

/// Convertible places picked by `choice`, in order of ID.
fn choose<'a>(places: &'a [Place], choice: &[&str]) -> Result<Vec<&'a Place>, String> {
    let mut all: Vec<&Place> = places.iter().filter(|p| p.rewrite.is_ok()).collect();
    match choice {
        ["all"] => Ok(all),
        ["ids", file] => {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            let ids: BTreeSet<&str> = text.split_whitespace().collect();
            all.retain(|p| ids.contains(p.id.as_str()));
            if all.len() != ids.len() {
                return Err(format!(
                    "{} of {} IDs are convertible places",
                    all.len(),
                    ids.len()
                ));
            }
            Ok(all)
        }
        ["fraction", fraction, seed] => {
            let fraction: f64 = fraction.parse().map_err(|e| format!("fraction: {e}"))?;
            let seed: u64 = seed.parse().map_err(|e| format!("seed: {e}"))?;
            let n = (all.len() as f64 * fraction).round() as usize;
            all.sort_by_cached_key(|p| hash(seed, &p.id));
            all.truncate(n);
            all.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(all)
        }
        _ => Err("choose `all`, `ids FILE` or `fraction F SEED`".to_owned()),
    }
}

/// FNV-1a then a `splitmix64` finish: the same pick on every machine and toolchain.
fn hash(seed: u64, id: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325 ^ seed;
    for byte in id.bytes() {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// Drop the parentheses around the replacement at `out[start..]` where the text around it
/// shows they are not needed, so the compiler does not warn about them.
fn unwrap_parens(out: &mut String, start: usize, after: &str) {
    let before = out[..start].trim_end();
    let opens = before.ends_with(['=', '(', '{', ',', '[', ';', '|'])
        || ["=>", "if", "match", "return"]
            .iter()
            .any(|w| before.ends_with(w));
    let lets_else = after.trim_start().starts_with("else");
    if !lets_else
        && (before.ends_with('=')
            || opens
                && after
                    .trim_start()
                    .starts_with([';', ',', ')', ']', '}', '{']))
    {
        out.pop();
        out.remove(start);
    }
}

/// Append `source[lo..hi]` with `places`, all inside it and sorted outer first, rewritten.
fn render(
    source: &str,
    lo: usize,
    hi: usize,
    places: &[&Place],
    out: &mut String,
) -> Result<(), String> {
    let slice = |a: usize, b: usize| {
        source
            .get(a..b)
            .ok_or_else(|| format!("sources changed since `find`: bytes {a}..{b}"))
    };
    let mut at = lo;
    for (i, place) in places.iter().enumerate() {
        if place.lo < at {
            continue;
        }
        out.push_str(slice(at, place.lo)?);
        let start = out.len();
        let inner: Vec<&Place> = places[i + 1..]
            .iter()
            .copied()
            .take_while(|p| p.lo < place.hi)
            .collect();
        for seg in place.rewrite.iter().flatten() {
            match seg {
                Seg::Lit(text) => out.push_str(text),
                &Seg::Src(a, b) => {
                    let within: Vec<&Place> = inner
                        .iter()
                        .copied()
                        .filter(|p| a <= p.lo && p.hi <= b)
                        .collect();
                    render(source, a, b, &within, out)?;
                }
            }
        }
        at = place.hi;
        unwrap_parens(out, start, slice(at, source.len())?);
    }
    out.push_str(slice(at, hi)?);
    Ok(())
}
