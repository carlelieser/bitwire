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
    /// The engine's sessions kept ending soon after they connected (#604);
    /// how the last one ended travels beside it, with no cause text.
    EngineKeepsStopping,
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
        if let Some(failure) = data_folder(status.code(), &said, folders) {
            return failure;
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

/// A refused data folder or settings file, in the Product owner's words,
/// naming what this shell asked for, as the engine's stderr does not
/// (P-83, P-136), and the link at fault when that is a link above the
/// folder, rebuilt from it by the depth only the marked line tells
/// (P-134). A settings file others can change keeps "Start with default
/// settings" on the screen, as setting the file aside answers it.
fn data_folder(code: Option<i32>, said: &str, folders: &Folders) -> Option<Failure> {
    let by_status = code.and_then(exit::Refusal::of_status)?;
    let (refused, _) = Refused::read(said);
    let refusal = match refused.as_ref().and_then(|refused| refused.kind) {
        Some(Refusal::ForeignLinkAbove) if by_status == Refusal::DataFolderForeign => {
            Refusal::ForeignLinkAbove
        }
        _ => by_status,
    };
    let refused = Refused {
        kind: Some(refusal),
        ..refused.unwrap_or_else(|| Refused::new(None, ""))
    };
    let cause = refused.sentence(&folders.data, &folders.config_file())?;
    let reason = match refused.target {
        Some(exit::Target::Config) => Reason::InvalidConfiguration,
        None => Reason::Other,
    };
    Some(Failure { cause, reason })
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
        Refused::new(Some(kind), reason)
    }

    /// The window's cause for a link above the folder names both paths in
    /// full, the link rebuilt from the folder this shell asked for by its
    /// depth; for the folder itself it is P-83's (P-134, E1, E2).
    #[test]
    fn a_link_of_another_users_above_the_folder_is_named_beside_it() {
        let folders = Folders::in_data(PathBuf::from("/home/me/.local/share/bitwire"));
        let said = "bitwired: refused: {\"kind\":\"foreign_link_above\",\"reason\":\"a link on the way to it is another user's\",\"depth\":2}\n";
        let foreign = Some(i32::from(exit::DATA_FOLDER_FOREIGN));

        let cause = data_folder(foreign, said, &folders).map(|failure| failure.cause);
        let other_status = data_folder(Some(i32::from(exit::DATA_FOLDER_UNKEPT)), said, &folders)
            .map(|failure| failure.cause);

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

        let failure = data_folder(Some(i32::from(exit::DATA_FOLDER_FOREIGN)), said, &folders);

        assert_eq!(
            failure
                .as_ref()
                .map(|failure| (failure.cause.as_str(), failure.reason)),
            Some((
                "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer.",
                Reason::Other
            ))
        );
        assert_eq!(
            data_folder(Some(i32::from(exit::INVALID_POLICY)), said, &folders),
            None
        );
    }

    /// P-144: told by the status, with no path, and only the screen's usual
    /// actions.
    #[test]
    fn a_data_folder_path_that_is_not_unicode_is_worded_with_no_path_and_no_extra_action() {
        let folders = Folders::in_data(PathBuf::from("/home/me/.local/share/bitwire"));
        let said = "bitwired: refused: {\"kind\":\"data_folder_path_not_unicode\",\"reason\":\"its path is not valid Unicode\"}\n";

        let failure = data_folder(
            Some(i32::from(exit::DATA_FOLDER_PATH_NOT_UNICODE)),
            said,
            &folders,
        );

        assert_eq!(
            failure.map(|failure| (failure.cause, failure.reason)),
            Some((
                "Bitwire didn't start because the name of its data folder, or of a folder on the way to it, has characters Bitwire can't read. Rename that folder, or choose another data folder.".to_owned(),
                Reason::Other
            ))
        );
    }

    /// P-136: the file or its folder, named as this shell asked for it,
    /// with "Start with default settings" kept on the screen.
    #[test]
    fn a_settings_file_others_can_change_is_named_by_its_part_and_keeps_the_default_start() {
        let mark = |part: &str| {
            format!(
                "bitwired: refused: {{\"kind\":\"others_can_change\",\"reason\":\"other people on this computer can change it\",\"target\":\"config\",\"part\":\"{part}\"}}\n"
            )
        };
        let shown = |part: &str| {
            let failure = data_folder(Some(i32::from(exit::OTHERS_CAN_CHANGE)), &mark(part), &folders());
            failure.map(|failure| (failure.cause, failure.reason))
        };
        let file = PathBuf::from("/home/me/.config/bitwire").join("config.toml");

        assert_eq!(
            shown("file"),
            Some((
                format!(
                    "Bitwire didn't start because other people on this computer can change its settings file, {}. Have its permissions set so only your account can change it, or start with default settings.",
                    file.display()
                ),
                Reason::InvalidConfiguration
            ))
        );
        assert_eq!(
            shown("folder"),
            Some((
                "Bitwire didn't start because other people on this computer can change the folder of its settings file, /home/me/.config/bitwire. Have its permissions set so only your account can change it, or start with default settings.".to_owned(),
                Reason::InvalidConfiguration
            ))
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
