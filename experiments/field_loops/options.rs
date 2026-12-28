//! Command-line options such as `--port 80 --verbose`, with help from the doc comments.
trait Value: Sized {
    const NEEDS_TEXT: bool = true;
    fn parse(text: &str) -> Result<Self, String>;
    fn absent(name: &str) -> Result<Self, String> {
        Err(format!("--{name} is required"))
    }
}
impl Value for u16 {
    fn parse(text: &str) -> Result<Self, String> {
        text.parse().map_err(|e| format!("`{text}`: {e}"))
    }
}
impl Value for bool {
    const NEEDS_TEXT: bool = false;
    fn parse(_: &str) -> Result<Self, String> {
        Ok(true)
    }
    fn absent(_: &str) -> Result<Self, String> {
        Ok(false)
    }
}

trait Options: Sized {
    fn from_args(args: &mut dyn Iterator<Item = String>) -> Result<Self, String>;
    fn help() -> String;
}
#[cfg(macro2code)]
impl<S: Struct> Options for S {
    fn from_args(args: &mut dyn Iterator<Item = String>) -> Result<S, String> {
        let mut found = slots::<S>();
        'args: while let Some(arg) = args.next() {
            for field in fields::<S>() {
                if arg.strip_prefix("--") == Some(field.name) {
                    let text = if <field::Type as Value>::NEEDS_TEXT {
                        args.next().ok_or(format!("{arg} needs a value"))?
                    } else {
                        String::new()
                    };
                    found[field] = Some(Value::parse(&text)?);
                    continue 'args;
                }
            }
            return Err(format!("unknown option {arg}\n{}", S::help()));
        }
        for field in fields::<S>() {
            if found[field].is_none() {
                found[field] = Some(Value::absent(field.name)?);
            }
        }
        Ok(found.build())
    }
    fn help() -> String {
        let mut help = S::DOC.to_owned();
        for field in fields::<S>() {
            help.push_str(&format!("\n  --{}  {}", field.name, field.doc));
        }
        help
    }
}

/// Serve a folder.
#[cfg_attr(macro2code, derive(Options))]
struct Serve {
    /// port to listen on
    port: u16,
    /// print each request
    verbose: bool,
}
