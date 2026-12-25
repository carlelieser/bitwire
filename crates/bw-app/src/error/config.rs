use std::fmt;

/// Why `config.toml` is refused: where in the file, when that is known,
/// and the key and the rule it breaks. It names no path, which the engine
/// writes as its line's destination does, and quotes no value, which is
/// the person's (A-123).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigRefusal {
    /// The line and column, from 1, where the key is written.
    pub at: Option<(usize, usize)>,
    pub message: String,
}

impl fmt::Display for ConfigRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("config.toml: ")?;
        if let Some((line, column)) = self.at {
            write!(formatter, "line {line}, column {column}: ")?;
        }
        formatter.write_str(&self.message)
    }
}
