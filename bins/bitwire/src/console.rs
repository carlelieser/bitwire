//! Where results and errors go: results to stdout, errors to stderr.

use std::io::{self, Write};

use crate::failure::Failure;

pub struct Console<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

impl<'a> Console<'a> {
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self { out, err }
    }

    /// Writes a result; a stdout that takes no more, such as a closed
    /// pipe, is the caller's to report.
    pub fn result(&mut self, text: &str) -> io::Result<()> {
        if !text.is_empty() {
            writeln!(self.out, "{text}")?;
        }
        self.out.flush()
    }

    /// Errors go to stderr; one that cannot be written has nowhere left
    /// to go, and the exit status still tells it.
    pub fn failure(&mut self, failure: &Failure) {
        let _ = writeln!(self.err, "error: {}", failure.message);
        if let Some(hint) = &failure.hint {
            let _ = writeln!(self.err, "hint: {hint}");
        }
    }

    /// A line of `-v` detail, on stderr.
    pub fn note(&mut self, line: &str) {
        let _ = writeln!(self.err, "bitwire: {line}");
    }

    pub fn usage(&mut self, text: &str) {
        let _ = write!(self.err, "{text}");
    }
}
