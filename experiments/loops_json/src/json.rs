//! JSON, read and written without serde. `cargo macro2code` copies the loops below for each marked type.
//!
//! Marks: `json(name = "x")` renames a field or variant, `json(default)` fills a missing field, `json(skip)` leaves a field out,
//! `json(camel)` on a struct and `json(lower)` on an enum spell all names as `threadId` and `notfound`,
//! `json(skip_empty)` does so when writing nothing, `""`, `[]` or `false`; on an enum, `json(tag = "x")` names the field that holds the
//! variant, and `json(whole)` on a variant reads its only field from the same object.
//! Unknown fields are ignored. Values deeper than `MAX_DEPTH` are refused, so that no input can exhaust the stack.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

const MAX_DEPTH: u8 = 128;

pub struct Error(String);

pub type Res<T> = Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<Error> for std::io::Error {
    fn from(error: Error) -> Self {
        Self::new(std::io::ErrorKind::InvalidData, error.0)
    }
}

pub trait ToJson {
    fn write(&self, out: &mut Vec<u8>);
    /// For `json(skip_empty)`.
    fn is_empty(&self) -> bool {
        false
    }
    /// For `json!`. A struct becomes `Value::Written`.
    fn value(&self) -> Value {
        Value::Written(to_raw_value(self))
    }
}

pub trait FromJson<'de>: Sized {
    fn read(r: &mut Reader<'de>) -> Res<Self>;
    /// The value of a field that is not there.
    fn missing(name: &str) -> Res<Self> {
        Err(Error(format!("missing field `{name}`")))
    }
}

#[cfg(macro2code)]
impl<S: Struct> ToJson for S {
    fn write(&self, out: &mut Vec<u8>) {
        let mut before = b'{';
        for field in fields::<S>() {
            if field.has("json", "skip") {
                continue;
            }
            if field.has("json", "skip_empty") {
                if ToJson::is_empty(field.of(self)) {
                    continue;
                }
            }
            write_key(out, &mut before, field.option("json", "name").unwrap_or(if S::has("json", "camel") { field.camel } else { field.name }));
            field.of(self).write(out);
        }
        write_end(out, before);
    }
}

#[cfg(macro2code)]
impl<E: Enum> ToJson for E {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            variant!(v) => write_str(out, v.option("json", "name").unwrap_or(if E::has("json", "lower") { v.lower } else { v.name })),
        }
    }
}

#[cfg(macro2code)]
impl<'de, S: Struct> FromJson<'de> for S {
    fn read(r: &mut Reader<'de>) -> Res<S> {
        let mut found = slots::<S>();
        let mut first = true;
        r.open(b'{')?;
        'keys: while r.more(b'}', &mut first)? {
            let key = r.key()?;
            let key: &str = &key;
            for field in fields::<S>() {
                if field.has("json", "skip") {
                    continue;
                }
                if key == field.option("json", "name").unwrap_or(if S::has("json", "camel") { field.camel } else { field.name }) {
                    if found[field].is_some() {
                        return Err(r.fail("repeated field"));
                    }
                    found[field] = Some(FromJson::read(r)?);
                    continue 'keys;
                }
            }
            r.skip()?;
        }
        for field in fields::<S>() {
            if found[field].is_none() {
                if field.has("json", "default") {
                    found[field] = Some(Default::default());
                } else if field.has("json", "skip") {
                    found[field] = Some(Default::default());
                } else {
                    found[field] = Some(FromJson::missing(field.option("json", "name").unwrap_or(if S::has("json", "camel") { field.camel } else { field.name }))?);
                }
            }
        }
        Ok(found.build())
    }
}

