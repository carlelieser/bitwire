use std::fmt;

/// Quotes no value, which is the person's, and names no path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigRefusal {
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
