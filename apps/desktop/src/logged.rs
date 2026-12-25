//! The shell's own lines on stderr (FEATURES F-7.3): what failed, and why
//! by kind only. An error's text can name a job, a file, or a folder, and
//! a notification's is a job's name, so neither ever goes here.

use std::io::{self, Write};
use std::sync::{Mutex, PoisonError};

use bw_core::api::ErrorKind;

use crate::activation::Line;
use crate::call_failure::CallFailure;

/// Why something failed, as a log line gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The engine refused, by its error's kind; none for a code it does not know.
    Engine(Option<ErrorKind>),
    /// The disk or the connection failed, by the error's kind.
    Io(io::ErrorKind),
    /// The system answered with this code, as its documentation writes it.
    #[cfg(windows)]
    Code(u32),
    /// The shell's own words for it.
    Said(&'static str),
}

impl From<&CallFailure> for Why {
    fn from(failure: &CallFailure) -> Self {
        match failure {
            CallFailure::Engine { error } => Self::Engine(error.kind()),
            CallFailure::NotConnected => Self::Said("not connected"),
            CallFailure::Closed { .. } => Self::Said("the connection closed"),
            CallFailure::BadReply { .. } => Self::Said("a reply that made no sense"),
            CallFailure::TooLarge { .. } => Self::Said("a call too large to send"),
        }
    }
}

impl From<&io::Error> for Why {
    fn from(error: &io::Error) -> Self {
        Self::Io(error.kind())
    }
}

/// Where the lines go instead of stderr, once a test asks.
static WRITTEN_TO: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);

/// Sends every later line to `writer` instead of stderr, so a test reads
/// what the shell's own sites write. The log file sink's writer takes this
/// place when it is built.
pub fn write_to(writer: Box<dyn Write + Send>) {
    *WRITTEN_TO.lock().unwrap_or_else(PoisonError::into_inner) = Some(writer);
}

/// Writes that `what` failed, and why.
pub fn failed(what: &'static str, why: Why) {
    write(&line(what, Some(why)));
}

/// Writes `what`, which needs no why.
pub fn said(what: &'static str) {
    write(&line(what, None));
}

/// Writes `what` with a count, the only value it carries.
pub fn counted(what: &'static str, count: usize) {
    write(&format!("bitwire: {what}: {count}"));
}

/// Writes how many links of `list` name files not on this computer's own
/// drives and were left out (P-160): the count only, never a name or a path.
pub fn left_out_links(list: &'static str, count: usize) {
    write(&format!(
        "bitwire: left out of {list}: {count} links to files not on this computer's own drives"
    ));
}

/// Writes a line about a window, which only the activation code builds,
/// from the shell's own window names, trigger names, and fixed words.
pub fn window_line(line: &Line) {
    write(&format!("bitwire: {line}"));
}

// The one place the shell's lines reach stderr; `xtask check-layers`
// refuses a direct write anywhere else in the shell (#296).
#[allow(clippy::print_stderr)]
fn write(line: &str) {
    let mut written_to = WRITTEN_TO.lock().unwrap_or_else(PoisonError::into_inner);
    match written_to.as_mut() {
        // A line that cannot be written has nowhere else to go.
        Some(writer) => drop(writeln!(writer, "{line}")),
        None => eprintln!("{line}"),
    }
}

fn line(what: &'static str, why: Option<Why>) -> String {
    match why {
        None => format!("bitwire: {what}"),
        Some(why) => format!("bitwire: {what} ({})", why.name()),
    }
}

impl Why {
    fn name(self) -> String {
        match self {
            Self::Engine(Some(kind)) => kind.name().to_owned(),
            Self::Engine(None) => "an engine error of no known kind".to_owned(),
            Self::Io(kind) => kind.to_string(),
            #[cfg(windows)]
            Self::Code(code) => format!("code {code:#x}"),
            Self::Said(words) => words.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use bw_core::api::{ErrorKind, RpcError};

    use super::{Why, line};
    use crate::call_failure::CallFailure;

    const SENTINEL: &str = "S3NT1NEL";

    fn refused(kind: ErrorKind) -> CallFailure {
        let message = format!("a file named {SENTINEL}.iso already exists in this folder");
        CallFailure::Engine {
            error: RpcError::new(kind, message),
        }
    }

    #[test]
    fn an_engine_refusal_is_written_by_its_kind_without_its_message() {
        for (kind, name) in [
            (ErrorKind::InvalidInput, "invalid_input"),
            (ErrorKind::UnsupportedLocator, "unsupported_locator"),
            (ErrorKind::Storage, "storage"),
        ] {
            let written = line(
                "can't read the engine's settings",
                Some(Why::from(&refused(kind))),
            );

            assert!(!written.contains(SENTINEL), "{written}");
            assert!(written.ends_with(&format!("({name})")), "{written}");
        }
    }

    #[test]
    fn a_closed_connection_or_bad_reply_is_written_without_its_cause() {
        let failures = [
            CallFailure::Closed {
                cause: SENTINEL.to_owned(),
                sent: true,
            },
            CallFailure::BadReply {
                cause: SENTINEL.to_owned(),
            },
        ];
        for failure in failures {
            let written = line("the tray can't follow the downloads", Some(Why::from(&failure)));

            assert!(!written.contains(SENTINEL), "{written}");
        }
    }

    #[test]
    fn a_call_too_large_is_written_without_its_sizes() {
        let failure = CallFailure::TooLarge {
            bytes: 987_654_321,
            limit: 123_456_789,
        };

        let written = line("can't apply the change", Some(Why::from(&failure)));

        assert_eq!(
            written,
            "bitwire: can't apply the change (a call too large to send)"
        );
    }

    #[test]
    fn a_disk_failure_is_written_by_its_kind() {
        let error = io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("/home/{SENTINEL}/unseen.json"),
        );

        let written = line("can't remember the unseen failures", Some(Why::from(&error)));

        assert!(!written.contains(SENTINEL), "{written}");
        assert!(written.ends_with("(permission denied)"), "{written}");
    }
}