#[cfg(macro2code)]
impl<'de, E: Enum> FromJson<'de> for E {
    fn read(r: &mut Reader<'de>) -> Res<E> {
        if E::has("json", "tag") {
            let tag = r.member(E::option("json", "tag").unwrap_or_default())?;
            for v in variants::<E>() {
                if tag == v.option("json", "name").unwrap_or(if E::has("json", "lower") { v.lower } else { v.name }) {
                    let mut found = slots(v);
                    if v.has("json", "whole") {
                        for field in fields(v) {
                            found[field] = Some(FromJson::read(r)?);
                        }
                        return Ok(found.build());
                    } else {
                        let mut first = true;
                        r.open(b'{')?;
                        'keys: while r.more(b'}', &mut first)? {
                            let key = r.key()?;
                            let key: &str = &key;
                            for field in fields(v) {
                                if key == field.option("json", "name").unwrap_or(field.name) {
                                    if found[field].is_some() {
                                        return Err(r.fail("repeated field"));
                                    }
                                    found[field] = Some(FromJson::read(r)?);
                                    continue 'keys;
                                }
                            }
                            r.skip()?;
                        }
                        for field in fields(v) {
                            if found[field].is_none() {
                                if field.has("json", "default") {
                                    found[field] = Some(Default::default());
                                } else {
                                    found[field] = Some(FromJson::missing(field.option("json", "name").unwrap_or(field.name))?);
                                }
                            }
                        }
                        return Ok(found.build());
                    }
                }
            }
            Err(r.fail(&format!("unknown variant `{tag}`")))
        } else {
            let text = r.text()?;
            for v in variants::<E>() {
                if text == v.option("json", "name").unwrap_or(if E::has("json", "lower") { v.lower } else { v.name }) {
                    let found = slots(v);
                    return Ok(found.build());
                }
            }
            Err(r.fail(&format!("unknown variant `{text}`")))
        }
    }
}
#[cfg(not(any(macro2code, verus_keep_ghost)))]
include!("json.m2c");

pub fn from_str<'de, T: FromJson<'de>>(text: &'de str) -> Res<T> {
    let mut r = Reader { text, at: 0, depth: 0 };
    let value = T::read(&mut r)?;
    r.end()?;
    Ok(value)
}

pub fn from_slice<'de, T: FromJson<'de>>(text: &'de [u8]) -> Res<T> {
    from_str(std::str::from_utf8(text).map_err(|e| Error(e.to_string()))?)
}

pub fn to_vec(value: &(impl ToJson + ?Sized)) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    value.write(&mut out);
    out
}

pub fn to_string(value: &(impl ToJson + ?Sized)) -> String {
    String::from_utf8(to_vec(value)).expect("only whole texts are written")
}

pub fn to_raw_value(value: &(impl ToJson + ?Sized)) -> Box<RawValue> {
    RawValue::boxed(to_string(value).into())
}

/// A value kept as its JSON text.
#[repr(transparent)]
pub struct RawValue(str);

impl RawValue {
    pub const NULL: &RawValue = RawValue::of("null");

    const fn of(text: &str) -> &RawValue {
        // SAFETY: `RawValue` is a `str` in memory.
        unsafe { &*(std::ptr::from_ref(text) as *const RawValue) }
    }

    fn boxed(text: Box<str>) -> Box<RawValue> {
        // SAFETY: as in `of`.
        unsafe { Box::from_raw(Box::into_raw(text) as *mut RawValue) }
    }

    pub fn from_string(text: String) -> Res<Box<RawValue>> {
        from_str::<&RawValue>(&text).map(ToOwned::to_owned)
    }

    pub fn get(&self) -> &str {
        &self.0
    }
}

impl ToOwned for RawValue {
    type Owned = Box<RawValue>;
    fn to_owned(&self) -> Box<RawValue> {
        Self::boxed(self.0.into())
    }
}

impl Clone for Box<RawValue> {
    fn clone(&self) -> Self {
        (**self).to_owned()
    }
}

impl fmt::Display for RawValue {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for RawValue {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    U64(u64),
    /// Below 0.
    I64(i64),
    F64(f64),
}

pub type Map<K, V> = BTreeMap<K, V>;

#[derive(Clone, Debug, Default)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Value>),
    Object(Map<String, Value>),
    /// Made by `json!` from a struct and only meant to be written; never read from a text.
    Written(Box<RawValue>),
}

