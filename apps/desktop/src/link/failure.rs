//! Why the engine did not start, as far as the window needs to tell causes apart.

use std::fmt;
use std::io::{self, Read};
use std::process::{Child, ChildStderr, ExitStatus};
use std::thread::JoinHandle;

use bw_core::exit;
use serde::Serialize;

use super::Folders;

/// What the engine says before it ends; more is not kept.
const KEPT: u64 = 8 * 1024;
const REFUSAL: &str = "invalid settings: ";
const POLICY_REFUSAL: &str = "managed policy: ";
/// What the window says when the engine is older than the data (FEATURES §5 "Engine connection").
pub const NEWER_DATA: &str = "This version is older than your data. Update Bitwire.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Other,
    /// `config.toml` holds the setting the engine refuses.
    InvalidConfiguration,
    /// A `BITWIRE_*` variable or a flag holds it.
    InvalidSettings,
    /// The database was written by a newer Bitwire; only an update helps.
    NewerData,
    /// The organization's managed policy cannot be applied; an administrator
    /// fixes it.
    InvalidPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub cause: String,
    pub reason: Reason,
}

impl From<String> for Failure {
    fn from(cause: String) -> Self {
        Self {
            cause,
            reason: Reason::Other,
        }
    }
}

impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        failure.cause
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.cause)
    }
}

/// An engine process and the start of what it says on stderr.
pub struct Spawned {
    pub child: Child,
    said: Option<JoinHandle<io::Result<String>>>,
}

impl Spawned {
    pub fn new(mut child: Child) -> Self {
        let said = child
            .stderr
            .take()
            .map(|stderr| std::thread::spawn(move || keep(stderr)));
        Self { child, said }
    }

    /// The failure of an engine that ended with `status` before it listened.
    pub fn failure(self, status: ExitStatus, folders: &Folders) -> Failure {
        if status.code() == Some(i32::from(exit::NEWER_DATABASE)) {
            return Failure {
                cause: NEWER_DATA.to_owned(),
                reason: Reason::NewerData,
            };
        }
        if status.code() == Some(i32::from(exit::INVALID_POLICY)) {
            let said = self.said.and_then(|said| said.join().ok()?.ok());
            return policy_failure(said.as_deref(), status);
        }
        let refused = status.code() == Some(i32::from(exit::INVALID_SETTINGS));
        if !refused {
            return format!("The engine stopped while starting ({status}).").into();
        }
        match self.said.map(JoinHandle::join) {
            Some(Ok(Ok(text))) => refusal(&text, folders),
            _ => format!("The engine refused your settings and ended ({status}).").into(),
        }
    }
}

/// What the window says when the managed policy cannot be applied; the
/// engine's reason follows when it said one.
fn policy_failure(said: Option<&str>, status: ExitStatus) -> Failure {
    let reason = said.and_then(|text| text.lines().find_map(policy_reason));
    let applied = match reason {
        Some(reason) => format!("can't be applied: {}", reason.trim_end_matches('.')),
        None => format!("can't be applied (the engine ended with {status})"),
    };
    Failure {
        cause: format!("Your organization's policy for Bitwire {applied}. Contact your administrator."),
        reason: Reason::InvalidPolicy,
    }
}

/// `bitwired: managed policy: <reason>`, as the engine put it.
fn policy_reason(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("bitwired: ")?
        .strip_prefix(POLICY_REFUSAL)
}

/// Keeps reading after `KEPT`, so a chatty engine never blocks on a full pipe.
fn keep(mut stderr: ChildStderr) -> io::Result<String> {
    let mut kept = Vec::new();
    (&mut stderr).take(KEPT).read_to_end(&mut kept)?;
    io::copy(&mut stderr, &mut io::sink())?;
    Ok(String::from_utf8_lossy(&kept).into_owned())
}

/// `bitwired: invalid settings: <source>: <key> <reason>`, as the engine put it.
fn refusal(said: &str, folders: &Folders) -> Failure {
    let message = first_line(said);
    let detail = message.strip_prefix(REFUSAL).unwrap_or(message);
    let file = folders.config_file().display().to_string();
    let reason = if message.contains(&file) {
        Reason::InvalidConfiguration
    } else {
        Reason::InvalidSettings
    };
    Failure {
        cause: format!("Your settings are invalid: {detail}"),
        reason,
    }
}

/// The first line the engine said, without its `bitwired: ` prefix.
fn first_line(said: &str) -> &str {
    let line = said
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    line.strip_prefix("bitwired: ").unwrap_or(line)
}
