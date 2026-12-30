//! loops_json SECONDS [SEED]: compares our reader and writer with serde_json on random and damaged texts.
//! Both must accept the same texts, read the same, and write the same. Load: 1 processor.
mod json;
use json::{RawValue, Value};
use std::time::{Duration, Instant};

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const SCALARS: &[&str] = &["null", "true", "false", "0", "-0", "7", "-1", "18446744073709551615", "18446744073709551616", "9999999999999999999",
    "10000000000000000000", "-9223372036854775808", "-9223372036854775809", "1.5", "-2.5e3", "1e400", "1E-7", "0.1", "01", "1.", ".5", "+1", "--1",
    "tru", "nul", "truex", "\"\"", "1e", "5e-324", "123456789012345678901234567890"];
const PIECES: &[&str] = &["a", "word ", "é", "漢字", "😀", "\\n", "\\\"", "\\\\", "\\/", "\\t", "\\b", "\\f", "\\r", "\\u0041", "\\u00e9", "\\ud83d\\ude00", "\\ud83d",
    "\\ude00", "\\ud83dx", "\\ud83d\\u0041", "\\u12", "\\x", "\n", "\u{1}", "\u{7f}", "\\u0000", "12345678", "long plain text without anything", "\\u001f", "/"];

fn text(r: &mut Random, out: &mut String) {
    out.push('"');
    for _ in 0..r.below(5) {
        // Mostly good pieces, or hardly any whole text would be good.
        let piece = r.pick(PIECES);
        let bad = matches!(piece, "\\ud83d" | "\\ude00" | "\\ud83dx" | "\\ud83d\\u0041" | "\\u12" | "\\x" | "\n" | "\u{1}");
        if !bad || r.below(12) == 0 { out.push_str(piece); }
    }
    out.push('"');
}

fn value(r: &mut Random, depth: usize, out: &mut String) {
    out.push_str(r.pick(&["", "", "", " ", "\n\t", "\r "]));
    match r.below(if depth > 4 { 5 } else { 9 }) {
        0..=1 => text(r, out),
        2..=4 => { let i = r.below(SCALARS.len()); let bad = i >= 18 && i != 26 && i != 28 && i != 29; out.push_str(if bad && r.below(8) > 0 { "3" } else { SCALARS[i] }) }
        5..=6 => {
            out.push('[');
            for i in 0..r.below(4) { if i > 0 { out.push(',') } value(r, depth + 1, out); }
            out.push(']');
        }
        _ => {
            out.push('{');
            for i in 0..r.below(4) { if i > 0 { out.push(',') } text(r, out); out.push_str(r.pick(&[":", " : "])); value(r, depth + 1, out); }
            out.push('}');
        }
    }
    out.push_str(r.pick(&["", "", "", " "]));
}

fn same(ours: &Value, theirs: &serde_json::Value) -> bool {
    use serde_json::Value as T;
    match (ours, theirs) {
        (Value::Null, T::Null) => true,
        (Value::Bool(a), T::Bool(b)) => a == b,
        (Value::String(a), T::String(b)) => a == b,
        (Value::Number(json::Number::U64(a)), T::Number(b)) => b.as_u64() == Some(*a),
        (Value::Number(json::Number::I64(a)), T::Number(b)) => b.as_i64() == Some(*a),
        (Value::Number(json::Number::F64(a)), T::Number(b)) => b.is_f64() && b.as_f64() == Some(*a),
        (Value::Array(a), T::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), T::Object(b)) => a.len() == b.len() && a.iter().zip(b).all(|((k, a), (l, b))| k == l && same(a, b)),
        _ => false,
    }
}

fn check(text: &str) -> Result<bool, &'static str> {
    let ours = json::from_str::<Value>(text);
    let theirs = serde_json::from_str::<serde_json::Value>(text);
    match (&ours, &theirs) {
        (Ok(a), Ok(b)) => {
            if !same(a, b) { return Err("read differently"); }
            let written = json::to_string(a);
            // Numbers with a fraction may be spelled differently, so compare what is read back.
            if serde_json::from_str::<serde_json::Value>(&written).ok().as_ref() != Some(b) { return Err("written wrongly"); }
            if !written.contains(['.', 'e']) && written != b.to_string() { return Err("written differently"); }
        }
        (Err(_), Err(_)) => {}
        _ => return Err("only 1 accepts it"),
    }
    let raw = json::from_str::<&RawValue>(text).ok().map(RawValue::get);
    let theirs_raw = serde_json::from_str::<&serde_json::value::RawValue>(text).ok().map(|raw| raw.get());
    if raw != theirs_raw { return Err("raw values differ"); }
    Ok(theirs.is_ok())
}

fn main() {
    let mut args = std::env::args().skip(1).map(|arg| arg.parse::<u64>().expect("a number"));
    let end = Instant::now() + Duration::from_secs(args.next().unwrap_or(10));
    let mut r = Random(args.next().unwrap_or(1) * 0x9e37_79b9_7f4a_7c15 | 1);
    let (mut n, mut good) = (0u64, 0u64);
    while Instant::now() < end {
        for _ in 0..1000 {
            let mut text = String::new();
            value(&mut r, 0, &mut text);
            if r.below(3) == 0 && !text.is_empty() {
                // Damage it: drop, repeat or replace 1 character.
                let mut chars: Vec<char> = text.chars().collect();
                let at = r.below(chars.len());
                match r.below(3) { 0 => _ = chars.remove(at), 1 => chars.insert(at, chars[at]), _ => chars[at] = ['{', '}', '[', ']', ',', ':', '"', '\\', '0', '-'][r.below(10)] }
                text = chars.into_iter().collect();
            }
            n += 1;
            match check(&text) { Ok(ok) => good += u64::from(ok), Err(why) => { println!("{why}: {text:?}"); std::process::exit(1) } }
        }
    }
    println!("{n} texts, {good} of them good: same");
}