impl<T: Into<String>> From<T> for Value {
    fn from(text: T) -> Self {
        Value::String(text.into())
    }
}

static NULL: Value = Value::Null;

impl Value {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.as_object()?.get(name)
    }
    pub fn as_object(&self) -> Option<&Map<String, Value>> {
        match self {
            Value::Object(object) => Some(object),
            Value::Written(_) => panic!("this struct is already text: read its fields before `json!`"),
            _ => None,
        }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut Map<String, Value>> {
        if let Value::Object(object) = self { Some(object) } else { None }
    }
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        if let Value::Array(array) = self { Some(array) } else { None }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Value::String(text) = self { Some(text) } else { None }
    }
    pub fn as_u64(&self) -> Option<u64> {
        if let Value::Number(Number::U64(n)) = self { Some(*n) } else { None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Value::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

/// `Null` when there is no such field.
impl std::ops::Index<&str> for Value {
    type Output = Value;
    fn index(&self, name: &str) -> &Value {
        self.get(name).unwrap_or(&NULL)
    }
}

/// `Null` when there is no such element.
impl std::ops::Index<usize> for Value {
    type Output = Value;
    fn index(&self, at: usize) -> &Value {
        self.as_array().and_then(|array| array.get(at)).unwrap_or(&NULL)
    }
}

/// Adds the field if there is none; panics if this is not an object.
impl std::ops::IndexMut<&str> for Value {
    fn index_mut(&mut self, name: &str) -> &mut Value {
        self.as_object_mut().expect("only objects have fields").entry(name.to_owned()).or_default()
    }
}

/// `Written` equals the value its text reads as.
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => a == b,
            (Value::Written(text), value) | (value, Value::Written(text)) => {
                from_str::<Value>(text.get()).is_ok_and(|read| read == *value)
            }
            _ => false,
        }
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<bool> for Value {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}

impl PartialEq<i32> for Value {
    fn eq(&self, other: &i32) -> bool {
        *self == other.value()
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&to_string(self))
    }
}

/// `json!({"name": expression, "list": [1, {"a": null}]})`; expressions are borrowed.
#[macro_export]
macro_rules! json {
    (@object $map:ident) => {};
    (@object $map:ident $key:tt : null $(, $($rest:tt)*)?) => {
        $map.insert(::std::string::String::from($key), $crate::json::Value::Null);
        $crate::json!(@object $map $($($rest)*)?);
    };
    (@object $map:ident $key:tt : {$($inner:tt)*} $(, $($rest:tt)*)?) => {
        $map.insert(::std::string::String::from($key), $crate::json!({$($inner)*}));
        $crate::json!(@object $map $($($rest)*)?);
    };
    (@object $map:ident $key:tt : [$($inner:tt)*] $(, $($rest:tt)*)?) => {
        $map.insert(::std::string::String::from($key), $crate::json!([$($inner)*]));
        $crate::json!(@object $map $($($rest)*)?);
    };
    (@object $map:ident $key:tt : $value:expr $(, $($rest:tt)*)?) => {
        $map.insert(::std::string::String::from($key), $crate::json::ToJson::value(&$value));
        $crate::json!(@object $map $($($rest)*)?);
    };
    (@array $list:ident) => {};
    (@array $list:ident null $(, $($rest:tt)*)?) => {
        $list.push($crate::json::Value::Null);
        $crate::json!(@array $list $($($rest)*)?);
    };
    (@array $list:ident {$($inner:tt)*} $(, $($rest:tt)*)?) => {
        $list.push($crate::json!({$($inner)*}));
        $crate::json!(@array $list $($($rest)*)?);
    };
    (@array $list:ident [$($inner:tt)*] $(, $($rest:tt)*)?) => {
        $list.push($crate::json!([$($inner)*]));
        $crate::json!(@array $list $($($rest)*)?);
    };
    (@array $list:ident $value:expr $(, $($rest:tt)*)?) => {
        $list.push($crate::json::ToJson::value(&$value));
        $crate::json!(@array $list $($($rest)*)?);
    };
    (null) => { $crate::json::Value::Null };
    ({}) => { $crate::json::Value::Object($crate::json::Map::new()) };
    ({$($inner:tt)*}) => {{
        let mut map = $crate::json::Map::new();
        $crate::json!(@object map $($inner)*);
        $crate::json::Value::Object(map)
    }};
    ([]) => { $crate::json::Value::Array(::std::vec::Vec::new()) };
    ([$($inner:tt)*]) => {{
        let mut list = ::std::vec::Vec::new();
        $crate::json!(@array list $($inner)*);
        $crate::json::Value::Array(list)
    }};
    ($value:expr) => { $crate::json::ToJson::value(&$value) };
}

