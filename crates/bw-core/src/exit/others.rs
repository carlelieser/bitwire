use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    DATA_FOLDER_FOREIGN, DATA_FOLDER_NOT_PRIVATE, DATA_FOLDER_PATH_NOT_UNICODE, DATA_FOLDER_UNKEPT,
    OTHERS_CAN_CHANGE, Refusal, Refused,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Config,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    File,
    Folder,
}

impl Refusal {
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
            | Self::MigrationFailed
            | Self::Unknown => None,
        }
    }
}

impl Refused {
    pub fn config(part: Part, reason: impl Into<String>) -> Self {
        Self {
            target: Some(Target::Config),
            part: Some(part),
            ..Self::new(Some(Refusal::OthersCanChange), reason)
        }
    }

    /// Names what the client asked for, which the engine's stderr does not.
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
