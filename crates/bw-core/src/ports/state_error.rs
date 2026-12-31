use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateErrorKind {
    MissingParent,
    Taken,
    NewerSchema,
    MigrationFailed,
    /// Migrating would leave a change out without saying so.
    SchemaGap,
    Corrupt,
    /// `job.list` decodes cursors in its own order, so meeting this is an engine bug.
    InvalidQuery,
    /// No stored text names it exactly, so nothing of the commit is written.
    PathNotUnicode,
    NoSpace,
    Io,
}

impl StateErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::MissingParent => "missing_parent",
            Self::NewerSchema => "newer_schema",
            Self::MigrationFailed => "migration_failed",
            Self::SchemaGap => "schema_gap",
            Self::Corrupt => "corrupt",
            Self::InvalidQuery => "invalid_query",
            Self::Taken => "taken",
            Self::PathNotUnicode => "path_not_unicode",
            Self::NoSpace => "no_space",
            Self::Io => "io",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateError {
    pub kind: StateErrorKind,
    pub message: String,
}

impl StateError {
    pub fn new(kind: StateErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for StateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "state store error ({}): {}",
            self.kind.name(),
            self.message
        )
    }
}

impl std::error::Error for StateError {}
