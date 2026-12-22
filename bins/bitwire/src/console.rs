//! Where results and errors go: results to stdout, errors to stderr.

use std::io::Write;

use crate::failure::Failure;

pub struct Console<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

impl<'a> Console<'a> {
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self { out, err }
    }

    pub fn result(&mut self, text: &str) {
        if !text.is_empty() {
            let _ = writeln!(self.out, "{text}");
        }
    }

    pub fn failure(&mut self, failure: &Failure) {
        let _ = writeln!(self.err, "error: {}", failure.message);
        if let Some(hint) = &failure.hint {
            let _ = writeln!(self.err, "hint: {hint}");
        }
    }

    pub fn usage(&mut self, text: &str) {
        let _ = write!(self.err, "{text}");
    }
}
