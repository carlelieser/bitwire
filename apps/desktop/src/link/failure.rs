//! Why the engine did not start, as far as the window needs to tell causes apart.

use std::fmt;
use std::process::ExitStatus;

use bw_core::exit::{self, Refusal, Refused};
use bw_core::own_path::in_full;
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
    /// A restart's stop failed: the engine still runs, its session kept (A-5).
    NotStopped,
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
/// this shell asked for, as the engine's stderr does not (P-83), and the
/// link at fault when that is a link above it, rebuilt from that folder by
/// the depth only the marked line tells (P-134).
fn data_folder(code: Option<i32>, said: &str, folders: &Folders) -> Option<String> {
    let by_status = code.and_then(exit::Refusal::of_status)?;
    let (refused, _) = Refused::read(said);
    let refusal = match refused.as_ref().and_then(|refused| refused.kind) {
        Some(Refusal::ForeignLinkAbove) if by_status == Refusal::DataFolderForeign => {
            Refusal::ForeignLinkAbove
        }
        _ => by_status,
    };
    refusal.data_folder_sentence(&folders.data, refused.as_ref())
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
/// Whether `config.toml` holds it is told by the refusal's kind, never by
/// a path in its reason (A-123). The reason names no path (A-140): the
/// folders this shell asked for are named in full in their roles' place.
fn refusal(refused: &Refused, folders: &Folders) -> Failure {
    let reason = if refused.kind == Some(Refusal::InvalidConfigFile) {
        Reason::InvalidConfiguration
    } else {
        Reason::InvalidSettings
    };
    let shown = in_full(&refused.reason, &folders.data, &folders.config);
    Failure {
        cause: format!("Your settings are invalid: {shown}"),
        reason,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use bw_core::exit::{Refusal, Refused};

    use super::{Folders, Reason, data_folder, exit, refusal};

    fn refused(kind: Refusal, reason: &str) -> Refused {
        Refused {
            kind: Some(kind),
            reason: reason.to_owned(),
            depth: None,
        }
    }

    /// The window's cause for a link above the folder names both paths in
    /// full, the link rebuilt from the folder this shell asked for by its
    /// depth; for the folder itself it is P-83's (P-134, E1, E2).
    #[test]
    fn a_link_of_another_users_above_the_folder_is_named_beside_it() {
        let folders = Folders::in_data(PathBuf::from("/home/me/.local/share/bitwire"));
        let said = "bitwired: refused: {\"kind\":\"foreign_link_above\",\"reason\":\"a link on the way to it is another user's\",\"depth\":2}\n";
        let foreign = Some(i32::from(exit::DATA_FOLDER_FOREIGN));

        let cause = data_folder(foreign, said, &folders);
        let other_status = data_folder(Some(i32::from(exit::DATA_FOLDER_UNKEPT)), said, &folders);

        assert_eq!(
            cause.as_deref(),
            Some(
                "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because /home/me/.local, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed."
            )
        );
        assert!(
            other_status.is_some_and(|cause| cause.contains("drive")),
            "the status decides the case"
        );
    }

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

    /// The log's form writes the home folder as `~`; the kind still tells it.
    #[test]
    fn a_config_file_refusal_written_from_the_home_folder_is_told_by_its_kind() {
        let written = "~/Library/Application Support/Bitwire/config.toml: line 2, column 1: \
                       connections.per_job must be at most 16";

        let failure = refusal(&refused(Refusal::InvalidConfigFile, written), &folders());

        assert_eq!(failure.reason, Reason::InvalidConfiguration);
    }

    #[test]
    fn a_reason_that_names_the_config_file_is_not_told_by_that_name() {
        let written = "BITWIRE_DOWNLOAD_DIR: /Users/al/Library/Application Support/Bitwire/config.toml \
                       is not a folder";

        let failure = refusal(&refused(Refusal::InvalidSettings, written), &folders());

        assert_eq!(failure.reason, Reason::InvalidSettings);
    }

    fn folders() -> Folders {
        Folders {
            data: PathBuf::from("/home/me/.local/share/bitwire"),
            config: PathBuf::from("/home/me/.config/bitwire"),
        }
    }

    /// The engine's stderr names no path (A-140): the window names the
    /// file in the folder this shell asked for.
    #[test]
    fn a_config_file_named_by_its_folder_is_named_in_the_folder_this_shell_asked_for() {
        let written =
            "config.toml in the config folder: line 2, column 1: connections.per_job must be at most 16";

        let failure = refusal(&refused(Refusal::InvalidConfigFile, written), &folders());

        assert_eq!(
            failure.cause,
            format!(
                "Your settings are invalid: {}: line 2, column 1: connections.per_job must be at most 16",
                PathBuf::from("/home/me/.config/bitwire")
                    .join("config.toml")
                    .display()
            )
        );
    }
}
