/// What a user writes by hand: an ordinary trait, with ordinary cases for simple types.
pub trait Json: Sized {
    fn write(&self, out: &mut String);
    fn read(r: &mut Reader) -> Res<Self>;
    /// A field that the text lacks.
    fn missing(r: &Reader, name: &str) -> Res<Self> {
        Err(r.fail(&format!("no field `{name}`")))
    }
}
impl Json for String {
    fn write(&self, out: &mut String) {
        json::write_str(out, self);
    }
    fn read(r: &mut Reader) -> Res<Self> {
        r.string()
    }
}
impl Json for u64 {
    fn write(&self, out: &mut String) {
        json::write_u64(out, *self);
    }
    fn read(r: &mut Reader) -> Res<Self> {
        r.u64()
    }
}
impl Json for i64 {
    fn write(&self, out: &mut String) {
        json::write_i64(out, *self);
    }
    fn read(r: &mut Reader) -> Res<Self> {
        r.i64()
    }
}
impl Json for bool {
    fn write(&self, out: &mut String) {
        json::write_bool(out, *self);
    }
    fn read(r: &mut Reader) -> Res<Self> {
        r.bool()
    }
}
impl<T: Json> Json for Option<T> {
    fn write(&self, out: &mut String) {
        match self {
            None => out.push_str("null"),
            Some(x) => x.write(out),
        }
    }
    fn read(r: &mut Reader) -> Res<Self> {
        if r.null() { Ok(None) } else { Ok(Some(T::read(r)?)) }
    }
    fn missing(_: &Reader, _: &str) -> Res<Self> {
        Ok(None)
    }
}
impl<T: Json> Json for Vec<T> {
    fn write(&self, out: &mut String) {
        out.push('[');
        let mut comma = false;
        for x in self {
            if comma {
                out.push(',');
            }
            comma = true;
            x.write(out);
        }
        out.push(']');
    }
    fn read(r: &mut Reader) -> Res<Self> {
        let mut items = Vec::new();
        let mut first = true;
        r.open(b'[')?;
        while r.more(b']', &mut first)? {
            items.push(T::read(r)?);
        }
        Ok(items)
    }
}