/// `name` must need no escapes.
pub fn write_key(out: &mut Vec<u8>, before: &mut u8, name: &str) {
    out.extend_from_slice(&[*before, b'"']);
    *before = b',';
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(b"\":");
}

pub fn write_end(out: &mut Vec<u8>, before: u8) {
    if before == b'{' {
        out.push(b'{');
    }
    out.push(b'}');
}

pub fn write_str(out: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    out.push(b'"');
    let mut from = 0;
    loop {
        let at = plain_until(bytes, from);
        out.extend_from_slice(&bytes[from..at]);
        let Some(b) = bytes.get(at) else { break };
        from = at + 1;
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            8 => out.extend_from_slice(b"\\b"),
            12 => out.extend_from_slice(b"\\f"),
            _ => {
                let hex = b"0123456789abcdef";
                out.extend_from_slice(&[b'\\', b'u', b'0', b'0', hex[usize::from(b >> 4)], hex[usize::from(b & 15)]]);
            }
        }
    }
    out.push(b'"');
}

pub fn write_u64(out: &mut Vec<u8>, mut n: u64) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[at..]);
}

/// Where the first `"`, `\` or control character at or after `at` is, else the end. Looks at 8 bytes at a time.
#[inline]
fn plain_until(bytes: &[u8], mut at: usize) -> usize {
    const ONES: u64 = u64::MAX / 255;
    const HIGHS: u64 = ONES << 7;
    while let Some(chunk) = bytes.get(at..at + 8) {
        let chunk = u64::from_le_bytes(chunk.try_into().expect("these are 8 bytes"));
        // The high bit of a byte below `limit`; may also be set in bytes after the first such one, which does not matter.
        let below = |chunk: u64, limit: u64| chunk.wrapping_sub(ONES * limit) & !chunk;
        let quote = below(chunk ^ (ONES * u64::from(b'"')), 1);
        let backslash = below(chunk ^ (ONES * u64::from(b'\\')), 1);
        let found = (quote | backslash | below(chunk, 0x20)) & HIGHS;
        if found != 0 {
            return at + found.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    while bytes.get(at).is_some_and(|b| *b >= 0x20 && *b != b'"' && *b != b'\\') {
        at += 1;
    }
    at
}

pub struct Reader<'de> {
    text: &'de str,
    at: usize,
    depth: u8,
}

impl<'de> Reader<'de> {
    #[cold]
    pub fn fail(&self, why: &str) -> Error {
        Error(format!("{why} at byte {}", self.at))
    }

    #[inline]
    fn peek(&mut self) -> u8 {
        let bytes = self.text.as_bytes();
        while let Some(b) = bytes.get(self.at) {
            if !matches!(b, b' ' | b'\n' | b'\t' | b'\r') {
                return *b;
            }
            self.at += 1;
        }
        0
    }

    #[inline]
    fn eat(&mut self, b: u8, why: &str) -> Res<()> {
        if self.peek() != b {
            return Err(self.fail(why));
        }
        self.at += 1;
        Ok(())
    }

    fn end(&mut self) -> Res<()> {
        self.peek();
        if self.at == self.text.len() { Ok(()) } else { Err(self.fail("trailing text")) }
    }

    /// Begin an object or a list; `more` ends it.
    pub fn open(&mut self, b: u8) -> Res<()> {
        self.eat(b, "wrong type")?;
        self.depth += 1;
        if self.depth == MAX_DEPTH { Err(self.fail("too deep")) } else { Ok(()) }
    }

    /// Whether another element follows; eats the comma or the closing `close`.
    #[inline]
    pub fn more(&mut self, close: u8, first: &mut bool) -> Res<bool> {
        if self.peek() == close {
            self.at += 1;
            self.depth -= 1;
            return Ok(false);
        }
        if !std::mem::take(first) {
            self.eat(b',', "expected `,`")?;
            if self.peek() == close {
                return Err(self.fail("trailing comma"));
            }
        }
        Ok(true)
    }

    #[inline]
    pub fn key(&mut self) -> Res<Cow<'de, str>> {
        let key = self.text()?;
        self.eat(b':', "expected `:`")?;
        Ok(key)
    }

    fn word(&mut self, word: &str) -> bool {
        self.peek();
        let is = self.text.as_bytes()[self.at..].starts_with(word.as_bytes());
        self.at += if is { word.len() } else { 0 };
        is
    }

    fn bool(&mut self) -> Res<bool> {
        let first = self.peek();
        if first == b't' && self.word("true") {
            Ok(true)
        } else if first == b'f' && self.word("false") {
            Ok(false)
        } else {
            Err(self.fail("expected a boolean"))
        }
    }

    fn digits(&mut self) -> Res<()> {
        let from = self.at;
        while self.text.as_bytes().get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        if self.at == from { Err(self.fail("expected a digit")) } else { Ok(()) }
    }

    /// Over a number; returns its text and whether it has neither fraction nor exponent.
    fn skip_number(&mut self) -> Res<(&'de str, bool)> {
        let negative = self.peek() == b'-';
        let from = self.at;
        self.at += usize::from(negative);
        let bytes = self.text.as_bytes();
        let start = self.at;
        self.digits()?;
        if bytes[start] == b'0' && self.at > start + 1 {
            return Err(self.fail("a number begins with 0"));
        }
        let mut is_whole = true;
        if bytes.get(self.at) == Some(&b'.') {
            is_whole = false;
            self.at += 1;
            self.digits()?;
        }
        if matches!(bytes.get(self.at), Some(b'e' | b'E')) {
            is_whole = false;
            self.at += 1;
            self.at += usize::from(matches!(bytes.get(self.at), Some(b'+' | b'-')));
            self.digits()?;
        }
        Ok((&self.text[from..self.at], is_whole))
    }

    fn number(&mut self) -> Res<Number> {
        let (text, is_whole) = self.skip_number()?;
        if is_whole && let Ok(n) = text.parse() {
            return Ok(Number::U64(n));
        }
        if is_whole && let Ok(n) = text.parse::<i64>() && n < 0 {
            return Ok(Number::I64(n));
        }
        let n: f64 = text.parse().map_err(|_| self.fail("bad number"))?;
        if n.is_finite() { Ok(Number::F64(n)) } else { Err(self.fail("number too large")) }
    }

    fn whole<T: TryFrom<u64> + TryFrom<i64>>(&mut self) -> Res<T> {
        // Nearly all numbers: up to 19 digits, which cannot overflow, and nothing after them.
        self.peek();
        let bytes = &self.text.as_bytes()[self.at..];
        let mut n = 0;
        let mut len = 0;
        while let Some(digit) = bytes.get(len).map(|b| b.wrapping_sub(b'0')).filter(|digit| *digit < 10) && len < 19 {
            n = n * 10 + u64::from(digit);
            len += 1;
        }
        if len > 0 && (bytes[0] != b'0' || len == 1) && !matches!(bytes.get(len), Some(b'0'..=b'9' | b'.' | b'e' | b'E')) {
            self.at += len;
            return T::try_from(n).map_err(|_| self.fail("number too large"));
        }
        let n = match self.number()? {
            Number::U64(n) => T::try_from(n).ok(),
            Number::I64(n) => T::try_from(n).ok(),
            Number::F64(_) => None,
        };
        n.ok_or_else(|| self.fail("expected another kind of number"))
    }

    #[inline]
    pub fn text(&mut self) -> Res<Cow<'de, str>> {
        self.eat(b'"', "expected a string")?;
        let from = self.at;
        self.at = plain_until(self.text.as_bytes(), from);
        match self.text.as_bytes().get(self.at) {
            Some(b'"') => {
                self.at += 1;
                Ok(self.text[from..self.at - 1].into())
            }
            Some(b'\\') => self.escaped(from).map(Into::into),
            _ => Err(self.fail("unfinished string")),
        }
    }

    fn escaped(&mut self, start: usize) -> Res<String> {
        let bytes = self.text.as_bytes();
        let mut out = self.text[start..self.at].to_owned();
        loop {
            let from = self.at;
            self.at = plain_until(bytes, from);
            out.push_str(&self.text[from..self.at]);
            match bytes.get(self.at) {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    let escape = bytes.get(self.at + 1).copied().unwrap_or(0);
                    self.at += 2;
                    out.push(match escape {
                        b'"' | b'\\' | b'/' => char::from(escape),
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => self.unicode()?,
                        _ => return Err(self.fail("bad escape")),
                    });
                }
                _ => return Err(self.fail("unfinished string")),
            }
        }
    }

    fn hex(&mut self) -> Res<u32> {
        let digits = self.text.as_bytes().get(self.at..self.at + 4);
        let n = digits.and_then(|d| d.iter().try_fold(0, |n, d| Some(n << 4 | char::from(*d).to_digit(16)?)));
        self.at += 4;
        n.ok_or_else(|| self.fail("bad escape"))
    }

    fn unicode(&mut self) -> Res<char> {
        let mut n = self.hex()?;
        if (0xd800..0xdc00).contains(&n) && self.text.as_bytes()[self.at..].starts_with(b"\\u") {
            self.at += 2;
            let low = self.hex()?;
            if !(0xdc00..0xe000).contains(&low) {
                return Err(self.fail("bad escape"));
            }
            n = 0x10000 + ((n - 0xd800) << 10) + (low - 0xdc00);
        }
        char::from_u32(n).ok_or_else(|| self.fail("bad escape"))
    }

    /// Over a text, which may hold escaped halves of characters that `text` refuses: Node.js writes such.
    fn skip_text(&mut self) -> Res<()> {
        self.eat(b'"', "expected a string")?;
        let bytes = self.text.as_bytes();
        loop {
            self.at = plain_until(bytes, self.at);
            match (bytes.get(self.at), bytes.get(self.at + 1)) {
                (Some(b'"'), _) => {
                    self.at += 1;
                    return Ok(());
                }
                (Some(b'\\'), Some(b'"' | b'\\' | b'/' | b'n' | b't' | b'r' | b'b' | b'f')) => self.at += 2,
                (Some(b'\\'), Some(b'u')) => {
                    self.at += 2;
                    self.hex()?;
                }
                (Some(b'\\'), _) => return Err(self.fail("bad escape")),
                _ => return Err(self.fail("unfinished string")),
            }
        }
    }

    /// Over a value, checking that it is JSON.
    pub fn skip(&mut self) -> Res<()> {
        let mut first = true;
        match self.peek() {
            b'"' => self.skip_text(),
            b'{' => {
                self.open(b'{')?;
                while self.more(b'}', &mut first)? {
                    self.skip_text()?;
                    self.eat(b':', "expected `:`")?;
                    self.skip()?;
                }
                Ok(())
            }
            b'[' => {
                self.open(b'[')?;
                while self.more(b']', &mut first)? {
                    self.skip()?;
                }
                Ok(())
            }
            b't' | b'f' => self.bool().map(drop),
            b'n' if self.word("null") => Ok(()),
            _ => self.skip_number().map(drop),
        }
    }

    /// The text in field `name` of the object that comes next, without moving on.
    pub fn member(&self, name: &str) -> Res<Cow<'de, str>> {
        let mut r = Reader { ..*self };
        let mut first = true;
        r.open(b'{')?;
        while r.more(b'}', &mut first)? {
            if r.key()? == name {
                return r.text();
            }
            r.skip()?;
        }
        Err(self.fail(&format!("missing field `{name}`")))
    }
}

