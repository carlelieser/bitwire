//! Why the engine did not start, as far as the window needs to tell causes apart.

use std::fmt;
use std::process::ExitStatus;

use bw_core::exit::{self, Refused};
use bw_rpc_client::start::Started;
use serde::Serialize;

use super::Folders;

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

/// An engine process this shell started.
pub struct Spawned {
    pub process: Started,
}

impl Spawned {
    pub fn new(process: Started) -> Self {
        Self { process }
    }

    /// The failure of an engine that ended with `status` before it listened.
    pub fn failure(mut self, status: ExitStatus, folders: &Folders) -> Failure {
        if status.code() == Some(i32::from(exit::NEWER_DATABASE)) {
            return Failure {
                cause: NEWER_DATA.to_owned(),
                reason: Reason::NewerData,
            };
        }
        let is_policy = status.code() == Some(i32::from(exit::INVALID_POLICY));
        let is_settings = status.code() == Some(i32::from(exit::INVALID_SETTINGS));
        if !is_policy && !is_settings {
            return format!("The engine stopped while starting ({status}).").into();
        }
        let (refused, _) = Refused::read(&self.process.said());
        if is_policy {
            return policy_failure(refused, status);
        }
        match refused {
            Some(refused) => refusal(&refused, folders),
            None => format!("The engine refused your settings and ended ({status}).").into(),
        }
    }
}

/// What the window says when the managed policy cannot be applied; the
/// engine's reason follows when it marked one.
fn policy_failure(refused: Option<Refused>, status: ExitStatus) -> Failure {
    let applied = match refused {
        Some(refused) => format!("can't be applied: {}", refused.reason.trim_end_matches('.')),
        None => format!("can't be applied (the engine ended with {status})"),
    };
    Failure {
        cause: format!("Your organization's policy for Bitwire {applied}. Contact your administrator."),
        reason: Reason::InvalidPolicy,
    }
}

/// The settings refusal the engine marked: `<source>: <key> <reason>`.
fn refusal(refused: &Refused, folders: &Folders) -> Failure {
    let file = folders.config_file().display().to_string();
    let reason = if refused.reason.contains(&file) {
        Reason::InvalidConfiguration
    } else {
        Reason::InvalidSettings
    };
    Failure {
        cause: format!("Your settings are invalid: {}", refused.reason),
        reason,
    }
}
