//! A line for the processes' logs (ARCHITECTURE §12.2): its level, and its
//! text in two forms. The log file's form names a path of Bitwire's own as
//! [`OwnPath`](crate::own_path::OwnPath) writes it, with the home folder as
//! `~`; the form shown to a person at their own terminal keeps the whole path.

use std::fmt;

/// How much a line matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The process could not do what it was asked, such as start.
    Error,
    Warning,
    Notice,
    /// What the process is doing, such as where it listens.
    Info,
}

impl Level {
    /// The level as a log line writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Notice => "notice",
            Self::Info => "info",
        }
    }
}

/// One line a process logs.
pub trait LogLine {
    fn level(&self) -> Level;

    /// The text as the log file holds it.
    fn logged(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result;

    /// The text for a person at their own terminal; the log file's form
    /// unless the line names a path.
    fn shown(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.logged(out)
    }
}

/// A line's [`LogLine::logged`] form, to format.
pub struct Logged<'a>(pub &'a dyn LogLine);

impl fmt::Display for Logged<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.logged(out)
    }
}

/// A line's [`LogLine::shown`] form, to format.
pub struct Shown<'a>(pub &'a dyn LogLine);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.shown(out)
    }
}

/// A line of text that names no path, the same in both forms.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub level: Level,
    pub text: &'a str,
}

impl LogLine for Said<'_> {
    fn level(&self) -> Level {
        self.level
    }

    fn logged(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.text)
    }
}