impl ToJson for str {
    fn write(&self, out: &mut Vec<u8>) {
        write_str(out, self);
    }
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
    fn value(&self) -> Value {
        Value::String(self.to_owned())
    }
}

impl ToJson for String {
    fn write(&self, out: &mut Vec<u8>) {
        write_str(out, self);
    }
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
    fn value(&self) -> Value {
        Value::String(self.clone())
    }
}

impl<'de> FromJson<'de> for String {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.text().map(Cow::into_owned)
    }
}

impl<'de> FromJson<'de> for Box<str> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.text().map(Into::into)
    }
}

impl ToJson for Cow<'_, str> {
    fn write(&self, out: &mut Vec<u8>) {
        write_str(out, self);
    }
    fn value(&self) -> Value {
        Value::String((**self).to_owned())
    }
}

impl<'de: 'a, 'a> FromJson<'de> for Cow<'a, str> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.text()
    }
}

impl ToJson for bool {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(if *self { b"true" } else { b"false" });
    }
    fn is_empty(&self) -> bool {
        !self
    }
    fn value(&self) -> Value {
        Value::Bool(*self)
    }
}

impl<'de> FromJson<'de> for bool {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.bool()
    }
}

macro_rules! whole_numbers {
    ($($unsigned:ty)*; $($signed:ty)*) => {
        $(impl ToJson for $unsigned {
            fn write(&self, out: &mut Vec<u8>) {
                write_u64(out, *self as u64);
            }
            fn value(&self) -> Value {
                Value::Number(Number::U64(*self as u64))
            }
        })*
        $(impl ToJson for $signed {
            fn write(&self, out: &mut Vec<u8>) {
                if *self < 0 {
                    out.push(b'-');
                }
                write_u64(out, self.unsigned_abs().into());
            }
            fn value(&self) -> Value {
                Value::Number(if *self < 0 { Number::I64((*self).into()) } else { Number::U64(self.unsigned_abs().into()) })
            }
        })*
        $(impl<'de> FromJson<'de> for $unsigned {
            fn read(r: &mut Reader<'de>) -> Res<Self> {
                r.whole()
            }
        })*
        $(impl<'de> FromJson<'de> for $signed {
            fn read(r: &mut Reader<'de>) -> Res<Self> {
                r.whole()
            }
        })*
    };
}
whole_numbers!(u16 u32 u64 usize; i32 i64);

