//! Where results and errors go: results to stdout, errors to stderr.

use std::io::{self, BufRead, IsTerminal, Write};

use crate::failure::Failure;
use crate::home::Home;
use crate::keys::{self, KeySource, SystemKeys};

/// What a command prints: its result on stdout, the `error:` lines of the
/// inputs that failed, and a line on stderr that says what an empty result
/// means or how many inputs went through. `code` is the exit status.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    pub out: String,
    /// Each printed as `error:` and its `hint:`.
    pub errors: Vec<Failure>,
    pub notice: Option<String>,
    pub code: u8,
    /// A failure that ended the command after `out` was done, told last.
    pub ended: Option<Failure>,
}

impl Printed {
    /// What was printed so far, then `failure`, which ends the command.
    #[must_use]
    pub fn ended_by(self, failure: Failure) -> Self {
        Self {
            code: failure.code,
            ended: Some(failure),
            ..self
        }
    }
}

impl From<String> for Printed {
    fn from(out: String) -> Self {
        Self {
            out,
            ..Self::default()
        }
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

/// Whether stdin and stderr are terminals: a person can be asked only
/// when both are, as the question goes to one and the answer comes from
/// the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terminals {
    pub is_stdin: bool,
    pub is_stderr: bool,
}

impl Terminals {
    pub fn detect() -> Self {
        Self {
            is_stdin: io::stdin().is_terminal(),
            is_stderr: io::stderr().is_terminal(),
        }
    }

    fn can_ask(self) -> bool {
        self.is_stdin && self.is_stderr
    }
}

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
    answers: Option<&'a mut dyn BufRead>,
    /// Where add keys come from; the system's random source when none.
    keys: Option<&'a mut dyn KeySource>,
    /// Where the home folder is; this machine's when none.
    home: Option<Home>,
}

impl<'a> Console<'a> {
    /// A console whose stdout is piped.
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self {
            out,
            err,
            terminal: Terminal::default(),
            answers: None,
            keys: None,
            home: None,
        }
    }

    /// A console on a terminal: `answers` is what the person types.
    #[must_use]
    pub fn with_answers(self, answers: &'a mut dyn BufRead) -> Self {
        Self {
            answers: Some(answers),
            ..self
        }
    }

    /// A console that asks on `answers`, what the person types, when
    /// `terminals` says one is there to answer.
    #[must_use]
    pub fn asking(self, terminals: Terminals, answers: &'a mut dyn BufRead) -> Self {
        if terminals.can_ask() {
            self.with_answers(answers)
        } else {
            self
        }
    }

    /// A person is there to answer a question.
    pub fn can_ask(&self) -> bool {
        self.answers.is_some()
    }

    /// Asks `question` on stderr; only `y` and `yes`, in either case, say
    /// yes, and a closed input says no.
    pub fn ask(&mut self, question: &str) -> io::Result<bool> {
        write!(self.err, "{question} [y/N] ")?;
        self.err.flush()?;
        let mut line = String::new();
        if let Some(answers) = self.answers.as_mut() {
            answers.read_line(&mut line)?;
        }
        Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
    }

    /// A console whose add keys come from `keys`.
    #[must_use]
    pub fn with_keys(self, keys: &'a mut dyn KeySource) -> Self {
        Self {
            keys: Some(keys),
            ..self
        }
    }

    /// A console whose home folder is `home`.
    #[must_use]
    pub fn with_home(self, home: Home) -> Self {
        Self {
            home: Some(home),
            ..self
        }
    }

    /// The home folder lines write as `~`.
    pub fn home(&self) -> Home {
        self.home.clone().unwrap_or_else(Home::system)
    }

    /// `count` add keys, one for each row an add sends.
    pub fn add_keys(&mut self, count: usize) -> Result<Vec<String>, Failure> {
        match self.keys.as_deref_mut() {
            Some(source) => keys::keys(source, count),
            None => keys::keys(&mut SystemKeys, count),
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

    /// A `warning:` line on stderr, and the `hint:` that says what to do.
    pub fn warning(&mut self, line: &str, hint: &str) {
        let _ = writeln!(self.err, "warning: {line}");
        let _ = writeln!(self.err, "hint: {hint}");
    }

    /// A line of `-v` detail, on stderr.
    pub fn note(&mut self, line: &str) {
        let _ = writeln!(self.err, "bitwire: {line}");
    }

    pub fn usage(&mut self, text: &str) {
        let _ = write!(self.err, "{text}");
    }
}
