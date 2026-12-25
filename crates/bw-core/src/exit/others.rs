//! A start refused because others could change what the engine reads: the
//! data folder, or the settings file and Bitwire's own folder for it,
//! marked by its target and part, with no path (A-140, A-167); and the
//! statuses a client ends with when its own check refuses the data folder.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    DATA_FOLDER_FOREIGN, DATA_FOLDER_NOT_PRIVATE, DATA_FOLDER_PATH_NOT_UNICODE, DATA_FOLDER_UNKEPT,
    OTHERS_CAN_CHANGE, Refusal, Refused,
};

/// What a refusal others could change is of, when it is not the data
/// folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// `config.toml`, the settings file.
    Config,
}

/// Which part of the [`Target`] others could change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    File,
    Folder,
}

impl Refusal {
    /// The status a data folder refusal ends with; none for any other.
    pub fn data_folder_status(self) -> Option<u8> {
        match self {
            Self::DataFolderForeign | Self::ForeignLinkAbove => Some(DATA_FOLDER_FOREIGN),
            Self::DataFolderNotPrivate => Some(DATA_FOLDER_NOT_PRIVATE),
            Self::DataFolderUnkept => Some(DATA_FOLDER_UNKEPT),
            Self::OthersCanChange => Some(OTHERS_CAN_CHANGE),
            Self::DataFolderPathNotUnicode => Some(DATA_FOLDER_PATH_NOT_UNICODE),
            Self::AlreadyRunning
            | Self::NewerDatabase
            | Self::InvalidSettings
            | Self::InvalidConfigFile
            | Self::InvalidPolicy
            | Self::Unknown => None,
        }
    }
}

impl Refused {
    /// The refusal of a settings file, or of its folder, others could
    /// change.
    pub fn config(part: Part, reason: impl Into<String>) -> Self {
        Self {
            target: Some(Target::Config),
            part: Some(part),
            ..Self::new(Some(Refusal::OthersCanChange), reason)
        }
    }

    /// What a person reads for a refused data folder or settings file, in
    /// the Product owner's words (P-83, P-114, P-136), naming what the
    /// client asked for, which the engine's stderr does not: `data`, and
    /// `config`, the settings file by the engine's own rule, or its folder
    /// for the folder part. None for any other refusal.
    pub fn sentence(&self, data: &Path, config: &Path) -> Option<String> {
        let kind = self.kind?;
        let (Some(Target::Config), Some(part)) = (self.target, self.part) else {
            return kind.data_folder_sentence(data, Some(self));
        };
        let what = match part {
            Part::File => format!("its settings file, {}", config.display()),
            Part::Folder => {
                let folder = config.parent().unwrap_or(config);
                format!("the folder of its settings file, {}", folder.display())
            }
        };
        (kind == Refusal::OthersCanChange).then(|| {
            format!(
                "Bitwire didn't start because other people on this computer can change {what}. Have its permissions set so only your account can change it, or start with default settings."
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = "/home/me/.local/share/bitwire";
    const CONFIG: &str = "/home/me/.config/bitwire/config.toml";

    #[test]
    fn a_settings_file_others_can_change_is_worded_by_its_part() {
        let sentence = |part| Refused::config(part, "x").sentence(Path::new(DATA), Path::new(CONFIG));

        assert_eq!(
            sentence(Part::File).as_deref(),
            Some(
                "Bitwire didn't start because other people on this computer can change its settings file, /home/me/.config/bitwire/config.toml. Have its permissions set so only your account can change it, or start with default settings."
            )
        );
        assert_eq!(
            sentence(Part::Folder).as_deref(),
            Some(
                "Bitwire didn't start because other people on this computer can change the folder of its settings file, /home/me/.config/bitwire. Have its permissions set so only your account can change it, or start with default settings."
            )
        );
    }

    #[test]
    fn the_settings_files_mark_names_its_target_and_part_and_no_path() {
        let line = Refused::config(Part::Folder, "other people on this computer can change it").line();

        assert!(
            line.contains(r#""kind":"others_can_change","target":"config","part":"folder""#),
            "{line}"
        );
        assert!(!line.contains("/home"), "{line}");
        assert_eq!(
            Refused::read(&line).0,
            Some(Refused::config(
                Part::Folder,
                "other people on this computer can change it"
            ))
        );
    }

    #[test]
    fn a_data_folder_refusal_is_still_worded_as_the_data_folders() {
        let refused = Refused::new(Some(Refusal::OthersCanChange), "x");

        let sentence = refused.sentence(Path::new(DATA), Path::new(CONFIG));

        assert!(
            sentence
                .is_some_and(|sentence| sentence.contains("its data folder, /home/me/.local/share/bitwire"))
        );
    }

    #[test]
    fn each_data_folder_refusal_has_its_status() {
        assert_eq!(Refusal::DataFolderForeign.data_folder_status(), Some(80));
        assert_eq!(Refusal::ForeignLinkAbove.data_folder_status(), Some(80));
        assert_eq!(Refusal::DataFolderNotPrivate.data_folder_status(), Some(81));
        assert_eq!(Refusal::DataFolderUnkept.data_folder_status(), Some(82));
        assert_eq!(Refusal::OthersCanChange.data_folder_status(), Some(83));
        assert_eq!(Refusal::DataFolderPathNotUnicode.data_folder_status(), Some(84));
        assert_eq!(Refusal::InvalidSettings.data_folder_status(), None);
    }
}