impl ToJson for Number {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Number::U64(n) => n.write(out),
            Number::I64(n) => n.write(out),
            Number::F64(n) => out.extend_from_slice(format!("{n:?}").as_bytes()),
        }
    }
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn write(&self, out: &mut Vec<u8>) {
        (**self).write(out);
    }
    fn is_empty(&self) -> bool {
        ToJson::is_empty(*self)
    }
    fn value(&self) -> Value {
        (**self).value()
    }
}

impl<T: ToJson + ?Sized> ToJson for Box<T> {
    fn write(&self, out: &mut Vec<u8>) {
        (**self).write(out);
    }
    fn is_empty(&self) -> bool {
        ToJson::is_empty(&**self)
    }
    fn value(&self) -> Value {
        (**self).value()
    }
}

impl<'de, T: FromJson<'de>> FromJson<'de> for Box<T> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        T::read(r).map(Box::new)
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Some(value) => value.write(out),
            None => out.extend_from_slice(b"null"),
        }
    }
    fn is_empty(&self) -> bool {
        self.is_none()
    }
    fn value(&self) -> Value {
        self.as_ref().map_or(Value::Null, ToJson::value)
    }
}

impl<'de, T: FromJson<'de>> FromJson<'de> for Option<T> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        if r.peek() == b'n' && r.word("null") { Ok(None) } else { T::read(r).map(Some) }
    }
    fn missing(_: &str) -> Res<Self> {
        Ok(None)
    }
}

