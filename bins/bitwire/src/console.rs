use std::io::{self, BufRead, IsTerminal, Write};

use crate::failure::Failure;
use crate::home::Home;
use crate::keys::{self, KeySource, SystemKeys};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    pub out: String,
    pub errors: Vec<Failure>,
    pub notice: Option<String>,
    pub code: u8,
    /// Told last, after `out` was done.
    pub ended: Option<Failure>,
}

impl Printed {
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terminal {
    /// `None` when stdout is piped or redirected.
    pub width: Option<usize>,
    pub has_no_color: bool,
}

const FALLBACK_WIDTH: usize = 80;

/// A person can be asked only when both stdin and stderr are terminals, as the
/// question goes to one and the answer comes from the other.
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
    /// The system's random source when none.
    keys: Option<&'a mut dyn KeySource>,
    /// This machine's when none.
    home: Option<Home>,
}

impl<'a> Console<'a> {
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

    #[must_use]
    pub fn with_answers(self, answers: &'a mut dyn BufRead) -> Self {
        Self {
            answers: Some(answers),
            ..self
        }
    }

    #[must_use]
    pub fn asking(self, terminals: Terminals, answers: &'a mut dyn BufRead) -> Self {
        if terminals.can_ask() {
            self.with_answers(answers)
        } else {
            self
        }
    }

    pub fn can_ask(&self) -> bool {
        self.answers.is_some()
    }

    /// Only `y` and `yes`, in either case, say yes, and a closed input says no.
    pub fn ask(&mut self, question: &str) -> io::Result<bool> {
        write!(self.err, "{question} [y/N] ")?;
        self.err.flush()?;
        let mut line = String::new();
        if let Some(answers) = self.answers.as_mut() {
            answers.read_line(&mut line)?;
        }
        Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
    }

    /// One of the choices, each printed with its first letter in brackets,
    /// `[s]kip`; the answer is the choice's place among them, and anything
    /// else, a closed input included, takes the first.
    pub fn choose(&mut self, question: &str, choices: &[&str]) -> io::Result<usize> {
        write!(self.err, "{question} ")?;
        let shown: Vec<String> = choices.iter().map(|label| marked(label)).collect();
        write!(self.err, "{} ", shown.join(" / "))?;
        self.err.flush()?;
        let mut line = String::new();
        if let Some(answers) = self.answers.as_mut() {
            answers.read_line(&mut line)?;
        }
        let typed = line
            .trim()
            .chars()
            .next()
            .map(|letter| letter.to_ascii_lowercase());
        let found = typed.and_then(|letter| choices.iter().position(|label| label.starts_with(letter)));
        Ok(found.unwrap_or(0))
    }

    #[must_use]
    pub fn with_keys(self, keys: &'a mut dyn KeySource) -> Self {
        Self {
            keys: Some(keys),
            ..self
        }
    }

    #[must_use]
    pub fn with_home(self, home: Home) -> Self {
        Self {
            home: Some(home),
            ..self
        }
    }

    pub fn home(&self) -> Home {
        self.home.clone().unwrap_or_else(Home::system)
    }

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

    pub fn notice(&mut self, line: &str) {
        let _ = writeln!(self.err, "{line}");
    }

    /// A progress line, exactly as `get` and `watch` draw them, carriage
    /// returns and escapes included; a stderr that takes no more is the
    /// caller's to report.
    pub fn progress(&mut self, text: &str) -> io::Result<()> {
        write!(self.err, "{text}")?;
        self.err.flush()
    }

    /// A stdout that takes no more, such as a closed pipe, is the caller's to report.
    pub fn result(&mut self, text: &str) -> io::Result<()> {
        if !text.is_empty() {
            writeln!(self.out, "{text}")?;
        }
        self.out.flush()
    }

    /// An error that cannot be written has nowhere left to go; the exit status
    /// still tells it.
    pub fn failure(&mut self, failure: &Failure) {
        let _ = writeln!(self.err, "error: {}", failure.message);
        if let Some(hint) = &failure.hint {
            let _ = writeln!(self.err, "hint: {hint}");
        }
    }

    pub fn warning(&mut self, line: &str, hint: &str) {
        let _ = writeln!(self.err, "warning: {line}");
        let _ = writeln!(self.err, "hint: {hint}");
    }

    pub fn note(&mut self, line: &str) {
        let _ = writeln!(self.err, "bitwire: {line}");
    }

    pub fn usage(&mut self, text: &str) {
        let _ = write!(self.err, "{text}");
    }
}

/// `[s]kip`: a label's first letter in brackets, the rest after it.
fn marked(label: &str) -> String {
    let mut chars = label.chars();
    let first = chars.next();
    let rest: String = chars.collect();
    match first {
        Some(first) => format!("[{first}]{rest}"),
        None => rest,
    }
}
