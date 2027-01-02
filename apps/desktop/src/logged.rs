//! The shell's own lines on stderr: what failed, and why by kind only. An
//! error's text can name a job, a file, or a folder, so it never goes here.

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use bw_core::api::ErrorKind;

use crate::activation::Line;
use crate::call_failure::CallFailure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// None for a code the shell does not know.
    Engine(Option<ErrorKind>),
    Io(io::ErrorKind),
    #[cfg(windows)]
    Code(u32),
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
            CallFailure::Timeout { .. } => Self::Said("the call timed out"),
        }
    }
}

impl From<&io::Error> for Why {
    fn from(error: &io::Error) -> Self {
        Self::Io(error.kind())
    }
}

static WRITTEN_TO: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);

/// Sends every later line to `writer` instead of stderr.
pub fn write_to(writer: Box<dyn Write + Send>) {
    *WRITTEN_TO.lock().unwrap_or_else(PoisonError::into_inner) = Some(writer);
}

pub fn failed(what: &'static str, why: Why) {
    write(&line(what, Some(why)));
}

pub fn said(what: &'static str) {
    write(&line(what, None));
}

pub fn counted(what: &'static str, count: usize) {
    write(&format!("bitwire: {what}: {count}"));
}

/// The count only, never a name or a path.
pub fn left_out_links(list: &'static str, count: usize) {
    write(&format!(
        "bitwire: left out of {list}: {count} links to files not on this computer's own drives"
    ));
}

pub fn window_line(line: &Line) {
    write_plain(&format!("bitwire: {line}"));
}

/// The `ui.interactive` mark (#329): how long after the process started the
/// first list page was drawn. Only a number, never a name or a path.
pub fn interactive(elapsed_ms: u64) {
    write_plain(&format!("bitwire: ui.interactive {elapsed_ms}ms"));
}

fn write_plain(line: &str) {
    if WRITTEN_TO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
    {
        write(line);
        return;
    }
    // The log file takes the line instead of stderr (#260), so a start
    // from a launcher leaves it behind. A write that fails drops the
    // line: logging never stops the process.
    if let Some(path) = log_file_path() {
        let escaped = line.replace('\n', "\\n").replace('\r', "\\r");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(file, "{escaped}");
        }
    }
}

fn log_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join("Library/Logs/Bitwire/bitwire-desktop.log"));
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join("AppData/Local")))?;
        return Some(base.join("Bitwire/logs/bitwire-desktop.log"));
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
        Some(base.join("bitwire-desktop.log"))
    }
}

// The one place the shell's lines reach stderr; `xtask check-layers`
// refuses a direct write anywhere else in the shell (#296).
#[allow(clippy::print_stderr)]
fn write(line: &str) {
    let mut written_to = WRITTEN_TO.lock().unwrap_or_else(PoisonError::into_inner);
    match written_to.as_mut() {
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