impl<T: ToJson> ToJson for [T] {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(b'[');
        for (at, value) in self.iter().enumerate() {
            if at > 0 {
                out.push(b',');
            }
            value.write(out);
        }
        out.push(b']');
    }
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
    fn value(&self) -> Value {
        Value::Array(self.iter().map(ToJson::value).collect())
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn write(&self, out: &mut Vec<u8>) {
        self.as_slice().write(out);
    }
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
    fn value(&self) -> Value {
        self.as_slice().value()
    }
}

impl<T: ToJson, const N: usize> ToJson for [T; N] {
    fn write(&self, out: &mut Vec<u8>) {
        self.as_slice().write(out);
    }
    fn value(&self) -> Value {
        self.as_slice().value()
    }
}

impl<'de, T: FromJson<'de>> FromJson<'de> for Vec<T> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        let mut found = Vec::new();
        let mut first = true;
        r.open(b'[')?;
        while r.more(b']', &mut first)? {
            found.push(T::read(r)?);
        }
        Ok(found)
    }
}

impl<A: ToJson, B: ToJson> ToJson for (A, B) {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(b'[');
        self.0.write(out);
        out.push(b',');
        self.1.write(out);
        out.push(b']');
    }
}

impl<'de, A: FromJson<'de>, B: FromJson<'de>> FromJson<'de> for (A, B) {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.open(b'[')?;
        let a = A::read(r)?;
        r.eat(b',', "expected `,`")?;
        let b = B::read(r)?;
        r.eat(b']', "expected `]`")?;
        r.depth -= 1;
        Ok((a, b))
    }
}

