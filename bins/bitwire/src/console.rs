//! Where results and errors go: results to stdout, errors to stderr.

use std::io::{self, IsTerminal, Write};

use crate::failure::Failure;

/// What a command prints: its result on stdout, and a line on stderr that
/// says what an empty result means.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    pub out: String,
    pub notice: Option<String>,
}

impl From<String> for Printed {
    fn from(out: String) -> Self {
        Self { out, notice: None }
    }
}

/// What the standard output is, for the commands that lay out columns or
/// color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terminal {
    /// The characters a line holds, when stdout is a terminal; `None` when
    /// it is piped or redirected.
    pub width: Option<usize>,
    /// `NO_COLOR` is set and not empty.
    pub has_no_color: bool,
}

const FALLBACK_WIDTH: usize = 80;

impl Terminal {
    pub fn detect() -> Self {
        let is_terminal = io::stdout().is_terminal();
        let has_no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        Self {
            width: is_terminal.then(columns),
            has_no_color,
        }
    }
}

#[cfg(unix)]
fn asked_columns() -> Option<usize> {
    let size = rustix::termios::tcgetwinsize(rustix::stdio::stdout()).ok()?;
    Some(usize::from(size.ws_col))
}

#[cfg(not(unix))]
fn asked_columns() -> Option<usize> {
    None
}

fn columns() -> usize {
    let from_variable = || std::env::var("COLUMNS").ok()?.parse().ok();
    let width = asked_columns().or_else(from_variable);
    width.filter(|width| *width > 0).unwrap_or(FALLBACK_WIDTH)
}

pub struct Console<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    terminal: Terminal,
}

impl<'a> Console<'a> {
    /// A console whose stdout is piped.
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self {
            out,
            err,
            terminal: Terminal::default(),
        }
    }

    #[must_use]
    pub fn with_terminal(self, terminal: Terminal) -> Self {
        Self { terminal, ..self }
    }

    pub fn terminal(&self) -> Terminal {
        self.terminal
    }

    /// A line on stderr that is no error, as `No downloads.`.
    pub fn notice(&mut self, line: &str) {
        let _ = writeln!(self.err, "{line}");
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
