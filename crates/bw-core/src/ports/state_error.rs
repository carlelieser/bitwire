//! How a [`StatePort`](super::StatePort) call failed.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateErrorKind {
    /// A write refers to a queue, job, or resource that does not exist, or
    /// deletes a queue that jobs are still in.
    MissingParent,
    /// A write gives a record a value only one may hold, which another
    /// holds, such as a job's add key.
    Taken,
    /// The database was written by a newer engine.
    NewerSchema,
    /// The database's applied migrations, or this engine's, skip a
    /// version, so migrating would leave a change out without saying so.
    SchemaGap,
    /// A stored value no longer decodes; the store is damaged.
    Corrupt,
    /// A read no store can answer: a page after a cursor of another order.
    /// `job.list` decodes a cursor in the order it reads, so this never
    /// answers a client; met, it is the engine's bug and reported as one.
    InvalidQuery,
    /// A write holds a path that is not valid Unicode, which no stored
    /// text names exactly, so nothing of the commit is written (#598).
    PathNotUnicode,
    /// The disk under the store is full (SQLite's `SQLITE_FULL`).
    NoSpace,
    Io,
}

impl StateErrorKind {
    /// The kind as text a person reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::MissingParent => "missing_parent",
            Self::NewerSchema => "newer_schema",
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
