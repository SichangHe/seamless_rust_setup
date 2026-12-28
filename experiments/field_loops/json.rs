//! JSON. By hand: `trait Json` with `u64`, `String`, `Option<T>`, `Vec<T>` as in `../plain_json/trait.rs`.
#[cfg(macro2code)]
impl<S: Struct> Json for S {
    fn write(&self, out: &mut String) {
        let mut before = '{';
        for field in fields::<S>() {
            out.push(before);
            before = ',';
            write_str(out, field.option("json", "name").unwrap_or(field.name));
            out.push(':');
            field.of(self).write(out);
        }
        if before == '{' {
            out.push('{');
        }
        out.push('}');
    }
    fn read(r: &mut Reader) -> Res<S> {
        let mut found = slots::<S>();
        let mut first = true;
        r.open(b'{')?;
        'keys: while r.more(b'}', &mut first)? {
            let key = r.key()?;
            for field in fields::<S>() {
                if key == field.option("json", "name").unwrap_or(field.name) {
                    found[field] = Some(Json::read(r)?);
                    continue 'keys;
                }
            }
            r.skip()?;
        }
        for field in fields::<S>() {
            if found[field].is_none() {
                found[field] = Some(Json::missing(r, field.name)?);
            }
        }
        Ok(found.build())
    }
}

#[cfg_attr(macro2code, derive(Json))]
struct Server {
    host: String,
    #[cfg_attr(macro2code, json(name = "portNumber"))]
    port: Option<u64>,
}
