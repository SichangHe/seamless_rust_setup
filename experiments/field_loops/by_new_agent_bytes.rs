// Compact binary format:
//   u8: one byte. u64: LEB128. String, Vec<T>: u64 length, then the items.
//   Option<T>: 0, or 1 then the value. Struct: its fields in order.
//   Enum: u64 variant position, then that variant's fields in order.
// Fields marked `bytes(skip)` are not written and are read as `Default::default()`.

/// Deepest allowed nesting of vectors, so that input cannot overflow the stack.
const MAX_DEPTH: u32 = 128;
/// A length above both this and the remaining input is damage. The allowance
/// is for items that take no bytes (a struct whose fields are all skipped).
const MAX_EMPTY_ITEMS: u64 = 1 << 16;

#[derive(Debug, PartialEq)]
pub enum Error {
    UnexpectedEnd,
    BadNumber,
    BadUtf8,
    BadTag(u64),
    BadLength(u64),
    TooDeep,
    TrailingBytes,
}

pub struct Input<'a> {
    bytes: &'a [u8],
    depth: u32,
}

impl<'a> Input<'a> {
    fn byte(&mut self) -> Result<u8, Error> {
        let (&first, rest) = self.bytes.split_first().ok_or(Error::UnexpectedEnd)?;
        self.bytes = rest;
        Ok(first)
    }

    fn take(&mut self, len: u64) -> Result<&'a [u8], Error> {
        let len = usize::try_from(len).map_err(|_| Error::BadLength(len))?;
        if len > self.bytes.len() {
            return Err(Error::UnexpectedEnd);
        }
        let (head, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        Ok(head)
    }
}

pub trait Write {
    fn write(&self, out: &mut Vec<u8>);
}

pub trait Read: Sized {
    fn read(input: &mut Input<'_>) -> Result<Self, Error>;
}

pub fn to_bytes<T: Write>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    value.write(&mut out);
    out
}

pub fn from_bytes<T: Read>(bytes: &[u8]) -> Result<T, Error> {
    let mut input = Input { bytes, depth: 0 };
    let value = T::read(&mut input)?;
    if input.bytes.is_empty() {
        Ok(value)
    } else {
        Err(Error::TrailingBytes)
    }
}

// Simple types.

impl Write for u8 {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(*self);
    }
}

impl Read for u8 {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        input.byte()
    }
}

impl Write for u64 {
    fn write(&self, out: &mut Vec<u8>) {
        let mut n = *self;
        while n >= 0x80 {
            out.push((n as u8) | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }
}

impl Read for u64 {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = input.byte()?;
            // The tenth byte may only hold the top bit.
            if shift == 63 && byte > 1 {
                return Err(Error::BadNumber);
            }
            n |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(Error::BadNumber)
    }
}

impl Write for String {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u64).write(out);
        out.extend_from_slice(self.as_bytes());
    }
}

impl Read for String {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        let len = u64::read(input)?;
        let bytes = input.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| Error::BadUtf8)
    }
}

impl<T: Write> Write for Vec<T> {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u64).write(out);
        for item in self {
            item.write(out);
        }
    }
}

impl<T: Read> Read for Vec<T> {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        let len = u64::read(input)?;
        if len > MAX_EMPTY_ITEMS && len > input.bytes.len() as u64 {
            return Err(Error::BadLength(len));
        }
        if input.depth >= MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        input.depth += 1;
        // No preallocation: `len` is not trusted.
        let mut items = Vec::new();
        for _ in 0..len {
            items.push(T::read(input)?);
        }
        input.depth -= 1;
        Ok(items)
    }
}

impl<T: Write> Write for Option<T> {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                value.write(out);
            }
        }
    }
}

impl<T: Read> Read for Option<T> {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        match input.byte()? {
            0 => Ok(None),
            1 => Ok(Some(T::read(input)?)),
            tag => Err(Error::BadTag(u64::from(tag))),
        }
    }
}

// All structs.

#[cfg(macro2code)]
impl<S: Struct> Write for S {
    fn write(&self, out: &mut Vec<u8>) {
        for field in fields::<S>() {
            if field.option("bytes", "skip").is_none() {
                field.of(self).write(out);
            }
        }
    }
}

#[cfg(macro2code)]
impl<S: Struct> Read for S {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        let mut found = slots::<S>();
        for field in fields::<S>() {
            found[field] = Some(if field.option("bytes", "skip").is_some() {
                Default::default()
            } else {
                Read::read(input)?
            });
        }
        Ok(found.build())
    }
}

// All enums.

#[cfg(macro2code)]
impl<E: Enum> Write for E {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            variant!(v) => {
                let mut tag = 0u64;
                for other in variants::<E>() {
                    if other.name == v.name {
                        break;
                    }
                    tag += 1;
                }
                tag.write(out);
                for field in fields(v) {
                    if field.option("bytes", "skip").is_none() {
                        field.of(v).write(out);
                    }
                }
            }
        }
    }
}

#[cfg(macro2code)]
impl<E: Enum> Read for E {
    fn read(input: &mut Input<'_>) -> Result<Self, Error> {
        let tag = u64::read(input)?;
        let mut position = 0u64;
        for v in variants::<E>() {
            if tag == position {
                let mut found = slots(v);
                for field in fields(v) {
                    found[field] = Some(if field.option("bytes", "skip").is_some() {
                        Default::default()
                    } else {
                        Read::read(input)?
                    });
                }
                return Ok(found.build());
            }
            position += 1;
        }
        Err(Error::BadTag(tag))
    }
}

// Example types. Every field type needs `Default`, because the `Default::default()`
// branch must compile for every field, skipped or not.

#[cfg_attr(macro2code, derive(Write, Read))]
#[derive(Debug, Default, PartialEq)]
struct Id(u64);

#[cfg_attr(macro2code, derive(Write, Read))]
#[derive(Debug, Default, PartialEq)]
enum Color {
    #[default]
    Red,
    Green,
    Blue,
}

#[cfg_attr(macro2code, derive(Write, Read))]
#[derive(Debug, Default, PartialEq)]
struct Player {
    id: Id,
    name: String,
    level: u8,
    color: Color,
    scores: Vec<u64>,
    nickname: Option<String>,
    #[cfg_attr(macro2code, bytes(skip))]
    cached_rank: u64,
}

#[cfg_attr(macro2code, derive(Write, Read))]
#[derive(Debug, Default, PartialEq)]
enum Command {
    #[default]
    Quit,
    Say(String, u8),
    Join {
        player: Player,
        room: Option<Id>,
        #[cfg_attr(macro2code, bytes(skip))]
        attempts: u8,
    },
}

fn main() {
    let commands = vec![
        Command::Quit,
        Command::Say("hello".to_string(), 3),
        Command::Join {
            player: Player {
                id: Id(300),
                name: "Ada".to_string(),
                level: 7,
                color: Color::Blue,
                scores: vec![1, u64::MAX],
                nickname: None,
                cached_rank: 0,
            },
            room: Some(Id(2)),
            attempts: 0,
        },
    ];

    let bytes = to_bytes(&commands);
    println!("{} bytes: {:?}", bytes.len(), bytes);
    assert_eq!(from_bytes::<Vec<Command>>(&bytes).as_ref(), Ok(&commands));

    // Every truncation is an error, and no single damaged byte causes a panic.
    for end in 0..bytes.len() {
        assert!(from_bytes::<Vec<Command>>(&bytes[..end]).is_err());
    }
    for at in 0..bytes.len() {
        for value in 0..=255 {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let _ = from_bytes::<Vec<Command>>(&damaged);
        }
    }
    println!("round trip and damage checks passed");
}
