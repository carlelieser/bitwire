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
        let said = self.process.said();
        if let Some(cause) = data_folder(status.code(), &said, folders) {
            return cause.into();
        }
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
        let (refused, _) = Refused::read(&said);
        if is_policy {
            return policy_failure(refused, status);
        }
        match refused {
            Some(refused) => refusal(&refused, folders),
            None => format!("The engine refused your settings and ended ({status}).").into(),
        }
    }
}

/// A refused data folder, in the Product owner's words, naming the folder
/// this shell asked for, as the engine's stderr does not (P-83).
fn data_folder(code: Option<i32>, said: &str, folders: &Folders) -> Option<String> {
    let refusal = code.and_then(exit::Refusal::of_status)?;
    let (refused, _) = Refused::read(said);
    let reason = refused.as_ref().map_or("", |refused| refused.reason.as_str());
    refusal.data_folder_sentence(&folders.data, reason)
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_refused_data_folder_names_the_folder_this_shell_asked_for() {
        let folders = Folders::in_data(PathBuf::from("/home/me/.local/share/bitwire"));
        let said = "bitwired: refused: {\"kind\":\"data_folder_foreign\",\"reason\":\"it belongs to another user of this computer\"}\n";

        let cause = data_folder(Some(i32::from(exit::DATA_FOLDER_FOREIGN)), said, &folders);

        assert_eq!(
            cause.as_deref(),
            Some(
                "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer."
            )
        );
        assert_eq!(
            data_folder(Some(i32::from(exit::INVALID_POLICY)), said, &folders),
            None
        );
    }
}
