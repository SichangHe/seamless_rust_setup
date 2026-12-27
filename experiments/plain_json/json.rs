//! JSON building blocks compiled once: no generics, no traits. Generated code for each type calls these.
pub type Res<T> = Result<T, String>;

pub fn write_str(out: &mut String, s: &str) {
    out.push('"');
    let mut from = 0;
    for (at, b) in s.bytes().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        out.push_str(&s[from..at]);
        from = at + 1;
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            _ => {
                out.push_str("\\u00");
                out.push(char::from(b"0123456789abcdef"[usize::from(b >> 4)]));
                out.push(char::from(b"0123456789abcdef"[usize::from(b & 15)]));
            }
        }
    }
    out.push_str(&s[from..]);
    out.push('"');
}
pub fn write_u64(out: &mut String, mut n: u64) {
    let mut digits = [0u8; 20];
    let mut at = 20;
    loop {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for d in &digits[at..] {
        out.push(char::from(*d));
    }
}
pub fn write_i64(out: &mut String, n: i64) {
    if n < 0 {
        out.push('-');
    }
    write_u64(out, n.unsigned_abs());
}
pub fn write_bool(out: &mut String, b: bool) {
    out.push_str(if b { "true" } else { "false" });
}

pub struct Reader<'a> {
    text: &'a str,
    at: usize,
}
impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }
    #[cold]
    pub fn fail(&self, why: &str) -> String {
        format!("{why} at byte {}", self.at)
    }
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
    fn eat(&mut self, b: u8, why: &str) -> Res<()> {
        if self.peek() != b {
            return Err(self.fail(why));
        }
        self.at += 1;
        Ok(())
    }
    pub fn end(&mut self) -> Res<()> {
        self.peek();
        if self.at == self.text.len() { Ok(()) } else { Err(self.fail("trailing text")) }
    }
    pub fn open(&mut self, b: u8) -> Res<()> {
        self.eat(b, "wrong type")
    }
    /// Whether another element follows; eats the comma or the closing `close`.
    pub fn more(&mut self, close: u8, first: &mut bool) -> Res<bool> {
        if self.peek() == close {
            self.at += 1;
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
    pub fn key(&mut self) -> Res<std::borrow::Cow<'a, str>> {
        let key = self.cow()?;
        self.eat(b':', "expected `:`")?;
        Ok(key)
    }
    pub fn null(&mut self) -> bool {
        self.peek();
        let is = self.text.as_bytes()[self.at..].starts_with(b"null");
        if is {
            self.at += 4;
        }
        is
    }
    pub fn bool(&mut self) -> Res<bool> {
        self.peek();
        let rest = &self.text.as_bytes()[self.at..];
        if rest.starts_with(b"true") {
            self.at += 4;
            Ok(true)
        } else if rest.starts_with(b"false") {
            self.at += 5;
            Ok(false)
        } else {
            Err(self.fail("expected a boolean"))
        }
    }
    pub fn u64(&mut self) -> Res<u64> {
        self.peek();
        let bytes = self.text.as_bytes();
        let start = self.at;
        let mut n = 0u64;
        while let Some(d) = bytes.get(self.at).map(|b| b.wrapping_sub(b'0')).filter(|d| *d < 10) {
            n = n
                .checked_mul(10)
                .and_then(|n| n.checked_add(u64::from(d)))
                .ok_or_else(|| self.fail("number too large"))?;
            self.at += 1;
        }
        let leading_zero = self.at > start + 1 && bytes[start] == b'0';
        if self.at == start || leading_zero || matches!(bytes.get(self.at), Some(b'.' | b'e' | b'E')) {
            return Err(self.fail("expected an integer"));
        }
        Ok(n)
    }
    pub fn i64(&mut self) -> Res<i64> {
        let negative = self.peek() == b'-';
        self.at += usize::from(negative);
        let n = self.u64()?;
        let n = if negative { 0i64.checked_sub_unsigned(n) } else { i64::try_from(n).ok() };
        n.ok_or_else(|| self.fail("number too large"))
    }
    pub fn string(&mut self) -> Res<String> {
        Ok(self.cow()?.into_owned())
    }
    fn cow(&mut self) -> Res<std::borrow::Cow<'a, str>> {
        self.eat(b'"', "expected a string")?;
        let bytes = self.text.as_bytes();
        let start = self.at;
        while let Some(b) = bytes.get(self.at) {
            match b {
                b'"' => {
                    self.at += 1;
                    return Ok(self.text[start..self.at - 1].into());
                }
                b'\\' => return self.escaped(start).map(Into::into),
                0..0x20 => break,
                _ => self.at += 1,
            }
        }
        Err(self.fail("unfinished string"))
    }
    fn escaped(&mut self, start: usize) -> Res<String> {
        let bytes = self.text.as_bytes();
        let mut out = self.text[start..self.at].to_owned();
        loop {
            let from = self.at;
            while bytes.get(self.at).is_some_and(|b| *b >= 0x20 && *b != b'"' && *b != b'\\') {
                self.at += 1;
            }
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
        let digits = self.text.get(self.at..self.at + 4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        let n = digits.and_then(|d| u32::from_str_radix(d, 16).ok()).ok_or_else(|| self.fail("bad escape"))?;
        self.at += 4;
        Ok(n)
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
    /// Over a value of an unknown field.
    pub fn skip(&mut self) -> Res<()> {
        let mut first = true;
        match self.peek() {
            b'"' => self.cow().map(drop),
            b'{' => {
                self.at += 1;
                while self.more(b'}', &mut first)? {
                    self.key()?;
                    self.skip()?;
                }
                Ok(())
            }
            b'[' => {
                self.at += 1;
                while self.more(b']', &mut first)? {
                    self.skip()?;
                }
                Ok(())
            }
            b't' | b'f' => self.bool().map(drop),
            b'n' if self.null() => Ok(()),
            b'-' | b'0'..=b'9' => {
                while matches!(self.text.as_bytes().get(self.at), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.at += 1;
                }
                Ok(())
            }
            _ => Err(self.fail("expected a value")),
        }
    }
}
