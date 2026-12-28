// One field's value, as the text to the right of `=`.
pub trait Value: Sized {
    fn parse(text: &str) -> Result<Self, String>;
    /// `None` means: write no line.
    fn show(&self) -> Option<String>;
    /// The value when the line is missing and there is no default.
    fn missing() -> Option<Self> {
        None
    }
}

impl Value for String {
    fn parse(text: &str) -> Result<Self, String> {
        Ok(text.to_string())
    }
    fn show(&self) -> Option<String> {
        Some(self.clone())
    }
}

impl Value for u32 {
    fn parse(text: &str) -> Result<Self, String> {
        text.parse().map_err(|_| format!("`{text}` is not a u32"))
    }
    fn show(&self) -> Option<String> {
        Some(self.to_string())
    }
}

impl Value for bool {
    fn parse(text: &str) -> Result<Self, String> {
        text.parse()
            .map_err(|_| format!("`{text}` is not true or false"))
    }
    fn show(&self) -> Option<String> {
        Some(self.to_string())
    }
}

impl<T: Value> Value for Option<T> {
    fn parse(text: &str) -> Result<Self, String> {
        T::parse(text).map(Some)
    }
    fn show(&self) -> Option<String> {
        self.as_ref().and_then(T::show)
    }
    fn missing() -> Option<Self> {
        Some(None)
    }
}

// All enums without data.
#[cfg(macro2code)]
impl<E: Enum> Value for E {
    fn parse(text: &str) -> Result<Self, String> {
        for v in variants::<E>() {
            if text == v.name.to_lowercase() {
                return Ok(slots(v).build());
            }
        }
        Err(format!("unknown value `{text}`"))
    }
    fn show(&self) -> Option<String> {
        match self {
            variant!(v) => Some(v.name.to_lowercase()),
        }
    }
}

/// Splits the text into (line number, key, value). Blank lines are skipped.
fn entries(text: &str) -> Result<Vec<(usize, &str, &str)>, String> {
    let mut out: Vec<(usize, &str, &str)> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if line.trim().is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("line {n}: expected `key = value`"))?;
        let key = key.trim();
        if out.iter().any(|e| e.1 == key) {
            return Err(format!("line {n}: key `{key}` appears twice"));
        }
        out.push((n, key, value.trim()));
    }
    Ok(out)
}

pub trait Settings: Sized {
    fn from_text(text: &str) -> Result<Self, String>;
    fn to_text(&self) -> String;
}

// All structs. Field options: conf(key = "..."), conf(default = "...").
#[cfg(macro2code)]
impl<S: Struct> Settings for S {
    fn from_text(text: &str) -> Result<Self, String> {
        let entries = entries(text)?;
        for &(n, key, _) in &entries {
            let mut known = false;
            for field in fields::<S>() {
                known |= key == field.option("conf", "key").unwrap_or(field.name);
            }
            if !known {
                return Err(format!("line {n}: unknown key `{key}`"));
            }
        }
        let mut found = slots::<S>();
        for field in fields::<S>() {
            let name = field.option("conf", "key").unwrap_or(field.name);
            found[field] = Some(match entries.iter().find(|e| e.1 == name) {
                Some(&(n, _, value)) => {
                    <field::Type as Value>::parse(value).map_err(|e| format!("line {n}: {e}"))?
                }
                None => match field.option("conf", "default") {
                    Some(d) => <field::Type as Value>::parse(d)
                        .map_err(|e| format!("default of `{name}`: {e}"))?,
                    None => <field::Type as Value>::missing()
                        .ok_or_else(|| format!("missing key `{name}`"))?,
                },
            });
        }
        Ok(found.build())
    }

    fn to_text(&self) -> String {
        let mut out = String::new();
        for field in fields::<S>() {
            if let Some(value) = field.of(self).show() {
                out.push_str(field.option("conf", "key").unwrap_or(field.name));
                out.push_str(" = ");
                out.push_str(&value);
                out.push('\n');
            }
        }
        out
    }
}

#[derive(Debug)]
#[cfg_attr(macro2code, derive(Value))]
enum Level {
    Error,
    Info,
    Debug,
}

#[derive(Debug)]
#[cfg_attr(macro2code, derive(Settings))]
struct Server {
    host: String,
    #[cfg_attr(macro2code, conf(key = "listen-port", default = "8080"))]
    port: u32,
    verbose: bool,
    motd: Option<String>,
}

#[derive(Debug)]
#[cfg_attr(macro2code, derive(Settings))]
struct Log {
    #[cfg_attr(macro2code, conf(default = "info"))]
    level: Level,
    max_files: Option<u32>,
}

fn demo<T: Settings + std::fmt::Debug>(text: &str) {
    match T::from_text(text) {
        Ok(value) => print!("{value:?}\n{}", value.to_text()),
        Err(e) => println!("error: {e}"),
    }
}

fn main() {
    demo::<Server>("host = example.org\nverbose = true\n");
    demo::<Server>("host = a\nlisten-port = many\nverbose = true\n");
    demo::<Server>("verbose = false\n");
    demo::<Log>("level = debug\nmax_files = 3\n");
    demo::<Log>("");
}
