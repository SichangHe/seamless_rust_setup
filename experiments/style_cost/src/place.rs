//! What `find` records and `apply` reads.
use serde::{Deserialize, Serialize};

/// Piece of a replacement: new text, or a byte range of the original file,
/// which is rendered with the chosen places inside it rewritten too.
#[derive(Clone, Serialize, Deserialize)]
pub enum Seg {
    Lit(String),
    Src(usize, usize),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Place {
    /// `file:line:column` of the whole chain.
    pub id: String,
    pub file: String,
    pub lo: usize,
    pub hi: usize,
    /// Last method of the chain.
    pub shape: String,
    /// Only compiled with `cfg(test)`.
    pub test: bool,
    /// The replacement, or why the place is left as it is.
    pub rewrite: Result<Vec<Seg>, String>,
}
