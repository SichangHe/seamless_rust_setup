//! Name the fields in which 2 values differ, such as `size.width`.
trait Changes {
    fn changes(&self, new: &Self, path: &str, out: &mut Vec<String>);
}
impl Changes for u64 {
    fn changes(&self, new: &u64, path: &str, out: &mut Vec<String>) {
        if self != new {
            out.push(path.to_owned());
        }
    }
}
#[cfg(macro2code)]
impl<S: Struct> Changes for S {
    fn changes(&self, new: &S, path: &str, out: &mut Vec<String>) {
        for field in fields::<S>() {
            let inner = format!("{path}.{}", field.name);
            field.of(self).changes(field.of(new), &inner, out);
        }
    }
}

#[cfg_attr(macro2code, derive(Changes))]
struct Size {
    width: u64,
    height: u64,
}