impl<T: ToJson> ToJson for Map<String, T> {
    fn write(&self, out: &mut Vec<u8>) {
        let mut before = b'{';
        for (name, value) in self {
            out.push(before);
            before = b',';
            write_str(out, name);
            out.push(b':');
            value.write(out);
        }
        write_end(out, before);
    }
    fn value(&self) -> Value {
        Value::Object(self.iter().map(|(name, value)| (name.clone(), value.value())).collect())
    }
}

impl ToJson for RawValue {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.0.as_bytes());
    }
}

impl<'de: 'a, 'a> FromJson<'de> for &'a RawValue {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        r.peek();
        let from = r.at;
        r.skip()?;
        Ok(RawValue::of(&r.text[from..r.at]))
    }
}

impl<'de> FromJson<'de> for Box<RawValue> {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        <&RawValue>::read(r).map(ToOwned::to_owned)
    }
}

impl ToJson for Value {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Value::Null => out.extend_from_slice(b"null"),
            Value::Bool(b) => b.write(out),
            Value::Number(n) => n.write(out),
            Value::String(text) => write_str(out, text),
            Value::Array(array) => array.write(out),
            Value::Object(object) => object.write(out),
            Value::Written(text) => text.write(out),
        }
    }
    fn value(&self) -> Value {
        self.clone()
    }
}

impl<'de> FromJson<'de> for Value {
    fn read(r: &mut Reader<'de>) -> Res<Self> {
        Ok(match r.peek() {
            b'"' => Value::String(String::read(r)?),
            b'{' => {
                let mut object = Map::new();
                let mut first = true;
                r.open(b'{')?;
                while r.more(b'}', &mut first)? {
                    let name = r.key()?.into_owned();
                    object.insert(name, Value::read(r)?);
                }
                Value::Object(object)
            }
            b'[' => Value::Array(Vec::read(r)?),
            b't' | b'f' => Value::Bool(r.bool()?),
            b'n' if r.word("null") => Value::Null,
            _ => Value::Number(r.number()?),
        })
    }
}

/// Panics if it is not UTF-8.
impl ToJson for std::path::PathBuf {
    fn write(&self, out: &mut Vec<u8>) {
        write_str(out, self.to_str().expect("only UTF-8 paths are written"));
    }
    fn value(&self) -> Value {
        Value::String(self.to_str().expect("only UTF-8 paths are written").to_owned())
    }
}
